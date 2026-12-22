//! Shared Agent Client Protocol (ACP) client over stdio (`agent-client-protocol` v1).

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::ExitStatus;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use agent_client_protocol::Client;
use agent_client_protocol::schema::ProtocolVersion;
use agent_client_protocol::v1::ConnectionTo;
use agent_client_protocol::v1::schema::{
    CancelNotification, ContentBlock, InitializeRequest, NewSessionRequest, PermissionOption,
    PermissionOptionKind, PromptRequest, RequestPermissionOutcome, RequestPermissionRequest,
    RequestPermissionResponse, SelectedPermissionOutcome, SessionConfigId, SessionConfigKind,
    SessionConfigOption, SessionConfigOptionCategory, SessionConfigOptionValue,
    SessionConfigSelectOptions, SessionConfigValueId, SessionId, SessionNotification,
    SessionUpdate, SetSessionConfigOptionRequest, StopReason, TextContent, ToolCall,
    ToolCallContent, ToolCallStatus, ToolCallUpdate, ToolCallUpdateFields, ToolKind,
};
use serde_json::Value;
use tokio::io::AsyncWriteExt;
use tokio::process::Child;
use tokio::sync::{Notify, mpsc};
use tokio::time::{Instant, sleep_until, timeout};

use crate::backend::AiBackend;
use crate::command::Program;
use crate::env::Env;
use crate::error::{AiError, FailKind, classify_text};
use crate::run::{
    EXIT_WAIT, Event, Group, Launch, LineError, Lines, Prepared, Run, STDERR_TAIL, log_stderr,
    prepare, progress, read_tail, run_short, shorten, spawn,
};
use crate::status::{BackendStatus, ModelOption, SignIn, parse_version};
use crate::task::{Answer, Limits, Task, check_answer};

const STATUS_PROBE_TIMEOUT: Duration = Duration::from_secs(8);
const CANCEL_FLUSH_WAIT: Duration = Duration::from_millis(250);

/// Backend-specific launch details for one ACP agent process.
pub(crate) struct AcpSpec {
    pub args: Vec<OsString>,
    pub vars: Vec<(OsString, OsString)>,
    pub cwd: PathBuf,
}

/// Information learned by probing an ACP agent's `initialize` (and optionally `session/new`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AcpProbe {
    pub version: Option<String>,
    pub models: Vec<ModelOption>,
}

/// Checks whether an ACP backend is installed and answers ACP `initialize`.
///
/// The `--version` command and the ACP `initialize` handshake run concurrently so Settings stays
/// responsive. This never calls `session/new`, so refreshing Settings › AI leaves no empty
/// sessions in the agent's history and does not start configured MCP servers. Because ACP agents
/// typically report "authentication required" only at `session/new`, a successful `initialize`
/// reports [`SignIn::Unknown`]; backends with a session-free sign-in check should report
/// [`SignIn::Yes`] or [`SignIn::No`] themselves.
pub(crate) async fn status(
    env: &Env,
    backend: AiBackend,
    probe_args: &[OsString],
    extra_vars: Vec<(OsString, OsString)>,
) -> BackendStatus {
    let program = match env.program(backend) {
        Ok(program) => program,
        Err(missing) => return BackendStatus::not_installed(backend, missing),
    };
    let mut vars = env.vars_for(&program);
    vars.extend(extra_vars);
    let cwd = env
        .work_dir(backend)
        .unwrap_or_else(|_| std::env::temp_dir());

    let (cli_version, probe) = tokio::join!(
        run_short(
            backend,
            &program,
            &["--version"],
            &cwd,
            &vars,
            Duration::from_secs(5),
        ),
        probe(backend, &program, probe_args, &cwd, &vars, false),
    );
    let version_from_cli = cli_version
        .and_then(|(code, out)| (code == Some(0)).then_some(out))
        .as_deref()
        .and_then(parse_version);
    match probe {
        Ok(probe) => {
            let version = version_from_cli.or(probe.version);
            BackendStatus::installed(backend, program.path, version, SignIn::Unknown)
        }
        Err(AiError::NotSignedIn) => {
            BackendStatus::installed(backend, program.path, version_from_cli, SignIn::No)
        }
        Err(_) => {
            BackendStatus::installed(backend, program.path, version_from_cli, SignIn::Unknown)
        }
    }
}

/// Reads the backend's dynamic model choices via ACP `initialize` + `session/new` (`mcpServers:
/// []`), returning an empty list when the backend is missing or does not report models.
///
/// Callers should invoke this lazily when the model picker needs choices for the selected backend
/// and cache the result so repeated refreshes do not create extra sessions.
#[allow(dead_code)] // Used by ACP backends that read models over ACP instead of a session-free CLI.
pub(crate) async fn models(
    env: &Env,
    backend: AiBackend,
    probe_args: &[OsString],
    extra_vars: Vec<(OsString, OsString)>,
) -> Vec<ModelOption> {
    let Ok(program) = env.program(backend) else {
        return Vec::new();
    };
    let mut vars = env.vars_for(&program);
    vars.extend(extra_vars);
    let cwd = env
        .work_dir(backend)
        .unwrap_or_else(|_| std::env::temp_dir());

    match probe(backend, &program, probe_args, &cwd, &vars, true).await {
        Ok(probe) => probe.models,
        Err(_) => Vec::new(),
    }
}

/// Starts one ACP backend, runs `initialize` (and `session/new` when `open_session` is true), and
/// closes it before returning.
pub(crate) async fn probe(
    backend: AiBackend,
    program: &Program,
    args: &[OsString],
    cwd: &Path,
    vars: &[(OsString, OsString)],
    open_session: bool,
) -> Result<AcpProbe, AiError> {
    let launch = Launch {
        backend,
        program: program.clone(),
        args: args.to_vec(),
        stdin: Vec::new(),
        cwd: cwd.to_path_buf(),
        vars: vars.to_vec(),
    };
    let limits = Limits {
        idle: STATUS_PROBE_TIMEOUT,
        total: STATUS_PROBE_TIMEOUT,
        stop_grace: Duration::from_millis(250),
        ..Limits::default()
    };
    let mut child = spawn(&launch).await?;
    let mut group = Group::new(&child);
    let stderr_task = child
        .stderr
        .take()
        .map(|err| tokio::spawn(read_tail(err, STDERR_TAIL)));

    let transport = match build_transport(&mut child, &limits) {
        Some(t) => t,
        None => {
            group.stop(&mut child, limits.stop_grace).await;
            return Err(AiError::Failed(FailKind::CouldNotStart));
        }
    };
    let too_long = Arc::clone(&transport.too_long);
    let bad_utf8 = Arc::clone(&transport.bad_utf8);
    let cwd_owned = cwd.to_path_buf();

    let client = Client.v1().name("hyperbox");
    let session_fut = client.connect_with(transport.lines, async move |cx| {
        let init = cx
            .send_request(InitializeRequest::new(ProtocolVersion::V1))
            .block_task()
            .await?;
        let version = init.agent_info.and_then(|info| {
            parse_version(&info.version)
                .or_else(|| (!info.version.is_empty()).then_some(info.version))
        });
        let models = if open_session {
            let session = cx
                .send_request(NewSessionRequest::new(cwd_owned).mcp_servers(vec![]))
                .block_task()
                .await?;
            models_from_config_options(session.config_options.as_deref().unwrap_or(&[]))
        } else {
            Vec::new()
        };
        Ok(AcpProbe { version, models })
    });

    let outcome = timeout(STATUS_PROBE_TIMEOUT, session_fut).await;
    if matches!(outcome, Ok(Ok(_))) {
        let _ = finish_child(
            &mut child,
            &mut group,
            Instant::now() + limits.stop_grace,
            limits.stop_grace,
        )
        .await;
    } else {
        group.stop(&mut child, limits.stop_grace).await;
    }
    let stderr = log_stderr(backend, stderr_task).await;

    if too_long.load(Ordering::Acquire) {
        return Err(AiError::Failed(FailKind::OutputTooLarge));
    }
    if bad_utf8.load(Ordering::Acquire) {
        return Err(AiError::Failed(FailKind::BadOutput));
    }

    match outcome {
        Ok(Ok(probe)) => Ok(probe),
        Ok(Err(error)) => Err(classify_acp_error(&error, &stderr, None)),
        Err(_) => Err(AiError::Timeout { idle: false }),
    }
}

/// Runs one `Task` over ACP stdio, streaming progress events and returning a schema-checked
/// [`Answer`].
pub(crate) fn run<F>(backend: AiBackend, env: Env, task: Task, build_spec: F) -> Run
where
    F: FnOnce(&Task, &Prepared) -> Result<AcpSpec, AiError> + Send + 'static,
{
    Run::start(move |stop, events| async move {
        let prepared = prepare(&env, backend, &task)?;
        let spec = build_spec(&task, &prepared)?;
        let deadline = Instant::now() + task.limits.total;
        progress(&events, Event::Started);

        let launch = Launch {
            backend,
            program: prepared.program,
            args: spec.args,
            stdin: Vec::new(),
            cwd: spec.cwd.clone(),
            vars: spec.vars,
        };
        let mut child = spawn(&launch).await?;
        let mut group = Group::new(&child);
        let stderr_task = child
            .stderr
            .take()
            .map(|err| tokio::spawn(read_tail(err, STDERR_TAIL)));

        let transport = match build_transport(&mut child, &task.limits) {
            Some(t) => t,
            None => {
                group.stop(&mut child, task.limits.stop_grace).await;
                return Err(AiError::Failed(FailKind::CouldNotStart));
            }
        };

        let answer_buf = Arc::new(Mutex::new(String::new()));
        let active_model = Arc::new(Mutex::new(None));
        let session_slot: Arc<Mutex<Option<SessionId>>> = Arc::new(Mutex::new(None));
        let too_long = Arc::clone(&transport.too_long);
        let bad_utf8 = Arc::clone(&transport.bad_utf8);
        let activity = Arc::clone(&transport.activity);

        let allow_tools = task.workspace.is_some();
        let client = Client
            .v1()
            .name("hyperbox")
            .on_receive_notification(
                {
                    let events = events.clone();
                    let answer_buf = Arc::clone(&answer_buf);
                    let active_model = Arc::clone(&active_model);
                    async move |notif: SessionNotification, _cx| {
                        handle_notification(notif, &answer_buf, &active_model, &events);
                        Ok(())
                    }
                },
                agent_client_protocol::on_receive_notification!(),
            )
            .on_receive_request(
                async move |req: RequestPermissionRequest, responder, _cx| {
                    responder.respond(permission_response(&req.options, allow_tools))
                },
                agent_client_protocol::on_receive_request!(),
            );

        let cwd = spec.cwd;
        let prompt_blocks = build_prompt_blocks(&task, &prepared.schema);
        let requested_model = task.model.clone();
        let stop_inner = stop.clone();
        let activity_inner = Arc::clone(&activity);
        let idle_limit = task.limits.idle;
        let session_slot_inner = Arc::clone(&session_slot);
        let active_model_inner = Arc::clone(&active_model);

        let session_fut = client.connect_with(transport.lines, async move |cx| {
            let prompt_work = run_session(
                &cx,
                cwd,
                prompt_blocks,
                requested_model,
                &session_slot_inner,
                &active_model_inner,
            );
            tokio::pin!(prompt_work);
            let mut idle_deadline = Instant::now() + idle_limit;
            loop {
                tokio::select! {
                    biased;
                    _ = stop_inner.cancelled() => {
                        let sid = session_slot_inner.lock().unwrap().clone();
                        if let Some(session_id) = sid {
                            let _ = cx.send_notification(CancelNotification::new(session_id));
                            tokio::time::sleep(CANCEL_FLUSH_WAIT).await;
                        }
                        return Ok(Err(AiError::Cancelled));
                    }
                    _ = sleep_until(deadline) => return Ok(Err(AiError::Timeout { idle: false })),
                    _ = sleep_until(idle_deadline) => return Ok(Err(AiError::Timeout { idle: true })),
                    _ = activity_inner.notified() => {
                        idle_deadline = Instant::now() + idle_limit;
                    }
                    result = &mut prompt_work => return result.map(Ok),
                }
            }
        });

        // Guard connect_with shutdown so an agent that holds pipes open cannot hang past deadline.
        let outcome = tokio::select! {
            biased;
            res = session_fut => Some(res),
            _ = sleep_until(deadline + Duration::from_secs(2)) => None,
        };

        let run_err = match &outcome {
            Some(Ok(Err(err))) => Some(err.clone()),
            None => Some(AiError::Timeout { idle: false }),
            _ => None,
        };

        let exit = if let Some(err) = run_err {
            group.stop(&mut child, task.limits.stop_grace).await;
            log_stderr(backend, stderr_task).await;
            return Err(err);
        } else if too_long.load(Ordering::Acquire) {
            group.stop(&mut child, task.limits.stop_grace).await;
            log_stderr(backend, stderr_task).await;
            return Err(AiError::Failed(FailKind::OutputTooLarge));
        } else if bad_utf8.load(Ordering::Acquire) {
            group.stop(&mut child, task.limits.stop_grace).await;
            log_stderr(backend, stderr_task).await;
            return Err(AiError::Failed(FailKind::BadOutput));
        } else {
            finish_child(&mut child, &mut group, deadline, task.limits.stop_grace).await
        };
        let stderr = log_stderr(backend, stderr_task).await;

        let stop_reason = match outcome {
            Some(Ok(Ok(reason))) => reason,
            Some(Err(err)) => return Err(classify_acp_error(&err, &stderr, exit)),
            None | Some(Ok(Err(_))) => unreachable!("handled above"),
        };

        if stop_reason == StopReason::Refusal {
            return Err(AiError::NoAnswer);
        }
        let raw = answer_buf.lock().unwrap().clone();
        let Some(value) = parse_json_answer(&raw) else {
            if let Some(classified) = classify_text(&raw).or_else(|| classify_text(&stderr)) {
                return Err(classified);
            }
            return Err(AiError::NoAnswer);
        };
        check_answer(&task.schema, &value).map_err(AiError::InvalidAnswer)?;
        let model = active_model.lock().unwrap().clone();
        Ok(Answer { value, model })
    })
}

async fn run_session(
    cx: &ConnectionTo<agent_client_protocol::Agent>,
    cwd: PathBuf,
    prompt_blocks: Vec<ContentBlock>,
    requested_model: Option<String>,
    session_slot: &Arc<Mutex<Option<SessionId>>>,
    active_model: &Arc<Mutex<Option<String>>>,
) -> Result<StopReason, agent_client_protocol::Error> {
    cx.send_request(InitializeRequest::new(ProtocolVersion::V1))
        .block_task()
        .await?;
    let session = cx
        .send_request(NewSessionRequest::new(cwd).mcp_servers(vec![]))
        .block_task()
        .await?;
    *session_slot.lock().unwrap() = Some(session.session_id.clone());

    if let Some((config_id, current)) =
        model_config_option(session.config_options.as_deref().unwrap_or(&[]))
    {
        if let Some(model) = requested_model {
            let updated = cx
                .send_request(SetSessionConfigOptionRequest::new(
                    session.session_id.clone(),
                    config_id,
                    SessionConfigOptionValue::ValueId {
                        value: SessionConfigValueId::new(model.as_str()),
                    },
                ))
                .block_task()
                .await?;
            let reported = model_config_option(&updated.config_options)
                .map(|(_, cur)| cur)
                .unwrap_or(model);
            *active_model.lock().unwrap() = Some(reported);
        } else {
            *active_model.lock().unwrap() = Some(current);
        }
    }

    let prompt_res = cx
        .send_request(PromptRequest::new(session.session_id, prompt_blocks))
        .block_task()
        .await?;
    Ok(prompt_res.stop_reason)
}

async fn finish_child(
    child: &mut Child,
    group: &mut Group,
    deadline: Instant,
    stop_grace: Duration,
) -> Option<ExitStatus> {
    let wait = EXIT_WAIT.min(deadline.saturating_duration_since(Instant::now()));
    match timeout(wait, child.wait()).await {
        Ok(Ok(status)) => {
            group.kill_rest();
            Some(status)
        }
        _ => {
            group.stop(child, stop_grace).await;
            None
        }
    }
}

type OutgoingLines = std::pin::Pin<Box<dyn futures::Sink<String, Error = std::io::Error> + Send>>;
type IncomingLines = std::pin::Pin<Box<dyn futures::Stream<Item = std::io::Result<String>> + Send>>;

struct TransportParts {
    lines: agent_client_protocol::Lines<OutgoingLines, IncomingLines>,
    activity: Arc<Notify>,
    too_long: Arc<AtomicBool>,
    bad_utf8: Arc<AtomicBool>,
}

fn build_transport(child: &mut Child, limits: &Limits) -> Option<TransportParts> {
    let stdin = child.stdin.take()?;
    let stdout = child.stdout.take()?;

    let activity = Arc::new(Notify::new());
    let too_long = Arc::new(AtomicBool::new(false));
    let bad_utf8 = Arc::new(AtomicBool::new(false));

    let outgoing_sink: OutgoingLines = Box::pin(futures::sink::unfold(
        stdin,
        |mut stdin, line: String| async move {
            stdin.write_all(line.as_bytes()).await?;
            stdin.write_all(b"\n").await?;
            stdin.flush().await?;
            Ok::<_, std::io::Error>(stdin)
        },
    ));

    let line_reader = Lines::new(stdout, limits.max_line, limits.max_output);
    let activity_clone = Arc::clone(&activity);
    let too_long_clone = Arc::clone(&too_long);
    let bad_utf8_clone = Arc::clone(&bad_utf8);

    let incoming_stream: IncomingLines = Box::pin(futures::stream::try_unfold(
        line_reader,
        move |mut reader| {
            let activity = Arc::clone(&activity_clone);
            let too_long = Arc::clone(&too_long_clone);
            let bad_utf8 = Arc::clone(&bad_utf8_clone);
            async move {
                loop {
                    match reader.next().await {
                        Ok(Some(raw)) => {
                            activity.notify_one();
                            let trimmed = raw.trim_ascii();
                            // Non-object lines on stdout are startup notices, not JSON-RPC frames.
                            if trimmed.is_empty() || trimmed[0] != b'{' {
                                continue;
                            }
                            let Ok(line) = std::str::from_utf8(trimmed) else {
                                bad_utf8.store(true, Ordering::Release);
                                return Err(std::io::Error::other("non-utf8 acp output"));
                            };
                            return Ok(Some((line.to_owned(), reader)));
                        }
                        Ok(None) => return Ok(None),
                        Err(LineError::TooLong) => {
                            too_long.store(true, Ordering::Release);
                            return Err(std::io::Error::other("acp output too long"));
                        }
                        Err(LineError::Io) => {
                            return Err(std::io::Error::other("acp stream io error"));
                        }
                    }
                }
            }
        },
    ));

    Some(TransportParts {
        lines: agent_client_protocol::Lines::new(outgoing_sink, incoming_stream),
        activity,
        too_long,
        bad_utf8,
    })
}

fn handle_notification(
    notif: SessionNotification,
    answer_buf: &Arc<Mutex<String>>,
    active_model: &Arc<Mutex<Option<String>>>,
    events: &mpsc::Sender<Event>,
) {
    match notif.update {
        SessionUpdate::AgentMessageChunk(chunk) => {
            if let ContentBlock::Text(text) = chunk.content
                && !text.text.is_empty()
            {
                answer_buf.lock().unwrap().push_str(&text.text);
                progress(events, Event::Delta(text.text));
            }
        }
        SessionUpdate::AgentThoughtChunk(_)
        | SessionUpdate::Plan(_)
        | SessionUpdate::PlanUpdate(_) => {
            progress(events, Event::Activity);
        }
        SessionUpdate::ToolCall(tc) => {
            progress(events, tool_event(&tc));
        }
        SessionUpdate::ToolCallUpdate(upd) => {
            if let Some(event) = tool_done_event(&upd) {
                progress(events, event);
            }
        }
        SessionUpdate::ConfigOptionUpdate(upd) => {
            if let Some((_, current)) = model_config_option(&upd.config_options) {
                *active_model.lock().unwrap() = Some(current);
            }
        }
        _ => {}
    }
}

fn tool_event(tc: &ToolCall) -> Event {
    let name = tc
        .name
        .clone()
        .filter(|n| !n.trim().is_empty())
        .unwrap_or_else(|| tool_kind_name(tc.kind).to_owned());
    let detail = tc
        .raw_input
        .as_ref()
        .and_then(tool_detail_from_value)
        .filter(|d| !d.is_empty())
        .unwrap_or_else(|| shorten(&tc.title));
    Event::Tool { name, detail }
}

fn tool_detail_from_value(input: &Value) -> Option<String> {
    ["command", "url", "query", "file_path", "path", "pattern"]
        .iter()
        .find_map(|key| input.get(*key).and_then(Value::as_str))
        .map(shorten)
}

fn tool_kind_name(kind: ToolKind) -> &'static str {
    match kind {
        ToolKind::Read => "Read",
        ToolKind::Edit => "Edit",
        ToolKind::Delete => "Delete",
        ToolKind::Move => "Move",
        ToolKind::Search => "Search",
        ToolKind::Execute => "Shell",
        ToolKind::Think => "Think",
        ToolKind::Fetch => "WebFetch",
        ToolKind::SwitchMode => "SwitchMode",
        _ => "Tool",
    }
}

fn tool_done_event(upd: &ToolCallUpdate) -> Option<Event> {
    let status = upd.fields.status?;
    let ok = match status {
        ToolCallStatus::Completed => true,
        ToolCallStatus::Failed => false,
        ToolCallStatus::Pending | ToolCallStatus::InProgress => return None,
        _ => return None,
    };
    Some(Event::ToolDone {
        ok,
        output: shorten(&tool_output_text(&upd.fields)),
    })
}

fn tool_output_text(fields: &ToolCallUpdateFields) -> String {
    if let Some(parts) = &fields.content {
        let mut texts = Vec::new();
        for part in parts {
            if let ToolCallContent::Content(content) = part
                && let ContentBlock::Text(t) = &content.content
                && !t.text.is_empty()
            {
                texts.push(t.text.as_str());
            }
        }
        if !texts.is_empty() {
            return texts.join("\n");
        }
    }
    match &fields.raw_output {
        Some(Value::String(s)) => s.clone(),
        Some(v) if !v.is_null() => v.to_string(),
        _ => String::new(),
    }
}

pub(crate) fn permission_response(
    options: &[PermissionOption],
    allow_tools: bool,
) -> RequestPermissionResponse {
    let preferred = if allow_tools {
        [
            PermissionOptionKind::AllowOnce,
            PermissionOptionKind::AllowAlways,
        ]
    } else {
        [
            PermissionOptionKind::RejectAlways,
            PermissionOptionKind::RejectOnce,
        ]
    };
    for kind in preferred {
        if let Some(option) = options.iter().find(|opt| opt.kind == kind) {
            return RequestPermissionResponse::new(RequestPermissionOutcome::Selected(
                SelectedPermissionOutcome::new(option.option_id.clone()),
            ));
        }
    }
    RequestPermissionResponse::new(RequestPermissionOutcome::Cancelled)
}

fn model_option_entry(options: &[SessionConfigOption]) -> Option<&SessionConfigOption> {
    options
        .iter()
        .find(|opt| matches!(opt.category, Some(SessionConfigOptionCategory::Model)))
        .or_else(|| options.iter().find(|opt| opt.id.0.as_ref() == "model"))
}

pub(crate) fn model_config_option(
    options: &[SessionConfigOption],
) -> Option<(SessionConfigId, String)> {
    let opt = model_option_entry(options)?;
    match &opt.kind {
        SessionConfigKind::Select(sel) => Some((opt.id.clone(), sel.current_value.0.to_string())),
        _ => None,
    }
}

pub(crate) fn models_from_config_options(options: &[SessionConfigOption]) -> Vec<ModelOption> {
    let Some(opt) = model_option_entry(options) else {
        return Vec::new();
    };
    let SessionConfigKind::Select(select) = &opt.kind else {
        return Vec::new();
    };
    let mut out = vec![ModelOption {
        id: None,
        name: "Default".to_owned(),
    }];
    let mut push_opt = |value: &str, name: &str| {
        if value.is_empty() {
            return;
        }
        out.push(ModelOption {
            id: Some(value.to_owned()),
            name: if name.trim().is_empty() {
                value.to_owned()
            } else {
                name.to_owned()
            },
        });
    };
    match &select.options {
        SessionConfigSelectOptions::Ungrouped(items) => {
            for item in items {
                push_opt(item.value.0.as_ref(), &item.name);
            }
        }
        SessionConfigSelectOptions::Grouped(groups) => {
            for group in groups {
                for item in &group.options {
                    push_opt(item.value.0.as_ref(), &item.name);
                }
            }
        }
        _ => {}
    }
    if out.len() == 1 {
        return Vec::new();
    }
    out
}

/// Builds the ACP `session/prompt` content blocks with Hyperbox's instructions and answer JSON
/// Schema in the first block, separate from the person's task text in the second block.
pub(crate) fn build_prompt_blocks(task: &Task, schema_json: &str) -> Vec<ContentBlock> {
    let mut instructions = String::new();
    if !task.system_prompt.trim().is_empty() {
        instructions.push_str(task.system_prompt.trim());
        instructions.push_str("\n\n");
    }
    instructions.push_str("Return only one valid JSON object matching this JSON Schema, with no markdown code fences or surrounding text:\n");
    instructions.push_str(schema_json);
    vec![
        ContentBlock::Text(TextContent::new(instructions)),
        ContentBlock::Text(TextContent::new(task.prompt.clone())),
    ]
}

/// Extracts a single JSON object from an ACP agent's text output, stripping markdown code fences
/// if the model wrapped its answer despite instructions.
pub(crate) fn parse_json_answer(text: &str) -> Option<Value> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Ok(value) = serde_json::from_str::<Value>(trimmed)
        && value.is_object()
    {
        return Some(value);
    }
    let unfenced = strip_code_fence(trimmed)?;
    let value = serde_json::from_str::<Value>(unfenced).ok()?;
    value.is_object().then_some(value)
}

fn strip_code_fence(text: &str) -> Option<&str> {
    let rest = text.strip_prefix("```")?;
    let after_lang = rest.find('\n').map(|idx| &rest[idx + 1..])?;
    let body = after_lang.trim_end().strip_suffix("```")?;
    Some(body.trim())
}

pub(crate) fn classify_acp_error(
    error: &agent_client_protocol::Error,
    stderr: &str,
    exit: Option<ExitStatus>,
) -> AiError {
    let code = i32::from(error.code);
    if let Some(classified) = classify_text(&error.message).or_else(|| classify_text(stderr)) {
        return classified;
    }
    // ACP / JSON-RPC server-defined -32000 often carries auth_required without standard phrasing.
    if code == -32000 && error.message.to_ascii_lowercase().contains("auth") {
        return AiError::NotSignedIn;
    }
    if let Some(data) = &error.data
        && let Some(classified) = classify_text(&data.to_string())
    {
        return classified;
    }
    // Parse/transport failures from agent_client_protocol map to BadOutput when process exited cleanly.
    if code == -32700 {
        return AiError::Failed(FailKind::BadOutput);
    }
    AiError::Failed(match exit {
        Some(status) if status.success() => FailKind::BadOutput,
        _ => FailKind::ToolError,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use agent_client_protocol::v1::schema::{
        PermissionOptionId, SessionConfigGroupId, SessionConfigSelectGroup,
        SessionConfigSelectOption,
    };
    use serde_json::json;

    #[test]
    fn extracts_grouped_and_ungrouped_models() {
        let ungrouped = SessionConfigOption::select(
            "model",
            "Model",
            "m1",
            vec![
                SessionConfigSelectOption::new("m1", "Model One"),
                SessionConfigSelectOption::new("m2", ""),
            ],
        )
        .category(SessionConfigOptionCategory::Model);
        let models = models_from_config_options(&[ungrouped]);
        assert_eq!(
            models,
            vec![
                ModelOption {
                    id: None,
                    name: "Default".into(),
                },
                ModelOption {
                    id: Some("m1".into()),
                    name: "Model One".into(),
                },
                ModelOption {
                    id: Some("m2".into()),
                    name: "m2".into(),
                },
            ]
        );

        let grouped = SessionConfigOption::select(
            "model",
            "Model",
            "g1",
            vec![SessionConfigSelectGroup::new(
                SessionConfigGroupId::new("grp"),
                "Group",
                vec![SessionConfigSelectOption::new("g1", "Grouped One")],
            )],
        );
        assert_eq!(models_from_config_options(&[grouped]).len(), 2);
    }

    #[test]
    fn permission_policy_follows_workspace() {
        let opts = vec![
            PermissionOption::new(
                PermissionOptionId::new("allow_once"),
                "Allow once",
                PermissionOptionKind::AllowOnce,
            ),
            PermissionOption::new(
                PermissionOptionId::new("reject_once"),
                "Reject once",
                PermissionOptionKind::RejectOnce,
            ),
            PermissionOption::new(
                PermissionOptionId::new("reject_always"),
                "Reject always",
                PermissionOptionKind::RejectAlways,
            ),
        ];
        assert_eq!(
            permission_response(&opts, true).outcome,
            RequestPermissionOutcome::Selected(SelectedPermissionOutcome::new("allow_once"))
        );
        assert_eq!(
            permission_response(&opts, false).outcome,
            RequestPermissionOutcome::Selected(SelectedPermissionOutcome::new("reject_always"))
        );
        assert_eq!(
            permission_response(&[], false).outcome,
            RequestPermissionOutcome::Cancelled
        );
    }

    #[test]
    fn build_prompt_blocks_separates_instructions_from_user_prompt() {
        let task = sample_task(None);
        let schema = serde_json::to_string(&task.schema).unwrap();
        let blocks = build_prompt_blocks(&task, &schema);
        assert_eq!(blocks.len(), 2);
        let ContentBlock::Text(first) = &blocks[0] else {
            panic!("expected text block 0");
        };
        let ContentBlock::Text(second) = &blocks[1] else {
            panic!("expected text block 1");
        };
        assert!(first.text.contains("Write concise HTML."));
        assert!(first.text.contains(&schema));
        assert!(!first.text.contains("PRIVATE-PROMPT"));
        assert_eq!(second.text, "PRIVATE-PROMPT Lina");
    }

    #[test]
    fn parses_plain_and_fenced_json_objects() {
        assert_eq!(
            parse_json_answer("{\"ok\":true}"),
            Some(json!({"ok": true}))
        );
        assert_eq!(
            parse_json_answer("```json\n{\"ok\":true}\n```"),
            Some(json!({"ok": true}))
        );
        assert_eq!(parse_json_answer("I cannot help with that."), None);
        assert_eq!(parse_json_answer("[1, 2, 3]"), None);
    }

    #[test]
    fn classifies_acp_errors() {
        let auth = agent_client_protocol::Error::new(-32000, "Authentication required");
        assert_eq!(classify_acp_error(&auth, "", None), AiError::NotSignedIn);
        let outdated = agent_client_protocol::Error::internal_error();
        assert_eq!(
            classify_acp_error(&outdated, "flag provided but not defined: -settings", None),
            AiError::Failed(FailKind::Outdated)
        );
        let rate = agent_client_protocol::Error::new(-32000, "limit")
            .data(json!({"detail": "429 Too Many Requests"}));
        assert_eq!(
            classify_acp_error(&rate, "", None),
            AiError::RateLimited { retry_after: None }
        );
    }

    fn write_fake_acp(dir: &Path, name: &str, script_body: &str) -> std::path::PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let path = dir.join(name);
        let full = format!("#!/bin/sh\nPATH=/usr/bin:/bin\nexport PATH\n{script_body}");
        std::fs::write(&path, full).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    fn fake_env(root: &Path, bin: &Path, log: &Path) -> Env {
        Env::with_search_path(root.join("work"), vec![bin.to_path_buf()])
            .set_var("FAKE_LOG", log.as_os_str())
    }

    fn sample_task(workspace: Option<PathBuf>) -> Task {
        Task {
            system_prompt: "Write concise HTML.".into(),
            prompt: "PRIVATE-PROMPT Lina".into(),
            schema: json!({
                "type": "object",
                "properties": {"name": {"type": "string"}},
                "required": ["name"],
                "additionalProperties": false
            }),
            model: Some("m2".into()),
            limits: Limits {
                idle: Duration::from_secs(3),
                total: Duration::from_secs(5),
                stop_grace: Duration::from_millis(200),
                ..Limits::default()
            },
            workspace,
        }
    }

    async fn collect_events(mut run: Run) -> Vec<Event> {
        let mut out = Vec::new();
        while let Some(ev) = run.next().await {
            out.push(ev);
        }
        out
    }

    #[tokio::test]
    async fn fake_acp_streams_tools_and_sets_model() {
        let tmp = tempfile::tempdir().unwrap();
        let bin = tmp.path().join("bin");
        let log = tmp.path().join("log");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::create_dir_all(&log).unwrap();

        let script = r#"
printf '%s\n' "$@" > "$FAKE_LOG/args"
pwd > "$FAKE_LOG/cwd"
while IFS= read -r line; do
  printf '%s\n' "$line" >> "$FAKE_LOG/rpc"
  id=$(printf '%s\n' "$line" | sed -n -E 's/.*"id":("[^"]*"|[0-9]+).*/\1/p')
  case "$line" in
    *'"method":"initialize"'*)
      printf 'stray startup notice that is not json\n'
      printf '{"jsonrpc":"2.0","id":%s,"result":{"protocolVersion":1,"agentCapabilities":{},"authMethods":[],"agentInfo":{"name":"fake","version":"2.4.0"}}}\n' "$id"
      ;;
    *'"method":"session/new"'*)
      printf '{"jsonrpc":"2.0","id":%s,"result":{"sessionId":"s-1","configOptions":[{"id":"model","name":"Model","category":"model","type":"select","currentValue":"m1","options":[{"value":"m1","name":"One"},{"value":"m2","name":"Two"}]}]}}\n' "$id"
      ;;
    *'"method":"session/set_config_option"'*)
      printf '{"jsonrpc":"2.0","id":%s,"result":{"configOptions":[{"id":"model","name":"Model","category":"model","type":"select","currentValue":"m2","options":[{"value":"m1","name":"One"},{"value":"m2","name":"Two"}]}]}}\n' "$id"
      ;;
    *'"method":"session/prompt"'*)
      printf '{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"s-1","update":{"sessionUpdate":"agent_thought_chunk","content":{"type":"text","text":"thinking"}}}}\n'
      printf '{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"s-1","update":{"sessionUpdate":"tool_call","toolCallId":"t1","title":"Run ls","kind":"execute","status":"pending","rawInput":{"command":"ls -la"}}}}\n'
      printf '{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"s-1","update":{"sessionUpdate":"tool_call_update","toolCallId":"t1","status":"completed","rawOutput":"ok"}}}\n'
      printf '%s\n' '{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"s-1","update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"{\"name\":"}}}}'
      printf '%s\n' '{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"s-1","update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"\"Lina\"}"}}}}'
      printf '{"jsonrpc":"2.0","id":%s,"result":{"stopReason":"end_turn"}}\n' "$id"
      exit 0
      ;;
  esac
done
"#;
        write_fake_acp(&bin, "claude", script);
        let env = fake_env(tmp.path(), &bin, &log);
        let task = sample_task(None);
        let run = run(AiBackend::ClaudeCode, env, task, |_task, prep| {
            Ok(AcpSpec {
                args: vec![OsString::from("acp"), OsString::from("--pure")],
                vars: prep.vars.clone(),
                cwd: prep.cwd.clone(),
            })
        });
        let events = collect_events(run).await;
        assert_eq!(events[0], Event::Started);
        assert!(events.contains(&Event::Activity), "{events:?}");
        assert!(events.contains(&Event::Tool {
            name: "Shell".into(),
            detail: "ls -la".into(),
        }));
        assert!(events.contains(&Event::ToolDone {
            ok: true,
            output: "ok".into(),
        }));
        assert!(events.contains(&Event::Delta("{\"name\":".into())));
        let Some(Event::Finished(Ok(answer))) = events.last() else {
            panic!("expected Finished(Ok), got {events:?}");
        };
        assert_eq!(answer.value, json!({"name": "Lina"}));
        assert_eq!(answer.model.as_deref(), Some("m2"));

        let args = std::fs::read_to_string(log.join("args")).unwrap();
        assert!(!args.contains("PRIVATE-PROMPT"));
        let rpc = std::fs::read_to_string(log.join("rpc")).unwrap();
        let prompt_req: Value = rpc
            .lines()
            .filter_map(|line| serde_json::from_str::<Value>(line).ok())
            .find(|v| v.get("method").and_then(Value::as_str) == Some("session/prompt"))
            .expect("session/prompt request recorded");
        let blocks = prompt_req["params"]["prompt"]
            .as_array()
            .expect("prompt content blocks array");
        assert_eq!(blocks.len(), 2, "{blocks:?}");
        let instructions = blocks[0]["text"].as_str().unwrap_or("");
        assert!(
            instructions.contains("Write concise HTML."),
            "{instructions}"
        );
        assert!(
            instructions.contains("\"required\":[\"name\"]"),
            "{instructions}"
        );
        assert!(!instructions.contains("PRIVATE-PROMPT"), "{instructions}");
        assert_eq!(blocks[1]["text"], "PRIVATE-PROMPT Lina");
    }

    #[tokio::test]
    async fn fake_acp_enforces_permission_policy_by_workspace() {
        let tmp = tempfile::tempdir().unwrap();
        let bin = tmp.path().join("bin");
        let log = tmp.path().join("log");
        let ws = tmp.path().join("workspace");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::create_dir_all(&log).unwrap();
        std::fs::create_dir_all(&ws).unwrap();

        let script = r#"
while IFS= read -r line; do
  id=$(printf '%s\n' "$line" | sed -n -E 's/.*"id":("[^"]*"|[0-9]+).*/\1/p')
  case "$line" in
    *'"method":"initialize"'*)
      printf '{"jsonrpc":"2.0","id":%s,"result":{"protocolVersion":1,"agentCapabilities":{},"authMethods":[]}}\n' "$id"
      ;;
    *'"method":"session/new"'*)
      printf '{"jsonrpc":"2.0","id":%s,"result":{"sessionId":"s-1"}}\n' "$id"
      ;;
    *'"method":"session/prompt"'*)
      prompt_id="$id"
      printf '{"jsonrpc":"2.0","id":99,"method":"session/request_permission","params":{"sessionId":"s-1","toolCall":{"toolCallId":"t1"},"options":[{"optionId":"allow_once","name":"Allow once","kind":"allow_once"},{"optionId":"reject_always","name":"Reject always","kind":"reject_always"}]}}\n'
      ;;
    *'"id":99'*)
      printf '%s\n' "$line" > "$FAKE_LOG/perm_reply"
      printf '%s\n' '{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"s-1","update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"{\"name\":\"Ok\"}"}}}}'
      printf '{"jsonrpc":"2.0","id":%s,"result":{"stopReason":"end_turn"}}\n' "$prompt_id"
      exit 0
      ;;
  esac
done
"#;
        write_fake_acp(&bin, "claude", script);
        let env = fake_env(tmp.path(), &bin, &log);

        // No workspace -> must reject.
        let mut t = sample_task(None);
        t.model = None;
        let answer = run(AiBackend::ClaudeCode, env.clone(), t, |_t, prep| {
            Ok(AcpSpec {
                args: vec![OsString::from("acp")],
                vars: prep.vars.clone(),
                cwd: prep.cwd.clone(),
            })
        })
        .finish()
        .await;
        assert!(answer.is_ok(), "{answer:?}");
        let reply_no_ws = std::fs::read_to_string(log.join("perm_reply")).unwrap();
        assert!(reply_no_ws.contains("reject_always"), "{reply_no_ws}");

        // With workspace -> must allow.
        let mut t2 = sample_task(Some(ws));
        t2.model = None;
        let answer2 = run(AiBackend::ClaudeCode, env, t2, |_t, prep| {
            Ok(AcpSpec {
                args: vec![OsString::from("acp")],
                vars: prep.vars.clone(),
                cwd: prep.cwd.clone(),
            })
        })
        .finish()
        .await;
        assert!(answer2.is_ok(), "{answer2:?}");
        let reply_ws = std::fs::read_to_string(log.join("perm_reply")).unwrap();
        assert!(reply_ws.contains("allow_once"), "{reply_ws}");
    }

    #[tokio::test]
    async fn fake_acp_status_uses_initialize_only_and_models_loads_separately() {
        let tmp = tempfile::tempdir().unwrap();
        let bin = tmp.path().join("bin");
        let log = tmp.path().join("log");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::create_dir_all(&log).unwrap();

        let ok_script = r#"
if [ "${1:-}" = "--version" ]; then
  printf 'fake-agent 1.9.2\n'
  exit 0
fi
while IFS= read -r line; do
  printf '%s\n' "$line" >> "$FAKE_LOG/rpc"
  id=$(printf '%s\n' "$line" | sed -n -E 's/.*"id":("[^"]*"|[0-9]+).*/\1/p')
  case "$line" in
    *'"method":"initialize"'*)
      printf '{"jsonrpc":"2.0","id":%s,"result":{"protocolVersion":1,"agentCapabilities":{},"authMethods":[{"id":"oauth","name":"Sign in"}]}}\n' "$id"
      ;;
    *'"method":"session/new"'*)
      printf '{"jsonrpc":"2.0","id":%s,"result":{"sessionId":"s-1","configOptions":[{"id":"model","name":"Model","category":"model","type":"select","currentValue":"m-fast","options":[{"value":"m-fast","name":"Fast"}]}]}}\n' "$id"
      exit 0
      ;;
  esac
done
"#;
        write_fake_acp(&bin, "claude", ok_script);
        let env = fake_env(tmp.path(), &bin, &log);
        let st = status(
            &env,
            AiBackend::ClaudeCode,
            &[OsString::from("acp")],
            vec![],
        )
        .await;
        assert_eq!(st.signed_in, SignIn::Unknown);
        assert_eq!(st.install.unwrap().version.as_deref(), Some("1.9.2"));
        assert!(st.models.is_empty());
        let status_rpc = std::fs::read_to_string(log.join("rpc")).unwrap();
        assert!(
            status_rpc.contains("\"method\":\"initialize\""),
            "{status_rpc}"
        );
        assert!(
            !status_rpc.contains("\"method\":\"session/new\""),
            "status must not open a session: {status_rpc}"
        );

        let dynamic = models(
            &env,
            AiBackend::ClaudeCode,
            &[OsString::from("acp")],
            vec![],
        )
        .await;
        assert_eq!(
            dynamic,
            vec![
                ModelOption {
                    id: None,
                    name: "Default".into(),
                },
                ModelOption {
                    id: Some("m-fast".into()),
                    name: "Fast".into(),
                },
            ]
        );

        let session_auth_fail_script = r#"
if [ "${1:-}" = "--version" ]; then
  printf 'fake-agent 1.9.2\n'
  exit 0
fi
while IFS= read -r line; do
  id=$(printf '%s\n' "$line" | sed -n -E 's/.*"id":("[^"]*"|[0-9]+).*/\1/p')
  case "$line" in
    *'"method":"initialize"'*)
      printf '{"jsonrpc":"2.0","id":%s,"result":{"protocolVersion":1,"agentCapabilities":{},"authMethods":[{"id":"oauth","name":"Sign in"}]}}\n' "$id"
      ;;
    *'"method":"session/new"'*)
      printf '{"jsonrpc":"2.0","id":%s,"error":{"code":-32000,"message":"Authentication required"}}\n' "$id"
      exit 0
      ;;
  esac
done
"#;
        write_fake_acp(&bin, "claude", session_auth_fail_script);
        let st_session_auth = status(
            &env,
            AiBackend::ClaudeCode,
            &[OsString::from("acp")],
            vec![],
        )
        .await;
        assert_eq!(st_session_auth.signed_in, SignIn::Unknown);
        assert!(st_session_auth.models.is_empty());
        let mut t = sample_task(None);
        t.model = None;
        let run_auth = run(AiBackend::ClaudeCode, env.clone(), t, |_t, prep| {
            Ok(AcpSpec {
                args: vec![OsString::from("acp")],
                vars: prep.vars.clone(),
                cwd: prep.cwd.clone(),
            })
        })
        .finish()
        .await;
        assert_eq!(run_auth, Err(AiError::NotSignedIn));

        let auth_fail_script = r#"
if [ "${1:-}" = "--version" ]; then
  printf 'fake-agent 1.9.2\n'
  exit 0
fi
while IFS= read -r line; do
  id=$(printf '%s\n' "$line" | sed -n -E 's/.*"id":("[^"]*"|[0-9]+).*/\1/p')
  case "$line" in
    *'"method":"initialize"'*)
      printf '{"jsonrpc":"2.0","id":%s,"error":{"code":-32000,"message":"Authentication required"}}\n' "$id"
      exit 0
      ;;
  esac
done
"#;
        write_fake_acp(&bin, "claude", auth_fail_script);
        let st2 = status(
            &env,
            AiBackend::ClaudeCode,
            &[OsString::from("acp")],
            vec![],
        )
        .await;
        assert_eq!(st2.signed_in, SignIn::No);
        assert!(st2.models.is_empty());
    }

    #[tokio::test]
    async fn fake_acp_stop_cancels_and_kills_process_group() {
        let tmp = tempfile::tempdir().unwrap();
        let bin = tmp.path().join("bin");
        let log = tmp.path().join("log");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::create_dir_all(&log).unwrap();

        let script = r#"
while IFS= read -r line; do
  id=$(printf '%s\n' "$line" | sed -n -E 's/.*"id":("[^"]*"|[0-9]+).*/\1/p')
  case "$line" in
    *'"method":"initialize"'*)
      printf '{"jsonrpc":"2.0","id":%s,"result":{"protocolVersion":1,"agentCapabilities":{},"authMethods":[]}}\n' "$id"
      ;;
    *'"method":"session/new"'*)
      printf '{"jsonrpc":"2.0","id":%s,"result":{"sessionId":"s-cancel"}}\n' "$id"
      ;;
    *'"method":"session/prompt"'*)
      sleep 30 &
      printf '%s\n' "$!" > "$FAKE_LOG/child.pid"
      ;;
    *'"method":"session/cancel"'*)
      printf 'cancelled\n' > "$FAKE_LOG/got_cancel"
      ;;
  esac
done
"#;
        write_fake_acp(&bin, "claude", script);
        let env = fake_env(tmp.path(), &bin, &log);
        let mut t = sample_task(None);
        t.model = None;
        t.limits.total = Duration::from_secs(10);
        t.limits.idle = Duration::from_secs(10);
        let run = run(AiBackend::ClaudeCode, env, t, |_t, prep| {
            Ok(AcpSpec {
                args: vec![OsString::from("acp")],
                vars: prep.vars.clone(),
                cwd: prep.cwd.clone(),
            })
        });
        let stop = run.stop_handle();
        let log_for_wait = log.clone();
        let wait_pid = tokio::spawn(async move {
            for _ in 0..200 {
                if let Ok(s) = std::fs::read_to_string(log_for_wait.join("child.pid"))
                    && !s.trim().is_empty()
                {
                    return s.trim().to_owned();
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            panic!("child.pid not written");
        });
        let child_pid = wait_pid.await.unwrap();
        stop.stop();
        assert_eq!(run.finish().await, Err(AiError::Cancelled));
        assert!(
            log.join("got_cancel").exists(),
            "session/cancel was not received before process group shutdown"
        );

        for _ in 0..100 {
            let alive = std::process::Command::new("kill")
                .args(["-0", &child_pid])
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status()
                .map(|s| s.success())
                .unwrap_or(false);
            if !alive {
                return;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        panic!("grandchild process {child_pid} still alive after stop");
    }

    #[tokio::test]
    async fn fake_acp_caps_oversized_line_and_idle_timeout() {
        let tmp = tempfile::tempdir().unwrap();
        let bin = tmp.path().join("bin");
        let log = tmp.path().join("log");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::create_dir_all(&log).unwrap();

        let big_script = r#"
while IFS= read -r line; do
  id=$(printf '%s\n' "$line" | sed -n -E 's/.*"id":("[^"]*"|[0-9]+).*/\1/p')
  case "$line" in
    *'"method":"initialize"'*)
      printf '{"jsonrpc":"2.0","id":%s,"result":{"protocolVersion":1,"agentCapabilities":{},"authMethods":[]}}\n' "$id"
      ;;
    *'"method":"session/new"'*)
      printf '{"jsonrpc":"2.0","id":%s,"result":{"sessionId":"s-1"}}\n' "$id"
      ;;
    *'"method":"session/prompt"'*)
      python3 -c 'print("{" + "\"x\":\"" + "a"*500 + "\"}")' 2>/dev/null || printf '{"x":"%0500d"}\n' 0
      sleep 1
      ;;
  esac
done
"#;
        write_fake_acp(&bin, "claude", big_script);
        let env = fake_env(tmp.path(), &bin, &log);
        let mut t = sample_task(None);
        t.model = None;
        t.limits.max_line = 200;
        let res = run(AiBackend::ClaudeCode, env.clone(), t, |_t, prep| {
            Ok(AcpSpec {
                args: vec![OsString::from("acp")],
                vars: prep.vars.clone(),
                cwd: prep.cwd.clone(),
            })
        })
        .finish()
        .await;
        assert_eq!(res, Err(AiError::Failed(FailKind::OutputTooLarge)));

        let idle_script = r#"
while IFS= read -r line; do
  id=$(printf '%s\n' "$line" | sed -n -E 's/.*"id":("[^"]*"|[0-9]+).*/\1/p')
  case "$line" in
    *'"method":"initialize"'*)
      printf '{"jsonrpc":"2.0","id":%s,"result":{"protocolVersion":1,"agentCapabilities":{},"authMethods":[]}}\n' "$id"
      ;;
    *'"method":"session/new"'*)
      printf '{"jsonrpc":"2.0","id":%s,"result":{"sessionId":"s-1"}}\n' "$id"
      ;;
    *'"method":"session/prompt"'*)
      sleep 5
      ;;
  esac
done
"#;
        write_fake_acp(&bin, "claude", idle_script);
        let mut t2 = sample_task(None);
        t2.model = None;
        t2.limits.idle = Duration::from_millis(200);
        t2.limits.total = Duration::from_secs(3);
        let res2 = run(AiBackend::ClaudeCode, env, t2, |_t, prep| {
            Ok(AcpSpec {
                args: vec![OsString::from("acp")],
                vars: prep.vars.clone(),
                cwd: prep.cwd.clone(),
            })
        })
        .finish()
        .await;
        assert_eq!(res2, Err(AiError::Timeout { idle: true }));
    }

    #[tokio::test]
    async fn fake_acp_handles_refusal_and_invalid_schema() {
        let tmp = tempfile::tempdir().unwrap();
        let bin = tmp.path().join("bin");
        let log = tmp.path().join("log");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::create_dir_all(&log).unwrap();

        let refusal_script = r#"
while IFS= read -r line; do
  id=$(printf '%s\n' "$line" | sed -n -E 's/.*"id":("[^"]*"|[0-9]+).*/\1/p')
  case "$line" in
    *'"method":"initialize"'*)
      printf '{"jsonrpc":"2.0","id":%s,"result":{"protocolVersion":1,"agentCapabilities":{},"authMethods":[]}}\n' "$id"
      ;;
    *'"method":"session/new"'*)
      printf '{"jsonrpc":"2.0","id":%s,"result":{"sessionId":"s-1"}}\n' "$id"
      ;;
    *'"method":"session/prompt"'*)
      printf '%s\n' '{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"s-1","update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"{\"name\":\"Lina\"}"}}}}'
      printf '{"jsonrpc":"2.0","id":%s,"result":{"stopReason":"refusal"}}\n' "$id"
      exit 0
      ;;
  esac
done
"#;
        write_fake_acp(&bin, "claude", refusal_script);
        let env = fake_env(tmp.path(), &bin, &log);
        let mut t = sample_task(None);
        t.model = None;
        let res = run(AiBackend::ClaudeCode, env.clone(), t, |_t, prep| {
            Ok(AcpSpec {
                args: vec![OsString::from("acp")],
                vars: prep.vars.clone(),
                cwd: prep.cwd.clone(),
            })
        })
        .finish()
        .await;
        assert_eq!(res, Err(AiError::NoAnswer));

        let invalid_schema_script = r#"
while IFS= read -r line; do
  id=$(printf '%s\n' "$line" | sed -n -E 's/.*"id":("[^"]*"|[0-9]+).*/\1/p')
  case "$line" in
    *'"method":"initialize"'*)
      printf '{"jsonrpc":"2.0","id":%s,"result":{"protocolVersion":1,"agentCapabilities":{},"authMethods":[]}}\n' "$id"
      ;;
    *'"method":"session/new"'*)
      printf '{"jsonrpc":"2.0","id":%s,"result":{"sessionId":"s-1"}}\n' "$id"
      ;;
    *'"method":"session/prompt"'*)
      printf '%s\n' '{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"s-1","update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"{\"wrong\":1}"}}}}'
      printf '{"jsonrpc":"2.0","id":%s,"result":{"stopReason":"end_turn"}}\n' "$id"
      exit 0
      ;;
  esac
done
"#;
        write_fake_acp(&bin, "claude", invalid_schema_script);
        let mut t2 = sample_task(None);
        t2.model = None;
        let res2 = run(AiBackend::ClaudeCode, env, t2, |_t, prep| {
            Ok(AcpSpec {
                args: vec![OsString::from("acp")],
                vars: prep.vars.clone(),
                cwd: prep.cwd.clone(),
            })
        })
        .finish()
        .await;
        assert!(
            matches!(res2, Err(AiError::InvalidAnswer(_))),
            "expected InvalidAnswer, got {res2:?}"
        );
    }
}

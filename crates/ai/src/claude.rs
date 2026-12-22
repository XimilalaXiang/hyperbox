//! Claude Code: `claude -p` with `--output-format stream-json`.

use std::ffi::OsString;
use std::time::Duration;

use serde_json::Value;
use tokio::time::Instant;

use crate::backend::AiBackend;
use crate::env::Env;
use crate::error::{AiError, FailKind, classify_text};
use crate::run::{
    Dialect, End, Event, Finish, Launch, RetryReason, Run, drive, prepare, progress, run_short,
    shorten,
};
use crate::status::{BackendStatus, SignIn, parse_version};
use crate::task::{Answer, Task, check_answer};
use crate::{BoxFuture, Driver};

/// Claude Code's refusal of `--strict-mcp-config` when an administrator's MCP file exists.
const MANAGED_MCP_REFUSAL: &str = "cannot use --strict-mcp-config when an enterprise mcp config";

pub(crate) struct Claude {
    pub env: Env,
}

impl Driver for Claude {
    fn backend(&self) -> AiBackend {
        AiBackend::ClaudeCode
    }

    fn status(&self) -> BoxFuture<'_, BackendStatus> {
        Box::pin(status(&self.env))
    }

    fn run(&self, task: Task) -> Run {
        let env = self.env.clone();
        Run::start(move |stop, events| async move {
            let prepared = prepare(&env, AiBackend::ClaudeCode, &task)?;
            let deadline = Instant::now() + task.limits.total;
            progress(&events, Event::Started);
            let mut strict_mcp = true;
            loop {
                let launch = Launch {
                    backend: AiBackend::ClaudeCode,
                    program: prepared.program.clone(),
                    args: args(&task, &prepared.schema, strict_mcp),
                    stdin: task.prompt.clone().into_bytes(),
                    cwd: prepared.cwd.clone(),
                    vars: prepared.vars.clone(),
                };
                let dialect = Box::new(ClaudeDialect::default());
                match drive(launch, dialect, &task, deadline, &stop, &events).await {
                    Ok((value, model)) => {
                        check_answer(&task.schema, &value).map_err(AiError::InvalidAnswer)?;
                        return Ok(Answer { value, model });
                    }
                    Err(Finish::RetryWithoutStrictMcp) if strict_mcp => {
                        log::info!("ai: claude: managed MCP config; running with MCP tools denied");
                        strict_mcp = false;
                    }
                    Err(Finish::RetryWithoutStrictMcp) => {
                        return Err(AiError::Failed(FailKind::ToolError));
                    }
                    Err(Finish::Error(error)) => return Err(error),
                }
            }
        })
    }
}

/// The content blocks of one kind in a stream message (`message.content[]`).
fn blocks<'a>(value: &'a Value, kind: &'a str) -> impl Iterator<Item = &'a Value> + 'a {
    value
        .get("message")
        .and_then(|m| m.get("content"))
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(move |b| b.get("type").and_then(Value::as_str) == Some(kind))
}

/// What a tool call does, from its input: the command, the address, the file or the query.
fn tool_detail(input: Option<&Value>) -> String {
    let Some(input) = input else {
        return String::new();
    };
    ["command", "url", "query", "file_path", "path", "pattern"]
        .iter()
        .find_map(|k| input.get(*k).and_then(Value::as_str))
        .map(shorten)
        .unwrap_or_default()
}

/// The command line. Every flag that keeps the run away from the person's files, commands,
/// MCP servers, hooks, plugins and sessions is here; the prompt is not (it goes on stdin).
pub(crate) fn args(task: &Task, schema: &str, strict_mcp: bool) -> Vec<OsString> {
    let mut args: Vec<String> = vec![
        "-p".into(),
        "--output-format".into(),
        "stream-json".into(),
        // stream-json with -p needs --verbose.
        "--verbose".into(),
        "--include-partial-messages".into(),
        "--json-schema".into(),
        schema.into(),
    ];
    if task.workspace.is_none() {
        // No built-in tool: no file reads, no commands, no web.
        args.extend(["--tools".into(), String::new()]);
    }
    if strict_mcp {
        // Only servers from --mcp-config load, and there are none.
        args.push("--strict-mcp-config".into());
    } else {
        // An administrator's servers still connect; their tools are denied.
        args.extend(["--disallowedTools".into(), "mcp__*".into()]);
    }
    args.extend([
        "--settings".into(),
        r#"{"disableAllHooks":true}"#.into(),
        "--disable-slash-commands".into(),
        "--no-session-persistence".into(),
        // No tools: anything that would ask is refused. With a workspace the tools run as
        // they normally do, with no one to ask. Never plan mode.
        "--permission-mode".into(),
        if task.workspace.is_some() {
            "bypassPermissions".into()
        } else {
            "dontAsk".into()
        },
    ]);
    if !task.system_prompt.is_empty() {
        args.extend(["--system-prompt".into(), task.system_prompt.clone()]);
    }
    if let Some(model) = &task.model {
        args.extend(["--model".into(), model.clone()]);
    }
    args.into_iter().map(OsString::from).collect()
}

async fn status(env: &Env) -> BackendStatus {
    let backend = AiBackend::ClaudeCode;
    let program = match env.program(backend) {
        Ok(program) => program,
        Err(missing) => return BackendStatus::not_installed(backend, missing),
    };
    let Ok(cwd) = env.work_dir(backend) else {
        return BackendStatus::installed(backend, program.path, None, SignIn::Unknown);
    };
    let vars = env.vars_for(&program);
    let limit = Duration::from_secs(15);
    let (version, auth) = tokio::join!(
        run_short(backend, &program, &["--version"], &cwd, &vars, limit),
        run_short(
            backend,
            &program,
            &["auth", "status", "--json"],
            &cwd,
            &vars,
            limit
        ),
    );
    let version = version.and_then(|(_, out)| parse_version(&out));
    // The reply also holds the account's address and organization: only `loggedIn` is read.
    let signed_in = match auth {
        Some((_, out)) => match serde_json::from_str::<Value>(out.trim())
            .ok()
            .and_then(|v| v.get("loggedIn").and_then(Value::as_bool))
        {
            Some(true) => SignIn::Yes,
            Some(false) => SignIn::No,
            None => SignIn::Unknown,
        },
        None => SignIn::Unknown,
    };
    BackendStatus::installed(backend, program.path, version, signed_in)
}

/// Reads Claude Code's stream: `system` (`init`, `api_retry`), `stream_event` (the partial
/// message), `assistant`, and the `result` at the end.
#[derive(Default)]
pub(crate) struct ClaudeDialect {
    model: Option<String>,
    result: Option<Value>,
    /// The error category and delay of the last `api_retry`.
    last_retry: Option<(String, Option<Duration>)>,
    idle_extension: Option<Duration>,
}

impl Dialect for ClaudeDialect {
    fn line(&mut self, value: Value, events: &mut Vec<Event>) {
        match value.get("type").and_then(Value::as_str) {
            Some("system") => match value.get("subtype").and_then(Value::as_str) {
                Some("init") => {
                    self.model = value
                        .get("model")
                        .and_then(Value::as_str)
                        .map(str::to_owned);
                }
                Some("api_retry") => {
                    let category = value
                        .get("error")
                        .and_then(Value::as_str)
                        .unwrap_or("unknown")
                        .to_owned();
                    let delay = value
                        .get("retry_delay_ms")
                        .and_then(Value::as_u64)
                        .map(Duration::from_millis);
                    events.push(Event::Retrying {
                        attempt: number(&value, "attempt").unwrap_or(1),
                        max_attempts: number(&value, "max_retries"),
                        delay,
                        reason: retry_reason(&category, value.get("error_status")),
                    });
                    self.idle_extension = delay;
                    self.last_retry = Some((category, delay));
                }
                _ => {}
            },
            Some("stream_event") => {
                let Some(event) = value.get("event") else {
                    return;
                };
                if event.get("type").and_then(Value::as_str) != Some("content_block_delta") {
                    return;
                }
                let delta = event.get("delta");
                let text = match delta.and_then(|d| d.get("type")).and_then(Value::as_str) {
                    Some("text_delta") => delta.and_then(|d| d.get("text")),
                    Some("input_json_delta") => delta.and_then(|d| d.get("partial_json")),
                    _ => {
                        events.push(Event::Activity);
                        return;
                    }
                };
                if let Some(text) = text.and_then(Value::as_str).filter(|t| !t.is_empty()) {
                    events.push(Event::Delta(text.to_owned()));
                }
            }
            Some("assistant") => {
                events.push(Event::Activity);
                for call in blocks(&value, "tool_use") {
                    let name = call.get("name").and_then(Value::as_str).unwrap_or("tool");
                    events.push(Event::Tool {
                        name: name.to_owned(),
                        detail: tool_detail(call.get("input")),
                    });
                }
            }
            Some("user") => {
                for done in blocks(&value, "tool_result") {
                    let ok = !done
                        .get("is_error")
                        .and_then(Value::as_bool)
                        .unwrap_or(false);
                    let output = match done.get("content") {
                        Some(Value::String(s)) => s.clone(),
                        Some(Value::Array(parts)) => parts
                            .iter()
                            .filter_map(|p| p.get("text").and_then(Value::as_str))
                            .collect::<Vec<_>>()
                            .join("\n"),
                        _ => String::new(),
                    };
                    events.push(Event::ToolDone {
                        ok,
                        output: shorten(&output),
                    });
                }
            }
            // A later result (a follow-up turn) replaces an earlier one.
            Some("result") => self.result = Some(value),
            _ => {}
        }
    }

    fn take_idle_extension(&mut self) -> Option<Duration> {
        self.idle_extension.take()
    }

    fn finish(self: Box<Self>, end: End<'_>) -> Result<(Value, Option<String>), Finish> {
        let retry_error = || {
            self.last_retry
                .as_ref()
                .and_then(|(c, d)| error_for_category(c, *d))
        };
        let Some(result) = &self.result else {
            if end
                .stderr
                .to_ascii_lowercase()
                .contains(MANAGED_MCP_REFUSAL)
            {
                return Err(Finish::RetryWithoutStrictMcp);
            }
            let error = classify_text(end.stderr)
                .or_else(retry_error)
                .unwrap_or(AiError::Failed(match end.exit {
                    Some(status) if status.success() => FailKind::BadOutput,
                    _ => FailKind::ToolError,
                }));
            return Err(error.into());
        };
        let subtype = result.get("subtype").and_then(Value::as_str).unwrap_or("");
        let is_error = result
            .get("is_error")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        if subtype == "success" && !is_error {
            return match result.get("structured_output") {
                Some(value) if !value.is_null() => Ok((value.clone(), self.model.clone())),
                // The model answered in words, or refused.
                _ => Err(AiError::NoAnswer.into()),
            };
        }
        if subtype == "error_max_structured_output_retries" {
            return Err(AiError::NoAnswer.into());
        }
        let delay = self.last_retry.as_ref().and_then(|(_, d)| *d);
        let by_status = match result.get("api_error_status").and_then(Value::as_u64) {
            Some(429) => Some(AiError::RateLimited { retry_after: delay }),
            Some(529) => Some(AiError::Overloaded { retry_after: delay }),
            Some(401 | 403) => Some(AiError::NotSignedIn),
            _ => None,
        };
        let mut text = result
            .get("result")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        if let Some(errors) = result.get("errors").and_then(Value::as_array) {
            for error in errors.iter().filter_map(Value::as_str) {
                text.push('\n');
                text.push_str(error);
            }
        }
        if text.to_ascii_lowercase().contains(MANAGED_MCP_REFUSAL) {
            return Err(Finish::RetryWithoutStrictMcp);
        }
        Err(by_status
            .or_else(|| classify_text(&text))
            .or_else(retry_error)
            .unwrap_or(AiError::Failed(FailKind::ToolError))
            .into())
    }
}

fn number(value: &Value, key: &str) -> Option<u32> {
    value
        .get(key)
        .and_then(Value::as_u64)
        .and_then(|n| u32::try_from(n).ok())
}

fn retry_reason(category: &str, status: Option<&Value>) -> RetryReason {
    match category {
        "rate_limit" => RetryReason::RateLimit,
        "overloaded" => RetryReason::Overloaded,
        "server_error" => RetryReason::Server,
        _ if status.is_none_or(Value::is_null) => RetryReason::Network,
        _ => RetryReason::Other,
    }
}

fn error_for_category(category: &str, delay: Option<Duration>) -> Option<AiError> {
    match category {
        "rate_limit" => Some(AiError::RateLimited { retry_after: delay }),
        "overloaded" => Some(AiError::Overloaded { retry_after: delay }),
        "authentication_failed" | "oauth_org_not_allowed" => Some(AiError::NotSignedIn),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::os::unix::process::ExitStatusExt;
    use std::process::ExitStatus;

    fn feed(lines: &[Value]) -> (Box<ClaudeDialect>, Vec<Event>) {
        let mut dialect = Box::new(ClaudeDialect::default());
        let mut events = Vec::new();
        for line in lines {
            dialect.line(line.clone(), &mut events);
        }
        (dialect, events)
    }

    fn end(code: i32, stderr: &str) -> End<'_> {
        End {
            exit: Some(ExitStatus::from_raw(code << 8)),
            stderr,
        }
    }

    #[test]
    fn reads_the_structured_answer_and_deltas() {
        let (dialect, events) = feed(&[
            json!({"type": "system", "subtype": "init", "model": "claude-sonnet-x"}),
            json!({"type": "stream_event", "event": {"type": "content_block_delta", "delta": {"type": "input_json_delta", "partial_json": "{\"name\""}}}),
            json!({"type": "stream_event", "event": {"type": "content_block_delta", "delta": {"type": "text_delta", "text": "Hi"}}}),
            json!({"type": "unknown_future_type", "x": 1}),
            json!({"type": "result", "subtype": "success", "is_error": false, "structured_output": {"name": "A"}}),
        ]);
        assert_eq!(
            events,
            vec![Event::Delta("{\"name\"".into()), Event::Delta("Hi".into())]
        );
        assert_eq!(
            dialect.finish(end(0, "")),
            Ok((json!({"name": "A"}), Some("claude-sonnet-x".into())))
        );
    }

    #[test]
    fn no_structured_output_is_no_answer() {
        let (dialect, _) = feed(&[
            json!({"type": "result", "subtype": "success", "is_error": false, "result": "I cannot help with that."}),
        ]);
        assert_eq!(
            dialect.finish(end(0, "")),
            Err(Finish::Error(AiError::NoAnswer))
        );
        let (dialect, _) = feed(&[
            json!({"type": "result", "subtype": "error_max_structured_output_retries", "is_error": true}),
        ]);
        assert_eq!(
            dialect.finish(end(1, "")),
            Err(Finish::Error(AiError::NoAnswer))
        );
    }

    #[test]
    fn retry_events_and_rate_limit() {
        let (mut dialect, events) = feed(&[
            json!({"type": "system", "subtype": "api_retry", "attempt": 2, "max_retries": 10, "retry_delay_ms": 4000, "error_status": 429, "error": "rate_limit"}),
        ]);
        assert_eq!(
            events,
            vec![Event::Retrying {
                attempt: 2,
                max_attempts: Some(10),
                delay: Some(Duration::from_secs(4)),
                reason: RetryReason::RateLimit
            }]
        );
        assert_eq!(dialect.take_idle_extension(), Some(Duration::from_secs(4)));
        assert_eq!(dialect.take_idle_extension(), None);
        dialect.line(
            json!({"type": "result", "subtype": "success", "is_error": true, "result": "API Error", "api_error_status": 429}),
            &mut Vec::new(),
        );
        assert_eq!(
            dialect.finish(end(1, "")),
            Err(Finish::Error(AiError::RateLimited {
                retry_after: Some(Duration::from_secs(4))
            }))
        );
    }

    #[test]
    fn not_signed_in() {
        let (dialect, _) = feed(&[
            json!({"type": "result", "subtype": "success", "is_error": true, "result": "Not logged in · Please run /login"}),
        ]);
        assert_eq!(
            dialect.finish(end(1, "")),
            Err(Finish::Error(AiError::NotSignedIn))
        );
    }

    #[test]
    fn no_result_reads_stderr() {
        let (dialect, _) = feed(&[]);
        assert_eq!(
            dialect.finish(end(1, "error: unknown option '--no-session-persistence'")),
            Err(Finish::Error(AiError::Failed(FailKind::Outdated)))
        );
        let (dialect, _) = feed(&[]);
        assert_eq!(
            dialect.finish(end(
                1,
                "Error: You cannot use --strict-mcp-config when an enterprise MCP config is present"
            )),
            Err(Finish::RetryWithoutStrictMcp)
        );
        let (dialect, _) = feed(&[]);
        assert_eq!(
            dialect.finish(end(0, "")),
            Err(Finish::Error(AiError::Failed(FailKind::BadOutput)))
        );
    }

    #[test]
    fn args_isolate_the_run() {
        let task = Task {
            system_prompt: "Write a signature.".into(),
            prompt: "PRIVATE".into(),
            schema: json!({"type": "object"}),
            model: Some("haiku".into()),
            limits: Default::default(),
            workspace: None,
        };
        let args: Vec<String> = args(&task, "{}", true)
            .into_iter()
            .map(|a| a.into_string().unwrap())
            .collect();
        for flag in [
            "--strict-mcp-config",
            "--disable-slash-commands",
            "--no-session-persistence",
            "--include-partial-messages",
        ] {
            assert!(args.iter().any(|a| a == flag), "{flag}");
        }
        let backends = args.iter().position(|a| a == "--tools").unwrap();
        assert_eq!(args[backends + 1], "");
        assert!(args.iter().any(|a| a == r#"{"disableAllHooks":true}"#));
        assert!(!args.iter().any(|a| a.contains("PRIVATE")));
        assert!(!args.iter().any(|a| a == "--bare"));
        let fallback: Vec<String> = super::args(&task, "{}", false)
            .into_iter()
            .map(|a| a.into_string().unwrap())
            .collect();
        assert!(!fallback.iter().any(|a| a == "--strict-mcp-config"));
        assert!(fallback.iter().any(|a| a == "mcp__*"));
    }

    #[test]
    fn a_workspace_turns_the_tools_on() {
        let task = Task {
            system_prompt: String::new(),
            prompt: "PRIVATE".into(),
            schema: json!({"type": "object"}),
            model: None,
            limits: crate::Limits::with_tools(),
            workspace: Some("/tmp/hb-run".into()),
        };
        let args: Vec<String> = args(&task, "{}", true)
            .into_iter()
            .map(|a| a.into_string().unwrap())
            .collect();
        assert!(!args.iter().any(|a| a == "--tools"), "the tools stay on");
        let mode = args.iter().position(|a| a == "--permission-mode").unwrap();
        assert_eq!(args[mode + 1], "bypassPermissions");
        assert!(args.iter().any(|a| a == "--strict-mcp-config"));
        assert!(!args.iter().any(|a| a.contains("PRIVATE")));
    }

    #[test]
    fn tool_calls_and_their_results_are_events() {
        let (_, events) = feed(&[
            json!({"type": "assistant", "message": {"content": [
                {"type": "text", "text": "I will fetch it."},
                {"type": "tool_use", "id": "t1", "name": "Bash", "input": {"command": "curl -sL https://example.com/logo.svg\n  -o logo.svg"}}
            ]}}),
            json!({"type": "user", "message": {"content": [
                {"type": "tool_result", "tool_use_id": "t1", "is_error": true, "content": [{"type": "text", "text": "curl: (22) 404"}]}
            ]}}),
        ]);
        assert!(events.contains(&Event::Tool {
            name: "Bash".into(),
            detail: "curl -sL https://example.com/logo.svg -o logo.svg".into()
        }));
        assert!(events.contains(&Event::ToolDone {
            ok: false,
            output: "curl: (22) 404".into()
        }));
        assert_eq!(shorten(&"x".repeat(500)).chars().count(), 300);
    }
}

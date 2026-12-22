//! Codex: `codex exec --json`, one JSON event per line.

use std::ffi::OsString;
use std::io::Write;
use std::time::Duration;

use serde_json::Value;
use tokio::time::Instant;

use crate::backend::AiBackend;
use crate::env::Env;
use crate::error::{AiError, FailKind, classify_text};
use crate::run::{
    Dialect, End, Event, Finish, Launch, RetryReason, Run, drive, prepare, progress, run_short,
};
use crate::status::{BackendStatus, SignIn, parse_version};
use crate::task::{Answer, Task, check_answer};
use crate::{BoxFuture, Driver};

/// Codex features that give the model a way to read files, run code, reach the web or load
/// the person's extensions. `--ignore-user-config` already skips the person's config.toml;
/// these hold even when a default changes. An unknown feature key is only a warning in Codex,
/// so an older or newer Codex still runs.
const FEATURES_OFF: &[&str] = &[
    "shell_tool",
    "unified_exec",
    "view_image",
    "apply_patch_freeform",
    "js_repl",
    "code_mode",
    "multi_agent",
    "memories",
    "web_search_request",
    "web_search_cached",
    "image_generation",
    "browser_use",
    "computer_use",
    "tool_search",
    "tool_suggest",
    "plugins",
    "plugin_hooks",
    "apps",
    "connectors",
    "hooks",
    "codex_hooks",
];

pub(crate) struct Codex {
    pub env: Env,
}

impl Driver for Codex {
    fn backend(&self) -> AiBackend {
        AiBackend::Codex
    }

    fn status(&self) -> BoxFuture<'_, BackendStatus> {
        Box::pin(status(&self.env))
    }

    fn run(&self, task: Task) -> Run {
        let env = self.env.clone();
        Run::start(move |stop, events| async move {
            let prepared = prepare(&env, AiBackend::Codex, &task)?;
            // Codex reads the schema from a file; it lives outside the working folder and goes
            // when the run ends.
            let schema_file = write_schema(&env, &prepared.schema)?;
            let deadline = Instant::now() + task.limits.total;
            progress(&events, Event::Started);
            let launch = Launch {
                backend: AiBackend::Codex,
                program: prepared.program,
                args: args(&task, schema_file.path().as_os_str()),
                stdin: task.prompt.clone().into_bytes(),
                cwd: prepared.cwd,
                vars: prepared.vars,
            };
            let dialect = Box::new(CodexDialect::default());
            match drive(launch, dialect, &task, deadline, &stop, &events).await {
                Ok((value, model)) => {
                    check_answer(&task.schema, &value).map_err(AiError::InvalidAnswer)?;
                    Ok(Answer { value, model })
                }
                Err(Finish::Error(error)) => Err(error),
                Err(Finish::RetryWithoutStrictMcp) => Err(AiError::Failed(FailKind::ToolError)),
            }
        })
    }
}

fn write_schema(env: &Env, schema: &str) -> Result<tempfile::NamedTempFile, AiError> {
    let fail = |e: std::io::Error| {
        log::warn!("ai: codex: schema file: {}", e.kind());
        AiError::Failed(FailKind::CouldNotStart)
    };
    let dir = env.scratch_dir().map_err(fail)?;
    let mut file = tempfile::Builder::new()
        .prefix("schema-")
        .suffix(".json")
        .tempfile_in(dir)
        .map_err(fail)?;
    file.write_all(schema.as_bytes()).map_err(fail)?;
    file.flush().map_err(fail)?;
    Ok(file)
}

/// The command line. The prompt is not in it: `-` reads it from stdin.
pub(crate) fn args(task: &Task, schema_file: &std::ffi::OsStr) -> Vec<OsString> {
    let mut args: Vec<OsString> = [
        "exec",
        "--json",
        // No session files, no git check (the folder is an empty one of Hyperbox's).
        "--ephemeral",
        "--skip-git-repo-check",
        // Not the person's config.toml (their MCP servers, hooks, plugins, profiles) nor
        // their command rules; the sign-in in CODEX_HOME still applies.
        "--ignore-user-config",
        "--ignore-rules",
    ]
    .into_iter()
    .map(OsString::from)
    .collect();
    // No tools: read-only, no web. A workspace: Codex may write there and reach the network.
    args.push("--sandbox".into());
    args.push(
        if task.workspace.is_some() {
            "workspace-write"
        } else {
            "read-only"
        }
        .into(),
    );
    let mut config = |value: String| {
        args.push("-c".into());
        args.push(value.into());
    };
    config(r#"approval_policy="never""#.into());
    config("mcp_servers={}".into());
    if task.workspace.is_some() {
        config("sandbox_workspace_write.network_access=true".into());
        config(r#"web_search="live""#.into());
    } else {
        config(r#"web_search="disabled""#.into());
    }
    for feature in FEATURES_OFF {
        config(format!("features.{feature}=false"));
    }
    if !task.system_prompt.is_empty() {
        // A JSON string is a valid TOML basic string.
        let text = serde_json::to_string(&task.system_prompt).unwrap_or_else(|_| "\"\"".into());
        config(format!("developer_instructions={text}"));
    }
    args.push("--output-schema".into());
    args.push(schema_file.to_owned());
    if let Some(model) = &task.model {
        args.push("--model".into());
        args.push(model.into());
    }
    args.push("-".into());
    args
}

async fn status(env: &Env) -> BackendStatus {
    let backend = AiBackend::Codex;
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
        run_short(backend, &program, &["login", "status"], &cwd, &vars, limit),
    );
    let version = version.and_then(|(_, out)| parse_version(&out));
    // `codex login status` ends with 0 when signed in and 1 when not; its text is not read.
    let signed_in = match auth {
        Some((Some(0), _)) => SignIn::Yes,
        Some((Some(1), _)) => SignIn::No,
        _ => SignIn::Unknown,
    };
    BackendStatus::installed(backend, program.path, version, signed_in)
}

/// Reads Codex's events: `thread.started`, `turn.started`, `item.*`, `turn.completed`,
/// `turn.failed` and `error`.
#[derive(Default)]
pub(crate) struct CodexDialect {
    message: Option<String>,
    completed: bool,
    failed: Option<String>,
    last_error: Option<String>,
}

impl Dialect for CodexDialect {
    fn line(&mut self, value: Value, events: &mut Vec<Event>) {
        match value.get("type").and_then(Value::as_str) {
            Some("item.started") => {
                events.push(Event::Activity);
                let item = value.get("item");
                let kind = item.and_then(|i| i.get("type")).and_then(Value::as_str);
                let text = |k: &str| {
                    item.and_then(|i| i.get(k))
                        .and_then(Value::as_str)
                        .map(crate::run::shorten)
                        .unwrap_or_default()
                };
                match kind {
                    Some("command_execution") => events.push(Event::Tool {
                        name: "Shell".into(),
                        detail: text("command"),
                    }),
                    Some("web_search") => events.push(Event::Tool {
                        name: "WebSearch".into(),
                        detail: text("query"),
                    }),
                    _ => {}
                }
            }
            Some("thread.started" | "turn.started" | "item.updated") => {
                events.push(Event::Activity);
            }
            Some("item.completed") => {
                let item = value.get("item");
                match item.and_then(|i| i.get("type")).and_then(Value::as_str) {
                    Some("agent_message") => {
                        if let Some(text) = item.and_then(|i| i.get("text")).and_then(Value::as_str)
                        {
                            events.push(Event::Delta(text.to_owned()));
                            self.message = Some(text.to_owned());
                        }
                    }
                    Some("command_execution") => {
                        let ok = item
                            .and_then(|i| i.get("exit_code"))
                            .and_then(Value::as_i64)
                            .is_none_or(|c| c == 0);
                        let output = item
                            .and_then(|i| i.get("aggregated_output"))
                            .and_then(Value::as_str)
                            .unwrap_or_default();
                        events.push(Event::ToolDone {
                            ok,
                            output: crate::run::shorten(output),
                        });
                    }
                    _ => events.push(Event::Activity),
                }
            }
            Some("turn.completed") => self.completed = true,
            Some("turn.failed") => {
                self.failed = Some(
                    value
                        .get("error")
                        .and_then(|e| e.get("message"))
                        .and_then(Value::as_str)
                        .unwrap_or("turn failed")
                        .to_owned(),
                );
            }
            Some("error") => {
                let message = value.get("message").and_then(Value::as_str).unwrap_or("");
                if let Some((attempt, max)) = reconnecting(message) {
                    events.push(Event::Retrying {
                        attempt,
                        max_attempts: Some(max),
                        delay: None,
                        reason: RetryReason::Network,
                    });
                } else {
                    self.last_error = Some(message.to_owned());
                }
            }
            _ => {}
        }
    }

    fn finish(self: Box<Self>, end: End<'_>) -> Result<(Value, Option<String>), Finish> {
        if let Some(failure) = &self.failed {
            return Err(classify_text(failure)
                .or_else(|| self.last_error.as_deref().and_then(classify_text))
                .unwrap_or(AiError::Failed(FailKind::ToolError))
                .into());
        }
        if self.completed || self.message.is_some() {
            // With --output-schema the last message is the JSON answer; words are a refusal.
            return match self
                .message
                .as_deref()
                .and_then(|m| serde_json::from_str::<Value>(m.trim()).ok())
            {
                Some(value) => Ok((value, None)),
                None => Err(AiError::NoAnswer.into()),
            };
        }
        let error = classify_text(end.stderr)
            .or_else(|| self.last_error.as_deref().and_then(classify_text))
            .unwrap_or(AiError::Failed(match end.exit {
                Some(status) if status.success() => FailKind::BadOutput,
                _ => FailKind::ToolError,
            }));
        Err(error.into())
    }
}

/// Codex reports a broken stream it will try again as `Reconnecting... 2/5 (…)`.
fn reconnecting(message: &str) -> Option<(u32, u32)> {
    let rest = message.trim_start().strip_prefix("Reconnecting")?;
    let rest = rest.trim_start_matches(['.', '…', ' ']);
    let numbers: String = rest
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '/')
        .collect();
    let (attempt, max) = numbers.split_once('/')?;
    Some((attempt.parse().ok()?, max.parse().ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::os::unix::process::ExitStatusExt;
    use std::process::ExitStatus;

    fn feed(lines: &[Value]) -> (Box<CodexDialect>, Vec<Event>) {
        let mut dialect = Box::new(CodexDialect::default());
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
    fn reads_the_last_agent_message_as_json() {
        let (dialect, events) = feed(&[
            json!({"type": "thread.started", "thread_id": "t"}),
            json!({"type": "turn.started"}),
            json!({"type": "item.completed", "item": {"id": "i0", "type": "reasoning", "text": "…"}}),
            json!({"type": "item.completed", "item": {"id": "i1", "type": "agent_message", "text": "{\"name\":\"A\"}"}}),
            json!({"type": "turn.completed", "usage": {"input_tokens": 1}}),
        ]);
        assert_eq!(
            events.last(),
            Some(&Event::Delta("{\"name\":\"A\"}".into()))
        );
        assert_eq!(dialect.finish(end(0, "")), Ok((json!({"name": "A"}), None)));
    }

    #[test]
    fn words_are_no_answer() {
        let (dialect, _) = feed(&[
            json!({"type": "item.completed", "item": {"id": "i1", "type": "agent_message", "text": "I can't help with that."}}),
            json!({"type": "turn.completed", "usage": {}}),
        ]);
        assert_eq!(
            dialect.finish(end(0, "")),
            Err(Finish::Error(AiError::NoAnswer))
        );
        let (dialect, _) = feed(&[json!({"type": "turn.completed", "usage": {}})]);
        assert_eq!(
            dialect.finish(end(0, "")),
            Err(Finish::Error(AiError::NoAnswer))
        );
    }

    #[test]
    fn failures_by_kind() {
        let (dialect, events) = feed(&[
            json!({"type": "error", "message": "Reconnecting... 2/5 (stream disconnected before completion)"}),
            json!({"type": "error", "message": "exceeded retry limit, last status: 429 Too Many Requests"}),
            json!({"type": "turn.failed", "error": {"message": "turn failed"}}),
        ]);
        assert_eq!(
            events,
            vec![Event::Retrying {
                attempt: 2,
                max_attempts: Some(5),
                delay: None,
                reason: RetryReason::Network
            }]
        );
        assert_eq!(
            dialect.finish(end(1, "")),
            Err(Finish::Error(AiError::RateLimited { retry_after: None }))
        );
        let (dialect, _) = feed(&[
            json!({"type": "turn.failed", "error": {"message": "Your access token could not be refreshed"}}),
        ]);
        assert_eq!(
            dialect.finish(end(1, "")),
            Err(Finish::Error(AiError::NotSignedIn))
        );
        let (dialect, _) = feed(&[]);
        assert_eq!(
            dialect.finish(end(
                2,
                "error: unexpected argument '--ignore-user-config' found"
            )),
            Err(Finish::Error(AiError::Failed(FailKind::Outdated)))
        );
    }

    #[test]
    fn args_isolate_the_run() {
        let task = Task {
            system_prompt: "Say \"hi\"\nnow".into(),
            prompt: "PRIVATE".into(),
            schema: json!({"type": "object"}),
            model: None,
            limits: Default::default(),
            workspace: None,
        };
        let args: Vec<String> = args(&task, std::ffi::OsStr::new("/s.json"))
            .into_iter()
            .map(|a| a.into_string().unwrap())
            .collect();
        for flag in [
            "--ephemeral",
            "--skip-git-repo-check",
            "--ignore-user-config",
            "mcp_servers={}",
            "features.shell_tool=false",
            "features.hooks=false",
            r#"web_search="disabled""#,
        ] {
            assert!(args.iter().any(|a| a == flag), "{flag}");
        }
        let sandbox = args.iter().position(|a| a == "--sandbox").unwrap();
        assert_eq!(args[sandbox + 1], "read-only");
        assert!(
            args.iter()
                .any(|a| a == r#"developer_instructions="Say \"hi\"\nnow""#)
        );
        assert_eq!(args.last().unwrap(), "-");
        assert!(!args.iter().any(|a| a.contains("PRIVATE")));
        assert!(!args.iter().any(|a| a == "--model"));
    }

    #[test]
    fn a_workspace_lets_codex_write_and_reach_the_web() {
        let task = Task {
            system_prompt: String::new(),
            prompt: "PRIVATE".into(),
            schema: json!({"type": "object"}),
            model: None,
            limits: crate::Limits::with_tools(),
            workspace: Some("/tmp/hb-run".into()),
        };
        let args: Vec<String> = args(&task, std::ffi::OsStr::new("/s.json"))
            .into_iter()
            .map(|a| a.into_string().unwrap())
            .collect();
        let sandbox = args.iter().position(|a| a == "--sandbox").unwrap();
        assert_eq!(args[sandbox + 1], "workspace-write");
        assert!(
            args.iter()
                .any(|a| a == "sandbox_workspace_write.network_access=true")
        );
        assert!(args.iter().any(|a| a == r#"web_search="live""#));
    }

    #[test]
    fn reconnect_messages() {
        assert_eq!(reconnecting("Reconnecting... 1/5"), Some((1, 5)));
        assert_eq!(reconnecting("Reconnecting… 3/5 (timeout)"), Some((3, 5)));
        assert_eq!(reconnecting("stream error"), None);
    }
}

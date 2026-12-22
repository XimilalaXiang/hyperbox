//! OpenCode backend over ACP (`opencode acp --pure`).

use std::collections::BTreeSet;
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{Map, Value, json};

use crate::acp::{self, AcpSpec};
use crate::backend::AiBackend;
use crate::command::Program;
use crate::env::Env;
use crate::error::{AiError, classify_text};
use crate::run::{Run, run_short};
use crate::status::{BackendStatus, ModelOption, SignIn};
use crate::task::Task;
use crate::{BoxFuture, Driver};

const CONFIG_CONTENT_VAR: &str = "OPENCODE_CONFIG_CONTENT";
const ISOLATED_AGENT: &str = "hyperbox";

pub(crate) struct OpenCode {
    pub env: Env,
}

impl Driver for OpenCode {
    fn backend(&self) -> AiBackend {
        AiBackend::OpenCode
    }

    fn status(&self) -> BoxFuture<'_, BackendStatus> {
        Box::pin(async move {
            let program = match self.env.program(AiBackend::OpenCode) {
                Ok(program) => program,
                Err(missing) => {
                    return BackendStatus::not_installed(AiBackend::OpenCode, missing);
                }
            };
            let cwd = self
                .env
                .work_dir(AiBackend::OpenCode)
                .unwrap_or_else(|_| std::env::temp_dir());
            let mut models_vars = self.env.vars_for(&program);
            let config = build_config_content(|name| var_from_slice(&models_vars, name), None);
            let extra_vars = vec![(
                OsString::from(CONFIG_CONTENT_VAR),
                OsString::from(config.clone()),
            )];
            models_vars.retain(|(k, _)| k != CONFIG_CONTENT_VAR);
            models_vars.push((OsString::from(CONFIG_CONTENT_VAR), OsString::from(config)));
            let args = acp_args();

            let mut status = acp::status(&self.env, AiBackend::OpenCode, &args, extra_vars).await;
            if status.install.is_none() || status.signed_in == SignIn::No {
                return status;
            }
            // Run `opencode models --pure` after `acp::status` closes its child so both
            // processes do not open OpenCode's SQLite database at the same time.
            match run_models_cli(&program, &cwd, &models_vars).await {
                Some((Some(0), out)) => {
                    let models = parse_models_output(&out);
                    status.signed_in = if models.is_empty() {
                        SignIn::No
                    } else {
                        SignIn::Yes
                    };
                }
                Some((Some(_), out)) => {
                    if matches!(classify_text(&out), Some(AiError::NotSignedIn)) {
                        status.signed_in = SignIn::No;
                    }
                }
                _ => {}
            }
            status
        })
    }

    fn has_dynamic_models(&self) -> bool {
        true
    }

    fn models(&self) -> BoxFuture<'_, Vec<ModelOption>> {
        Box::pin(async move {
            let Ok(program) = self.env.program(AiBackend::OpenCode) else {
                return Vec::new();
            };
            let cwd = self
                .env
                .work_dir(AiBackend::OpenCode)
                .unwrap_or_else(|_| std::env::temp_dir());
            let mut vars = self.env.vars_for(&program);
            let config = build_config_content(|name| var_from_slice(&vars, name), None);
            vars.retain(|(k, _)| k != CONFIG_CONTENT_VAR);
            vars.push((OsString::from(CONFIG_CONTENT_VAR), OsString::from(config)));
            match run_models_cli(&program, &cwd, &vars).await {
                Some((Some(0), out)) => parse_models_output(&out),
                _ => Vec::new(),
            }
        })
    }

    fn run(&self, task: Task) -> Run {
        let env = self.env.clone();
        acp::run(AiBackend::OpenCode, env, task, |task, prepared| {
            let config = build_config_content(
                |name| var_from_slice(&prepared.vars, name),
                task.workspace.as_deref(),
            );
            let mut vars = prepared.vars.clone();
            vars.retain(|(k, _)| k != CONFIG_CONTENT_VAR);
            vars.push((OsString::from(CONFIG_CONTENT_VAR), OsString::from(config)));
            Ok(AcpSpec {
                args: acp_args(),
                vars,
                cwd: prepared.cwd.clone(),
            })
        })
    }
}

fn acp_args() -> Vec<OsString> {
    vec![OsString::from("acp"), OsString::from("--pure")]
}

/// Runs `opencode models --pure` and retries once after a brief backoff on transient non-auth
/// exit failures (such as SQLite `database is locked` when a previous `opencode acp` run is still
/// shutting down). Does not retry on timeouts so a hung `models` probe does not stall Settings.
async fn run_models_cli(
    program: &Program,
    cwd: &Path,
    vars: &[(OsString, OsString)],
) -> Option<(Option<i32>, String)> {
    const MODELS_TIMEOUT: Duration = Duration::from_secs(8);
    const RETRY_BACKOFF: Duration = Duration::from_millis(250);
    run_models_cli_with(program, cwd, vars, MODELS_TIMEOUT, RETRY_BACKOFF).await
}

async fn run_models_cli_with(
    program: &Program,
    cwd: &Path,
    vars: &[(OsString, OsString)],
    timeout: Duration,
    retry_backoff: Duration,
) -> Option<(Option<i32>, String)> {
    let first = run_short(
        AiBackend::OpenCode,
        program,
        &["models", "--pure"],
        cwd,
        vars,
        timeout,
    )
    .await;
    let should_retry = match &first {
        Some((Some(0), _)) => false,
        Some((Some(_), out)) => !matches!(classify_text(out), Some(AiError::NotSignedIn)),
        _ => false,
    };
    if !should_retry {
        return first;
    }
    tokio::time::sleep(retry_backoff).await;
    run_short(
        AiBackend::OpenCode,
        program,
        &["models", "--pure"],
        cwd,
        vars,
        timeout,
    )
    .await
}

/// Parses `opencode models --pure` output (`provider/model-id` per line) into model options with
/// `"Default"` first. Runs without opening an ACP session so no empty session is saved.
pub(crate) fn parse_models_output(output: &str) -> Vec<ModelOption> {
    let mut out = vec![ModelOption {
        id: None,
        name: "Default".to_owned(),
    }];
    let mut seen = BTreeSet::new();
    for raw in output.lines() {
        let id = raw.trim();
        if id.is_empty() || id.contains(char::is_whitespace) || !id.contains('/') {
            continue;
        }
        if seen.insert(id.to_owned()) {
            out.push(ModelOption {
                id: Some(id.to_owned()),
                name: id.to_owned(),
            });
        }
    }
    if out.len() == 1 {
        return Vec::new();
    }
    out
}

fn var_from_slice<'a>(vars: &'a [(OsString, OsString)], name: &str) -> Option<&'a OsStr> {
    vars.iter()
        .rev()
        .find(|(k, _)| k == name)
        .map(|(_, v)| v.as_os_str())
}

/// Builds `OPENCODE_CONFIG_CONTENT` to isolate one OpenCode ACP process.
///
/// OpenCode deep-merges config files, so `"mcp": {}` leaves the person's configured MCP servers
/// active. Every server name found in the person's config files is explicitly turned off with
/// `{"enabled": false}`. Plugins are disabled (`"plugin": []`) in addition to `--pure`. Runs
/// without a workspace set `"permission": "ask"` so OpenCode sends `session/request_permission`
/// for every tool call (which Hyperbox's ACP driver refuses) instead of `"deny"`, which strips
/// all tools and causes models such as `opencode/big-pickle` to stall without deltas.
pub(crate) fn build_config_content<'a>(
    get_var: impl Fn(&str) -> Option<&'a OsStr>,
    workspace: Option<&Path>,
) -> String {
    let disabled_mcp = discover_mcp_servers(&get_var, workspace);
    let mut mcp_map = Map::new();
    for name in disabled_mcp {
        mcp_map.insert(name, json!({ "enabled": false }));
    }
    let mut root = Map::new();
    root.insert("plugin".into(), Value::Array(Vec::new()));
    root.insert("mcp".into(), Value::Object(mcp_map));
    if workspace.is_none() {
        root.insert("permission".into(), Value::String("ask".into()));
        // Select a Hyperbox-owned agent with `"permission": "ask"` so per-agent allow rules in
        // the person's `opencode.json` or `~/.config/opencode/agent(s)/*.md` cannot bypass
        // `session/request_permission`.
        root.insert("default_agent".into(), Value::String(ISOLATED_AGENT.into()));
        root.insert(
            "agent".into(),
            json!({
                ISOLATED_AGENT: {
                    "mode": "primary",
                    "permission": "ask",
                }
            }),
        );
    }
    Value::Object(root).to_string()
}

/// Finds every MCP server name declared in the person's OpenCode config files (or an existing
/// `OPENCODE_CONFIG_CONTENT` variable) so Hyperbox can disable each one by name.
fn discover_mcp_servers<'a>(
    get_var: &impl Fn(&str) -> Option<&'a OsStr>,
    workspace: Option<&Path>,
) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    for path in config_paths(get_var, workspace) {
        if let Ok(text) = std::fs::read_to_string(&path) {
            extract_mcp_names(&text, &mut names);
        }
    }
    if let Some(inline) = get_var(CONFIG_CONTENT_VAR).and_then(OsStr::to_str) {
        extract_mcp_names(inline, &mut names);
    }
    names
}

fn config_paths<'a>(
    get_var: &impl Fn(&str) -> Option<&'a OsStr>,
    workspace: Option<&Path>,
) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    if let Some(explicit) = get_var("OPENCODE_CONFIG") {
        paths.push(PathBuf::from(explicit));
    }
    let mut push_dir = |dir: PathBuf| {
        for file in ["config.json", "opencode.json", "opencode.jsonc"] {
            let candidate = dir.join(file);
            if !paths.contains(&candidate) {
                paths.push(candidate);
            }
        }
    };

    if let Some(dir) = get_var("OPENCODE_CONFIG_DIR") {
        push_dir(PathBuf::from(dir));
    }
    if let Some(xdg) = get_var("XDG_CONFIG_HOME") {
        push_dir(PathBuf::from(xdg).join("opencode"));
    }
    if let Some(home) = get_var("HOME") {
        push_dir(PathBuf::from(home).join(".config").join("opencode"));
    }
    if let Some(profile) = get_var("USERPROFILE") {
        push_dir(PathBuf::from(profile).join(".config").join("opencode"));
    }
    if let Some(appdata) = get_var("APPDATA") {
        push_dir(PathBuf::from(appdata).join("opencode"));
    }
    if let Some(ws) = workspace {
        let start = ws.canonicalize().unwrap_or_else(|_| ws.to_path_buf());
        for dir in start.ancestors() {
            push_dir(dir.to_path_buf());
            push_dir(dir.join(".opencode"));
            if dir.join(".git").exists() {
                break;
            }
        }
    }
    paths
}

fn extract_mcp_names(text: &str, out: &mut BTreeSet<String>) {
    let cleaned = strip_jsonc(text);
    let Ok(Value::Object(root)) = serde_json::from_str::<Value>(&cleaned) else {
        return;
    };
    let Some(Value::Object(mcp)) = root.get("mcp") else {
        return;
    };
    for key in mcp.keys() {
        out.insert(key.clone());
    }
}

/// Strips JSONC `//` line comments, `/* ... */` block comments, and trailing commas before `}` or
/// `]` while preserving string literals verbatim. Never panics on malformed input.
fn strip_jsonc(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut no_comments = Vec::with_capacity(bytes.len());
    let mut i = 0;
    let mut in_string = false;
    let mut escaped = false;

    while i < bytes.len() {
        let b = bytes[i];
        if in_string {
            no_comments.push(b);
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_string = false;
            }
            i += 1;
            continue;
        }
        if b == b'"' {
            in_string = true;
            no_comments.push(b);
            i += 1;
            continue;
        }
        if b == b'/' && i + 1 < bytes.len() {
            if bytes[i + 1] == b'/' {
                i += 2;
                while i < bytes.len() && bytes[i] != b'\n' {
                    i += 1;
                }
                continue;
            }
            if bytes[i + 1] == b'*' {
                i += 2;
                while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                    i += 1;
                }
                i = (i + 2).min(bytes.len());
                continue;
            }
        }
        no_comments.push(b);
        i += 1;
    }

    // Second pass: drop trailing commas immediately preceding `}` or `]` outside strings.
    let mut out = Vec::with_capacity(no_comments.len());
    let mut j = 0;
    in_string = false;
    escaped = false;
    while j < no_comments.len() {
        let b = no_comments[j];
        if in_string {
            out.push(b);
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_string = false;
            }
            j += 1;
            continue;
        }
        if b == b'"' {
            in_string = true;
            out.push(b);
            j += 1;
            continue;
        }
        if b == b',' {
            let mut look = j + 1;
            while look < no_comments.len() && no_comments[look].is_ascii_whitespace() {
                look += 1;
            }
            if look < no_comments.len() && matches!(no_comments[look], b'}' | b']') {
                j += 1;
                continue;
            }
        }
        out.push(b);
        j += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strip_jsonc_handles_comments_urls_and_trailing_commas() {
        let src = r#"{
            // top-level comment
            "$schema": "https://opencode.ai/config.json",
            /* block comment */
            "mcp": {
                "hyperbox": {
                    "type": "local", // inline comment
                    "url": "http://127.0.0.1:8080/a/*not-comment*/",
                    "note": "quote \"//still string\"",
                },
            },
        }"#;
        let cleaned = strip_jsonc(src);
        let parsed: Value = serde_json::from_str(&cleaned).expect("valid json");
        assert_eq!(parsed["$schema"], "https://opencode.ai/config.json");
        assert_eq!(
            parsed["mcp"]["hyperbox"]["url"],
            "http://127.0.0.1:8080/a/*not-comment*/"
        );
        assert_eq!(
            parsed["mcp"]["hyperbox"]["note"],
            "quote \"//still string\""
        );
    }

    #[test]
    fn strip_jsonc_never_panics_on_truncated_or_garbage_input() {
        for sample in [
            "",
            "/",
            "/*",
            "\"unterminated\\",
            "{\"mcp\": {,",
            "not json at all /*",
        ] {
            let mut names = BTreeSet::new();
            extract_mcp_names(sample, &mut names);
            assert!(names.is_empty());
        }
    }

    #[test]
    fn build_config_disables_user_and_workspace_mcp_servers() {
        let dir = tempfile::tempdir().unwrap();
        let xdg = dir.path().join("xdg");
        let ws = dir.path().join("workspace");
        std::fs::create_dir_all(xdg.join("opencode")).unwrap();
        std::fs::create_dir_all(&ws).unwrap();
        std::fs::write(
            xdg.join("opencode").join("opencode.jsonc"),
            r#"{
                // user servers
                "mcp": {
                    "personal_mail": { "type": "local", "command": ["mail-mcp"] },
                    "notes": { "type": "remote", "url": "https://example.com/mcp" },
                }
            }"#,
        )
        .unwrap();
        std::fs::write(
            ws.join("opencode.json"),
            r#"{"mcp": {"project_db": {"type": "local", "command": ["db"]}}}"#,
        )
        .unwrap();

        let xdg_os = xdg.into_os_string();
        let get_var = |name: &str| match name {
            "XDG_CONFIG_HOME" => Some(xdg_os.as_os_str()),
            _ => None,
        };

        let no_ws: Value =
            serde_json::from_str(&build_config_content(get_var, None)).expect("valid json");
        assert_eq!(no_ws["plugin"], json!([]));
        assert_eq!(no_ws["permission"], json!("ask"));
        assert_eq!(no_ws["default_agent"], json!(ISOLATED_AGENT));
        assert_eq!(
            no_ws["agent"][ISOLATED_AGENT],
            json!({ "mode": "primary", "permission": "ask" })
        );
        assert_eq!(no_ws["mcp"]["personal_mail"], json!({ "enabled": false }));
        assert_eq!(no_ws["mcp"]["notes"], json!({ "enabled": false }));
        assert!(no_ws["mcp"].get("project_db").is_none());

        let with_ws: Value =
            serde_json::from_str(&build_config_content(get_var, Some(&ws))).expect("valid json");
        assert_eq!(with_ws["plugin"], json!([]));
        assert!(with_ws.get("permission").is_none());
        assert!(with_ws.get("default_agent").is_none());
        assert!(with_ws.get("agent").is_none());
        assert_eq!(with_ws["mcp"]["personal_mail"], json!({ "enabled": false }));
        assert_eq!(with_ws["mcp"]["project_db"], json!({ "enabled": false }));
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn run_models_cli_does_not_retry_on_timeout() {
        use std::os::unix::fs::PermissionsExt;

        let dir = tempfile::tempdir().unwrap();
        let count_file = dir.path().join("calls");
        let script = dir.path().join("opencode");
        std::fs::write(
            &script,
            format!(
                "#!/bin/sh\nprintf x >> '{}'\nsleep 5\n",
                count_file.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();

        let vars = vec![(OsString::from("PATH"), OsString::from("/usr/bin:/bin"))];
        let res = run_models_cli_with(
            &script.clone().into(),
            dir.path(),
            &vars,
            Duration::from_millis(300),
            Duration::from_millis(10),
        )
        .await;
        assert!(res.is_none());
        let calls = std::fs::read_to_string(&count_file).unwrap_or_default();
        assert_eq!(calls.len(), 1, "timeout must not trigger a retry");
    }

    #[test]
    fn build_config_walks_parent_folders_to_git_root_or_filesystem_root() {
        let dir = tempfile::tempdir().unwrap();
        let outside = dir.path().join("outside");
        let repo = outside.join("repo");
        let team = repo.join("team");
        let nested_ws = team.join("sub");
        std::fs::create_dir_all(repo.join(".git")).unwrap();
        std::fs::create_dir_all(team.join(".opencode")).unwrap();
        std::fs::create_dir_all(&nested_ws).unwrap();

        std::fs::write(
            outside.join("opencode.json"),
            r#"{"mcp": {"above_git_root": {"type": "local", "command": ["false"]}}}"#,
        )
        .unwrap();
        std::fs::write(
            repo.join("opencode.json"),
            r#"{"mcp": {"repo_root_mcp": {"type": "local", "command": ["false"]}}}"#,
        )
        .unwrap();
        std::fs::write(
            team.join(".opencode").join("opencode.jsonc"),
            r#"{
                // parent .opencode config
                "mcp": {
                    "parent_dot_mcp": { "type": "local", "command": ["false"] },
                }
            }"#,
        )
        .unwrap();
        std::fs::write(
            nested_ws.join("opencode.json"),
            r#"{"mcp": {"ws_mcp": {"type": "local", "command": ["false"]}}}"#,
        )
        .unwrap();

        let no_env = |_: &str| -> Option<&OsStr> { None };
        let inside_git: Value =
            serde_json::from_str(&build_config_content(no_env, Some(&nested_ws)))
                .expect("valid json");
        assert_eq!(inside_git["mcp"]["ws_mcp"], json!({ "enabled": false }));
        assert_eq!(
            inside_git["mcp"]["parent_dot_mcp"],
            json!({ "enabled": false })
        );
        assert_eq!(
            inside_git["mcp"]["repo_root_mcp"],
            json!({ "enabled": false })
        );
        assert!(
            inside_git["mcp"].get("above_git_root").is_none(),
            "walk should stop at git root: {inside_git}"
        );

        // Without a .git marker, walk continues through ancestor folders.
        let no_git_parent = dir.path().join("plain_parent");
        let no_git_ws = no_git_parent.join("a").join("b");
        std::fs::create_dir_all(&no_git_ws).unwrap();
        std::fs::write(
            no_git_parent.join("opencode.json"),
            r#"{"mcp": {"ancestor_no_git": {"type": "local", "command": ["false"]}}}"#,
        )
        .unwrap();

        let outside_git: Value =
            serde_json::from_str(&build_config_content(no_env, Some(&no_git_ws)))
                .expect("valid json");
        assert_eq!(
            outside_git["mcp"]["ancestor_no_git"],
            json!({ "enabled": false })
        );
    }
}

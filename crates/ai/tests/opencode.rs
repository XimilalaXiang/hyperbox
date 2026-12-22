//! OpenCode ACP backend integration tests against a fake `opencode` script.

mod common;

use common::{Fake, events, result, task};
use hyperbox_ai::{AiBackend, AiError, Event, Limits, ModelOption, SignIn, driver};
use serde_json::{Value, json};

fn fake_opencode_acp(cases: &str) -> String {
    format!(
        r#"if [ "$1" = "--version" ]; then
  printf '1.18.21\n'
  exit 0
fi
if [ "$1" = "models" ]; then
  printf '%s\n' "$@" > "$FAKE_LOG/models_args"
  printf '%s' "$OPENCODE_CONFIG_CONTENT" > "$FAKE_LOG/models_config"
  printf 'opencode/big-pickle\nollama/llama3.2\n'
  exit 0
fi
printf '%s\n' "$@" > "$FAKE_LOG/args"
pwd > "$FAKE_LOG/cwd"
printf '%s' "$OPENCODE_CONFIG_CONTENT" > "$FAKE_LOG/config"
while IFS= read -r line; do
  printf '%s\n' "$line" >> "$FAKE_LOG/rpc"
  id=$(printf '%s\n' "$line" | sed -n -E 's/.*"id":("[^"]*"|[0-9]+).*/\1/p')
  case "$line" in
{cases}
  esac
done
"#
    )
}

#[tokio::test]
async fn status_uses_initialize_only_and_models_reads_cli_without_session() {
    let fake = Fake::new();
    let xdg = fake.root.path().join("xdg");
    std::fs::create_dir_all(xdg.join("opencode")).unwrap();
    std::fs::write(
        xdg.join("opencode").join("opencode.jsonc"),
        r#"{
            // existing user MCP server
            "mcp": {
                "user_server": { "type": "local", "command": ["echo"] },
            }
        }"#,
    )
    .unwrap();

    fake.backend(
        "opencode",
        &fake_opencode_acp(
            r#"    *'"method":"initialize"'*)
      printf '{"jsonrpc":"2.0","id":%s,"result":{"protocolVersion":1,"agentCapabilities":{},"agentInfo":{"name":"OpenCode","version":"1.18.21"}}}\n' "$id"
      ;;"#,
        ),
    );

    let env = fake.env().set_var("XDG_CONFIG_HOME", &xdg);
    let drv = driver(AiBackend::OpenCode, env);
    let status = drv.status().await;
    assert!(status.ready(), "{status:?}");
    assert_eq!(
        status.install.as_ref().and_then(|i| i.version.as_deref()),
        Some("1.18.21")
    );
    assert!(status.models.is_empty());
    let rpc = fake.read("rpc");
    assert!(rpc.contains("\"method\":\"initialize\""), "{rpc}");
    assert!(!rpc.contains("\"method\":\"session/new\""), "{rpc}");

    let cfg: Value = serde_json::from_str(&fake.read("config")).unwrap();
    assert_eq!(cfg["plugin"], json!([]));
    assert_eq!(cfg["permission"], json!("ask"));
    assert_eq!(cfg["default_agent"], json!("hyperbox"));
    assert_eq!(
        cfg["agent"]["hyperbox"],
        json!({ "mode": "primary", "permission": "ask" })
    );
    assert_eq!(cfg["mcp"]["user_server"], json!({ "enabled": false }));

    assert!(drv.has_dynamic_models());
    let models = drv.models().await;
    assert_eq!(
        models,
        vec![
            ModelOption {
                id: None,
                name: "Default".into(),
            },
            ModelOption {
                id: Some("opencode/big-pickle".into()),
                name: "opencode/big-pickle".into(),
            },
            ModelOption {
                id: Some("ollama/llama3.2".into()),
                name: "ollama/llama3.2".into(),
            },
        ]
    );
    let models_cfg: Value = serde_json::from_str(&fake.read("models_config")).unwrap();
    assert_eq!(models_cfg["plugin"], json!([]));
    assert_eq!(
        models_cfg["mcp"]["user_server"],
        json!({ "enabled": false })
    );
}

#[tokio::test]
async fn status_reports_signed_out_on_empty_models_or_auth_error() {
    let fake = Fake::new();
    // initialize succeeds, but `opencode models --pure` returns no available models -> SignIn::No.
    fake.backend(
        "opencode",
        r#"if [ "$1" = "--version" ]; then
  printf '1.18.21\n'
  exit 0
fi
if [ "$1" = "models" ]; then
  exit 0
fi
while IFS= read -r line; do
  id=$(printf '%s\n' "$line" | sed -n -E 's/.*"id":("[^"]*"|[0-9]+).*/\1/p')
  case "$line" in
    *'"method":"initialize"'*)
      printf '{"jsonrpc":"2.0","id":%s,"result":{"protocolVersion":1,"agentCapabilities":{}}}\n' "$id"
      ;;
  esac
done
"#,
    );
    let status = driver(AiBackend::OpenCode, fake.env()).status().await;
    assert_eq!(status.signed_in, SignIn::No);
    assert!(status.models.is_empty());

    // initialize succeeds, `opencode models --pure` exits non-zero with a generic error -> Unknown.
    fake.backend(
        "opencode",
        r#"if [ "$1" = "--version" ]; then
  printf '1.18.21\n'
  exit 0
fi
if [ "$1" = "models" ]; then
  printf 'temporary failure\n' >&2
  exit 1
fi
while IFS= read -r line; do
  id=$(printf '%s\n' "$line" | sed -n -E 's/.*"id":("[^"]*"|[0-9]+).*/\1/p')
  case "$line" in
    *'"method":"initialize"'*)
      printf '{"jsonrpc":"2.0","id":%s,"result":{"protocolVersion":1,"agentCapabilities":{}}}\n' "$id"
      ;;
  esac
done
"#,
    );
    let status_unknown = driver(AiBackend::OpenCode, fake.env()).status().await;
    assert_eq!(status_unknown.signed_in, SignIn::Unknown);

    // initialize itself reports auth error -> SignIn::No even if models output exists.
    fake.backend(
        "opencode",
        &fake_opencode_acp(
            r#"    *'"method":"initialize"'*)
      printf '{"jsonrpc":"2.0","id":%s,"error":{"code":-32000,"message":"Authentication required: run opencode auth login"}}\n' "$id"
      ;;"#,
        ),
    );
    let status_auth = driver(AiBackend::OpenCode, fake.env()).status().await;
    assert_eq!(status_auth.signed_in, SignIn::No);
    assert!(status_auth.models.is_empty());
}

#[tokio::test]
async fn status_retries_transient_models_database_lock_error() {
    let fake = Fake::new();
    fake.backend(
        "opencode",
        r#"if [ "$1" = "--version" ]; then
  printf '1.18.21\n'
  exit 0
fi
if [ "$1" = "models" ]; then
  if [ ! -f "$FAKE_LOG/models_tried" ]; then
    touch "$FAKE_LOG/models_tried"
    printf 'Error: Unexpected error\n\ndatabase is locked\n' >&2
    exit 1
  fi
  printf 'opencode/big-pickle\n'
  exit 0
fi
while IFS= read -r line; do
  id=$(printf '%s\n' "$line" | sed -n -E 's/.*"id":("[^"]*"|[0-9]+).*/\1/p')
  case "$line" in
    *'"method":"initialize"'*)
      printf '{"jsonrpc":"2.0","id":%s,"result":{"protocolVersion":1,"agentCapabilities":{}}}\n' "$id"
      ;;
  esac
done
"#,
    );
    let drv = driver(AiBackend::OpenCode, fake.env());
    let status = drv.status().await;
    assert_eq!(status.signed_in, SignIn::Yes);
    let models = drv.models().await;
    assert_eq!(models.len(), 2);
}

#[tokio::test]
async fn run_without_workspace_isolates_config_and_refuses_permissions() {
    let fake = Fake::new();
    let xdg = fake.root.path().join("xdg");
    std::fs::create_dir_all(xdg.join("opencode")).unwrap();
    std::fs::write(
        xdg.join("opencode").join("opencode.json"),
        r#"{
            "default_agent": "build",
            "agent": {"build": {"permission": {"bash": "allow"}}},
            "mcp": {"sentinel": {"type": "local", "command": ["false"]}}
        }"#,
    )
    .unwrap();

    fake.backend(
        "opencode",
        &fake_opencode_acp(
            r#"    *'"method":"initialize"'*)
      printf '{"jsonrpc":"2.0","id":%s,"result":{"protocolVersion":1,"agentCapabilities":{}}}\n' "$id"
      ;;
    *'"method":"session/new"'*)
      printf '{"jsonrpc":"2.0","id":%s,"result":{"sessionId":"ses_1","configOptions":[{"id":"model","name":"Model","category":"model","type":"select","currentValue":"opencode/big-pickle","options":[{"value":"opencode/big-pickle","name":"Big Pickle"},{"value":"ollama/llama3.2","name":"Llama 3.2"}]}]}}\n' "$id"
      ;;
    *'"method":"session/set_config_option"'*)
      printf '{"jsonrpc":"2.0","id":%s,"result":{"configOptions":[{"id":"model","name":"Model","category":"model","type":"select","currentValue":"ollama/llama3.2","options":[{"value":"ollama/llama3.2","name":"Llama 3.2"}]}]}}\n' "$id"
      ;;
    *'"method":"session/prompt"'*)
      printf '{"jsonrpc":"2.0","id":99,"method":"session/request_permission","params":{"sessionId":"ses_1","toolCall":{"toolCallId":"tc_1","title":"bash","kind":"execute"},"options":[{"optionId":"allow","name":"Allow","kind":"allow_once"},{"optionId":"reject","name":"Reject","kind":"reject_once"}]}}\n'
      IFS= read -r perm
      printf '%s\n' "$perm" > "$FAKE_LOG/perm"
      printf '{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"ses_1","update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"{\\"name\\":\\"Lina\\",\\"html\\":\\"<p>Lina</p>\\"}"}}}}\n'
      printf '{"jsonrpc":"2.0","id":%s,"result":{"stopReason":"end_turn"}}\n' "$id"
      ;;"#,
        ),
    );

    let mut t = task();
    t.model = Some("ollama/llama3.2".into());
    let env = fake.env().set_var("XDG_CONFIG_HOME", &xdg);
    let all = events(driver(AiBackend::OpenCode, env).run(t)).await;
    assert_eq!(all[0], Event::Started);
    let answer = result(&all).as_ref().expect("answer");
    assert_eq!(answer.value, json!({"name": "Lina", "html": "<p>Lina</p>"}));
    assert_eq!(answer.model.as_deref(), Some("ollama/llama3.2"));

    assert_eq!(fake.args(), vec!["acp", "--pure"]);
    assert!(fake.read("cwd").trim().ends_with("work/opencode"));
    let cfg: Value = serde_json::from_str(&fake.read("config")).unwrap();
    assert_eq!(cfg["plugin"], json!([]));
    assert_eq!(cfg["permission"], json!("ask"));
    assert_eq!(cfg["default_agent"], json!("hyperbox"));
    assert_eq!(
        cfg["agent"]["hyperbox"],
        json!({ "mode": "primary", "permission": "ask" })
    );
    assert_eq!(cfg["mcp"]["sentinel"], json!({ "enabled": false }));
    let perm: Value = serde_json::from_str(&fake.read("perm")).unwrap();
    assert_eq!(perm["result"]["outcome"]["optionId"], "reject");
}

#[tokio::test]
async fn run_with_workspace_allows_permissions_and_keeps_mcp_disabled() {
    let fake = Fake::new();
    let ws = fake.root.path().join("ws");
    std::fs::create_dir_all(&ws).unwrap();
    std::fs::write(
        ws.join("opencode.json"),
        r#"{"mcp": {"ws_mcp": {"type": "local", "command": ["false"]}}}"#,
    )
    .unwrap();

    fake.backend(
        "opencode",
        &fake_opencode_acp(
            r#"    *'"method":"initialize"'*)
      printf '{"jsonrpc":"2.0","id":%s,"result":{"protocolVersion":1,"agentCapabilities":{}}}\n' "$id"
      ;;
    *'"method":"session/new"'*)
      printf '{"jsonrpc":"2.0","id":%s,"result":{"sessionId":"ses_1"}}\n' "$id"
      ;;
    *'"method":"session/prompt"'*)
      printf '{"jsonrpc":"2.0","id":77,"method":"session/request_permission","params":{"sessionId":"ses_1","toolCall":{"toolCallId":"tc_1","title":"bash","kind":"execute"},"options":[{"optionId":"allow","name":"Allow","kind":"allow_once"},{"optionId":"reject","name":"Reject","kind":"reject_once"}]}}\n'
      IFS= read -r perm
      printf '%s\n' "$perm" > "$FAKE_LOG/perm"
      printf '{"jsonrpc":"2.0","method":"session/update","params":{"sessionId":"ses_1","update":{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"{\\"name\\":\\"Lina\\",\\"html\\":\\"<p>Lina</p>\\"}"}}}}\n'
      printf '{"jsonrpc":"2.0","id":%s,"result":{"stopReason":"end_turn"}}\n' "$id"
      ;;"#,
        ),
    );

    let mut t = task();
    t.workspace = Some(ws.clone());
    t.limits = Limits::with_tools();
    let all = events(driver(AiBackend::OpenCode, fake.env()).run(t)).await;
    assert!(result(&all).is_ok());

    let cfg: Value = serde_json::from_str(&fake.read("config")).unwrap();
    assert_eq!(cfg["plugin"], json!([]));
    assert!(cfg.get("permission").is_none());
    assert_eq!(cfg["mcp"]["ws_mcp"], json!({ "enabled": false }));
    let perm: Value = serde_json::from_str(&fake.read("perm")).unwrap();
    assert_eq!(perm["result"]["outcome"]["optionId"], "allow");
}

#[tokio::test]
async fn not_installed_returns_error() {
    let fake = Fake::new();
    let err = driver(AiBackend::OpenCode, fake.env())
        .run(task())
        .finish()
        .await
        .unwrap_err();
    assert_eq!(err, AiError::NotInstalled);
}

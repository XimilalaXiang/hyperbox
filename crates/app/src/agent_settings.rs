//! `Agents`, the QML singleton of Settings › AI. It shows the Agents, their access and their
//! activity as JSON, and sends each change to the agent store on the mail runtime; the store's
//! change signal brings the new state back. A key reaches QML once, in `keyMade`.

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
    }
    extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[qml_singleton]
        /// "Allow agents to connect".
        #[qproperty(bool, allowed, READ, NOTIFY)]
        /// `[{ id, name, kind, made, used, keyMade, connected, access, preset }]`: `used` and the
        /// times in ms (`used` 0: never connected); `access` `{ accounts: { "<id>": [action] },
        /// later: [action] }`; `preset` `read`, `organize`, `all` or `custom`.
        #[qproperty(QString, agents_json, READ, NOTIFY, cxx_name = "agentsJson")]
        /// The table's columns: `[{ id, name, calendar }]`, the Accounts now.
        #[qproperty(QString, columns_json, READ, NOTIFY, cxx_name = "columnsJson")]
        /// The binary that the commands start, by its absolute path.
        #[qproperty(QString, executable, READ, CONSTANT)]
        type Agents = super::AgentsRust;

        #[qinvokable]
        #[cxx_name = "setAllowed"]
        fn set_allowed(self: &Agents, allowed: bool);
        /// Makes an Agent with this access; answers with `keyMade`.
        #[qinvokable]
        #[cxx_name = "connectAgent"]
        fn connect_agent(self: &Agents, name: &QString, kind: &QString, access: &QString);
        /// "Make a new key": the old key stops at once; answers with `keyMade`.
        #[qinvokable]
        #[cxx_name = "newKey"]
        fn new_key(self: &Agents, agent: f64);
        #[qinvokable]
        fn remove(self: &Agents, agent: f64);
        #[qinvokable]
        #[cxx_name = "setAccess"]
        fn set_access(self: &Agents, agent: f64, access: &QString);
        /// The Agent's Recent activity; answers with `activityReady`.
        #[qinvokable]
        #[cxx_name = "loadActivity"]
        fn load_activity(self: &Agents, agent: f64, limit: i32);
        /// Undoes a line of Recent activity; answers with `undone`.
        #[qinvokable]
        fn undo(self: &Agents, activity: f64);
        /// The command (`claude`, `codex`) or the MCP settings JSON (`other`) with the key.
        #[qinvokable]
        fn command(self: &Agents, kind: &QString, key: &QString) -> QString;

        #[qsignal]
        #[cxx_name = "keyMade"]
        fn key_made(self: Pin<&mut Agents>, agent: f64, key: QString);
        #[qsignal]
        #[cxx_name = "activityReady"]
        fn activity_ready(self: Pin<&mut Agents>, agent: f64, json: QString);
        /// `error` is empty when the undo worked.
        #[qsignal]
        fn undone(self: Pin<&mut Agents>, activity: f64, error: QString);
        #[qsignal]
        fn failed(self: Pin<&mut Agents>, text: QString);
        /// An agent asked to show something: `kind` `thread` (with its `account`), `draft` or
        /// `event`.
        #[qsignal]
        #[cxx_name = "openRequested"]
        fn open_requested(self: Pin<&mut Agents>, kind: QString, account: f64, target: QString);
        /// An agent reads or changes settings (docs/adr/0023): `op` `read`, `write` or
        /// `themes`, `args` JSON. The window answers with `answerWindow`.
        #[qsignal]
        #[cxx_name = "windowRequested"]
        fn window_requested(self: Pin<&mut Agents>, request: f64, op: QString, args: QString);
        /// `json` `{ ok: … }` or `{ error: "…" }`.
        #[qinvokable]
        #[cxx_name = "answerWindow"]
        fn answer_window(self: &Agents, request: f64, json: &QString);
    }
    impl cxx_qt::Initialize for Agents {}
    impl cxx_qt::Threading for Agents {}
}

use std::pin::Pin;
use std::sync::Arc;

use cxx_qt::{CxxQtThread, CxxQtType, Threading};
use cxx_qt_lib::QString;
use hyperbox_mcp::{Access, Kind};
use serde_json::{Value, json};

use crate::agents::{AppHost, executable, hub, set_opener, set_window_caller};
use crate::service::service;
use hyperbox_mcp::Hub;

#[derive(Default)]
pub struct AgentsRust {
    allowed: bool,
    agents_json: QString,
    columns_json: QString,
    executable: QString,
}

/// The state Settings shows, read off the GUI thread.
fn snapshot(hub: &Hub<AppHost>) -> (bool, String, String) {
    let columns = hub.columns();
    let names = hyperbox_mcp::Host::accounts(hub.host.as_ref());
    let agents = hub.agents.list().unwrap_or_else(|e| {
        log::warn!("agents: the list did not load: {e}");
        Vec::new()
    });
    let list: Vec<Value> = agents
        .iter()
        .map(|a| {
            let preset = a
                .access
                .preset(&columns)
                .map_or(json!("custom"), |p| json!(p));
            json!({
                "id": a.id,
                "name": a.name,
                "kind": a.kind,
                "made": a.made,
                "used": a.used.unwrap_or(0),
                "keyMade": a.key_made,
                "connected": hub.agents.connected(a.id),
                "access": a.access,
                "preset": preset,
            })
        })
        .collect();
    let columns: Vec<Value> = names
        .iter()
        .map(|a| json!({"id": a.id.0, "name": a.name, "calendar": a.calendar}))
        .collect();
    (
        hub.agents.allowed(),
        Value::Array(list).to_string(),
        Value::Array(columns).to_string(),
    )
}

impl cxx_qt::Initialize for qobject::Agents {
    fn initialize(mut self: Pin<&mut Self>) {
        self.as_mut().rust_mut().agents_json = QString::from("[]");
        self.as_mut().rust_mut().columns_json = QString::from("[]");
        self.as_mut().rust_mut().executable = QString::from(executable().as_str());
        let qt = self.qt_thread();
        let opener = self.qt_thread();
        set_opener(Box::new(move |kind, account, target| {
            let kind = kind.to_owned();
            let _ = opener.queue(move |agents| {
                agents.open_requested(
                    QString::from(kind.as_str()),
                    account as f64,
                    QString::from(target.as_str()),
                )
            });
        }));
        let window = self.qt_thread();
        set_window_caller(Box::new(move |n, op, args| {
            let op = op.to_owned();
            let _ = window.queue(move |agents| {
                agents.window_requested(
                    n as f64,
                    QString::from(op.as_str()),
                    QString::from(args.as_str()),
                )
            });
        }));
        service().spawn(async move {
            let hub = Arc::clone(hub());
            let mut changes = hub.agents.subscribe();
            let mut accounts = service().watch_accounts();
            loop {
                let (allowed, agents, columns) = {
                    let hub = Arc::clone(&hub);
                    match tokio::task::spawn_blocking(move || snapshot(&hub)).await {
                        Ok(snapshot) => snapshot,
                        Err(_) => break,
                    }
                };
                let sent = qt.queue(move |mut a| {
                    if a.allowed != allowed {
                        a.as_mut().rust_mut().allowed = allowed;
                        a.as_mut().allowed_changed();
                    }
                    let agents = QString::from(agents.as_str());
                    if a.agents_json != agents {
                        a.as_mut().rust_mut().agents_json = agents;
                        a.as_mut().agents_json_changed();
                    }
                    let columns = QString::from(columns.as_str());
                    if a.columns_json != columns {
                        a.as_mut().rust_mut().columns_json = columns;
                        a.as_mut().columns_json_changed();
                    }
                });
                if sent.is_err() {
                    break;
                }
                tokio::select! {
                    changed = changes.changed() => if changed.is_err() { break },
                    changed = accounts.changed() => if changed.is_err() { break },
                }
            }
        });
    }
}

impl qobject::Agents {
    /// Runs `work` with the hub on the mail runtime; an error goes to `failed`.
    fn run(
        &self,
        work: impl FnOnce(
            &Hub<AppHost>,
            &CxxQtThread<qobject::Agents>,
        ) -> hyperbox_core::contract::Result<()>
        + Send
        + 'static,
    ) {
        let qt = self.qt_thread();
        service().spawn(async move {
            let hub = Arc::clone(hub());
            let thread = qt.clone();
            let result = tokio::task::spawn_blocking(move || work(&hub, &thread)).await;
            if let Ok(Err(e)) = result {
                let text = e.to_string();
                let _ = qt.queue(move |a| a.failed(QString::from(text.as_str())));
            }
        });
    }

    fn set_allowed(&self, allowed: bool) {
        self.run(move |hub, _| hub.agents.set_allowed(allowed));
    }

    fn connect_agent(&self, name: &QString, kind: &QString, access: &QString) {
        let (name, kind, access) = (name.to_string(), kind.to_string(), access.to_string());
        self.run(move |hub, qt| {
            let kind = Kind::parse(&kind).unwrap_or(Kind::Other);
            let access: Access =
                serde_json::from_str(&access).unwrap_or_else(|_| Access::new(&hub.columns()));
            let (agent, key) = hub.agents.add(&name, kind, &access)?;
            let _ = qt.queue(move |a| a.key_made(agent.id as f64, QString::from(key.as_str())));
            Ok(())
        });
    }

    fn new_key(&self, agent: f64) {
        self.run(move |hub, qt| {
            let key = hub.agents.new_key(agent as i64)?;
            let _ = qt.queue(move |a| a.key_made(agent, QString::from(key.as_str())));
            Ok(())
        });
    }

    fn remove(&self, agent: f64) {
        self.run(move |hub, _| hub.agents.remove(agent as i64));
    }

    fn set_access(&self, agent: f64, access: &QString) {
        let access = access.to_string();
        self.run(move |hub, _| {
            let access: Access = serde_json::from_str(&access).map_err(|_| {
                hyperbox_core::contract::Error::Invalid("Could not read the access.".into())
            })?;
            hub.agents.set_access(agent as i64, &access)
        });
    }

    fn load_activity(&self, agent: f64, limit: i32) {
        self.run(move |hub, qt| {
            let lines = hub
                .agents
                .activity(agent as i64, limit.clamp(1, 500) as u32)?;
            let json = serde_json::to_string(&lines).unwrap_or_else(|_| "[]".into());
            let _ = qt.queue(move |a| a.activity_ready(agent, QString::from(json.as_str())));
            Ok(())
        });
    }

    fn undo(&self, activity: f64) {
        let qt = self.qt_thread();
        service().spawn(async move {
            let error = match hub().undo(activity as i64, None).await {
                Ok(()) => String::new(),
                Err(refusal) => refusal.0,
            };
            let _ = qt.queue(move |a| a.undone(activity, QString::from(error.as_str())));
        });
    }

    fn answer_window(&self, request: f64, json: &QString) {
        crate::agents::window_answered(request as u64, &json.to_string());
    }

    fn command(&self, kind: &QString, key: &QString) -> QString {
        QString::from(
            command_text(
                &kind.to_string(),
                &self.executable.to_string(),
                &key.to_string(),
            )
            .as_str(),
        )
    }
}

/// The command for `claude`, `codex` and `opencode`; the MCP settings JSON for another agent.
fn command_text(kind: &str, executable: &str, key: &str) -> String {
    let quoted = if executable.contains(|c: char| c.is_whitespace() || "'\"\\$`".contains(c)) {
        format!("'{}'", executable.replace('\'', r"'\''"))
    } else {
        executable.to_owned()
    };
    match kind {
        "claude" | "codex" | "opencode" => {
            format!("{kind} mcp add hyperbox -- {quoted} mcp --key {key}")
        }
        // As the board shows it: the arguments on one line.
        _ => {
            let text = |s: &str| serde_json::to_string(s).unwrap_or_default();
            format!(
                "{{\n  \"mcpServers\": {{\n    \"hyperbox\": {{\n      \"command\": {},\n      \"args\": [\"mcp\", \"--key\", {}]\n    }}\n  }}\n}}",
                text(executable),
                text(key)
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::command_text;

    #[test]
    fn commands_name_the_binary_by_its_path_and_quote_spaces() {
        assert_eq!(
            command_text("claude", "/usr/bin/hyperbox", "hbk_a"),
            "claude mcp add hyperbox -- /usr/bin/hyperbox mcp --key hbk_a"
        );
        assert_eq!(
            command_text(
                "codex",
                "/Applications/Hyperbox.app/Contents/MacOS/hyperbox",
                "hbk_a"
            ),
            "codex mcp add hyperbox -- /Applications/Hyperbox.app/Contents/MacOS/hyperbox mcp --key hbk_a"
        );
        assert_eq!(
            command_text("opencode", "/usr/bin/hyperbox", "hbk_a"),
            "opencode mcp add hyperbox -- /usr/bin/hyperbox mcp --key hbk_a"
        );
        assert_eq!(
            command_text("claude", "/home/me/Apps/Hyperbox x86_64.AppImage", "hbk_a"),
            "claude mcp add hyperbox -- '/home/me/Apps/Hyperbox x86_64.AppImage' mcp --key hbk_a"
        );
        let other = command_text("other", "/usr/bin/hyperbox", "hbk_a");
        let json: serde_json::Value = serde_json::from_str(&other).unwrap();
        assert_eq!(json["mcpServers"]["hyperbox"]["args"][2], "hbk_a");
        assert!(
            other.contains("\"args\": [\"mcp\", \"--key\", \"hbk_a\"]"),
            "{other}"
        );
    }
}

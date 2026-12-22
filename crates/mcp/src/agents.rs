//! The Agents and what they did: `agents.sqlite` in the profile's home folder (mode 600). It
//! holds each Agent's name, the hash of its key and its access, the "Allow agents to connect"
//! switch, and 30 days of Recent activity. The live connections are here too, so a new key, a
//! removal or the switch cuts an Agent off at once.

use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use hyperbox_core::contract::model::AccountId;
use hyperbox_core::contract::{Error, Result};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use tokio_util::sync::CancellationToken;

use crate::access::Access;
use crate::keys;

/// Hyperbox keeps this much of what each Agent did.
pub const ACTIVITY_DAYS: i64 = 30;
const DAY_MS: i64 = 86_400_000;

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS agents (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL,
    kind TEXT NOT NULL,
    key_hash TEXT NOT NULL UNIQUE,
    key_made INTEGER NOT NULL,
    made INTEGER NOT NULL,
    used INTEGER,
    access TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS activity (
    id INTEGER PRIMARY KEY,
    agent INTEGER NOT NULL,
    at INTEGER NOT NULL,
    icon TEXT NOT NULL,
    text TEXT NOT NULL,
    accounts TEXT NOT NULL,
    undo TEXT,
    undone INTEGER NOT NULL DEFAULT 0,
    open TEXT,
    reads INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX IF NOT EXISTS activity_agent ON activity(agent, at);
CREATE TABLE IF NOT EXISTS settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
";

/// Which agent the command is for: Settings shows its own command for each.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Claude,
    Codex,
    OpenCode,
    Other,
}

impl Kind {
    pub fn parse(text: &str) -> Option<Kind> {
        serde_json::from_value(serde_json::Value::String(text.into())).ok()
    }

    fn key(self) -> &'static str {
        match self {
            Kind::Claude => "claude",
            Kind::Codex => "codex",
            Kind::OpenCode => "opencode",
            Kind::Other => "other",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Agent {
    pub id: i64,
    pub name: String,
    pub kind: Kind,
    /// When its key was made (ms since the epoch).
    pub key_made: i64,
    pub made: i64,
    /// Its last call, or none when it never connected.
    pub used: Option<i64>,
    pub access: Access,
}

/// One line of Recent activity.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Activity {
    pub id: i64,
    pub agent: i64,
    pub at: i64,
    /// The kit icon of the line.
    pub icon: String,
    pub text: String,
    /// The Accounts it touched, as the line names them ("Gmail and Fastmail").
    pub accounts: String,
    /// Whether Hyperbox can still undo it.
    pub undoable: bool,
    pub undone: bool,
    /// The id that "Open" shows (`drf_…`, `thr_…`, `evt_…`), if any.
    pub open: Option<String>,
}

/// What a write logs.
#[derive(Debug, Clone, Default)]
pub struct Entry {
    pub icon: &'static str,
    pub text: String,
    pub accounts: String,
    pub undo: Option<serde_json::Value>,
    pub open: Option<String>,
}

pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

fn db(e: rusqlite::Error) -> Error {
    Error::Storage(format!("agents: {e}"))
}

pub struct Agents {
    conn: Mutex<Connection>,
    /// The connections of each Agent: their number and the token that ends them.
    live: Mutex<HashMap<i64, Vec<(u64, CancellationToken)>>>,
    next: AtomicU64,
    /// Grows after every change, for Settings and the server.
    changes: tokio::sync::watch::Sender<u64>,
}

impl Agents {
    /// Opens (or makes) the file, readable by this user only.
    pub fn open(path: &Path) -> Result<Self> {
        let conn = Connection::open(path).map_err(db)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))
                .map_err(|e| Error::Storage(format!("agents: {e}")))?;
        }
        Self::with(conn)
    }

    pub fn in_memory() -> Result<Self> {
        Self::with(Connection::open_in_memory().map_err(db)?)
    }

    fn with(conn: Connection) -> Result<Self> {
        conn.execute_batch(SCHEMA).map_err(db)?;
        let agents = Self {
            conn: Mutex::new(conn),
            live: Mutex::default(),
            next: AtomicU64::new(1),
            changes: tokio::sync::watch::Sender::new(0),
        };
        agents.prune(now_ms())?;
        Ok(agents)
    }

    fn conn(&self) -> MutexGuard<'_, Connection> {
        self.conn.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn live(&self) -> MutexGuard<'_, HashMap<i64, Vec<(u64, CancellationToken)>>> {
        self.live.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn changed(&self) {
        self.changes.send_modify(|n| *n += 1);
    }

    /// A receiver that wakes after each change (an Agent, its access, a connection, activity).
    pub fn subscribe(&self) -> tokio::sync::watch::Receiver<u64> {
        self.changes.subscribe()
    }

    /// "Allow agents to connect": off by default.
    pub fn allowed(&self) -> bool {
        self.conn()
            .query_row("SELECT value FROM settings WHERE key='allow'", [], |r| {
                r.get::<_, String>(0)
            })
            .optional()
            .ok()
            .flatten()
            .is_some_and(|v| v == "1")
    }

    /// Turning it off cuts every Agent off at once.
    pub fn set_allowed(&self, allowed: bool) -> Result<()> {
        self.conn()
            .execute(
                "INSERT INTO settings(key,value) VALUES('allow',?1)
                 ON CONFLICT(key) DO UPDATE SET value=excluded.value",
                [if allowed { "1" } else { "0" }],
            )
            .map_err(db)?;
        if !allowed {
            let ids: Vec<i64> = self.live().keys().copied().collect();
            for id in ids {
                self.cut_off(id);
            }
        }
        self.changed();
        Ok(())
    }

    pub fn list(&self) -> Result<Vec<Agent>> {
        let conn = self.conn();
        let mut query = conn
            .prepare_cached(
                "SELECT id,name,kind,key_made,made,used,access FROM agents ORDER BY made, id",
            )
            .map_err(db)?;
        query
            .query_map([], read_agent)
            .map_err(db)?
            .collect::<rusqlite::Result<_>>()
            .map_err(db)
    }

    pub fn agent(&self, id: i64) -> Result<Agent> {
        self.conn()
            .query_row(
                "SELECT id,name,kind,key_made,made,used,access FROM agents WHERE id=?",
                [id],
                read_agent,
            )
            .optional()
            .map_err(db)?
            .ok_or_else(|| Error::NotFound("This agent is removed.".into()))
    }

    /// A new Agent and its key: the only time the key exists outside the Agent's command.
    pub fn add(&self, name: &str, kind: Kind, access: &Access) -> Result<(Agent, String)> {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > 60 {
            return Err(Error::Invalid(
                "Enter a name of at most 60 characters.".into(),
            ));
        }
        let key = keys::new_key().map_err(|e| Error::Storage(format!("agents: {e}")))?;
        let now = now_ms();
        let id =
            {
                let conn = self.conn();
                conn.execute(
                "INSERT INTO agents(name,kind,key_hash,key_made,made,access) VALUES (?,?,?,?,?,?)",
                params![name, kind.key(), keys::hash(&key), now, now, to_json(access)],
            )
            .map_err(db)?;
                conn.last_insert_rowid()
            };
        self.changed();
        Ok((self.agent(id)?, key))
    }

    /// "Make a new key": the old key stops at once, and its connections end.
    pub fn new_key(&self, id: i64) -> Result<String> {
        let key = keys::new_key().map_err(|e| Error::Storage(format!("agents: {e}")))?;
        let changed = self
            .conn()
            .execute(
                "UPDATE agents SET key_hash=?, key_made=? WHERE id=?",
                params![keys::hash(&key), now_ms(), id],
            )
            .map_err(db)?;
        if changed == 0 {
            return Err(Error::NotFound("This agent is removed.".into()));
        }
        self.cut_off(id);
        self.changed();
        Ok(key)
    }

    /// "Remove agent": its key stops and its connections end at once; its activity stays for
    /// [`ACTIVITY_DAYS`].
    pub fn remove(&self, id: i64) -> Result<()> {
        self.conn()
            .execute("DELETE FROM agents WHERE id=?", [id])
            .map_err(db)?;
        self.cut_off(id);
        self.changed();
        Ok(())
    }

    pub fn set_access(&self, id: i64, access: &Access) -> Result<()> {
        let changed = self
            .conn()
            .execute(
                "UPDATE agents SET access=? WHERE id=?",
                params![to_json(access), id],
            )
            .map_err(db)?;
        if changed == 0 {
            return Err(Error::NotFound("This agent is removed.".into()));
        }
        self.changed();
        Ok(())
    }

    /// The Agent with this key, while agents may connect. A key of the wrong shape is never
    /// looked up.
    pub fn verify(&self, key: &str) -> Option<i64> {
        if !keys::well_formed(key) || !self.allowed() {
            return None;
        }
        self.conn()
            .query_row(
                "SELECT id FROM agents WHERE key_hash=?",
                [keys::hash(key)],
                |r| r.get(0),
            )
            .optional()
            .ok()
            .flatten()
    }

    /// Records a call of the Agent (the "used … ago" of the list).
    pub fn touch(&self, id: i64) {
        if let Err(e) = self
            .conn()
            .execute("UPDATE agents SET used=? WHERE id=?", params![now_ms(), id])
        {
            log::warn!("agents: the last use was not saved: {e}");
        }
        self.changed();
    }

    /// Accounts changed: an added Account gets each Agent's Later boxes, a removed one goes.
    pub fn accounts_changed(&self, added: &[AccountId], now: &[AccountId]) -> Result<()> {
        for mut agent in self.list()? {
            let before = agent.access.clone();
            for &account in added {
                agent.access.account_added(account);
            }
            agent.access.keep_only(now);
            if agent.access != before {
                self.set_access(agent.id, &agent.access)?;
            }
        }
        Ok(())
    }

    pub fn log(&self, agent: i64, entry: Entry) -> Result<i64> {
        let id = {
            let conn = self.conn();
            conn.execute(
                "INSERT INTO activity(agent,at,icon,text,accounts,undo,open) VALUES (?,?,?,?,?,?,?)",
                params![
                    agent,
                    now_ms(),
                    entry.icon,
                    entry.text,
                    entry.accounts,
                    entry.undo.map(|u| u.to_string()),
                    entry.open
                ],
            )
            .map_err(db)?;
            conn.last_insert_rowid()
        };
        self.changed();
        Ok(id)
    }

    /// A Thread the Agent read. Reads within ten minutes are one line ("Read 8 threads").
    pub fn log_read(&self, agent: i64, account: &str) {
        let now = now_ms();
        let result = (|| -> rusqlite::Result<()> {
            let conn = self.conn();
            let last: Option<(i64, i64, String)> = conn
                .query_row(
                    "SELECT id,reads,accounts FROM activity WHERE agent=? AND reads>0 AND at>=?
                     ORDER BY at DESC, id DESC LIMIT 1",
                    params![agent, now - 10 * 60_000],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .optional()?;
            match last {
                Some((id, reads, accounts)) => {
                    let accounts =
                        if accounts.split(" and ").any(|a| a == account) || account.is_empty() {
                            accounts
                        } else {
                            format!("{accounts} and {account}")
                        };
                    conn.execute(
                        "UPDATE activity SET reads=?, text=?, accounts=?, at=? WHERE id=?",
                        params![
                            reads + 1,
                            format!("Read {} threads", reads + 1),
                            accounts,
                            now,
                            id
                        ],
                    )?;
                }
                None => {
                    conn.execute(
                        "INSERT INTO activity(agent,at,icon,text,accounts,reads)
                         VALUES (?,?,'search','Read 1 thread',?,1)",
                        params![agent, now, account],
                    )?;
                }
            }
            Ok(())
        })();
        if let Err(e) = result {
            log::warn!("agents: a read was not logged: {e}");
        }
        self.changed();
    }

    /// The Agent's activity, newest first.
    pub fn activity(&self, agent: i64, limit: u32) -> Result<Vec<Activity>> {
        let conn = self.conn();
        let mut query = conn
            .prepare_cached(
                "SELECT id,agent,at,icon,text,accounts,undo IS NOT NULL,undone,open FROM activity
                 WHERE agent=? AND at>=? ORDER BY at DESC, id DESC LIMIT ?",
            )
            .map_err(db)?;
        query
            .query_map(
                params![agent, now_ms() - ACTIVITY_DAYS * DAY_MS, limit],
                |r| {
                    let undone: bool = r.get(7)?;
                    Ok(Activity {
                        id: r.get(0)?,
                        agent: r.get(1)?,
                        at: r.get(2)?,
                        icon: r.get(3)?,
                        text: r.get(4)?,
                        accounts: r.get(5)?,
                        undoable: r.get::<_, bool>(6)? && !undone,
                        undone,
                        open: r.get(8)?,
                    })
                },
            )
            .map_err(db)?
            .collect::<rusqlite::Result<_>>()
            .map_err(db)
    }

    /// The undo of a line, once: the line is marked undone in the same step, so two Undo
    /// clicks (or the Agent and the person) never undo twice. `agent`: only that Agent's lines.
    pub fn take_undo(&self, activity: i64, agent: Option<i64>) -> Result<serde_json::Value> {
        let mut conn = self.conn();
        let tx = conn.transaction().map_err(db)?;
        let row: Option<(i64, Option<String>, bool, i64)> = tx
            .query_row(
                "SELECT agent,undo,undone,at FROM activity WHERE id=?",
                [activity],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .optional()
            .map_err(db)?;
        let undo = match row {
            Some((owner, _, _, _)) if agent.is_some_and(|a| a != owner) => None,
            Some((_, _, true, _)) => {
                return Err(Error::Rejected("This change is already undone.".into()));
            }
            Some((_, Some(undo), false, at)) if at >= now_ms() - ACTIVITY_DAYS * DAY_MS => {
                Some(undo)
            }
            Some(_) => {
                return Err(Error::Rejected("Hyperbox cannot undo this change.".into()));
            }
            None => None,
        };
        let undo = undo.ok_or_else(|| Error::NotFound("There is no such change.".into()))?;
        tx.execute("UPDATE activity SET undone=1 WHERE id=?", [activity])
            .map_err(db)?;
        tx.commit().map_err(db)?;
        drop(conn);
        self.changed();
        serde_json::from_str(&undo).map_err(|e| Error::Storage(format!("agents: {e}")))
    }

    /// An undo that did not work: the line can be undone again.
    pub fn restore_undo(&self, activity: i64) {
        if let Err(e) = self
            .conn()
            .execute("UPDATE activity SET undone=0 WHERE id=?", [activity])
        {
            log::warn!("agents: an undo that failed stays marked: {e}");
        }
        self.changed();
    }

    /// Drops activity older than [`ACTIVITY_DAYS`].
    pub fn prune(&self, now: i64) -> Result<()> {
        self.conn()
            .execute(
                "DELETE FROM activity WHERE at<?",
                [now - ACTIVITY_DAYS * DAY_MS],
            )
            .map_err(db)?;
        Ok(())
    }

    /// A new connection of `agent`, and the token that ends it.
    pub fn connect(&self, agent: i64) -> (u64, CancellationToken) {
        let n = self.next.fetch_add(1, Ordering::Relaxed);
        let token = CancellationToken::new();
        self.live()
            .entry(agent)
            .or_default()
            .push((n, token.clone()));
        self.changed();
        (n, token)
    }

    pub fn disconnect(&self, agent: i64, n: u64) {
        let mut live = self.live();
        if let Some(list) = live.get_mut(&agent) {
            list.retain(|(m, _)| *m != n);
            if list.is_empty() {
                live.remove(&agent);
            }
        }
        drop(live);
        self.changed();
    }

    /// Whether the Agent has a connection now.
    pub fn connected(&self, agent: i64) -> bool {
        self.live().contains_key(&agent)
    }

    fn cut_off(&self, agent: i64) {
        if let Some(list) = self.live().remove(&agent) {
            for (_, token) in list {
                token.cancel();
            }
        }
    }
}

fn to_json(access: &Access) -> String {
    serde_json::to_string(access).unwrap_or_else(|_| "{}".into())
}

fn read_agent(r: &rusqlite::Row) -> rusqlite::Result<Agent> {
    let kind: String = r.get(2)?;
    let access: String = r.get(6)?;
    Ok(Agent {
        id: r.get(0)?,
        name: r.get(1)?,
        kind: Kind::parse(&kind).unwrap_or(Kind::Other),
        key_made: r.get(3)?,
        made: r.get(4)?,
        used: r.get(5)?,
        // A damaged access row allows nothing.
        access: serde_json::from_str(&access).unwrap_or_default(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::access::{Action, Column};

    fn columns() -> Vec<Column> {
        vec![Column {
            account: AccountId(1),
            calendar: true,
        }]
    }

    #[test]
    fn a_key_works_only_while_agents_may_connect_and_until_a_new_one() {
        let agents = Agents::in_memory().unwrap();
        let (agent, key) = agents
            .add("Claude Code", Kind::Claude, &Access::new(&columns()))
            .unwrap();
        assert_eq!(agents.verify(&key), None, "off by default");
        agents.set_allowed(true).unwrap();
        assert_eq!(agents.verify(&key), Some(agent.id));
        assert_eq!(agents.verify("hbk_wrong"), None);
        let (_, token) = agents.connect(agent.id);
        let new = agents.new_key(agent.id).unwrap();
        assert!(token.is_cancelled(), "a new key cuts the old connection");
        assert_eq!(agents.verify(&key), None);
        assert_eq!(agents.verify(&new), Some(agent.id));
        let (_, token) = agents.connect(agent.id);
        agents.remove(agent.id).unwrap();
        assert!(token.is_cancelled(), "a removal cuts it");
        assert_eq!(agents.verify(&new), None);
    }

    #[test]
    fn the_switch_cuts_every_agent_off() {
        let agents = Agents::in_memory().unwrap();
        agents.set_allowed(true).unwrap();
        let (agent, _) = agents
            .add("Codex", Kind::Codex, &Access::new(&columns()))
            .unwrap();
        let (_, token) = agents.connect(agent.id);
        assert!(agents.connected(agent.id));
        agents.set_allowed(false).unwrap();
        assert!(token.is_cancelled());
        assert!(!agents.connected(agent.id));
    }

    #[test]
    fn the_file_never_holds_the_key() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("agents.sqlite");
        let agents = Agents::open(&path).unwrap();
        let (_, key) = agents
            .add("Cursor", Kind::Other, &Access::new(&columns()))
            .unwrap();
        drop(agents);
        let bytes = std::fs::read(&path).unwrap();
        let random = key.strip_prefix(keys::PREFIX).unwrap().as_bytes();
        assert!(!bytes.windows(random.len()).any(|w| w == random));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&path).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
    }

    #[test]
    fn an_undo_runs_once_and_only_for_its_agent() {
        let agents = Agents::in_memory().unwrap();
        let access = Access::new(&columns());
        let (a, _) = agents.add("A", Kind::Other, &access).unwrap();
        let (b, _) = agents.add("B", Kind::Other, &access).unwrap();
        let line = agents
            .log(
                a.id,
                Entry {
                    icon: "archive",
                    text: "Archived 1 thread".into(),
                    accounts: "Gmail".into(),
                    undo: Some(serde_json::json!({"x": 1})),
                    open: None,
                },
            )
            .unwrap();
        assert!(agents.take_undo(line, Some(b.id)).is_err());
        assert_eq!(agents.take_undo(line, Some(a.id)).unwrap()["x"], 1);
        assert!(matches!(
            agents.take_undo(line, None),
            Err(Error::Rejected(_))
        ));
        agents.restore_undo(line);
        assert!(agents.take_undo(line, None).is_ok());
        assert!(!agents.activity(a.id, 10).unwrap()[0].undoable);
    }

    #[test]
    fn an_added_account_gets_later_and_a_removed_one_goes() {
        let agents = Agents::in_memory().unwrap();
        let mut access = Access::new(&columns());
        access.later.insert(Action::Read);
        let (agent, _) = agents.add("A", Kind::Other, &access).unwrap();
        agents
            .accounts_changed(&[AccountId(2)], &[AccountId(2)])
            .unwrap();
        let access = agents.agent(agent.id).unwrap().access;
        assert!(access.allows(AccountId(2), Action::Read));
        assert!(!access.allows(AccountId(1), Action::Read));
    }
}

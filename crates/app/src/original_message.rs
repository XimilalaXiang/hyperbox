//! `OriginalMessage` (QML): a message as its bytes are, for the View original window. The bytes
//! come from the server when the window opens (the store keeps only the parsed parts); they are
//! read on a worker thread. `SourceLines` shows the same message by its `key`.

mod info;

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
        include!("cxx-qt-lib/qurl.h");
        type QUrl = cxx_qt_lib::QUrl;
        include!("clipboard_file.h");
        fn hyperbox_app_copy_text(text: &QString);
    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        // loading, ready, offline, auth (the account needs a sign-in), gone or failed.
        #[qproperty(QString, state, READ, NOTIFY)]
        // What the store knows before the download, as JSON: `{ subject, from, email, date, size,
        // provider, address, account, file }`; `provider` is empty when nobody names it.
        #[qproperty(QString, head_json, READ, NOTIFY, cxx_name = "headJson")]
        // The parts, the checks and the path (`info::info`) as JSON; empty until ready.
        #[qproperty(QString, info_json, READ, NOTIFY, cxx_name = "infoJson")]
        // Names the message for `SourceLines`; 0 until ready.
        #[qproperty(i32, key, READ, NOTIFY)]
        type OriginalMessage = super::OriginalMessageRust;

        /// Reads the message from the server; again after a failure.
        #[qinvokable]
        fn open(self: Pin<&mut OriginalMessage>, message: f64);
        /// Puts the whole source on the clipboard, then `copied`.
        #[qinvokable]
        #[cxx_name = "copySource"]
        fn copy_source(self: &OriginalMessage);
        /// Writes the message to `file` as the server has it, then `saved` or `saveFailed`.
        #[qinvokable]
        fn save(self: &OriginalMessage, file: &QUrl);
        /// Writes the decoded bytes of a part to `file`, then `saved` or `saveFailed`.
        #[qinvokable]
        #[cxx_name = "savePart"]
        fn save_part(self: &OriginalMessage, part: i32, file: &QUrl);
        /// Reads what a part holds, then `inspected`.
        #[qinvokable]
        fn inspect(self: &OriginalMessage, part: i32);
        /// Writes a part to a private file for the previewer, then `prepared`.
        #[qinvokable]
        fn prepare(self: &OriginalMessage, part: i32);

        #[qsignal]
        fn copied(self: Pin<&mut OriginalMessage>);
        #[qsignal]
        fn saved(self: Pin<&mut OriginalMessage>, name: QString, file: QUrl);
        /// `error`: a sentence for people.
        #[qsignal]
        #[cxx_name = "saveFailed"]
        fn save_failed(self: Pin<&mut OriginalMessage>, error: QString);
        /// `info`: `{ sha256, kind, format, damaged }` as JSON.
        #[qsignal]
        fn inspected(self: Pin<&mut OriginalMessage>, part: i32, info: QString);
        /// `file` is empty when the part could not be written.
        #[qsignal]
        fn prepared(self: Pin<&mut OriginalMessage>, part: i32, file: QUrl);
    }

    impl cxx_qt::Threading for OriginalMessage {}
}

use std::path::PathBuf;
use std::pin::Pin;
use std::sync::{Arc, Mutex, PoisonError, Weak};

use cxx_qt::{CxxQtThread, CxxQtType, Threading};
use cxx_qt_lib::{QString, QUrl};
use hyperbox_core::contract::Error;
use hyperbox_core::contract::model::MessageId;
use hyperbox_mime::Original;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::service::service;
use crate::{attachment_files, attachment_kind, view};

#[derive(Default)]
pub struct OriginalMessageRust {
    state: QString,
    head_json: QString,
    info_json: QString,
    key: i32,
    original: Option<Arc<Original>>,
    /// A late answer for a message that is no longer asked for is dropped.
    asked: u64,
}

/// The messages that a window shows, for `SourceLines`: the window owns them.
static OPEN: Mutex<Open> = Mutex::new(Open {
    last: 0,
    messages: Vec::new(),
});

struct Open {
    last: i32,
    /// By the key it was given.
    messages: Vec<(i32, Weak<Original>)>,
}

fn share(original: &Arc<Original>) -> i32 {
    let mut open = OPEN.lock().unwrap_or_else(PoisonError::into_inner);
    open.messages.retain(|(_, o)| o.strong_count() > 0);
    open.last += 1;
    let key = open.last;
    open.messages.push((key, Arc::downgrade(original)));
    key
}

pub(crate) fn shared(key: i32) -> Option<Arc<Original>> {
    let open = OPEN.lock().unwrap_or_else(PoisonError::into_inner);
    (open.messages.iter())
        .find(|(k, _)| *k == key)
        .and_then(|(_, o)| o.upgrade())
}

impl qobject::OriginalMessage {
    fn open(mut self: Pin<&mut Self>, message: f64) {
        let asked = {
            let mut rust = self.as_mut().rust_mut();
            rust.asked += 1;
            rust.asked
        };
        self.as_mut().set_state("loading");
        let qt = self.qt_thread();
        let s = service();
        s.spawn(async move {
            let result = async {
                let (_, meta, _) = s
                    .read(move |store| store.message(MessageId(message as i64)))
                    .await?;
                let account = s
                    .account(meta.account)
                    .ok_or_else(|| Error::NotFound("the account".into()))?;
                let head = json!({
                    "subject": meta.subject,
                    "from": view::display_name(&meta.from),
                    "email": meta.from.email,
                    "date": meta.date,
                    "size": meta.size,
                    "provider": hyperbox_providers::of_account(&account).name,
                    "address": account.address,
                    "account": account.id.0,
                    "file": crate::composer::eml_name(&meta.subject),
                });
                tell(&qt, asked, move |mut this| {
                    this.as_mut().set_head_json(&head);
                });
                let raw = s.engine.raw_message(meta.account, &meta.remote_id).await?;
                let authserv = hyperbox_providers::by_id(account.profile).authserv_id;
                tokio::task::spawn_blocking(move || {
                    let original = Arc::new(Original::read(raw, authserv));
                    let info = info::info(&original, meta.date);
                    (original, info)
                })
                .await
                .map_err(|_| Error::Storage("Could not read the message.".into()))
            }
            .await;
            tell(&qt, asked, move |mut this| match result {
                Ok((original, info)) => {
                    this.as_mut().rust_mut().key = share(&original);
                    this.as_mut().rust_mut().original = Some(original);
                    this.as_mut().rust_mut().info_json = QString::from(&info.to_string());
                    this.as_mut().info_json_changed();
                    this.as_mut().key_changed();
                    this.set_state("ready");
                }
                Err(e) => {
                    log::warn!("the original of a message did not load: {e}");
                    this.set_state(match e {
                        Error::Offline(_) => "offline",
                        Error::Auth(_) => "auth",
                        Error::NotFound(_) => "gone",
                        _ => "failed",
                    });
                }
            });
        });
    }

    fn set_state(mut self: Pin<&mut Self>, state: &str) {
        let state = QString::from(state);
        if self.state != state {
            self.as_mut().rust_mut().state = state;
            self.state_changed();
        }
    }

    fn set_head_json(mut self: Pin<&mut Self>, head: &Value) {
        self.as_mut().rust_mut().head_json = QString::from(&head.to_string());
        self.head_json_changed();
    }

    /// Runs `work` on the message off the GUI thread, then `then` with its answer on it.
    fn work<T: Send + 'static>(
        &self,
        work: impl FnOnce(&Original) -> T + Send + 'static,
        then: impl FnOnce(Pin<&mut Self>, T) + Send + 'static,
    ) {
        let Some(original) = self.original.clone() else {
            return;
        };
        let qt = self.qt_thread();
        std::thread::spawn(move || {
            let answer = work(&original);
            let _ = qt.queue(move |this| then(this, answer));
        });
    }

    fn copy_source(&self) {
        self.work(
            |o| QString::from(&String::from_utf8_lossy(&o.raw).replace("\r\n", "\n")),
            |this, text| {
                qobject::hyperbox_app_copy_text(&text);
                this.copied();
            },
        );
    }

    fn save(&self, file: &QUrl) {
        self.write(file, |o| Some(o.raw.to_vec()));
    }

    fn save_part(&self, part: i32, file: &QUrl) {
        self.write(file, move |o| o.part_bytes(usize::try_from(part).ok()?));
    }

    fn write(
        &self,
        file: &QUrl,
        bytes: impl FnOnce(&Original) -> Option<Vec<u8>> + Send + 'static,
    ) {
        let url = file.clone();
        // Not a local file: an empty path, which fails to write.
        let path = PathBuf::from(
            file.to_local_file()
                .map(|p| p.to_string())
                .unwrap_or_default(),
        );
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        self.work(
            move |o| {
                let written = match bytes(o) {
                    Some(bytes) => std::fs::write(&path, bytes).map_err(|e| e.to_string()),
                    None => Err("the message has no such part".to_owned()),
                };
                match written {
                    Ok(()) => Ok(name),
                    Err(e) => Err(attachment_files::error_text(&Error::Storage(e), &name)),
                }
            },
            move |this, result| match result {
                Ok(name) => this.saved(QString::from(&name), url),
                Err(e) => this.save_failed(QString::from(&e)),
            },
        );
    }

    fn inspect(&self, part: i32) {
        self.work(
            move |o| {
                let at = usize::try_from(part).ok()?;
                let bytes = o.part_bytes(at)?;
                let p = &o.parts[at];
                let info = attachment_kind::inspect(&p.name, &p.mime, &bytes);
                let mut json = serde_json::to_value(info).ok()?;
                json["sha256"] = json!(format!("{:x}", Sha256::digest(&bytes)));
                Some(json.to_string())
            },
            move |this, info| this.inspected(part, QString::from(&info.unwrap_or_default())),
        );
    }

    fn prepare(&self, part: i32) {
        self.work(
            move |o| {
                let at = usize::try_from(part).ok()?;
                let name = match o.parts.get(at)?.name.as_str() {
                    "" => "part",
                    name => name,
                };
                crate::composer::private_file(name, &o.part_bytes(at)?)
                    .inspect_err(|e| log::warn!("a part was not written for the previewer: {e}"))
                    .ok()
            },
            move |this, path| {
                let url = path
                    .map(|p| QUrl::from_local_file(&QString::from(&*p.to_string_lossy())))
                    .unwrap_or_default();
                this.prepared(part, url);
            },
        );
    }
}

/// Runs `then` on the GUI thread, unless another message was asked for since.
fn tell(
    qt: &CxxQtThread<qobject::OriginalMessage>,
    asked: u64,
    then: impl FnOnce(Pin<&mut qobject::OriginalMessage>) + Send + 'static,
) {
    let _ = qt.queue(move |this| {
        if this.asked == asked {
            then(this);
        }
    });
}

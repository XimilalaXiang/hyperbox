//! `AttachmentFiles` (QML): fetch, preview, open and save a Message's attachments.
//! The files come from the engine's attachment cache in the profile
//! (`Engine::attachment_file`: downloaded with progress when they are not there, kept after a
//! restart): the tiles' thumbnails and the previewer read that file, Open in app hands its URL to
//! the desktop, and Save copies it where the user chose. Thumbnails are made here, off the GUI
//! thread, and kept in the same cache.

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
        include!("cxx-qt-lib/qurl.h");
        type QUrl = cxx_qt_lib::QUrl;
        include!("clipboard_file.h");
        fn hyperbox_app_copy_file(path: &QString, image: bool);
        include!("attachment_cache.h");
        fn hyperbox_app_thumbnail(path: &QString, pdf: bool) -> Vec<u8>;
        fn hyperbox_app_pdf_text(path: &QString, max_chars: usize) -> String;
        fn hyperbox_app_download_dir() -> QString;
        fn hyperbox_app_watch_input();
        fn hyperbox_app_quiet_ms() -> u64;
    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        type AttachmentFiles = super::AttachmentFilesRust;

        /// Fetches the file into the private folder (once per run), then `fetched` gives its URL
        /// and what it holds (`attachment_kind::Info` as JSON).
        #[qinvokable]
        fn fetch(
            self: &AttachmentFiles,
            message: f64,
            part: &QString,
            name: &QString,
            mime: &QString,
        );
        /// Encodes a local draft-copy path for the viewer and desktop portal.
        #[qinvokable]
        #[cxx_name = "localUrl"]
        fn local_url(self: &AttachmentFiles, path: &QString) -> QUrl;
        /// Inspect a draft copy with the same classifier as a fetched message file.
        #[qinvokable]
        #[cxx_name = "inspectLocal"]
        fn inspect_local(self: &AttachmentFiles, file: &QUrl, name: &QString, mime: &QString);
        /// The inspection result for this local URL, or empty if reading failed.
        #[qsignal]
        #[cxx_name = "localInspected"]
        fn local_inspected(self: Pin<&mut AttachmentFiles>, file: QUrl, info: QString);
        #[qinvokable]
        #[cxx_name = "saveLocalFiles"]
        fn save_local_files(self: &AttachmentFiles, list: &QString, folder: &QUrl);
        /// Stops this object's downloads of the file (the previewer closed). A download that
        /// someone else waits for goes on.
        #[qinvokable]
        fn cancel(self: &AttachmentFiles, message: f64, part: &QString);
        /// For each file of a Message (`files`: JSON `[{part, name, mime_type}]`) that is on this
        /// computer, `cached` gives its URL and its thumbnail, with no download. A file the
        /// background downloads later sends `cached` then.
        #[qinvokable]
        fn lookup(self: &AttachmentFiles, message: f64, files: &QString);
        /// Fetches the file, then `opened` gives its URL for the desktop.
        #[qinvokable]
        fn open(self: &AttachmentFiles, message: f64, part: &QString, name: &QString);
        /// Writes the file to `file` (a local file URL), from the private copy when there is
        /// one, then `saved`.
        #[qinvokable]
        fn save(self: &AttachmentFiles, message: f64, part: &QString, name: &QString, file: &QUrl);
        /// Copies a file that is already here (a file of an attached message) to `file`, then
        /// `saved` with message -1 and the name as `part`.
        #[qinvokable]
        #[cxx_name = "saveLocal"]
        fn save_local(self: &AttachmentFiles, from: &QUrl, name: &QString, file: &QUrl);
        /// Saves several files of one Message into `folder`, each with its name (" (1)" when the
        /// name is taken), then `savedAll`. A file that cannot be fetched now (offline) is
        /// counted as missing; the others are still saved.
        #[qinvokable]
        #[cxx_name = "saveAll"]
        fn save_all(self: &AttachmentFiles, message: f64, files: &QString, folder: &QUrl);
        /// Hands a file that is here to the desktop through the portal: its default app
        /// (read-only), or with `ask` the desktop's app chooser ("Open with"). `launchFailed`
        /// when there is no portal: the caller opens the URL itself.
        #[qinvokable]
        fn launch(self: &AttachmentFiles, file: &QUrl, ask: bool);
        /// Puts a file that is here on the clipboard: for file managers, and for an image the
        /// image itself (decoded off the GUI thread).
        #[qinvokable]
        #[cxx_name = "copyFile"]
        fn copy_file(self: &AttachmentFiles, file: &QUrl, image: bool);
        /// Shows a saved file in the file manager, selected ("Show in folder").
        #[qinvokable]
        #[cxx_name = "showInFolder"]
        fn show_in_folder(self: &AttachmentFiles, file: &QUrl);
        /// Reads an attached message (a fetched `.eml`) off the GUI thread: its headers, its text
        /// and its own files, which it writes next to it; then `mailRead` (P6, first level).
        #[qinvokable]
        #[cxx_name = "readMail"]
        fn read_mail(self: &AttachmentFiles, file: &QUrl);
        /// Reads a fetched text file off the GUI thread, then `textRead`.
        #[qinvokable]
        #[cxx_name = "readText"]
        fn read_text(self: &AttachmentFiles, file: &QUrl);
        /// The kind the name and MIME type declare (`attachment_kind::Kind`, camelCase).
        #[qinvokable]
        fn kind(self: &AttachmentFiles, name: &QString, mime: &QString) -> QString;
        /// Whether the desktop could run the file as a program: Hyperbox does not open those.
        #[qinvokable]
        #[cxx_name = "runsCode"]
        fn runs_code(self: &AttachmentFiles, name: &QString) -> bool;
        /// The name from mail made safe as a file name (the save dialog's suggestion).
        #[qinvokable]
        #[cxx_name = "safeName"]
        fn safe_name(self: &AttachmentFiles, name: &QString) -> QString;

        #[qsignal]
        fn fetched(
            self: Pin<&mut AttachmentFiles>,
            message: f64,
            part: QString,
            file: QUrl,
            info: QString,
        );
        /// Bytes received so far of `total` (0 when unknown), for "1.2 MB of 4.0 MB".
        #[qsignal]
        fn progress(
            self: Pin<&mut AttachmentFiles>,
            message: f64,
            part: QString,
            received: f64,
            total: f64,
        );
        /// The file is on this computer; `thumbnail` is empty when it has none.
        #[qsignal]
        fn cached(
            self: Pin<&mut AttachmentFiles>,
            message: f64,
            part: QString,
            file: QUrl,
            thumbnail: QUrl,
        );
        #[qsignal]
        fn opened(self: Pin<&mut AttachmentFiles>, message: f64, part: QString, file: QUrl);
        #[qsignal]
        fn saved(self: Pin<&mut AttachmentFiles>, message: f64, part: QString, file: QUrl);
        #[qsignal]
        #[cxx_name = "savedAll"]
        fn saved_all(
            self: Pin<&mut AttachmentFiles>,
            message: f64,
            count: i32,
            missing: i32,
            folder: QUrl,
        );
        /// The portal could not take `file` (`folder`: for Show in folder).
        #[qsignal]
        #[cxx_name = "launchFailed"]
        fn launch_failed(self: Pin<&mut AttachmentFiles>, file: QUrl, folder: bool);
        /// `mail`: `MailView` as JSON, or empty when the file is not a message.
        #[qsignal]
        #[cxx_name = "mailRead"]
        fn mail_read(self: Pin<&mut AttachmentFiles>, file: QUrl, mail: QString);
        /// `text`: at most 1 MB of it; `cut` when the file is longer.
        #[qsignal]
        #[cxx_name = "textRead"]
        fn text_read(self: Pin<&mut AttachmentFiles>, file: QUrl, text: QString, cut: bool);
        /// `reason`: offline, busy (`retry_at`: seconds since the epoch, 0 when unknown), gone,
        /// auth, write (a save that could not write) or failed. `error`: a sentence for people.
        #[qsignal]
        fn failed(
            self: Pin<&mut AttachmentFiles>,
            message: f64,
            part: QString,
            reason: QString,
            error: QString,
            retry_at: f64,
        );
    }

    impl cxx_qt::Threading for AttachmentFiles {}
}

use std::collections::{HashMap, HashSet};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use cxx_qt::{CxxQtThread, Threading};
use cxx_qt_lib::{QString, QUrl};
use hyperbox_core::contract::Error;
use hyperbox_core::contract::model::MessageId;
use hyperbox_core::contract::source::Priority;
pub use hyperbox_sync::{private_dir, safe_name};
use tokio::task::AbortHandle;

use crate::attachment_kind::{self, Kind};
use crate::service::service;

/// Progress reaches QML at most this often.
const PROGRESS_EVERY: Duration = Duration::from_millis(100);

type DownloadTasks = HashMap<(i64, String), Vec<AbortHandle>>;

#[derive(Default)]
pub struct AttachmentFilesRust {
    /// This object's downloads, by file: cancelled when the previewer closes.
    tasks: Arc<Mutex<DownloadTasks>>,
    /// Messages whose tiles want to hear when the background caches one of their files.
    watched: Arc<Mutex<HashSet<i64>>>,
    listening: AtomicBool,
}

/// What happens after the file is in the private folder.
enum Then {
    /// `fetched`, with what the file holds (the MIME type helps).
    Fetched(String),
    Open,
    /// A copy to the file the user chose.
    Save(PathBuf),
}

/// A finished fetch, for the GUI thread.
enum Done {
    Fetched(PathBuf, String),
    Opened(PathBuf),
    Saved(PathBuf),
}

impl qobject::AttachmentFiles {
    fn fetch(&self, message: f64, part: &QString, name: &QString, mime: &QString) {
        self.run(message, part, name, Then::Fetched(mime.to_string()));
    }

    fn open(&self, message: f64, part: &QString, name: &QString) {
        self.run(message, part, name, Then::Open);
    }

    fn save(&self, message: f64, part: &QString, name: &QString, file: &QUrl) {
        // Not a local file: an empty path, which fails to write.
        let target = PathBuf::from(
            file.to_local_file()
                .map(|p| p.to_string())
                .unwrap_or_default(),
        );
        self.run(message, part, name, Then::Save(target));
    }

    fn local_url(&self, path: &QString) -> QUrl {
        if Path::new(&path.to_string()).is_absolute() {
            QUrl::from_local_file(path)
        } else {
            QUrl::default()
        }
    }

    fn inspect_local(&self, file: &QUrl, name: &QString, mime: &QString) {
        let (url, name, mime) = (file.clone(), name.to_string(), mime.to_string());
        let path = file.to_local_file().map(|p| PathBuf::from(p.to_string()));
        let qt = self.qt_thread();
        std::thread::spawn(move || {
            let info = path
                .and_then(|path| inspect(&path, &name, &mime).ok())
                .unwrap_or_default();
            let _ = qt.queue(move |mut files| {
                files
                    .as_mut()
                    .local_inspected(url, QString::from(info.as_str()))
            });
        });
    }

    fn save_local_files(&self, list: &QString, folder: &QUrl) {
        #[derive(serde::Deserialize)]
        struct LocalFile {
            local_path: PathBuf,
            name: String,
        }
        let list = serde_json::from_str::<Vec<LocalFile>>(&list.to_string());
        let dir = folder.to_local_file().map(|f| PathBuf::from(f.to_string()));
        let url = folder.clone();
        let qt = self.qt_thread();
        std::thread::spawn(move || {
            let result = (|| -> std::io::Result<i32> {
                let mut count = 0;
                let dir = dir.ok_or(std::io::ErrorKind::InvalidInput)?;
                for item in list? {
                    save_in_folder(&item.local_path, &dir, &item.name)?;
                    count += 1;
                }
                Ok(count)
            })();
            let _ = qt.queue(move |mut files| match result {
                Ok(count) => files.as_mut().saved_all(-1.0, count, 0, url),
                Err(e) => files.as_mut().failed(
                    -1.0,
                    QString::default(),
                    QString::from("write"),
                    QString::from(e.to_string().as_str()),
                    0.0,
                ),
            });
        });
    }

    fn save_local(&self, from: &QUrl, name: &QString, file: &QUrl) {
        let local =
            |u: &QUrl| PathBuf::from(u.to_local_file().map(|p| p.to_string()).unwrap_or_default());
        let (from, to, url, name) = (local(from), local(file), file.clone(), name.to_string());
        let qt = self.qt_thread();
        std::thread::spawn(move || {
            let result = std::fs::copy(&from, &to);
            let _ = qt.queue(move |mut files| match result {
                Ok(_) => files
                    .as_mut()
                    .saved(-1.0, QString::from(name.as_str()), url),
                Err(e) => files.as_mut().failed(
                    -1.0,
                    QString::from(name.as_str()),
                    QString::from("write"),
                    QString::from(error_text(&Error::Storage(e.to_string()), &name).as_str()),
                    0.0,
                ),
            });
        });
    }

    fn save_all(&self, message: f64, files: &QString, folder: &QUrl) {
        #[derive(serde::Deserialize)]
        struct File {
            part: String,
            name: String,
        }
        let files: Vec<File> = serde_json::from_str(&files.to_string()).unwrap_or_default();
        let dir = PathBuf::from(
            folder
                .to_local_file()
                .map(|p| p.to_string())
                .unwrap_or_default(),
        );
        let url = folder.clone();
        let qt = self.qt_thread();
        let id = MessageId(message as i64);
        service().spawn(async move {
            let (mut count, mut missing, mut error) = (0, 0, None);
            for f in files {
                match fetch(id, &f.part, |_, _| {}).await {
                    Ok(path) => {
                        let (dir, name) = (dir.clone(), f.name.clone());
                        let copied =
                            tokio::task::spawn_blocking(move || save_in_folder(&path, &dir, &name))
                                .await;
                        match copied {
                            Ok(Ok(_)) => count += 1,
                            Ok(Err(e)) => {
                                error = Some((f.name, Error::Storage(e.to_string())));
                                break;
                            }
                            Err(_) => missing += 1,
                        }
                    }
                    Err(_) => missing += 1,
                }
            }
            let _ = qt.queue(move |mut files| match error {
                Some((name, e)) => files.as_mut().failed(
                    message,
                    QString::default(),
                    QString::from("write"),
                    QString::from(error_text(&e, &name).as_str()),
                    0.0,
                ),
                None => files.as_mut().saved_all(message, count, missing, url),
            });
        });
    }

    fn launch(&self, file: &QUrl, ask: bool) {
        self.portal(file, false, move |path| async move {
            hyperbox_desktop::open::open_file(&path, ask).await
        });
    }

    fn copy_file(&self, file: &QUrl, image: bool) {
        if let Some(path) = file.to_local_file() {
            qobject::hyperbox_app_copy_file(&path, image);
        }
    }

    fn show_in_folder(&self, file: &QUrl) {
        self.portal(file, true, |path| async move {
            hyperbox_desktop::open::show_in_folder(&path).await
        });
    }

    /// Runs a portal call for a local file; `launchFailed` when it fails. A choice the person
    /// cancels in the chooser is not a failure.
    fn portal<F, Fut>(&self, file: &QUrl, folder: bool, call: F)
    where
        F: FnOnce(PathBuf) -> Fut + Send + 'static,
        Fut: std::future::Future<Output = Result<(), String>> + Send,
    {
        let qt = self.qt_thread();
        let url = file.clone();
        let path = PathBuf::from(
            file.to_local_file()
                .map(|p| p.to_string())
                .unwrap_or_default(),
        );
        service().spawn(async move {
            match call(path).await {
                Ok(()) => {}
                Err(e) => {
                    log::warn!("the desktop portal did not open the file: {e}");
                    let _ = qt.queue(move |mut files| files.as_mut().launch_failed(url, folder));
                }
            }
        });
    }

    fn read_mail(&self, file: &QUrl) {
        let qt = self.qt_thread();
        let url = file.clone();
        let path = PathBuf::from(
            file.to_local_file()
                .map(|p| p.to_string())
                .unwrap_or_default(),
        );
        std::thread::spawn(move || {
            let mail = std::fs::read(&path)
                .ok()
                .and_then(|raw| mail_view(&path, &raw))
                .and_then(|view| serde_json::to_string(&view).ok())
                .unwrap_or_default();
            let _ = qt.queue(move |mut files| {
                files.as_mut().mail_read(url, QString::from(mail.as_str()))
            });
        });
    }

    fn read_text(&self, file: &QUrl) {
        let qt = self.qt_thread();
        let url = file.clone();
        let path = file
            .to_local_file()
            .map(|p| p.to_string())
            .unwrap_or_default();
        std::thread::spawn(move || {
            let (text, cut) = std::fs::File::open(&path)
                .and_then(|file| {
                    let mut bytes = Vec::new();
                    file.take(attachment_kind::TEXT_LIMIT as u64 + 1)
                        .read_to_end(&mut bytes)?;
                    Ok(attachment_kind::text(&bytes))
                })
                .unwrap_or_default();
            let _ = qt.queue(move |mut files| {
                files
                    .as_mut()
                    .text_read(url, QString::from(text.as_str()), cut)
            });
        });
    }

    fn kind(&self, name: &QString, mime: &QString) -> QString {
        let kind = attachment_kind::declared(&name.to_string(), &mime.to_string());
        let json = serde_json::to_string(&kind).unwrap_or_default();
        QString::from(json.trim_matches('"'))
    }

    fn runs_code(&self, name: &QString) -> bool {
        runs_code(&name.to_string())
    }

    fn safe_name(&self, name: &QString) -> QString {
        QString::from(safe_name(&name.to_string()).as_str())
    }

    fn cancel(&self, message: f64, part: &QString) {
        let key = (message as i64, part.to_string());
        let tasks = self
            .tasks
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&key);
        for task in tasks.into_iter().flatten() {
            task.abort();
        }
    }

    fn lookup(&self, message: f64, files: &QString) {
        #[derive(serde::Deserialize)]
        struct File {
            part: String,
            name: String,
            #[serde(default)]
            mime_type: String,
        }
        let files: Vec<File> = serde_json::from_str(&files.to_string()).unwrap_or_default();
        self.watched
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(message as i64);
        self.listen();
        let qt = self.qt_thread();
        service().spawn(async move {
            for f in files {
                announce(&qt, message, &f.part, &f.name, &f.mime_type).await;
            }
        });
    }

    /// Hears the background cache a file of a watched Message, and tells its tile.
    fn listen(&self) {
        if self.listening.swap(true, Ordering::Relaxed) {
            return;
        }
        let qt = self.qt_thread();
        let watched = Arc::clone(&self.watched);
        let s = service();
        let mut events = s.engine.events();
        s.spawn(async move {
            loop {
                let (message, part) = match events.recv().await {
                    Ok(hyperbox_sync::Event::AttachmentCached { message, part }) => (message, part),
                    Ok(_) | Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(_) => return,
                };
                if !watched
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .contains(&message.0)
                {
                    continue;
                }
                let found = service()
                    .engine
                    .read(move |s| s.message(message).map(|(_, meta, _)| meta))
                    .await;
                let Some(info) = found
                    .ok()
                    .and_then(|m| m.attachments.into_iter().find(|a| a.part == part))
                else {
                    continue;
                };
                // The object is gone: stop listening.
                if !announce(&qt, message.0 as f64, &part, &info.name, &info.mime_type).await {
                    return;
                }
            }
        });
    }

    fn run(&self, message: f64, part: &QString, name: &QString, then: Then) {
        let qt = self.qt_thread();
        let s = service();
        let id = MessageId(message as i64);
        let part = part.to_string();
        let name = name.to_string();
        let key = (id.0, part.clone());
        let handle = s.spawn(async move {
            let told = Mutex::new(Instant::now() - PROGRESS_EVERY);
            let progress = {
                let (qt, part) = (qt.clone(), part.clone());
                move |got: u64, of: u64| {
                    let mut last = told.lock().unwrap_or_else(PoisonError::into_inner);
                    if got < of && last.elapsed() < PROGRESS_EVERY {
                        return;
                    }
                    *last = Instant::now();
                    let part = part.clone();
                    let _ = qt.queue(move |mut files| {
                        files.as_mut().progress(
                            message,
                            QString::from(part.as_str()),
                            got as f64,
                            of as f64,
                        )
                    });
                }
            };
            let result = match fetch(id, &part, progress).await {
                Ok(path) => {
                    let (name, file) = (name.clone(), path.clone());
                    let done = tokio::task::spawn_blocking(move || finish(&file, &name, then))
                        .await
                        .unwrap_or_else(|_| Err(Error::Storage("the copy stopped".into())));
                    // Its thumbnail, for the tile after a restart.
                    if done.is_ok() {
                        thumbnail(id, &part, &path).await;
                    }
                    done
                }
                Err(e) => Err(e),
            };
            let _ = qt.queue(move |mut files| {
                let part = QString::from(part.as_str());
                let url =
                    |p: &Path| QUrl::from_local_file(&QString::from(p.to_string_lossy().as_ref()));
                match result {
                    Ok(Done::Fetched(path, info)) => files.as_mut().fetched(
                        message,
                        part,
                        url(&path),
                        QString::from(info.as_str()),
                    ),
                    Ok(Done::Opened(path)) => files.as_mut().opened(message, part, url(&path)),
                    Ok(Done::Saved(path)) => files.as_mut().saved(message, part, url(&path)),
                    Err(e) => {
                        let (reason, retry_at) = reason(&e);
                        files.as_mut().failed(
                            message,
                            part,
                            QString::from(reason),
                            QString::from(error_text(&e, &name).as_str()),
                            retry_at,
                        )
                    }
                }
            });
        });
        let mut tasks = self.tasks.lock().unwrap_or_else(PoisonError::into_inner);
        let list = tasks.entry(key).or_default();
        list.retain(|t| !t.is_finished());
        list.push(handle);
    }
}

/// The file on this computer: from the attachment cache, else downloaded into it.
async fn fetch(
    message: MessageId,
    part: &str,
    progress: impl Fn(u64, u64) + Send + Sync,
) -> hyperbox_core::contract::Result<PathBuf> {
    service()
        .engine
        .attachment_file(message, part, Priority::Now, progress)
        .await
}

/// The cached thumbnail of an image or a PDF, made from its file when there is none yet.
async fn thumbnail(message: MessageId, part: &str, file: &Path) -> Option<PathBuf> {
    let engine = &service().engine;
    if let Ok(Some(thumb)) = engine.thumbnail(message, part).await {
        return Some(thumb);
    }
    let path = file.to_owned();
    let png = tokio::task::spawn_blocking(move || {
        let name = path.file_name()?.to_string_lossy().into_owned();
        let pdf = match attachment_kind::declared(&name, "") {
            Kind::Pdf => true,
            Kind::Image => false,
            _ => return None,
        };
        let bytes =
            qobject::hyperbox_app_thumbnail(&QString::from(path.to_string_lossy().as_ref()), pdf);
        (!bytes.is_empty()).then_some(bytes)
    })
    .await
    .ok()
    .flatten()?;
    engine.add_thumbnail(message, part, png).await.ok()
}

/// Sends `cached` for a file that is on this computer, with its thumbnail. False when the
/// QML object is gone.
async fn announce(
    qt: &CxxQtThread<qobject::AttachmentFiles>,
    message: f64,
    part: &str,
    name: &str,
    mime: &str,
) -> bool {
    let id = MessageId(message as i64);
    let Ok(Some(file)) = service().engine.cached_attachment(id, part).await else {
        return true;
    };
    let thumb = match attachment_kind::declared(name, mime) {
        Kind::Image | Kind::Pdf => thumbnail(id, part, &file).await,
        _ => None,
    };
    let part = part.to_owned();
    qt.queue(move |mut files| {
        let url = |p: &Path| QUrl::from_local_file(&QString::from(p.to_string_lossy().as_ref()));
        files.as_mut().cached(
            message,
            QString::from(part.as_str()),
            url(&file),
            thumb.as_deref().map(url).unwrap_or_default(),
        )
    })
    .is_ok()
}

/// Text inspection reads its NUL-check prefix. JPEG dimensions can follow variable-length segments.
fn inspect(path: &Path, name: &str, mime: &str) -> std::io::Result<String> {
    let file = std::fs::File::open(path)?;
    let mut bytes = Vec::new();
    let limit = if attachment_kind::declared(name, mime) == Kind::Image {
        u64::MAX
    } else {
        8192
    };
    file.take(limit).read_to_end(&mut bytes)?;
    Ok(serde_json::to_string(&attachment_kind::inspect(
        name, mime, &bytes,
    ))?)
}

/// After the fetch, off the GUI thread: reads what the file holds, or copies it.
fn finish(path: &Path, name: &str, then: Then) -> hyperbox_core::contract::Result<Done> {
    let storage = |e: std::io::Error| Error::Storage(e.to_string());
    match then {
        Then::Fetched(mime) => Ok(Done::Fetched(
            path.to_owned(),
            inspect(path, name, &mime).map_err(storage)?,
        )),
        Then::Open => Ok(Done::Opened(path.to_owned())),
        Then::Save(target) => {
            std::fs::copy(path, &target).map_err(storage)?;
            Ok(Done::Saved(target))
        }
    }
}

/// An attached message as the previewer shows it (P6): read-only, its own files written next to
/// it so they preview in the same overlay.
#[derive(serde::Serialize)]
struct MailView {
    from: String,
    to: String,
    date: i64,
    subject: String,
    text: String,
    files: Vec<MailFile>,
}

#[derive(serde::Serialize)]
struct MailFile {
    name: String,
    size: u64,
    mime_type: String,
    /// The local copy (a path).
    path: String,
    info: attachment_kind::Info,
}

fn mail_view(path: &Path, raw: &[u8]) -> Option<MailView> {
    use hyperbox_core::contract::model::{AccountId, Address};
    let (meta, _) = hyperbox_mime::parse(raw, AccountId(0), "", None).ok()?;
    let draft = hyperbox_mime::parse_draft(raw).ok()?;
    let show = |a: &Address| match &a.name {
        Some(name) if !name.is_empty() => format!("{name} <{}>", a.email),
        _ => a.email.clone(),
    };
    // Its files go to this run's folder, never into the cache.
    let folder = path.parent()?.file_name()?.to_string_lossy().into_owned();
    let inner = open_dir(&format!("mail-{folder}")).ok()?;
    let files = draft
        .attachments
        .iter()
        // Inline images belong to the body, not the files row.
        .filter(|a| a.content_id.is_none())
        .enumerate()
        .filter_map(|(n, a)| {
            let at = private_dir(&inner, &n.to_string()).ok()?;
            let file = at.join(safe_name(&a.name));
            let mut out = hyperbox_core::private_fs::file_options()
                .write(true)
                .create(true)
                .truncate(true)
                .open(&file)
                .ok()?;
            out.write_all(&a.data).ok()?;
            Some(MailFile {
                name: a.name.clone(),
                size: a.data.len() as u64,
                mime_type: a.mime_type.clone(),
                path: file.to_string_lossy().into_owned(),
                info: attachment_kind::inspect(&a.name, &a.mime_type, &a.data),
            })
        })
        .collect();
    Some(MailView {
        from: show(&meta.from),
        to: meta.to.iter().map(show).collect::<Vec<_>>().join(", "),
        date: meta.date,
        subject: meta.subject,
        text: draft.text,
        files,
    })
}

/// The text of a PDF file, at most about `max_chars` characters; empty for a scan or a locked
/// file. Blocking.
pub(crate) fn pdf_text(path: &Path, max_chars: usize) -> String {
    qobject::hyperbox_app_pdf_text(&QString::from(path.to_string_lossy().as_ref()), max_chars)
}

/// The person's Downloads folder, if the system has one.
pub(crate) fn download_dir() -> Option<PathBuf> {
    let dir = qobject::hyperbox_app_download_dir().to_string();
    (!dir.is_empty()).then(|| PathBuf::from(dir))
}

/// Save all never overwrites a file, including during concurrent saves of duplicate names.
/// Returns the path it wrote.
pub(crate) fn save_in_folder(source: &Path, dir: &Path, name: &str) -> std::io::Result<PathBuf> {
    let mut source = std::fs::File::open(source)?;
    loop {
        let target = free_name(dir, name);
        let output = hyperbox_core::private_fs::file_options()
            .write(true)
            .create_new(true)
            .open(&target);
        match output {
            Ok(mut output) => {
                if let Err(error) = std::io::copy(&mut source, &mut output) {
                    // Only the incomplete new file from this attempt needs cleanup.
                    let _ = std::fs::remove_file(target);
                    return Err(error);
                }
                return Ok(target);
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
}

/// `name` in `dir`, made safe, with " (1)", " (2)"… before the extension when it is taken.
fn free_name(dir: &Path, name: &str) -> PathBuf {
    let name = safe_name(name);
    let (stem, ext) = match name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() => (stem.to_owned(), format!(".{ext}")),
        _ => (name.clone(), String::new()),
    };
    let mut path = dir.join(&name);
    let mut n = 1;
    while path.symlink_metadata().is_ok() {
        path = dir.join(format!("{stem} ({n}){ext}"));
        n += 1;
    }
    path
}

/// The folder for this run's files of attached messages: `opened` in the profile's home folder
/// (owner-only), cleared at each start.
pub(crate) fn open_root() -> PathBuf {
    hyperbox_core::profile::home().join("opened")
}

/// A new owner-only folder `sub` in [`open_root`]. It makes the profile's home folder when it is
/// missing: only the mail store makes it, and a demo run, a test or a capture has no store there.
pub(crate) fn open_dir(sub: &str) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(hyperbox_core::profile::home())?;
    private_dir(&open_root(), sub)
}

/// Removes the files an earlier run wrote there: the app calls it once at start. Only a real,
/// owner-only folder is removed (never through a link).
pub fn clear_opened_files() {
    clear_dir(&open_root());
}

fn clear_dir(root: &Path) {
    let Ok(meta) = std::fs::symlink_metadata(root) else {
        return;
    };
    if meta.is_dir()
        && hyperbox_core::private_fs::owner_only(&meta)
        && let Err(e) = std::fs::remove_dir_all(root)
    {
        log::warn!("the opened attachments were not cleared: {e}");
    }
}

/// File types that the desktop runs as programs (or installs) when it opens them.
const PROGRAMS: [&str; 29] = [
    "desktop",
    "sh",
    "bash",
    "zsh",
    "fish",
    "csh",
    "ksh",
    "py",
    "pl",
    "rb",
    "php",
    "lua",
    "js",
    "jar",
    "jnlp",
    "exe",
    "msi",
    "bat",
    "cmd",
    "com",
    "scr",
    "ps1",
    "vbs",
    "appimage",
    "run",
    "bin",
    "deb",
    "rpm",
    "flatpakref",
];

/// Whether a file with this name would run code when the desktop opens it. Trailing dots and
/// spaces do not hide the type ("setup.exe. " is still a program).
pub fn runs_code(name: &str) -> bool {
    let name = safe_name(name).to_ascii_lowercase();
    let name = name.trim_end_matches(|c: char| c == '.' || c.is_whitespace());
    name.rsplit_once('.')
        .is_some_and(|(_, ext)| PROGRAMS.contains(&ext))
}

/// Why a fetch failed, for the previewer's states (S3–S6), and when a busy server takes it again.
fn reason(e: &Error) -> (&'static str, f64) {
    match e {
        Error::Offline(_) => ("offline", 0.0),
        Error::Server {
            retry_after: Some(s),
            ..
        } => {
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_secs());
            ("busy", (now + s) as f64)
        }
        Error::NotFound(_) => ("gone", 0.0),
        Error::Auth(_) => ("auth", 0.0),
        Error::Storage(_) => ("write", 0.0),
        _ => ("failed", 0.0),
    }
}

/// A sentence for people about a failed fetch or save (attachments.md, the save error toast).
pub(crate) fn error_text(e: &Error, name: &str) -> String {
    match e {
        Error::Offline(_) => "You are offline. Try again when you are connected.".into(),
        Error::Auth(_) => "Sign in again to get this file.".into(),
        Error::NotFound(_) => "The file is no longer on the server.".into(),
        Error::Storage(why) => {
            let why = why.to_ascii_lowercase();
            let name = safe_name(name);
            if why.contains("read-only") || why.contains("permission denied") {
                format!("Could not save {name}: the folder is read-only.")
            } else if why.contains("no space") || why.contains("quota") {
                format!("Could not save {name}: the disk is full.")
            } else {
                format!("Could not save {name}.")
            }
        }
        _ => "Hyperbox could not get the file.".into(),
    }
}

/// Starts recording the person's input (the background download pauses after it). Call on the
/// GUI thread once the QGuiApplication exists.
pub fn watch_input() {
    qobject::hyperbox_app_watch_input();
}

/// The time since the person's last input.
pub fn quiet_for() -> Duration {
    Duration::from_millis(qobject::hyperbox_app_quiet_ms())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn save_all_never_overwrites_a_file() {
        let tmp = std::env::temp_dir().join(format!("hyperbox-free-name-{}", std::process::id()));
        std::fs::create_dir_all(&tmp).unwrap();
        assert_eq!(free_name(&tmp, "a.pdf"), tmp.join("a.pdf"));
        std::fs::write(tmp.join("a.pdf"), b"x").unwrap();
        assert_eq!(free_name(&tmp, "a.pdf"), tmp.join("a (1).pdf"));
        std::fs::write(tmp.join("a (1).pdf"), b"x").unwrap();
        assert_eq!(free_name(&tmp, "a.pdf"), tmp.join("a (2).pdf"));
        std::fs::write(tmp.join("README"), b"x").unwrap();
        assert_eq!(free_name(&tmp, "README"), tmp.join("README (1)"));
        assert_eq!(free_name(&tmp, "../x.txt"), tmp.join("x.txt"));
        std::fs::remove_dir_all(&tmp).unwrap();
    }

    #[test]
    fn reads_the_text_of_a_pdf_and_nothing_from_a_broken_one() {
        let lease = Path::new(env!("CARGO_MANIFEST_DIR")).join("../demo/files/lease-2027.pdf");
        let text = pdf_text(&lease, 100_000);
        assert!(text.contains("Lease renewal 2027"), "{text}");
        assert!(text.contains("1,450 EUR per month"), "{text}");

        let tmp =
            std::env::temp_dir().join(format!("hyperbox-pdf-text-{}.pdf", std::process::id()));
        std::fs::write(&tmp, b"%PDF-1.7 not a document").unwrap();
        assert_eq!(pdf_text(&tmp, 100_000), "");
        std::fs::remove_file(&tmp).unwrap();
    }

    #[test]
    fn names_from_mail_stay_in_their_folder() {
        assert_eq!(safe_name("itinerary.pdf"), "itinerary.pdf");
        assert_eq!(safe_name("../../.bashrc"), "bashrc");
        assert_eq!(safe_name("C:\\Users\\x\\report.docx"), "report.docx");
        assert_eq!(safe_name("a\u{0}b\nc.txt"), "abc.txt");
        assert_eq!(safe_name(".hidden"), "hidden");
        assert_eq!(safe_name(""), "attachment");
        assert_eq!(safe_name("dir/"), "attachment");
        assert_eq!(safe_name(" .. "), "attachment");
        let long = "é".repeat(150) + ".pdf";
        let cut = safe_name(&long);
        assert!(cut.len() <= 200 && cut.starts_with('é'), "{cut}");
    }

    #[test]
    fn programs_are_not_opened_and_documents_are() {
        for name in [
            "setup.EXE",
            "run.sh",
            "evil.desktop",
            "x.AppImage",
            "a/b/c.jar ",
            "t.py",
            "s.ksh",
            "x.js",
            "app.jnlp",
            "i.php",
            "m.lua",
            "setup.exe.",
            "setup.exe . . ",
            "run.SH...",
        ] {
            assert!(runs_code(name), "{name}");
        }
        for name in [
            "itinerary.pdf",
            "photo.jpeg",
            "contract.docx",
            "README",
            "sh",
            "a.shx",
        ] {
            assert!(!runs_code(name), "{name}");
        }
    }

    #[test]
    fn opened_files_are_private_and_not_executable() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = std::env::temp_dir().join(format!("hyperbox-files-test-{}", std::process::id()));
        let dir = private_dir(&tmp, "7-2").unwrap();
        assert_eq!(
            std::fs::metadata(&tmp).unwrap().permissions().mode() & 0o777,
            0o700
        );
        assert_eq!(
            std::fs::metadata(&dir).unwrap().permissions().mode() & 0o777,
            0o700
        );
        // Again: the folders exist and are private.
        assert_eq!(private_dir(&tmp, "7-2").unwrap(), dir);
        // A folder that others can enter is refused.
        let open = tmp.join("open");
        std::fs::create_dir(&open).unwrap();
        std::fs::set_permissions(&open, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert!(private_dir(&open, "x").is_err());
        std::fs::remove_dir_all(&tmp).unwrap();
    }

    #[test]
    fn opened_files_are_cleared_but_never_through_a_link() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = std::env::temp_dir().join(format!("hyperbox-clear-test-{}", std::process::id()));
        // A private folder of opened files is removed.
        let root = tmp.join("opened");
        std::fs::create_dir_all(&tmp).unwrap();
        let dir = private_dir(&root, "7-2").unwrap();
        std::fs::write(dir.join("a.pdf"), b"x").unwrap();
        clear_dir(&root);
        assert!(!root.exists());
        // A link in its place, or a folder others can enter, is left alone.
        let other = tmp.join("other");
        std::fs::create_dir_all(&other).unwrap();
        std::fs::write(other.join("keep.txt"), b"x").unwrap();
        std::os::unix::fs::symlink(&other, &root).unwrap();
        clear_dir(&root);
        assert!(other.join("keep.txt").exists());
        std::fs::remove_file(&root).unwrap();
        std::fs::set_permissions(&other, std::fs::Permissions::from_mode(0o755)).unwrap();
        clear_dir(&other);
        assert!(other.join("keep.txt").exists());
        std::fs::remove_dir_all(&tmp).unwrap();
    }
}

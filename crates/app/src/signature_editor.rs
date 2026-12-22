//! `SignatureEditor`, the bridge of the signature window (docs/adr/0025): one designed signature
//! for one address, its edits and Undo, the preview HTML, the logo upload, the sent-mail finder
//! and the AI runs.
//!
//! Nothing slow runs on the GUI thread. The preview is drawn on the editor's own worker thread
//! (the HTML, the link icons as PNG); a logo is read there too. The logo upload, the sent-mail
//! search and the save run on the mail runtime; an AI run has a thread with its own runtime. Each
//! answer comes back through `qt_thread()` and counts only when it is still the newest.

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
    }
    extern "RustQt" {
        #[qobject]
        #[qml_element]
        /// The Account and the address of the signature (set by `open`).
        #[qproperty(f64, account)]
        #[qproperty(QString, address)]
        /// The address has no saved signature: the window says "New signature".
        #[qproperty(bool, is_new, cxx_name = "isNew")]
        /// What the inspector shows: `{ design, hasAi, accent, presets, linkStyle, logoSize, name,
        /// title, company, phone, links: [{ url, kind, type, words }], logo }`.
        #[qproperty(QString, model_json, cxx_name = "modelJson")]
        /// The preview HTML on the white and the dark paper (images as data, fields marked with
        /// `data-hb`), and the HTML mode's code.
        #[qproperty(QString, preview_light, cxx_name = "previewLight")]
        #[qproperty(QString, preview_dark, cxx_name = "previewDark")]
        #[qproperty(QString, source)]
        /// Grows with each preview: the paper crossfades to it. `changeKind` says how: `shape`
        /// (rises 3 px), `paint` (fades in place) or `fresh` (the first signature after the
        /// skeleton). `marked`: the parts an AI change touched, separated by spaces.
        #[qproperty(i32, revision)]
        #[qproperty(QString, change_kind, cxx_name = "changeKind")]
        #[qproperty(QString, marked)]
        #[qproperty(bool, dirty)]
        #[qproperty(bool, can_undo, cxx_name = "canUndo")]
        /// `idle`, `suggesting`, `changing` or `error`.
        #[qproperty(QString, ai_phase, cxx_name = "aiPhase")]
        /// What the AI row says: `""`, `suggested` or `changed`.
        #[qproperty(QString, ai_label, cxx_name = "aiLabel")]
        /// The words of the change that runs or ran last.
        #[qproperty(QString, ai_asked, cxx_name = "aiAsked")]
        #[qproperty(QString, ai_error, cxx_name = "aiError")]
        /// What the run does now (`thinking`, `web`, `download`, `image`, `working`, `layout`,
        /// `details`, `drawing`, `images`, `retrying`), `""` before it starts.
        #[qproperty(QString, ai_step, cxx_name = "aiStep")]
        /// The run's log, one line each: the agent's tool calls and their results, the images,
        /// the check.
        #[qproperty(QString, ai_log, cxx_name = "aiLog")]
        /// The answer as the backend writes it (the last 32 KB).
        #[qproperty(QString, ai_stream, cxx_name = "aiStream")]
        /// The first suggestion of a new signature is being written: the paper shows a skeleton.
        #[qproperty(bool, writing_first, cxx_name = "writingFirst")]
        /// The AI backend and its model (Settings › AI › AI in Hyperbox: an empty backend is the
        /// first one on this computer), and the name of the backend a run uses.
        #[qproperty(QString, backend, READ, WRITE, NOTIFY)]
        #[qproperty(QString, ai_model, READ, WRITE, NOTIFY, cxx_name = "aiModel")]
        #[qproperty(QString, backend_name, cxx_name = "backendName")]
        /// The sent-mail search runs.
        #[qproperty(bool, looking)]
        /// What a new signature started from: `""`, `found` (the signature in `foundCount` sent
        /// messages) or `none`.
        #[qproperty(QString, start_note, cxx_name = "startNote")]
        #[qproperty(i32, found_count, cxx_name = "foundCount")]
        /// `""`, `up` (uploading) or `failed`; the file's name, its size line, the picture as data
        /// and why a file was refused.
        #[qproperty(QString, logo_state, cxx_name = "logoState")]
        #[qproperty(QString, logo_name, cxx_name = "logoName")]
        #[qproperty(QString, logo_meta, cxx_name = "logoMeta")]
        #[qproperty(QString, logo_image, cxx_name = "logoImage")]
        #[qproperty(QString, logo_error, cxx_name = "logoError")]
        /// Save waits for the logo upload.
        #[qproperty(bool, saving)]
        /// The link icons for the inspector: `{ kind: { field, row } }` with `field` and `row`
        /// each `{ dark, light }` data URLs.
        #[qproperty(QString, glyphs_json, cxx_name = "glyphsJson")]
        /// For tests and captures: only these folders are searched for the AI backends (as
        /// `AiBackends.searchPath`), so a real backend is never found or started.
        #[qproperty(QString, search_path, READ, WRITE, NOTIFY, cxx_name = "searchPath")]
        /// The person's own commands for the backends (`AiBackends.commands`).
        #[qproperty(QString, commands, READ, WRITE, NOTIFY)]
        /// For tests and captures: `hold` (an upload never ends), `fail` or `ok`; never the network.
        #[qproperty(QString, upload_mode, READ, WRITE, NOTIFY, cxx_name = "uploadMode")]
        /// For tests and captures: the sent messages' text as a JSON array, in place of the store
        /// (`hold`: a search that never ends).
        #[qproperty(QString, sent_fixture, READ, WRITE, NOTIFY, cxx_name = "sentFixture")]
        type SignatureEditor = super::SignatureEditorRust;

        /// Opens the signature of `address`: the saved one, or a new one from `name` (then call
        /// `lookForSent`, after the window's first frame).
        #[qinvokable]
        fn open(self: Pin<&mut SignatureEditor>, account: f64, address: &QString, name: &QString);
        /// Looks for the person's signature in their sent mail; with `suggest`, AI then writes
        /// the first suggestion.
        #[qinvokable]
        #[cxx_name = "lookForSent"]
        fn look_for_sent(self: Pin<&mut SignatureEditor>, suggest: bool);
        #[qinvokable]
        #[cxx_name = "setField"]
        fn set_field(self: Pin<&mut SignatureEditor>, key: &QString, value: &QString);
        #[qinvokable]
        #[cxx_name = "setLink"]
        fn set_link(self: Pin<&mut SignatureEditor>, index: i32, url: &QString);
        #[qinvokable]
        #[cxx_name = "setLinkWords"]
        fn set_link_words(self: Pin<&mut SignatureEditor>, index: i32, words: &QString);
        #[qinvokable]
        #[cxx_name = "addLink"]
        fn add_link(self: Pin<&mut SignatureEditor>);
        #[qinvokable]
        #[cxx_name = "removeLink"]
        fn remove_link(self: Pin<&mut SignatureEditor>, index: i32);
        #[qinvokable]
        #[cxx_name = "setLinkStyle"]
        fn set_link_style(self: Pin<&mut SignatureEditor>, style: &QString);
        #[qinvokable]
        #[cxx_name = "setDesign"]
        fn set_design(self: Pin<&mut SignatureEditor>, design: &QString);
        /// A preset id or `#rrggbb`.
        #[qinvokable]
        #[cxx_name = "setAccent"]
        fn set_accent(self: Pin<&mut SignatureEditor>, accent: &QString);
        #[qinvokable]
        #[cxx_name = "setLogoSize"]
        fn set_logo_size(self: Pin<&mut SignatureEditor>, size: &QString);
        #[qinvokable]
        #[cxx_name = "removeLogo"]
        fn remove_logo(self: Pin<&mut SignatureEditor>);
        /// Reads the file at `path` as the logo and uploads it.
        #[qinvokable]
        #[cxx_name = "chooseLogo"]
        fn choose_logo(self: Pin<&mut SignatureEditor>, path: &QString);
        #[qinvokable]
        #[cxx_name = "retryLogo"]
        fn retry_logo(self: Pin<&mut SignatureEditor>);
        /// The HTML mode's code: the signature becomes the person's own HTML.
        #[qinvokable]
        #[cxx_name = "setCustomHtml"]
        fn set_custom_html(self: Pin<&mut SignatureEditor>, html: &QString);
        #[qinvokable]
        #[cxx_name = "useDesignAgain"]
        fn use_design_again(self: Pin<&mut SignatureEditor>);
        #[qinvokable]
        fn undo(self: Pin<&mut SignatureEditor>);
        /// AI suggests a signature (over the current one: Undo takes it back).
        #[qinvokable]
        fn suggest(self: Pin<&mut SignatureEditor>);
        /// AI changes the signature as `words` say.
        #[qinvokable]
        fn change(self: Pin<&mut SignatureEditor>, words: &QString);
        /// Stops the AI run; the signature stays as it was.
        #[qinvokable]
        fn stop(self: Pin<&mut SignatureEditor>);
        /// Saves: `saved` (it saves now), `waiting` (after the logo upload), `logoFailed` (ask
        /// first), `busy` or `nothing`. `withoutLogo` removes a logo that did not upload first.
        #[qinvokable]
        fn save(self: Pin<&mut SignatureEditor>, without_logo: bool) -> QString;
        /// `{ l, c, h (degrees), lifted }` of `#rrggbb`: `lifted` when links use a darker tone.
        #[qinvokable]
        #[cxx_name = "colorInfo"]
        fn color_info(self: &SignatureEditor, hex: &QString) -> QString;
        /// `#rrggbb` of an OKLCH colour (h in degrees).
        #[qinvokable]
        #[cxx_name = "oklchHex"]
        fn oklch_hex(self: &SignatureEditor, l: f64, c: f64, h: f64) -> QString;
        /// `#rrggbb` of a CSS colour (hex or `oklch()`), `""` when it is none.
        #[qinvokable]
        #[cxx_name = "parseColor"]
        fn parse_color(self: &SignatureEditor, text: &QString) -> QString;

        /// The signature is saved.
        #[qsignal]
        fn saved(self: Pin<&mut SignatureEditor>);
        /// Save could not finish: `message` says why.
        #[qsignal]
        #[cxx_name = "saveFailed"]
        fn save_failed(self: Pin<&mut SignatureEditor>, message: QString);
        /// A save that waited for the logo found that it did not upload: ask first.
        #[qsignal]
        #[cxx_name = "logoChoiceNeeded"]
        fn logo_choice_needed(self: Pin<&mut SignatureEditor>);
    }
    impl cxx_qt::Threading for SignatureEditor {}
}

pub(crate) mod edit;
mod logo;
pub(crate) mod preview;

use std::path::PathBuf;
use std::pin::Pin;
use std::sync::mpsc;

use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::QString;
use hyperbox_ai::{AiBackend, AiError, Answer};
use hyperbox_core::contract::model::AccountId;
use hyperbox_signature::ai::{
    ANSWER_STEPS, Facts, change_task, current_html, images, read_answer_with, suggest_task,
    with_tools,
};
use hyperbox_signature::color::Oklch;
use hyperbox_signature::site::Site;
use hyperbox_signature::{Accent, Design, ImageHost, Logo, LogoSize, Rgb, Signature, StoredError};
use serde_json::{Value, json};

use crate::ai_run::{self, Runs, Spec, Update};
use crate::compose::sender;
use crate::service::service;
use edit::Edits;
use preview::{IconCache, LocalLogo, Rendered};

/// How many sent messages the finder reads.
const SENT_MESSAGES: usize = 30;

/// Work for the editor's thread.
enum Job {
    Render {
        generation: u64,
        sig: Box<Signature>,
        /// The images the preview shows from memory: the logo and an AI design's own.
        images: Vec<LocalLogo>,
    },
    /// The stored form with its mail HTML, and the icons to upload.
    Save {
        generation: u64,
        sig: Box<Signature>,
    },
    Logo {
        generation: u64,
        path: PathBuf,
    },
    Glyphs,
}

#[derive(Clone)]
struct KnownLogo {
    data: String,
    name: String,
    meta: String,
}

/// A logo picked in this window: its bytes, until the image host has them.
#[derive(Clone)]
struct PickedLogo {
    bytes: Vec<u8>,
    local: LocalLogo,
}

pub struct SignatureEditorRust {
    account: f64,
    address: QString,
    is_new: bool,
    model_json: QString,
    preview_light: QString,
    preview_dark: QString,
    source: QString,
    revision: i32,
    change_kind: QString,
    marked: QString,
    dirty: bool,
    can_undo: bool,
    ai_phase: QString,
    ai_label: QString,
    ai_asked: QString,
    ai_error: QString,
    ai_step: QString,
    ai_log: QString,
    ai_stream: QString,
    writing_first: bool,
    backend: QString,
    ai_model: QString,
    backend_name: QString,
    looking: bool,
    start_note: QString,
    found_count: i32,
    logo_state: QString,
    logo_name: QString,
    logo_meta: QString,
    logo_image: QString,
    logo_error: QString,
    saving: bool,
    glyphs_json: QString,
    search_path: QString,
    commands: QString,
    upload_mode: QString,
    sent_fixture: QString,
    // Not properties.
    edits: Option<Edits>,
    worker: Option<mpsc::Sender<Job>>,
    /// The newest render, AI run, search, upload and save: an older answer is dropped.
    render_generation: u64,
    open_generation: u64,
    /// Stop pressed while the sent-mail search runs: the search then starts no suggestion.
    held: bool,
    upload_generation: u64,
    /// The AI run on show.
    ai: Runs,
    /// The kind and the marks of the change the next render shows.
    pending_kind: &'static str,
    pending_marks: String,
    found: Option<String>,
    picked: Option<PickedLogo>,
    /// The logos this window has the bytes of (picked or fetched), by their hosted address: the
    /// preview shows them as data, with their file name and size line.
    known: std::collections::HashMap<String, KnownLogo>,
    /// The bytes of the images AI made in this window, by host address: Save uploads the ones
    /// the saved signature shows.
    made: std::collections::HashMap<String, Vec<u8>>,
    save_waits: bool,
}

impl Default for SignatureEditorRust {
    fn default() -> Self {
        SignatureEditorRust {
            account: -1.0,
            address: QString::default(),
            is_new: false,
            model_json: QString::from("{}"),
            preview_light: QString::default(),
            preview_dark: QString::default(),
            source: QString::default(),
            revision: 0,
            change_kind: QString::from("fresh"),
            marked: QString::default(),
            dirty: false,
            can_undo: false,
            ai_phase: QString::from("idle"),
            ai_label: QString::default(),
            ai_asked: QString::default(),
            ai_error: QString::default(),
            ai_step: QString::default(),
            ai_log: QString::default(),
            ai_stream: QString::default(),
            writing_first: false,
            backend: QString::default(),
            ai_model: QString::default(),
            backend_name: QString::from(AiBackend::ClaudeCode.name()),
            looking: false,
            start_note: QString::default(),
            found_count: 0,
            logo_state: QString::default(),
            logo_name: QString::default(),
            logo_meta: QString::default(),
            logo_image: QString::default(),
            logo_error: QString::default(),
            saving: false,
            glyphs_json: QString::from("{}"),
            search_path: QString::default(),
            commands: QString::default(),
            upload_mode: QString::default(),
            sent_fixture: QString::default(),
            edits: None,
            worker: None,
            render_generation: 0,
            open_generation: 0,
            held: false,
            upload_generation: 0,
            ai: Runs::default(),
            pending_kind: "fresh",
            pending_marks: String::new(),
            found: None,
            picked: None,
            known: Default::default(),
            made: Default::default(),
            save_waits: false,
        }
    }
}

/// What the worker sends back.
enum Done {
    Render(u64, Rendered),
    Save(u64, Result<(Value, Vec<Vec<u8>>), String>),
    Logo(u64, Result<logo::Picked, String>),
    Glyphs(String),
}

fn run_worker(jobs: mpsc::Receiver<Job>, done: impl Fn(Done) -> bool) {
    let mut cache = IconCache::default();
    while let Ok(job) = jobs.recv() {
        // Only the newest render waits: typing sends one per key.
        let mut job = job;
        if matches!(job, Job::Render { .. }) {
            while let Ok(next) = jobs.try_recv() {
                if matches!(next, Job::Render { .. }) {
                    job = next;
                } else {
                    if !answer(job, &mut cache, &done) {
                        return;
                    }
                    job = next;
                }
            }
        }
        if !answer(job, &mut cache, &done) {
            return;
        }
    }
}

fn answer(job: Job, cache: &mut IconCache, done: &impl Fn(Done) -> bool) -> bool {
    match job {
        Job::Render {
            generation,
            sig,
            images,
        } => done(Done::Render(
            generation,
            preview::render_all(&sig, cache, &images),
        )),
        Job::Save { generation, sig } => {
            let set = preview::icons(&sig, cache);
            let result = preview::mail_html(&sig, &set)
                .ok_or_else(|| {
                    "The signature is too large. Hyperbox takes at most 64 KB.".to_owned()
                })
                .map(|mail| {
                    let mut stored = sig.to_stored();
                    if let Some(o) = stored.as_object_mut() {
                        o.insert(sender::MAIL_HTML.into(), Value::String(mail));
                    }
                    (stored, set.pngs)
                });
            done(Done::Save(generation, result))
        }
        Job::Logo { generation, path } => {
            let result = std::fs::read(&path)
                .map_err(|_| "Hyperbox could not read this file.".to_owned())
                .and_then(|bytes| logo::read(bytes).map_err(str::to_owned));
            done(Done::Logo(generation, result))
        }
        Job::Glyphs => done(Done::Glyphs(glyphs(cache))),
    }
}

/// The link icons in the inspector's colours: in a field (`#d4d4d8` on dark, `#3f3f46` on light)
/// and in the Content list (`#a1a1aa`, `#52525b`).
fn glyphs(cache: &mut IconCache) -> String {
    let tone = |hex: &str| Rgb::from_hex(hex).unwrap_or(Rgb::new(0, 0, 0));
    let mut out = serde_json::Map::new();
    for kind in hyperbox_signature::LinkKind::ALL {
        let mut pair = |dark: &str, light: &str| {
            let mut url = |hex: &str| {
                cache
                    .png(kind, tone(hex))
                    .map(|png| preview::data_url(&png, "image/png"))
                    .unwrap_or_default()
            };
            json!({ "dark": url(dark), "light": url(light) })
        };
        let field = pair("#d4d4d8", "#3f3f46");
        let row = pair("#a1a1aa", "#52525b");
        out.insert(kind.id().into(), json!({ "field": field, "row": row }));
    }
    Value::Object(out).to_string()
}

/// The step while Hyperbox makes the answer's images (after the backend answered).
const MAKING_IMAGES: &str = "images";

/// What a signature run gives: the answer, the images made for it, and the signature it
/// started from.
type RunResult = (Answer, Vec<images::Made>, Signature);

/// The hosted images of an HTML (an AI design's own images).
fn html_images(html: &str) -> Vec<String> {
    let mut urls = Vec::new();
    let mut rest = html;
    while let Some(at) = rest.find(hyperbox_signature::IMAGE_HOST) {
        let tail = &rest[at..];
        let end = tail.find(['"', '\'', ' ', '>']).unwrap_or(tail.len());
        let url = &tail[..end];
        if hyperbox_signature::is_hosted_image(url) && !urls.iter().any(|u| u == url) {
            urls.push(url.to_owned());
        }
        rest = &tail[end..];
    }
    urls
}

/// Every hosted image the signature shows: the logo and an AI design's own.
fn image_urls(sig: &Signature) -> Vec<String> {
    let mut urls: Vec<String> = sig.fields.logo.iter().map(|l| l.url.clone()).collect();
    for url in html_images(&sig.html) {
        if !urls.contains(&url) {
            urls.push(url);
        }
    }
    urls
}

fn degrees(radians: f64) -> f64 {
    (radians.to_degrees() + 360.0) % 360.0
}

impl qobject::SignatureEditor {
    fn phase(&self) -> &'static str {
        match self.rust().ai_phase.to_string().as_str() {
            "suggesting" => "suggesting",
            "changing" => "changing",
            "error" => "error",
            _ => "idle",
        }
    }

    fn edit_with<R>(self: Pin<&mut Self>, f: impl FnOnce(&mut Edits) -> R) -> Option<R> {
        let mut rust = self.rust_mut();
        rust.edits.as_mut().map(f)
    }

    fn edits(&self) -> Option<&Edits> {
        self.rust().edits.as_ref()
    }

    fn worker(mut self: Pin<&mut Self>) -> mpsc::Sender<Job> {
        if let Some(tx) = &self.rust().worker {
            return tx.clone();
        }
        let (tx, rx) = mpsc::channel();
        let qt = self.qt_thread();
        let spawned = std::thread::Builder::new()
            .name("signature".into())
            .spawn(move || {
                run_worker(rx, move |done| {
                    qt.queue(move |editor| editor.finish(done)).is_ok()
                })
            });
        if spawned.is_err() {
            log::warn!("signature: the worker thread did not start");
        }
        self.as_mut().rust_mut().worker = Some(tx.clone());
        tx
    }

    fn send(self: Pin<&mut Self>, job: Job) {
        let _ = self.worker().send(job);
    }

    fn finish(mut self: Pin<&mut Self>, done: Done) {
        match done {
            Done::Render(generation, rendered) => {
                if generation != self.rust().render_generation {
                    return;
                }
                let kind = self.rust().pending_kind;
                let marks = std::mem::take(&mut self.as_mut().rust_mut().pending_marks);
                self.as_mut()
                    .set_preview_light(QString::from(rendered.light.as_str()));
                self.as_mut()
                    .set_preview_dark(QString::from(rendered.dark.as_str()));
                self.as_mut()
                    .set_source(QString::from(rendered.source.as_str()));
                self.as_mut().set_change_kind(QString::from(kind));
                self.as_mut().set_marked(QString::from(marks.as_str()));
                let revision = self.rust().revision + 1;
                self.as_mut().set_revision(revision);
            }
            Done::Save(generation, result) => {
                if generation != self.rust().render_generation {
                    // Changed while the save was made: make it again from the newest.
                    if self.rust().saving || self.rust().save_waits {
                        self.as_mut().start_save();
                    }
                    return;
                }
                match result {
                    Ok((stored, icons)) => self.store(stored, icons),
                    Err(message) => {
                        self.as_mut().set_saving(false);
                        self.save_failed(QString::from(message.as_str()));
                    }
                }
            }
            Done::Logo(generation, result) => {
                if generation != self.rust().upload_generation {
                    return;
                }
                match result {
                    Ok(picked) => self.take_logo(picked),
                    Err(message) => self.set_logo_error(QString::from(message.as_str())),
                }
            }
            Done::Glyphs(json) => self.set_glyphs_json(QString::from(json.as_str())),
        }
    }

    /// Shows the edits: the inspector's model, the buttons, and a new preview.
    fn refresh(mut self: Pin<&mut Self>, kind: &'static str, marks: String) {
        let Some(e) = self.edits() else {
            return;
        };
        let model = edit::model(e).to_string();
        let (dirty, can_undo, sig) = (e.dirty(), e.can_undo(), e.sig.clone());
        self.as_mut().set_model_json(QString::from(model.as_str()));
        self.as_mut().set_dirty(dirty);
        self.as_mut().set_can_undo(can_undo);
        let images: Vec<LocalLogo> = image_urls(&sig)
            .into_iter()
            .filter_map(|url| {
                self.rust().known.get(&url).map(|k| LocalLogo {
                    data: k.data.clone(),
                    url,
                })
            })
            .collect();
        let generation = {
            let mut rust = self.as_mut().rust_mut();
            rust.render_generation += 1;
            rust.pending_kind = kind;
            rust.pending_marks = marks;
            rust.render_generation
        };
        self.send(Job::Render {
            generation,
            sig: Box::new(sig),
            images,
        });
    }

    /// A change by the person: one step of Undo, the AI row and the start note go.
    fn apply(mut self: Pin<&mut Self>, edit: impl FnOnce(&mut Signature), typing: Option<&str>) {
        if !matches!(self.phase(), "idle" | "error") {
            return;
        }
        let changed = self.as_mut().edit_with(|e| {
            let before = e.sig.clone();
            let next = e.with(edit);
            e.set(next.clone(), typing).then_some((before, next))
        });
        let Some((before, next)) = changed.flatten() else {
            return;
        };
        let kind = if edit::is_shape(&before, &next) {
            "shape"
        } else {
            "paint"
        };
        self.as_mut().set_ai_label(QString::default());
        self.as_mut().set_start_note(QString::default());
        self.refresh(kind, String::new());
    }

    fn open(mut self: Pin<&mut Self>, account: f64, address: &QString, name: &QString) {
        let address_text = address.to_string();
        let stored = service()
            .account(AccountId(account as i64))
            .and_then(|a| sender::stored_signature(&a, &address_text).cloned());
        let saved = stored
            .as_ref()
            .and_then(|v| match Signature::from_stored(v) {
                Ok(sig) => Some(sig),
                Err(StoredError::Newer) => {
                    log::warn!("signature: a newer Hyperbox saved this signature");
                    None
                }
                Err(StoredError::Invalid) => None,
            });
        let is_new = saved.is_none();
        let sig = saved
            .clone()
            .unwrap_or_else(|| edit::start(&name.to_string(), &address_text));
        {
            let mut rust = self.as_mut().rust_mut();
            rust.edits = Some(Edits::new(sig, saved));
            rust.open_generation += 1;
            rust.ai.stop();
            rust.upload_generation += 1;
            rust.held = false;
            rust.found = None;
            rust.picked = None;
            rust.save_waits = false;
        }
        self.as_mut().set_account(account);
        self.as_mut().set_address(address.clone());
        self.as_mut().set_is_new(is_new);
        self.as_mut().set_ai_phase(QString::from("idle"));
        self.as_mut().set_ai_label(QString::default());
        self.as_mut().set_ai_asked(QString::default());
        self.as_mut().set_ai_error(QString::default());
        self.as_mut().set_writing_first(false);
        self.as_mut().set_looking(false);
        self.as_mut().set_start_note(QString::default());
        self.as_mut().set_logo_state(QString::default());
        self.as_mut().set_logo_error(QString::default());
        self.as_mut().set_logo_image(QString::default());
        self.as_mut().set_saving(false);
        let logo = self.edits().and_then(|e| e.sig.fields.logo.clone());
        let known = logo
            .as_ref()
            .and_then(|l| self.rust().known.get(&l.url).cloned());
        let (name, meta, image) = match (&logo, known) {
            (_, Some(k)) => (k.name, k.meta, k.data),
            (Some(l), None) => (
                "Logo".to_owned(),
                format!("{} × {}", l.width, l.height),
                String::new(),
            ),
            (None, None) => Default::default(),
        };
        self.as_mut().set_logo_name(QString::from(name.as_str()));
        self.as_mut().set_logo_meta(QString::from(meta.as_str()));
        self.as_mut().set_logo_image(QString::from(image.as_str()));
        let name = ai_run::pick_backend(&self.backend().to_string(), &self.ai_env()).name();
        self.as_mut().set_backend_name(QString::from(name));
        if self.rust().glyphs_json.to_string() == "{}" {
            self.as_mut().send(Job::Glyphs);
        }
        if let Some(l) = logo.filter(|_| image.is_empty()) {
            self.as_mut().fetch_logo(l);
        }
        let own: Vec<String> = self
            .edits()
            .map(|e| html_images(&e.sig.html))
            .unwrap_or_default();
        for url in own {
            self.as_mut().fetch_image(url);
        }
        self.refresh("fresh", String::new());
    }

    /// A saved logo, fetched once for the preview (the mail shows it from the image host).
    fn fetch_logo(self: Pin<&mut Self>, logo: Logo) {
        if !hyperbox_signature::is_hosted_image(&logo.url) || !self.upload_mode().is_empty() {
            return;
        }
        let qt = self.qt_thread();
        let generation = self.rust().open_generation;
        crate::thread_reader::image_runtime().spawn(async move {
            let Some(bytes) = crate::thread_reader::remote_image(&logo.url).await else {
                return;
            };
            let Ok(picked) = logo::read(bytes) else {
                return;
            };
            let _ = qt.queue(move |mut editor| {
                if editor.rust().open_generation != generation {
                    return;
                }
                let data = preview::data_url(&picked.bytes, picked.mime);
                editor.as_mut().set_logo_image(QString::from(data.as_str()));
                let meta = format!("{} × {}", picked.width, picked.height);
                editor.as_mut().rust_mut().known.insert(
                    logo.url,
                    KnownLogo {
                        data,
                        name: "Logo".into(),
                        meta,
                    },
                );
                editor.refresh("paint", String::new());
            });
        });
    }

    /// An AI design's own image, fetched once for the preview.
    fn fetch_image(self: Pin<&mut Self>, url: String) {
        if self.rust().known.contains_key(&url) || !self.upload_mode().is_empty() {
            return;
        }
        let qt = self.qt_thread();
        let generation = self.rust().open_generation;
        crate::thread_reader::image_runtime().spawn(async move {
            let Some(bytes) = crate::thread_reader::remote_image(&url).await else {
                return;
            };
            let Ok(picked) = logo::read(bytes) else {
                return;
            };
            let _ = qt.queue(move |mut editor| {
                if editor.rust().open_generation != generation {
                    return;
                }
                let data = preview::data_url(&picked.bytes, picked.mime);
                editor.as_mut().rust_mut().known.insert(
                    url,
                    KnownLogo {
                        data,
                        name: String::new(),
                        meta: String::new(),
                    },
                );
                editor.refresh("paint", String::new());
            });
        });
    }

    fn ai_env(&self) -> hyperbox_ai::Env {
        ai_run::env(
            &self.search_path().to_string(),
            &self.commands().to_string(),
        )
    }

    fn look_for_sent(mut self: Pin<&mut Self>, suggest: bool) {
        let account = AccountId(self.rust().account as i64);
        let address = self.address().to_string();
        let generation = self.rust().open_generation;
        let fixture_text = self.sent_fixture().to_string();
        if suggest {
            // The loading line names the backend from the start, not only once AI runs.
            let env = self.ai_env();
            let backend = ai_run::pick_backend(&self.backend().to_string(), &env);
            self.as_mut()
                .set_backend_name(QString::from(backend.name()));
        }
        self.as_mut().set_looking(true);
        // A test's search that never ends ("Looking for your signature…").
        if fixture_text == "hold" {
            return;
        }
        let fixture: Option<Vec<String>> = (!fixture_text.is_empty())
            .then(|| serde_json::from_str(&fixture_text).unwrap_or_default());
        // A test's search (a fixture) reads no website.
        let domain = fixture
            .is_none()
            .then(|| hyperbox_signature::site::company_domain(&address))
            .flatten();
        let qt = self.qt_thread();
        service().spawn(async move {
            // The company's website, beside the sent-mail search.
            let site = async {
                match &domain {
                    Some(d) => hyperbox_signature::site::look(d).await,
                    None => Site::default(),
                }
            };
            let bodies = async {
                match fixture {
                    Some(bodies) => bodies,
                    None => service()
                        .sent_bodies(account, &address, SENT_MESSAGES)
                        .await
                        .unwrap_or_else(|e| {
                            log::warn!("signature: the sent mail was not read: {e}");
                            Vec::new()
                        }),
                }
            };
            let (site, bodies) = tokio::join!(site, bodies);
            let refs: Vec<&str> = bodies.iter().map(String::as_str).collect();
            let found = hyperbox_signature::sent::find(&refs);
            let count = found.as_ref().map_or(0, |f| {
                let lines: Vec<&str> = f.block.lines().map(str::trim).collect();
                refs.iter()
                    .filter(|b| lines.iter().all(|l| b.contains(l)))
                    .count()
            });
            let _ = qt.queue(move |editor| editor.found(generation, found, count, suggest, site));
        });
    }

    fn found(
        mut self: Pin<&mut Self>,
        generation: u64,
        found: Option<hyperbox_signature::sent::Found>,
        count: usize,
        suggest: bool,
        site: Site,
    ) {
        if generation != self.rust().open_generation {
            return;
        }
        self.as_mut().set_looking(false);
        let untouched = self.edits().is_some_and(|e| !e.can_undo());
        let address = self.address().to_string();
        // The website's logo, when the signature has none: part of the start, not an edit.
        let logo = match (&site.logo, untouched) {
            (Some(bytes), true) if self.edits().is_some_and(|e| e.sig.fields.logo.is_none()) => {
                logo::read(bytes.clone()).ok()
            }
            _ => None,
        };
        let logo = logo.map(|picked| {
            let name = hyperbox_signature::site::company_domain(&address).unwrap_or_default();
            self.as_mut().set_logo_name(QString::from(name.as_str()));
            self.as_mut().hold_logo(picked)
        });
        if untouched && let Some(e) = self.as_mut().rust_mut().edits.as_mut() {
            let mut next = match &found {
                Some(f) => edit::with_found(&e.sig, &f.fields),
                None => e.sig.clone(),
            };
            edit::with_site(&mut next, &address, site.company.as_deref(), logo.clone());
            *e = Edits::new(next, None);
        }
        match &found {
            Some(f) => {
                self.as_mut().rust_mut().found = Some(f.block.clone());
                self.as_mut().set_found_count(count as i32);
                self.as_mut().set_start_note(QString::from("found"));
            }
            None => self.as_mut().set_start_note(QString::from("none")),
        }
        if untouched && (found.is_some() || site != Site::default()) {
            self.as_mut().refresh("shape", String::new());
        }
        if logo.is_some() {
            self.as_mut().upload();
        }
        if suggest && untouched && !self.rust().held {
            self.as_mut().set_writing_first(true);
            self.start_ai(None);
        }
    }

    fn set_field(self: Pin<&mut Self>, key: &QString, value: &QString) {
        let (key, value) = (key.to_string(), value.to_string());
        self.apply(|s| edit::set_field(s, &key, &value), Some(&key.clone()));
    }

    fn set_link(self: Pin<&mut Self>, index: i32, url: &QString) {
        let url = url.to_string();
        let typing = format!("link{index}");
        self.apply(
            |s| {
                if let Some(l) = s.fields.links.get_mut(index as usize) {
                    l.url = url;
                }
            },
            Some(&typing),
        );
    }

    fn set_link_words(self: Pin<&mut Self>, index: i32, words: &QString) {
        let words = words.to_string();
        let typing = format!("words{index}");
        self.apply(
            |s| {
                if let Some(l) = s.fields.links.get_mut(index as usize) {
                    l.label = Some(words).filter(|w| !w.trim().is_empty());
                }
            },
            Some(&typing),
        );
    }

    fn add_link(self: Pin<&mut Self>) {
        self.apply(edit::add_link, None);
    }

    fn remove_link(self: Pin<&mut Self>, index: i32) {
        self.apply(
            |s| {
                if (index as usize) < s.fields.links.len() {
                    s.fields.links.remove(index as usize);
                }
            },
            None,
        );
    }

    fn set_link_style(self: Pin<&mut Self>, style: &QString) {
        if let Some(style) = edit::parse_style(&style.to_string()) {
            self.apply(|s| s.link_style = style, None);
        }
    }

    fn set_design(mut self: Pin<&mut Self>, design: &QString) {
        let Some(next) = self.edits().and_then(|e| e.design(&design.to_string())) else {
            return;
        };
        self.as_mut().apply(|s| *s = next, None);
    }

    fn set_accent(self: Pin<&mut Self>, accent: &QString) {
        if let Some(accent) = Accent::parse(&accent.to_string()) {
            self.apply(|s| s.accent = accent, Some("accent"));
        }
    }

    fn set_logo_size(self: Pin<&mut Self>, size: &QString) {
        if let Some(size) = edit::parse_size(&size.to_string()) {
            self.apply(
                |s| {
                    if let Some(l) = s.fields.logo.as_mut() {
                        l.size = size;
                    }
                },
                None,
            );
        }
    }

    fn remove_logo(mut self: Pin<&mut Self>) {
        self.as_mut().apply(|s| s.fields.logo = None, None);
        self.as_mut().rust_mut().upload_generation += 1;
        self.as_mut().set_logo_state(QString::default());
        self.as_mut().set_logo_name(QString::default());
        self.as_mut().set_logo_meta(QString::default());
        self.as_mut().set_logo_image(QString::default());
    }

    fn choose_logo(mut self: Pin<&mut Self>, path: &QString) {
        let path = crate::file_url::local_path(&path.to_string());
        let generation = {
            let mut rust = self.as_mut().rust_mut();
            rust.upload_generation += 1;
            rust.upload_generation
        };
        self.as_mut().set_logo_error(QString::default());
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        self.as_mut().set_logo_name(QString::from(name.as_str()));
        self.send(Job::Logo { generation, path });
    }

    fn take_logo(mut self: Pin<&mut Self>, picked: logo::Picked) {
        let logo = self.as_mut().hold_logo(picked);
        self.as_mut().apply(
            |s| {
                let size = s.fields.logo.as_ref().map_or(LogoSize::M, |l| l.size);
                s.fields.logo = Some(Logo { size, ..logo });
            },
            None,
        );
        self.upload();
    }

    /// Keeps a logo's bytes for the preview and the upload, and gives its signature logo.
    fn hold_logo(mut self: Pin<&mut Self>, picked: logo::Picked) -> Logo {
        let url = preview::hosted_url(&picked.bytes, picked.ext);
        let data = preview::data_url(&picked.bytes, picked.mime);
        let meta = format!(
            "{} × {} · {}",
            picked.width,
            picked.height,
            logo::size_text(picked.bytes.len())
        );
        self.as_mut().set_logo_meta(QString::from(meta.as_str()));
        self.as_mut().set_logo_image(QString::from(data.as_str()));
        let name = self.logo_name().to_string();
        self.as_mut().rust_mut().known.insert(
            url.clone(),
            KnownLogo {
                data: data.clone(),
                name,
                meta: meta.clone(),
            },
        );
        self.as_mut().rust_mut().picked = Some(PickedLogo {
            bytes: picked.bytes,
            local: LocalLogo {
                url: url.clone(),
                data,
            },
        });
        let (width, height) = (picked.width, picked.height);
        Logo {
            url,
            width,
            height,
            size: LogoSize::M,
        }
    }

    fn retry_logo(self: Pin<&mut Self>) {
        if self.rust().picked.is_some() {
            self.upload();
        }
    }

    /// Uploads the picked logo in the background.
    fn upload(mut self: Pin<&mut Self>) {
        let Some(picked) = self.rust().picked.clone() else {
            return;
        };
        let generation = {
            let mut rust = self.as_mut().rust_mut();
            rust.upload_generation += 1;
            rust.upload_generation
        };
        self.as_mut().set_logo_state(QString::from("up"));
        self.as_mut().set_logo_error(QString::default());
        let mode = self.upload_mode().to_string();
        let qt = self.qt_thread();
        service().spawn(async move {
            let result = match mode.as_str() {
                "hold" => std::future::pending().await,
                "fail" => Err(()),
                "ok" => Ok(picked.local.url.clone()),
                _ => upload_bytes(picked.bytes.clone()).await,
            };
            let _ = qt.queue(move |editor| editor.uploaded(generation, result));
        });
    }

    fn uploaded(mut self: Pin<&mut Self>, generation: u64, result: Result<String, ()>) {
        if generation != self.rust().upload_generation {
            return;
        }
        match result {
            Ok(url) => {
                // The host names an image by its bytes: the address is the one Hyperbox made.
                if self
                    .rust()
                    .picked
                    .as_ref()
                    .is_some_and(|p| p.local.url != url)
                {
                    log::warn!("signature: the image host gave another address");
                }
                self.as_mut().set_logo_state(QString::default());
                if self.rust().save_waits {
                    self.as_mut().rust_mut().save_waits = false;
                    self.start_save();
                }
            }
            Err(()) => {
                self.as_mut().set_logo_state(QString::from("failed"));
                self.as_mut().set_logo_error(QString::from(
                    "Hyperbox could not upload the logo. Check your connection, then try again.",
                ));
                if self.rust().save_waits {
                    self.as_mut().rust_mut().save_waits = false;
                    self.as_mut().set_saving(false);
                    self.logo_choice_needed();
                }
            }
        }
    }

    fn set_custom_html(self: Pin<&mut Self>, html: &QString) {
        let html = html.to_string();
        self.apply(
            |s| {
                s.design = Design::Custom;
                s.html = html;
            },
            Some("html"),
        );
    }

    fn use_design_again(mut self: Pin<&mut Self>) {
        let Some(next) = self.edits().map(Edits::design_again) else {
            return;
        };
        self.as_mut().apply(|s| *s = next, None);
    }

    fn undo(mut self: Pin<&mut Self>) {
        if matches!(self.phase(), "suggesting" | "changing") {
            return;
        }
        let undone = self
            .as_mut()
            .edit_with(|e| e.undo().map(|left| edit::is_shape(&left, &e.sig)));
        let Some(shape) = undone.flatten() else {
            return;
        };
        let kind = if shape { "shape" } else { "paint" };
        self.as_mut().set_ai_label(QString::default());
        self.as_mut().set_ai_phase(QString::from("idle"));
        self.refresh(kind, String::new());
    }

    fn suggest(self: Pin<&mut Self>) {
        self.start_ai(None);
    }

    fn change(self: Pin<&mut Self>, words: &QString) {
        let words = words.to_string();
        if !words.trim().is_empty() {
            self.start_ai(Some(words));
        }
    }

    /// Starts a suggestion (`words` none) or a change, on its own thread.
    fn start_ai(mut self: Pin<&mut Self>, words: Option<String>) {
        let Some(e) = self.edits() else {
            return;
        };
        let current = e.sig.clone();
        let task = match &words {
            Some(words) => change_task(&current, words),
            None => {
                let f = &current.fields;
                suggest_task(&Facts {
                    title: f.title.clone(),
                    phone: f.phone.clone(),
                    current: Some(current_html(&current)),
                    name: f.name.clone(),
                    domain: hyperbox_signature::site::company_domain(&self.address().to_string()),
                    company: f.company.clone(),
                    logo: f.logo.clone(),
                    links: f.links.clone(),
                    found: self.rust().found.clone(),
                    previous: (current.design == Design::Ai).then(|| current.html.clone()),
                })
            }
        };
        let phase = if words.is_some() {
            "changing"
        } else {
            "suggesting"
        };
        self.as_mut().set_ai_phase(QString::from(phase));
        self.as_mut().set_ai_error(QString::default());
        self.as_mut().set_ai_step(QString::default());
        self.as_mut().set_ai_log(QString::default());
        self.as_mut().set_ai_stream(QString::default());
        self.as_mut()
            .set_ai_asked(QString::from(words.as_deref().unwrap_or_default()));
        let env = self.ai_env();
        let backend = ai_run::pick_backend(&self.backend().to_string(), &env);
        self.as_mut()
            .set_backend_name(QString::from(backend.name()));
        hyperbox_analytics::record(hyperbox_analytics::Event::FeatureUsed {
            feature: hyperbox_analytics::Feature::AiAsk,
            via: hyperbox_analytics::Via::Settings,
            detail: hyperbox_analytics::Backend::parse(backend.id())
                .map(hyperbox_analytics::Detail::Backend),
        });
        let model = Some(self.ai_model().to_string()).filter(|m| !m.is_empty());
        // Every signature run has the agent's tools: its own folder, the web, images.
        let spec = Spec {
            backend,
            env,
            task: Box::new(move |folder| {
                let mut task = match folder {
                    Some(folder) => with_tools(task, folder),
                    None => task,
                };
                task.model = model;
                task
            }),
            tools: true,
            answer_steps: ANSWER_STEPS,
            // The answer's own images are made before it shows: drawn, fetched or read from the
            // run's folder, with their image host addresses.
            finish: Box::new(move |mut answer, folder, tell| {
                Box::pin(async move {
                    let asks = answer
                        .value
                        .get("images")
                        .and_then(Value::as_array)
                        .is_some_and(|i| !i.is_empty());
                    if asks {
                        tell.step(MAKING_IMAGES);
                    }
                    let report = images::resolve(&mut answer.value, folder.as_deref()).await;
                    for note in report.notes {
                        tell.line(note);
                    }
                    Ok((answer, report.made, current))
                })
            }),
        };
        let qt = self.qt_thread();
        let started = self
            .as_mut()
            .rust_mut()
            .ai
            .start(qt, spec, Self::ai_update, Self::ai_done);
        if let Err(error) = started {
            self.as_mut().set_ai_phase(QString::from("error"));
            let text = ai_run::error_text(backend.name(), &error, "signature");
            self.set_ai_error(QString::from(text.as_str()));
        }
    }

    /// What the run on show tells: its step, a log line, the answer so far.
    fn ai_update(mut self: Pin<&mut Self>, generation: u64, update: Update) {
        if !self.rust().ai.is_current(generation) {
            return;
        }
        match update {
            Update::Step(step) => self.set_ai_step(QString::from(step)),
            Update::Line(line) => self.as_mut().log_line(&line),
            Update::Stream(text) => self.set_ai_stream(QString::from(text.as_str())),
        }
    }

    fn log_line(self: Pin<&mut Self>, line: &str) {
        let log = ai_run::add_line(&self.ai_log().to_string(), line);
        self.set_ai_log(QString::from(log.as_str()));
    }

    fn ai_done(
        mut self: Pin<&mut Self>,
        generation: u64,
        result: Option<Result<RunResult, AiError>>,
    ) {
        if !self.as_mut().rust_mut().ai.ended(generation) {
            return;
        }
        let suggesting = self.phase() == "suggesting";
        self.as_mut().set_writing_first(false);
        let Some(result) = result else {
            self.as_mut().set_ai_phase(QString::from("idle"));
            return;
        };
        let read = result.and_then(|(answer, made, base)| {
            let next = read_answer_with(&answer.value, &base, &made).inspect_err(|e| {
                self.as_mut()
                    .log_line(&format!("Hyperbox did not use the answer: {e}."));
            })?;
            Ok((next, made))
        });
        if read.is_ok() {
            self.as_mut().log_line("Shown in the preview.");
        }
        let read = read.map(|(next, made)| {
            // The preview shows the new images from memory; Save uploads them.
            for image in made {
                let data = preview::data_url(&image.bytes, image.mime);
                let rust = &mut self.as_mut().rust_mut();
                rust.known.insert(
                    image.url.clone(),
                    KnownLogo {
                        data,
                        name: String::new(),
                        meta: String::new(),
                    },
                );
                rust.made.insert(image.url, image.bytes);
            }
            next
        });
        match read {
            Ok(next) => {
                let Some(before) = self.as_mut().edit_with(|e| {
                    let before = e.sig.clone();
                    e.set(next.clone(), None);
                    before
                }) else {
                    return;
                };
                let kind = if edit::is_shape(&before, &next) {
                    "shape"
                } else {
                    "paint"
                };
                let marks = edit::changed(&before, &next).join(" ");
                self.as_mut().set_ai_phase(QString::from("idle"));
                self.as_mut().set_start_note(QString::default());
                self.as_mut().set_ai_label(QString::from(if suggesting {
                    "suggested"
                } else {
                    "changed"
                }));
                let fresh = self.rust().change_kind.to_string();
                let kind = if suggesting && self.rust().is_new && fresh == "fresh" {
                    "fresh"
                } else {
                    kind
                };
                self.refresh(kind, marks);
            }
            Err(error) => {
                log::info!("signature: the AI run ended: {error}");
                let text =
                    ai_run::error_text(&self.backend_name().to_string(), &error, "signature");
                self.as_mut().set_ai_error(QString::from(text.as_str()));
                self.set_ai_phase(QString::from("error"));
            }
        }
    }

    fn stop(mut self: Pin<&mut Self>) {
        self.as_mut().rust_mut().ai.stop();
        self.as_mut().rust_mut().held = true;
        self.as_mut().set_writing_first(false);
        self.set_ai_phase(QString::from("idle"));
    }

    fn save(mut self: Pin<&mut Self>, without_logo: bool) -> QString {
        let phase = self.rust().ai_phase.to_string();
        if phase == "suggesting" || phase == "changing" || self.rust().saving {
            return QString::from("busy");
        }
        if !self.edits().is_some_and(Edits::dirty) && !without_logo {
            return QString::from("nothing");
        }
        // The first save of a signature that had none makes it; every later one edits it.
        let used = if self.edits().is_some_and(|e| e.saved.is_none()) {
            hyperbox_analytics::Feature::SignatureCreate
        } else {
            hyperbox_analytics::Feature::SignatureEdit
        };
        match self.rust().logo_state.to_string().as_str() {
            "up" => {
                crate::analytics::used(used, hyperbox_analytics::Via::Settings);
                self.as_mut().rust_mut().save_waits = true;
                self.as_mut().set_saving(true);
                return QString::from("waiting");
            }
            "failed" if !without_logo => return QString::from("logoFailed"),
            "failed" => self.as_mut().remove_logo(),
            _ => {}
        }
        crate::analytics::used(used, hyperbox_analytics::Via::Settings);
        self.as_mut().set_saving(true);
        self.start_save();
        QString::from("saved")
    }

    fn start_save(mut self: Pin<&mut Self>) {
        let Some(sig) = self.edits().map(|e| e.sig.clone()) else {
            return;
        };
        let generation = self.rust().render_generation;
        self.as_mut().set_saving(true);
        self.send(Job::Save {
            generation,
            sig: Box::new(sig),
        });
    }

    /// Uploads the link icons and AI's own images, then writes the stored form (the same bytes
    /// give the same address, so a later save that finds the host sends them again).
    fn store(self: Pin<&mut Self>, stored: Value, icons: Vec<Vec<u8>>) {
        let account = AccountId(self.rust().account as i64);
        let address = self.address().to_string();
        let real_upload = self.upload_mode().is_empty();
        // The images AI made that the saved mail shows go up with the icons.
        let mail = stored
            .get(sender::MAIL_HTML)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        let mut icons = icons;
        icons.extend(
            self.rust()
                .made
                .iter()
                .filter(|(url, _)| mail.contains(url.as_str()))
                .map(|(_, bytes)| bytes.clone()),
        );
        let qt = self.qt_thread();
        service().spawn(async move {
            // The images go up first: the Settings card and the composer show the saved
            // signature at once, from the image host, and an image still on its way was a gap
            // that never filled. A failed upload does not stop the save (the same bytes give the
            // same address, so the next save sends them again).
            if real_upload {
                for png in icons {
                    if upload_bytes(png).await.is_err() {
                        break;
                    }
                }
            }
            let result = service()
                .save_designed_signature(account, &address, stored)
                .await;
            let _ = qt.queue(move |mut editor| {
                editor.as_mut().set_saving(false);
                match result {
                    Ok(()) => {
                        if let Some(e) = editor.as_mut().rust_mut().edits.as_mut() {
                            e.saved = Some(e.sig.clone());
                        }
                        editor.as_mut().set_is_new(false);
                        editor.as_mut().set_dirty(false);
                        editor.saved();
                    }
                    Err(e) => editor.save_failed(QString::from(e.to_string().as_str())),
                }
            });
        });
    }

    fn color_info(&self, hex: &QString) -> QString {
        let Some(rgb) = Rgb::from_hex(&hex.to_string()) else {
            return QString::from("{}");
        };
        let o = rgb.oklch();
        let lifted = hyperbox_signature::color::custom_tones(rgb).link != rgb;
        let info = json!({ "l": o.l, "c": o.c, "h": degrees(o.h), "lifted": lifted });
        QString::from(info.to_string().as_str())
    }

    fn oklch_hex(&self, l: f64, c: f64, h: f64) -> QString {
        let rgb = Oklch {
            l,
            c,
            h: h.to_radians(),
        }
        .rgb();
        QString::from(rgb.hex().as_str())
    }

    fn parse_color(&self, text: &QString) -> QString {
        let text = text.to_string();
        match hyperbox_signature::color::parse(&text) {
            Some(c) if c.alpha >= 1.0 => QString::from(c.rgb.hex().as_str()),
            _ => QString::default(),
        }
    }
}

/// The mail HTML of `sig` with its link icons on the image host, through the sanitizer (none:
/// over 64 KB). The icons' addresses are the SHA-256 of their PNG, so they need no upload first.
pub(crate) fn mail_html(sig: &Signature) -> Option<String> {
    let mut cache = IconCache::default();
    preview::mail_html(sig, &preview::icons(sig, &mut cache))
}

/// The stored form of `sig` with its mail HTML (the `mail` key), and the link icons' PNG files
/// that must be on the image host. `Err` says why in words for people.
pub(crate) fn stored_with_mail(sig: &Signature) -> Result<(Value, Vec<Vec<u8>>), String> {
    let mut cache = IconCache::default();
    let set = preview::icons(sig, &mut cache);
    let mail = preview::mail_html(sig, &set)
        .ok_or_else(|| "The signature is too large. Hyperbox takes at most 64 KB.".to_owned())?;
    let mut stored = sig.to_stored();
    if let Some(o) = stored.as_object_mut() {
        o.insert(sender::MAIL_HTML.into(), Value::String(mail));
    }
    Ok((stored, set.pngs))
}

/// Puts the link icons on the image host, in the background; the first failure stops the rest
/// (the same bytes give the same address, so a later save sends them again).
pub(crate) fn upload_icons(pngs: Vec<Vec<u8>>) {
    if pngs.is_empty() {
        return;
    }
    service().spawn(async move {
        for png in pngs {
            if upload_bytes(png).await.is_err() {
                break;
            }
        }
    });
}

/// One image to the image host with this install's key.
async fn upload_bytes(bytes: Vec<u8>) -> Result<String, ()> {
    let key = service().image_host_key().await.map_err(|e| {
        log::warn!("signature: no image host key: {e}");
    })?;
    let host = hyperbox_signature::HttpImageHost::new(&key).map_err(|_| ())?;
    host.upload(bytes).await.map(|h| h.url).map_err(|e| {
        log::info!("signature: the upload failed: {e}");
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_hosted_images_of_a_design() {
        let a = format!("{}{}.png", hyperbox_signature::IMAGE_HOST, "a".repeat(64));
        let b = format!("{}{}.jpg", hyperbox_signature::IMAGE_HOST, "b".repeat(64));
        let html = format!(
            "<img src=\"{a}\"><img src='{b}'><img src=\"{a}\"><img src=\"https://example.com/x.png\"><img src=\"{}zz.png\">",
            hyperbox_signature::IMAGE_HOST
        );
        assert_eq!(html_images(&html), [a.clone(), b]);
        let mut sig = edit::start("Lina Haddad", "lina@acme.example.com");
        sig.html = format!("<img src=\"{a}\">");
        sig.fields.logo = Some(Logo {
            url: a.clone(),
            width: 1,
            height: 1,
            size: LogoSize::M,
        });
        assert_eq!(image_urls(&sig), [a], "the logo once");
    }

    #[test]
    fn the_worker_draws_a_signature_and_its_glyphs() {
        let (tx, rx) = mpsc::channel();
        let (out_tx, out_rx) = mpsc::channel();
        let worker = std::thread::spawn(move || run_worker(rx, move |d| out_tx.send(d).is_ok()));
        let sig = edit::start("Lina Haddad", "lina@acme.example.com");
        for generation in 1..=3 {
            tx.send(Job::Render {
                generation,
                sig: Box::new(sig.clone()),
                images: Vec::new(),
            })
            .unwrap();
        }
        tx.send(Job::Glyphs).unwrap();
        drop(tx);
        worker.join().unwrap();
        let answers: Vec<Done> = out_rx.iter().collect();
        let last_render = answers
            .iter()
            .rev()
            .find_map(|d| match d {
                Done::Render(g, r) => Some((*g, r)),
                _ => None,
            })
            .unwrap();
        assert_eq!(last_render.0, 3, "the newest render always comes");
        assert!(last_render.1.light.contains("Lina Haddad"));
        let glyphs = answers.iter().find_map(|d| match d {
            Done::Glyphs(json) => Some(json.clone()),
            _ => None,
        });
        let glyphs: Value = serde_json::from_str(&glyphs.unwrap()).unwrap();
        assert!(
            glyphs["linkedin"]["field"]["dark"]
                .as_str()
                .unwrap()
                .starts_with("data:image/png;base64,")
        );
    }

    #[test]
    fn a_save_holds_the_mail_html() {
        let mut cache = IconCache::default();
        let (tx, rx) = mpsc::channel();
        let mut sig = edit::start("Lina Haddad", "lina@acme.example.com");
        sig.fields.links = vec![hyperbox_signature::Link {
            url: "github.com/lina".into(),
            label: None,
        }];
        answer(
            Job::Save {
                generation: 1,
                sig: Box::new(sig),
            },
            &mut cache,
            &move |d| tx.send(d).is_ok(),
        );
        let Ok(Done::Save(1, Ok((stored, icons)))) = rx.recv() else {
            panic!("no save");
        };
        assert_eq!(stored["v"], 2);
        assert!(
            stored[sender::MAIL_HTML]
                .as_str()
                .unwrap()
                .contains("Lina Haddad")
        );
        assert_eq!(icons.len(), 1, "the GitHub icon goes up");
        let back = Signature::from_stored(&stored).unwrap();
        assert_eq!(back.fields.name, "Lina Haddad");
    }
}

//! One AI run for a window: the part every AI feature shares (docs/adr/0024). A feature gives
//! its task, the answer's keys that start a step, an optional finish (its own work on the
//! answer, in the run's thread) and two callbacks on its QObject; this module runs the backend
//! on a thread of its own (never the GUI thread), gives a run with tools its own folder and removes
//! it, stops on request, drops what an old run sends, and reports what happens:
//! - `Update::Step`: what the run does now, by id ([`hyperbox_ai::steps`], or the feature's own);
//! - `Update::Line`: a line of the run's log (each tool call and how it ended, the end), also
//!   in the app's log;
//! - `Update::Stream`: the answer as the backend writes it (the last 32 KB, at most every
//!   150 ms).
//!
//! A feature with no tools and no work after the answer:
//!
//! ```ignore
//! let spec = Spec {
//!     backend,
//!     env: ai_run::env("", ""),
//!     task: Box::new(move |_| task),
//!     tools: false,
//!     answer_steps: &[("body", "writing")],
//!     finish: Box::new(|answer, _, _| Box::pin(async move { Ok(answer) })),
//! };
//! let started = self.as_mut().rust_mut().ai.start(qt, spec, Self::ai_update, Self::ai_done);
//! ```
//!
//! `ai_update` keeps the step, the log ([`add_line`]) and the stream in the object's
//! properties when [`Runs::is_current`]; `ai_done` starts with [`Runs::ended`]. The kit's
//! `AiLog` and `AiStep` (Hyperbox.Ui) show them.

use std::collections::HashMap;
use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::Arc;
use std::time::{Duration, Instant};

use cxx_qt::{CxxQtThread, Threading};
use hyperbox_ai::steps::Steps;
use hyperbox_ai::{AiBackend, AiError, Answer, Env, Event, FailKind, Task};
use tokio::sync::Notify;

/// What a run tells its window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Update {
    Step(&'static str),
    Line(String),
    Stream(String),
}

/// How a feature takes an update or the end of a run: a function of its QObject, with the
/// run's generation (compare it with [`Runs::is_current`]).
pub type OnUpdate<T> = fn(Pin<&mut T>, u64, Update);
pub type OnDone<T, R> = fn(Pin<&mut T>, u64, Option<Result<R, AiError>>);

/// The feature's work on the answer, in the run's thread: the answer, the run's folder (a run
/// with tools) and the way to report.
pub type Finish<T, R> = Box<
    dyn FnOnce(
            Answer,
            Option<PathBuf>,
            Tell<T>,
        ) -> Pin<Box<dyn Future<Output = Result<R, AiError>> + Send>>
        + Send,
>;

/// One run's request.
pub struct Spec<T: Threading, R> {
    pub backend: AiBackend,
    pub env: Env,
    /// The task; for a run with tools it gets the run's new folder (see
    /// `hyperbox_signature::ai::with_tools` for a brief that says so).
    pub task: Box<dyn FnOnce(Option<PathBuf>) -> Task + Send>,
    /// The agent's tools on: the run gets a folder of its own.
    pub tools: bool,
    /// The answer's keys that start a step: `("html", "layout")`.
    pub answer_steps: &'static [(&'static str, &'static str)],
    pub finish: Finish<T, R>,
}

/// The runs of one window: the generation on show and how to stop it. Dropped with its
/// window, it stops the run.
#[derive(Default)]
pub struct Runs {
    generation: u64,
    stop: Option<Arc<Notify>>,
}

impl Drop for Runs {
    fn drop(&mut self) {
        if let Some(stop) = self.stop.take() {
            stop.notify_one();
        }
    }
}

impl Runs {
    /// Whether `generation` is the run on show: anything an older run sends is dropped.
    pub fn is_current(&self, generation: u64) -> bool {
        generation == self.generation
    }

    /// Stops the run on show; what it still sends is dropped.
    pub fn stop(&mut self) {
        if let Some(stop) = self.stop.take() {
            stop.notify_one();
        }
        self.generation += 1;
    }

    /// The run of `generation` ended: true when it is the one on show.
    pub fn ended(&mut self, generation: u64) -> bool {
        let current = self.is_current(generation);
        if current {
            self.stop = None;
        }
        current
    }

    /// Starts a run (stopping the one before) and gives its generation. `done` gets `None` when
    /// it was stopped.
    pub fn start<T, R>(
        &mut self,
        qt: CxxQtThread<T>,
        spec: Spec<T, R>,
        update: OnUpdate<T>,
        done: OnDone<T, R>,
    ) -> Result<u64, AiError>
    where
        T: Threading + 'static,
        R: Send + 'static,
    {
        self.stop();
        let stop = Arc::new(Notify::new());
        self.stop = Some(stop.clone());
        let generation = self.generation;
        let spawned = std::thread::Builder::new()
            .name("ai-run".into())
            .spawn(move || {
                let tell = Tell {
                    qt: qt.clone(),
                    generation,
                    update,
                };
                let result = match tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                {
                    Ok(runtime) => runtime.block_on(async move {
                        tokio::select! {
                            result = run(spec, &tell) => Some(result),
                            // Dropping the run stops the backend.
                            _ = stop.notified() => None,
                        }
                    }),
                    Err(_) => Some(Err(AiError::Failed(FailKind::CouldNotStart))),
                };
                let _ = qt.queue(move |object| done(object, generation, result));
            });
        match spawned {
            Ok(_) => Ok(generation),
            Err(_) => {
                self.stop = None;
                Err(AiError::Failed(FailKind::CouldNotStart))
            }
        }
    }
}

/// Sends a run's updates to its window from the run's thread.
pub struct Tell<T: Threading> {
    qt: CxxQtThread<T>,
    generation: u64,
    update: OnUpdate<T>,
}

impl<T: Threading + 'static> Tell<T> {
    pub fn line(&self, line: String) {
        log::info!("ai: {line}");
        self.send(Update::Line(line));
    }

    pub fn step(&self, step: &'static str) {
        self.send(Update::Step(step));
    }

    fn send(&self, what: Update) {
        let (generation, update) = (self.generation, self.update);
        let _ = self
            .qt
            .queue(move |object| update(object, generation, what));
    }
}

/// A new folder for one run with tools, under Hyperbox's AI folder; removed when it drops.
fn run_folder() -> std::io::Result<tempfile::TempDir> {
    let root = hyperbox_core::profile::home().join("ai").join("runs");
    std::fs::create_dir_all(&root)?;
    tempfile::Builder::new().prefix("run-").tempdir_in(root)
}

/// The run itself: the backend's events to the window, then the feature's finish.
async fn run<T: Threading + 'static, R>(spec: Spec<T, R>, tell: &Tell<T>) -> Result<R, AiError> {
    let name = spec.backend.name();
    let folder = if spec.tools {
        Some(run_folder().map_err(|_| {
            tell.line("Hyperbox could not make the run's folder.".into());
            AiError::Failed(FailKind::CouldNotStart)
        })?)
    } else {
        None
    };
    let path = folder.as_ref().map(|f| f.path().to_owned());
    let task = (spec.task)(path.clone());
    let mut events = hyperbox_ai::driver(spec.backend, spec.env).run(task);
    let mut steps = Steps::new(spec.answer_steps);
    let mut stream = String::new();
    let mut sent = Instant::now();
    let answer = loop {
        let Some(event) = events.next().await else {
            break Err(AiError::Failed(FailKind::ToolError));
        };
        if let Some(step) = steps.on(&event) {
            tell.step(step);
        }
        match event {
            Event::Started => tell.line(format!("{name} started.")),
            Event::Tool { name, detail } => tell.line(format!("→ {name}  {detail}")),
            Event::ToolDone { ok, output } => {
                let output: String = output.chars().take(240).collect();
                tell.line(format!("  {} {output}", if ok { "✓" } else { "✗" }));
            }
            Event::Retrying { attempt, .. } => {
                tell.line(format!(
                    "The provider is busy; {name} tries again (try {attempt})."
                ));
            }
            Event::Delta(piece) => {
                stream.push_str(&piece);
                if stream.len() > 40 << 10 {
                    let cut = stream.len() - (32 << 10);
                    let cut = (cut..stream.len())
                        .find(|i| stream.is_char_boundary(*i))
                        .unwrap_or(stream.len());
                    stream.drain(..cut);
                }
                if sent.elapsed() > Duration::from_millis(150) {
                    sent = Instant::now();
                    tell.send(Update::Stream(stream.clone()));
                }
            }
            Event::Activity => {}
            Event::Finished(result) => break result,
        }
    };
    tell.send(Update::Stream(stream));
    let answer = answer.inspect_err(|e| tell.line(format!("{name} ended: {e}.")))?;
    tell.line(format!(
        "{name} answered ({} characters).",
        answer.value.to_string().len()
    ));
    let result = (spec.finish)(answer, path, tell.clone()).await;
    drop(folder);
    result
}

impl<T: Threading> Clone for Tell<T> {
    fn clone(&self) -> Tell<T> {
        Tell {
            qt: self.qt.clone(),
            generation: self.generation,
            update: self.update,
        }
    }
}

/// What a window says after a failed run, by the backend's name; `thing` is what the run
/// makes ("signature": "Codex gave no signature Hyperbox can use").
pub fn error_text(backend: &str, error: &AiError, thing: &str) -> String {
    match error {
        AiError::NotInstalled => {
            format!(
                "Hyperbox cannot start {backend}. Install it, or correct its command in Settings › AI."
            )
        }
        AiError::NotSignedIn => {
            format!("{backend} is not signed in. Sign in to it in a terminal, then try again.")
        }
        AiError::RateLimited { .. } => {
            format!("{backend} reached its usage limit. Try again later.")
        }
        AiError::Overloaded { .. } => "The AI service is busy. Try again in a minute.".into(),
        AiError::Timeout { .. } => format!("{backend} took too long to answer. Try again."),
        AiError::Failed(FailKind::Outdated) => {
            format!("{backend} is too old for Hyperbox. Update it, then try again.")
        }
        AiError::NoAnswer | AiError::InvalidAnswer(_) | AiError::Failed(FailKind::BadOutput) => {
            format!("{backend} gave no {thing} Hyperbox can use. Try again.")
        }
        _ => format!("{backend} stopped with an error. Try again."),
    }
}

/// How the AI backends are found: the usual folders, or only the folders a test gives (so a
/// real backend is never found or started in a test), or the person's own commands (Settings › AI ›
/// Advanced): `{ "<backend id>": "<command>" }`.
pub fn env(search_path: &str, commands: &str) -> Env {
    let work_root = hyperbox_core::profile::home().join("ai");
    let env = if search_path.is_empty() {
        Env::new(work_root)
    } else {
        Env::with_search_path(work_root, std::env::split_paths(search_path).collect())
    };
    commands_by_backend(commands)
        .into_iter()
        .fold(env, |env, (backend, command)| {
            env.with_command(backend, &command)
        })
}

/// The commands of the setting; one that cannot be read counts as not set.
pub fn commands_by_backend(json: &str) -> HashMap<AiBackend, String> {
    serde_json::from_str::<HashMap<String, String>>(json)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|(id, command)| Some((AiBackend::from_id(&id)?, command)))
        .collect()
}

/// The chosen backend (Settings › AI), or the first one on this computer.
pub fn pick_backend(id: &str, env: &Env) -> AiBackend {
    AiBackend::from_id(id)
        .or_else(|| AiBackend::ALL.into_iter().find(|b| env.program(*b).is_ok()))
        .unwrap_or(AiBackend::ClaudeCode)
}

/// One log for a window: the lines of the run on show, the last 48 KB.
pub fn add_line(log: &str, line: &str) -> String {
    let mut log = log.to_owned();
    if log.len() > 64 << 10 {
        let cut = log.len() - (48 << 10);
        let cut = (cut..log.len())
            .find(|i| log.is_char_boundary(*i))
            .unwrap_or(log.len());
        log.drain(..cut);
    }
    if !log.is_empty() {
        log.push('\n');
    }
    log.push_str(line);
    log
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stopped_run_is_no_longer_current() {
        let mut runs = Runs::default();
        let first = runs.generation;
        runs.stop = Some(Arc::new(Notify::new()));
        runs.stop();
        assert!(runs.stop.is_none());
        assert!(
            !runs.is_current(first),
            "what the stopped run sends is dropped"
        );
        assert!(!runs.ended(first));
        let next = runs.generation;
        runs.stop = Some(Arc::new(Notify::new()));
        assert!(runs.ended(next));
        assert!(runs.stop.is_none());
    }

    #[test]
    fn error_texts_name_the_backend_and_the_next_step() {
        assert_eq!(
            error_text("Claude Code", &AiError::NotSignedIn, "signature"),
            "Claude Code is not signed in. Sign in to it in a terminal, then try again."
        );
        assert_eq!(
            error_text("Codex", &AiError::NoAnswer, "reply"),
            "Codex gave no reply Hyperbox can use. Try again."
        );
        for e in [
            AiError::NotInstalled,
            AiError::InvalidAnswer("x".into()),
            AiError::Timeout { idle: true },
            AiError::Failed(FailKind::ToolError),
        ] {
            let text = error_text("Codex", &e, "signature");
            assert!(text.ends_with('.') && !text.contains("we "), "{text}");
            assert!(!text.contains('\''), "no contractions: {text}");
        }
    }

    #[test]
    fn an_empty_choice_is_the_first_backend_found() {
        let none = Env::with_search_path("/nonexistent", Vec::new());
        assert_eq!(pick_backend("", &none), AiBackend::ClaudeCode);
        assert_eq!(pick_backend("codex", &none), AiBackend::Codex);
    }

    #[test]
    fn the_log_keeps_its_end() {
        let mut log = String::new();
        for i in 0..4000 {
            log = add_line(&log, &format!("line {i} {}", "é".repeat(10)));
        }
        assert!(log.len() <= 64 << 10);
        assert!(log.ends_with(&format!("line 3999 {}", "é".repeat(10))));
    }
}

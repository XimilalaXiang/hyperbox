//! AI in Hyperbox (docs/adr/0024): runs the person's own AI backend on this computer (Claude
//! Code or Codex, a command-line agent with its own sign-in), for one task at a time, and reads
//! its answer as JSON. "Backend" is the agent; "tools" are what an agent uses (the shell, the
//! web, files): a run has none unless its task gives it a workspace.
//!
//! - [`driver`] gives the [`Driver`] of an [`AiBackend`]: its [`Driver::status`] (installed,
//!   version, signed in) and [`Driver::run`].
//! - A [`Task`] has Hyperbox's instructions, the prompt (sent on stdin), a JSON Schema for the
//!   answer, the model, the [`Limits`] and an optional workspace (the agent's tools on).
//! - A [`Run`] streams [`Event`]s (the steps of the agent and its tool calls) and ends with the
//!   [`Answer`] or an [`AiError`] that says what the person can do. Stop it with
//!   [`Run::stop`] or a [`StopHandle`]; dropping it stops it too, and no process of it is left
//!   behind.
//! - [`steps::Steps`] turns the events into the step a window shows ("Searching the web").
//!
//! A run without a workspace is isolated: no file, command, web or MCP tools, no hooks or
//! plugins, no saved session, and an empty working folder of Hyperbox's.

mod acp;
mod backend;
mod claude;
mod codex;
mod command;
mod env;
mod error;
mod opencode;
mod run;
mod status;
pub mod steps;
mod task;

use std::pin::Pin;

pub use backend::{AiBackend, ModelChoice};
pub use command::{Command, Missing, Program};
pub use env::Env;
pub use error::{AiError, FailKind};
pub use run::{Event, RetryReason, Run, StopHandle};
pub use status::{BackendStatus, Install, ModelOption, SignIn};
pub use task::{Answer, Limits, Task};

pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// What drives one AI backend's program. A new kind of backend (an ACP agent) is a new
/// implementation; callers keep using this trait.
pub trait Driver: Send + Sync {
    fn backend(&self) -> AiBackend;

    /// Is the backend installed, which version, is it signed in. Takes up to some seconds (it
    /// starts the backend twice); call it off the GUI thread and keep the answer for a while.
    fn status(&self) -> BoxFuture<'_, BackendStatus>;

    /// Whether this backend loads its model list dynamically rather than from
    /// [`AiBackend::models`] alone.
    fn has_dynamic_models(&self) -> bool {
        false
    }

    /// Dynamic model choices for this backend, or empty when [`AiBackend::models`] is complete.
    /// Callers should invoke this only when the model picker needs the list for a selected
    /// backend and cache the answer, since some agents create a session to report their models.
    fn models(&self) -> BoxFuture<'_, Vec<ModelOption>> {
        Box::pin(async { Vec::new() })
    }

    /// Starts the task. Must be called inside a Tokio runtime. A backend that is not installed
    /// gives a run that finishes at once with [`AiError::NotInstalled`].
    fn run(&self, task: Task) -> Run;
}

/// The driver of `backend`.
pub fn driver(backend: AiBackend, env: Env) -> Box<dyn Driver> {
    match backend {
        AiBackend::ClaudeCode => Box::new(claude::Claude { env }),
        AiBackend::Codex => Box::new(codex::Codex { env }),
        AiBackend::OpenCode => Box::new(opencode::OpenCode { env }),
    }
}

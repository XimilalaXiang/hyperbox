//! Is the backend installed, which version, and is it signed in.

use std::path::PathBuf;

use crate::backend::AiBackend;
use crate::command::Missing;

/// One model option reported by an ACP backend's session setup.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelOption {
    pub id: Option<String>,
    pub name: String,
}

/// What Settings › AI shows for one backend.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackendStatus {
    pub backend: AiBackend,
    /// `None` when Hyperbox cannot find the backend.
    pub install: Option<Install>,
    /// Why there is no `install`.
    pub missing: Option<Missing>,
    pub signed_in: SignIn,
    /// Models discovered dynamically from the backend (empty when the backend uses static choices).
    pub models: Vec<ModelOption>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Install {
    pub path: PathBuf,
    /// The backend's version (`2.1.285`), when it says.
    pub version: Option<String>,
}

/// The backend's own sign-in. Hyperbox never reads or stores the account.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignIn {
    Yes,
    No,
    /// The check did not answer in time, or its answer was not clear.
    Unknown,
}

impl BackendStatus {
    pub(crate) fn not_installed(backend: AiBackend, missing: Missing) -> BackendStatus {
        BackendStatus {
            backend,
            install: None,
            missing: Some(missing),
            signed_in: SignIn::Unknown,
            models: Vec::new(),
        }
    }

    pub(crate) fn installed(
        backend: AiBackend,
        path: PathBuf,
        version: Option<String>,
        signed_in: SignIn,
    ) -> BackendStatus {
        BackendStatus {
            backend,
            install: Some(Install { path, version }),
            missing: None,
            signed_in,
            models: Vec::new(),
        }
    }

    /// Installed and signed in: Hyperbox can run tasks with it.
    pub fn ready(&self) -> bool {
        self.install.is_some() && self.signed_in == SignIn::Yes
    }
}

/// The first word that looks like a version: `2.1.285 (Claude Code)`, `codex-cli 0.150.0`.
pub(crate) fn parse_version(output: &str) -> Option<String> {
    output
        .split_whitespace()
        .map(|word| word.trim_start_matches('v'))
        .find(|word| {
            word.starts_with(|c: char| c.is_ascii_digit())
                && word.contains('.')
                && word.len() <= 32
                && word
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '+'))
        })
        .map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions() {
        assert_eq!(
            parse_version("2.1.285 (Claude Code)\n"),
            Some("2.1.285".into())
        );
        assert_eq!(parse_version("codex-cli 0.150.0"), Some("0.150.0".into()));
        assert_eq!(
            parse_version("codex-cli v0.9.1-alpha.2"),
            Some("0.9.1-alpha.2".into())
        );
        assert_eq!(parse_version("no version here"), None);
    }
}

//! The AI backends that Hyperbox can run, and the models each one offers.

/// An AI backend: a command-line agent on this computer (Claude Code, Codex), signed in by the
/// person. Later backends (ACP agents such as Gemini CLI) add a variant and a [`crate::Driver`];
/// callers that go through [`crate::driver`] do not change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum AiBackend {
    /// Anthropic's Claude Code (`claude`).
    ClaudeCode,
    /// OpenAI's Codex CLI (`codex`).
    Codex,
    /// OpenCode (`opencode`) over ACP.
    OpenCode,
}

/// One model the person can pick in Settings › AI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelChoice {
    /// What Hyperbox passes to the backend (`--model`). `None` is the backend's own default.
    pub id: Option<&'static str>,
    /// The name Settings shows.
    pub name: &'static str,
}

impl AiBackend {
    pub const ALL: [AiBackend; 3] = [AiBackend::ClaudeCode, AiBackend::Codex, AiBackend::OpenCode];

    /// The stable id for settings and logs.
    pub fn id(self) -> &'static str {
        match self {
            AiBackend::ClaudeCode => "claude",
            AiBackend::Codex => "codex",
            AiBackend::OpenCode => "opencode",
        }
    }

    pub fn from_id(id: &str) -> Option<AiBackend> {
        AiBackend::ALL
            .into_iter()
            .find(|backend| backend.id() == id)
    }

    /// The product name for the UI ("Claude Code is writing a signature…").
    pub fn name(self) -> &'static str {
        match self {
            AiBackend::ClaudeCode => "Claude Code",
            AiBackend::Codex => "Codex",
            AiBackend::OpenCode => "OpenCode",
        }
    }

    /// The executable's file name.
    pub fn program(self) -> &'static str {
        match self {
            AiBackend::ClaudeCode => "claude",
            AiBackend::Codex => "codex",
            AiBackend::OpenCode => "opencode",
        }
    }

    /// The models Settings offers, the backend's default first.
    ///
    /// Claude takes aliases, which follow the newest model of each family and work with a
    /// subscription, Bedrock and Vertex alike. Codex's list changes with each release and
    /// each account; these are the current ones, and the default is always safe. OpenCode
    /// reports its configured models dynamically over ACP, falling back to Default before the
    /// first probe.
    pub fn models(self) -> &'static [ModelChoice] {
        match self {
            AiBackend::ClaudeCode => &[
                ModelChoice {
                    id: None,
                    name: "Default",
                },
                ModelChoice {
                    id: Some("sonnet"),
                    name: "Sonnet",
                },
                ModelChoice {
                    id: Some("opus"),
                    name: "Opus",
                },
                ModelChoice {
                    id: Some("haiku"),
                    name: "Haiku",
                },
            ],
            AiBackend::Codex => &[
                ModelChoice {
                    id: None,
                    name: "Default",
                },
                ModelChoice {
                    id: Some("gpt-5.6-terra"),
                    name: "GPT-5.6 Terra",
                },
                ModelChoice {
                    id: Some("gpt-5.5"),
                    name: "GPT-5.5",
                },
                ModelChoice {
                    id: Some("gpt-5.4"),
                    name: "GPT-5.4",
                },
                ModelChoice {
                    id: Some("gpt-5.4-mini"),
                    name: "GPT-5.4 Mini",
                },
            ],
            AiBackend::OpenCode => &[ModelChoice {
                id: None,
                name: "Default",
            }],
        }
    }
}

/// A model name goes on the command line, so it must look like one: never a flag, never a
/// shell or TOML special character.
pub(crate) fn valid_model(model: &str) -> bool {
    !model.is_empty()
        && model.len() <= 128
        && !model.starts_with('-')
        && model.chars().all(|c| {
            c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | ':' | '/' | '[' | ']' | '@')
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_round_trip() {
        for backend in AiBackend::ALL {
            assert_eq!(AiBackend::from_id(backend.id()), Some(backend));
            assert_eq!(backend.models()[0].id, None);
        }
        assert_eq!(AiBackend::from_id("gemini"), None);
    }

    #[test]
    fn model_names_cannot_be_flags() {
        assert!(valid_model("sonnet"));
        assert!(valid_model("claude-opus-4-1[1m]"));
        assert!(valid_model("gpt-5.4-mini"));
        assert!(!valid_model("--dangerously-skip-permissions"));
        assert!(!valid_model("a b"));
        assert!(!valid_model("x\"y"));
        assert!(!valid_model(""));
    }
}

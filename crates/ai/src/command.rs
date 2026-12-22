//! The command a person sets for a backend, read as a terminal reads it: variables first, then
//! the program, then arguments that go before Hyperbox's own (`API_URL=https://… ~/bin/claude`,
//! `mise x -- opencode`). Without a program it only sets variables. No shell runs it, so `$NAME`,
//! `|` and `&&` have no meaning here.

use std::ffi::OsString;
use std::path::PathBuf;

/// A program to start, and what its command gives it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Program {
    pub path: PathBuf,
    /// Before the arguments of the backend itself.
    pub args: Vec<OsString>,
    pub vars: Vec<(OsString, OsString)>,
}

impl From<PathBuf> for Program {
    fn from(path: PathBuf) -> Program {
        Program {
            path,
            args: Vec::new(),
            vars: Vec::new(),
        }
    }
}

/// Why there is no program to start.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Missing {
    /// The backend is in none of the folders, and the person set no program.
    NotInstalled,
    /// The command has a quote that does not end.
    Unreadable,
    /// The command's program is not a file that can run.
    NoProgram(String),
}

/// A command in its parts.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Command {
    pub vars: Vec<(String, String)>,
    pub program: Option<String>,
    pub args: Vec<String>,
}

impl Command {
    /// `None` when a quote does not end.
    pub fn parse(text: &str) -> Option<Command> {
        // A backslash in a Windows path is a separator, not an escape.
        let mut words = split(text, cfg!(unix))?.into_iter().peekable();
        let mut command = Command::default();
        while let Some(pair) = words.peek().and_then(|word| assignment(word)) {
            command.vars.push(pair);
            words.next();
        }
        command.program = words.next();
        command.args = words.collect();
        Some(command)
    }
}

/// `NAME=value`, with a name that a shell takes.
fn assignment(word: &str) -> Option<(String, String)> {
    let (name, value) = word.split_once('=')?;
    let valid = name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    valid.then(|| (name.to_owned(), value.to_owned()))
}

/// The words of `text`: spaces separate them, quotes keep them together, and with `escapes` a
/// backslash takes the next character as it is (not inside single quotes).
fn split(text: &str, escapes: bool) -> Option<Vec<String>> {
    let mut words = Vec::new();
    // `None` between words: `""` is a word too.
    let mut word: Option<String> = None;
    let mut quote: Option<char> = None;
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (None, '\'' | '"') => {
                quote = Some(c);
                word.get_or_insert_default();
            }
            (None, c) if c.is_whitespace() => words.extend(word.take()),
            (None | Some('"'), '\\') if escapes => {
                let next = chars.next()?;
                let word = word.get_or_insert_default();
                // Inside double quotes only these are escaped, as in a shell.
                if quote.is_some() && !matches!(next, '"' | '\\' | '$' | '`') {
                    word.push('\\');
                }
                word.push(next);
            }
            (_, c) => word.get_or_insert_default().push(c),
        }
    }
    if quote.is_some() {
        return None;
    }
    words.extend(word);
    Some(words)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(text: &str) -> Vec<String> {
        split(text, true).unwrap()
    }

    #[test]
    fn words_are_split_as_in_a_shell() {
        assert_eq!(
            words("  mise x --  opencode "),
            ["mise", "x", "--", "opencode"]
        );
        assert_eq!(
            words(r#""/opt/My Tools/claude" -a"#),
            ["/opt/My Tools/claude", "-a"]
        );
        assert_eq!(words(r"/opt/My\ Tools/claude"), ["/opt/My Tools/claude"]);
        assert_eq!(
            words(r#"A='x "y" \z' B="q\"r\n""#),
            [r#"A=x "y" \z"#, r#"B=q"r\n"#]
        );
        assert_eq!(words("''"), [""]);
        assert!(words("   ").is_empty());
        for open in ["'x", "\"x", "a\\"] {
            assert_eq!(split(open, true), None, "{open}");
        }
        // Windows.
        assert_eq!(
            split(r#""C:\My Tools\opencode.exe" -a"#, false).unwrap(),
            [r"C:\My Tools\opencode.exe", "-a"]
        );
    }

    #[test]
    fn variables_come_before_the_program() {
        let command =
            Command::parse("URL=https://a.example/?x=1 _B= ~/bin/claude --c=1 D=2").unwrap();
        assert_eq!(
            command.vars,
            [
                ("URL".to_owned(), "https://a.example/?x=1".to_owned()),
                ("_B".to_owned(), String::new())
            ]
        );
        assert_eq!(command.program.as_deref(), Some("~/bin/claude"));
        assert_eq!(command.args, ["--c=1", "D=2"]);

        assert_eq!(Command::parse("A=1").unwrap().program, None);
        assert_eq!(Command::parse("").unwrap(), Command::default());
        // Not a name: it is the program.
        assert_eq!(
            Command::parse("1A=1").unwrap().program.as_deref(),
            Some("1A=1")
        );
    }
}

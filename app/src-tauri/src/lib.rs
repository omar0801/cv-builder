//! CV Builder's back end: everything the window asks for, in Rust.
//!
//! The page calls one Tauri command, `call`, with a command name and its arguments; `commands`
//! runs it and answers with JSON. Errors the user can act on are `UserError`s, worded for them.

pub mod ai;
pub mod commands;
pub mod compose;
pub mod cvread;
pub mod demo;
pub mod glass;
pub mod jobs;
pub mod latex;
pub mod material;
pub mod paths;
pub mod pdf;
pub mod selftest;
pub mod settings;
pub mod tailor;

/// A problem the user can fix; the message is shown as it is.
#[derive(Debug, Clone, PartialEq)]
pub struct UserError(pub String);

impl std::fmt::Display for UserError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for UserError {}

pub type Result<T> = std::result::Result<T, UserError>;

/// Shorthand for an error the user sees.
pub fn user<T>(message: impl Into<String>) -> Result<T> {
    Err(UserError(message.into()))
}

/// For file errors the user can do little about: say what failed, keep the detail for the log.
pub fn io_err(what: &str) -> impl Fn(std::io::Error) -> UserError + '_ {
    move |e| {
        eprintln!("{what}: {e}");
        UserError(format!("{what}. {e}"))
    }
}

/// Strings in Python's `len()` sense: characters, not bytes.
pub(crate) fn char_len(s: &str) -> usize {
    s.chars().count()
}

/// The first `n` characters of `s`.
pub(crate) fn take_chars(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

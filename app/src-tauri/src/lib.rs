//! CV Builder's back end: everything the window asks for, in Rust.
//!
//! The page calls one Tauri command, `call`, with a command name and its arguments; `commands`
//! runs it and answers with JSON. Errors the user can act on are `UserError`s, worded for them.

pub mod ai;
pub mod commands;
pub mod compose;
pub mod cvread;
pub mod demo;
pub mod jobs;
pub mod latex;
pub mod material;
pub mod paths;
pub mod pdf;
pub mod reply;
pub mod selftest;
pub mod settings;
pub mod tailor;
mod technical;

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
        UserError(format!("{what}. Check the disk is not full and that nothing else has the file open, then try again."))
    }
}

/// Write a file beside its place and swap it in, so a full disk or a crash cannot leave half of it.
pub(crate) fn write_safely(path: &std::path::Path, body: impl AsRef<[u8]>) -> std::io::Result<()> {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".tmp");
    let tmp = path.with_file_name(name);
    std::fs::write(&tmp, body).and_then(|()| std::fs::rename(&tmp, path)).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

/// Strings in Python's `len()` sense: characters, not bytes.
pub(crate) fn char_len(s: &str) -> usize {
    s.chars().count()
}

/// The first `n` characters of `s`.
pub(crate) fn take_chars(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

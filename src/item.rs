//! One line the launcher can show: its text, the same text folded for matching, how often it was picked, what picking it does.

use crate::fold::fold;

pub enum Action {
    /// A `.desktop` app: its raw `Exec`, run through `exec::argv` only when picked.
    App { exec: String, terminal: bool, dir: Option<String>, file: String },
    /// A program found in `PATH`, run by name; `dir` is the index in `cmds::path_dirs()` where the scan found it.
    Cmd { dir: usize },
    /// An X window, raised through the window manager.
    Win(u32),
    /// A dmenu line: picking prints it.
    Line,
}

pub struct Item {
    pub name: String,
    /// Shown dimmed after the name: generic name, window class.
    pub sub: String,
    pub fname: String,
    pub fsub: String,
    /// Folded keywords: matched, never shown.
    pub fkeys: String,
    /// Key in the history file; empty for items without history.
    pub key: String,
    pub uses: u32,
    pub action: Action,
}

impl Item {
    pub fn new(name: String, sub: String, keys: &str, key: String, action: Action) -> Self {
        // Most names are ASCII (all of PATH): lowercasing is the whole fold for them, without a char at a time.
        let f = |s: &str| if s.is_ascii() { s.to_ascii_lowercase() } else { fold(s).into_iter().collect() };
        Item { fname: f(&name), fsub: f(&sub), fkeys: f(keys), name, sub, key, uses: 0, action }
    }
}

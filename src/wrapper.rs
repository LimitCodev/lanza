//! What a shell script hands over to: `~/.local/bin/docker` may be three lines that end in `exec podman "$@"`. Only its last line is
//! read, and only when it says so plainly: what the lines before it decide is not guessed. Nothing is run.

use crate::sys::prelude::*;
use crate::sys::{env, path::Path};
use crate::{cache::try_bytes, out};

/// The most read of a script.
const MAX: u64 = 1 << 15;

/// Says it of the script `p`, when it is such a one.
pub fn note(p: &str) -> Option<String> {
    let b = try_bytes(Path::new(p), MAX).ok()?;
    // What a download that failed leaves behind. A shell runs both all the same.
    if b.is_empty() {
        return Some("it is empty: starting it does nothing".into());
    }
    if b.trim_ascii_start().starts_with(b"<") {
        return Some("it starts as a web page does, and not as a program".into());
    }
    let to = target(str::from_utf8(&b).ok()?, env::var("HOME").ok().as_deref())?;
    let gone = to.starts_with('/') && matches!(Path::new(&to).try_exists(), Ok(false));
    Some(format!("a script that ends in exec {}{}", out::name(&to), if gone { ", which is not there" } else { "" }))
}

/// The program that the last line of the shell script `text` starts in its place.
fn target(text: &str, home: Option<&str>) -> Option<String> {
    let shell = |w: &str| matches!(w.rsplit('/').next(), Some("sh" | "bash" | "dash" | "ash" | "ksh" | "zsh"));
    if !text.lines().next()?.strip_prefix("#!")?.split_whitespace().any(shell) {
        return None;
    }
    let comment = |l: &str| l.trim_start().starts_with('#');
    let mut lines = text.lines().rev().skip_while(|l| l.trim().is_empty() || comment(l));
    // Not indented: it is no branch of an `if`, whose `fi` would come after it anyway.
    let line = lines.next()?.strip_prefix("exec ")?.trim_start();
    if lines.next().is_some_and(|l| !comment(l) && l.trim_end().ends_with(['\\', '|', '&'])) {
        return None;
    }
    let (word, plain) = (first(line)?, line.starts_with('~'));
    let under = |h: &str| Some(format!("{}/{}", home?, word.strip_prefix(h)?));
    let word = under("$HOME/").or_else(|| under("${HOME}/")).or_else(|| under("~/").filter(|_| plain)).unwrap_or(word);
    // Options of `exec` itself, what only the shell can tell, and what depends on the directory it is started from.
    let unknown = word.starts_with(['-', '~']) || word.contains(['$', '`', '\\', '*', '?', '[', '{', '(', '=']);
    let relative = word.contains('/') && !word.starts_with('/');
    (!word.is_empty() && !unknown && !relative).then_some(word)
}

/// The first word of a command, without its quotes; `None` for a redirection, or where a quote hides a `$`.
fn first(line: &str) -> Option<String> {
    let (mut word, mut quote) = (String::new(), None);
    for c in line.chars() {
        match (quote, c) {
            (None, '"' | '\'') => quote = Some(c),
            (Some(q), _) if c == q => quote = None,
            (None, ' ' | '\t' | ';' | '&' | '|') => break,
            (None, '<' | '>') | (Some('\''), '$') => return None,
            _ => word.push(c),
        }
    }
    Some(word)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(rest: &str) -> String {
        target(&format!("#!/bin/sh\n{rest}"), Some("/home/me")).unwrap_or("-".into())
    }

    #[test]
    fn the_program_of_the_last_line() {
        assert_eq!(of("exec /usr/bin/podman \"$@\"\n"), "/usr/bin/podman");
        assert_eq!(of("# why\n[ -e /x ] || echo no >&2\nexec podman \"$@\"\n\n# end\n"), "podman");
        assert_eq!(of("exec '/opt/a b/x' \"$@\""), "/opt/a b/x");
        for home in ["\"$HOME/bin/x\"", "\"$HOME\"/bin/x", "${HOME}/bin/x", "~/bin/x"] {
            assert_eq!(of(&format!("exec {home} \"$@\"")), "/home/me/bin/x", "{home}");
        }
        assert_eq!(target("#!/usr/bin/env -S bash -e\nexec less", None).as_deref(), Some("less"));
    }

    #[test]
    fn what_only_the_shell_can_tell_is_not_said() {
        for line in [
            "exec \"$@\"",
            "exec $VAR/x",
            "exec -a name x",
            "exec > log",
            "exec 3>&1",
            "exec ./x",
            "exec bin/x",
            "exec \"~/x\"",
            "exec '$HOME/x'",
            "exec $(which x)",
            "exec",
            "exec ",
            "if y; then\n  exec x\nfi",
            "  exec x",
            "y && \\\nexec x",
            "y ||\nexec x",
            "exec x\necho after",
        ] {
            assert_eq!(of(line), "-", "{line}");
        }
        assert_eq!(target("#!/usr/bin/python3\nexec x", None), None);
        assert_eq!(target("exec x", None), None);
        assert_eq!(target("#!/bin/sh\nexec $HOME/x", None), None);
    }
}

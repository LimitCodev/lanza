//! What is shown of a command or an address, which can have a password in it: the program, and the files that it clearly names.

use crate::sys::prelude::*;

/// Programs that fetch another one and run it: that name is their first word.
const FETCH: [&str; 3] = ["npx", "bunx", "uvx"];

/// What a program that another one runs ends in.
const SCRIPTS: [&str; 14] =
    ["js", "mjs", "cjs", "ts", "mts", "cts", "py", "sh", "bash", "zsh", "fish", "rb", "pl", "ps1"];

/// The machine of an address. What follows it can be a key, and what is before it a password.
pub fn site(url: &str) -> String {
    let (scheme, rest) = url.split_once("://").unwrap_or(("", url));
    let (before, after) = rest.split_at(rest.find(['/', '?', '#', '\\']).unwrap_or(rest.len()));
    let host = before.rsplit('@').next().unwrap_or_default();
    let (name, port) = host.split_once(':').unwrap_or((host, "0"));
    let number = !port.is_empty() && port.bytes().all(|c| c.is_ascii_digit());
    match (word(name), word(scheme)) {
        // A password with a `/` ends before its `@`.
        (Some(_), Some(s)) if number && host.len() < 100 && !after.contains('@') => format!("calls {s}://{host}"),
        _ => "calls an address that is not shown".into(),
    }
}

/// `w` when it is the name of a file, a package or a program and nothing else.
pub fn word(w: &str) -> Option<&str> {
    let plain = |c: char| c.is_alphanumeric() || "/._-@~$+{}".contains(c);
    (!w.is_empty() && w.len() < 200 && w.chars().all(plain)).then_some(w)
}

/// What to say of a command, and the program to look up; `shell` when one reads `line`, which then has several words. With
/// `args` the line is the name of a program, whatever is in it. What is not shown is told to be there.
pub fn command(line: &str, args: &[String], shell: bool) -> (String, Option<String>) {
    let words = if shell && args.is_empty() { split(line) } else { vec![(line.to_owned(), true)] };
    let first = words.iter().position(|(w, quoted)| *quoted || !variable(w)).unwrap_or(words.len());
    let words: Vec<String> = words.into_iter().map(|w| w.0).collect();
    let Some(program) = words.get(first).filter(|p| word(p).is_some()) else {
        return ("starts what is not shown here".into(), None);
    };
    let fetches = FETCH.iter().any(|f| program.rsplit('/').next() == Some(f));
    let said = format!("starts {program}{}", rest(words[first + 1..].iter().chain(args), fetches, first > 0));
    // Where programs are looked for can have another one with that name.
    let path = words[..first].iter().any(|w| w.starts_with("PATH="));
    let known = program.starts_with('/') || !path && !program.contains(['$', '~', '/']);
    (said, known.then(|| program.clone()))
}

/// The words after a program that clearly are files, and that there are others.
pub fn rest<'w>(words: impl Iterator<Item = &'w String>, mut fetches: bool, mut more: bool) -> String {
    let (mut said, mut value) = (String::new(), false);
    for w in words {
        let script = w.rsplit_once('.').is_some_and(|(_, end)| SCRIPTS.contains(&end));
        let path = ["/", "./", "../", "~/", "$"].iter().any(|p| w.starts_with(p)) && w.contains('/');
        let option = w.starts_with('-');
        // The word after an option can be its value, and a password.
        let named = !option && (script || !value && (path || fetches));
        fetches &= option || value;
        value = option && !w.contains('=') && !["-y", "--yes"].contains(&&**w);
        match word(w).filter(|_| named) {
            Some(w) => said = said + " " + w,
            None => more = true,
        }
    }
    if more {
        said += ", with more that is not shown";
    }
    said
}

/// Whether a shell sets a variable with `w` and does nothing else, as `A=1;x` would.
fn variable(w: &str) -> bool {
    let Some((name, value)) = w.split_once('=') else { return false };
    let harmless = |c: char| c.is_alphanumeric() || "/._-@~+=:,%".contains(c);
    name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        && value.chars().all(harmless)
}

/// The words of a command as a shell has them, and whether a quote is in one before any `=`: that one sets no variable. What is
/// between quotes is one word, and never shown when it has a space.
fn split(line: &str) -> Vec<(String, bool)> {
    let (mut all, mut word, mut quoted, mut quote) = (Vec::new(), String::new(), false, None);
    for c in line.chars() {
        match (c, quote) {
            (' ' | '\t' | '\n', None) => all.push((core::mem::take(&mut word), core::mem::take(&mut quoted))),
            ('"' | '\'', None) => {
                quote = Some(c);
                quoted |= !word.contains('=');
            }
            (c, Some(q)) if c == q => quote = None,
            _ => word.push(c),
        }
    }
    all.push((word, quoted));
    all.retain(|(w, quoted)| *quoted || !w.is_empty());
    all
}

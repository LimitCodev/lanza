//! The terminal for `Terminal=true` apps and Ctrl+Enter, and how each one is told what to run.

/// After `$TERMINAL`: i3's, which picks one itself; the desktop's (<https://github.com/Vladimir-csp/xdg-terminal-exec>);
/// Debian's; and the one that is nearly always there.
const KNOWN: [&str; 4] = ["i3-sensible-terminal", "xdg-terminal-exec", "x-terminal-emulator", "xterm"];

/// `argv` in the first terminal that `exists`; `None` when none does. Looked for only when it is needed.
pub fn wrap(argv: Vec<String>, chosen: Option<&str>, exists: impl Fn(&str) -> bool) -> Option<Vec<String>> {
    let term = chosen.into_iter().chain(KNOWN).find(|t| exists(t))?;
    let run = match term.rsplit('/').next().unwrap_or(term) {
        "xdg-terminal-exec" => None,
        // Their `-e` takes the command as one text, or is no more.
        "gnome-terminal" | "kgx" | "ptyxis" => Some("--"),
        "xfce4-terminal" | "mate-terminal" | "terminator" => Some("-x"),
        _ => Some("-e"),
    };
    Some([term].into_iter().chain(run).map(String::from).chain(argv).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_that_is_there_in_its_own_way() {
        let with = |chosen, there: &[&str]| {
            let argv = wrap(vec!["htop".into(), "-d 5".into()], chosen, |t| there.contains(&t));
            argv.map(|a| a.join("|"))
        };
        let all = &["i3-sensible-terminal", "xdg-terminal-exec", "xterm", "foot", "/opt/gnome-terminal"][..];
        assert_eq!(with(None, all).unwrap(), "i3-sensible-terminal|-e|htop|-d 5");
        assert_eq!(with(None, &all[1..]).unwrap(), "xdg-terminal-exec|htop|-d 5");
        assert_eq!(with(Some("foot"), all).unwrap(), "foot|-e|htop|-d 5");
        assert_eq!(with(Some("/opt/gnome-terminal"), all).unwrap(), "/opt/gnome-terminal|--|htop|-d 5");
        assert_eq!(with(Some("not-here"), &["xterm"]).unwrap(), "xterm|-e|htop|-d 5");
        assert_eq!(with(Some("not-here"), &[]), None);
    }
}

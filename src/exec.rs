//! The `Exec` key of a `.desktop` file turned into argv: quoting, escapes and field codes as the Desktop Entry spec says.

use crate::sys::prelude::*;

/// Splits `exec` into arguments. `%c` is the app's name, `%k` its file, `%%` a percent sign; the file and URL codes
/// (`%f %F %u %U` and the deprecated ones) are dropped, since lsinstalled opens an app without files.
pub fn argv(exec: &str, name: &str, file: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let (mut in_quotes, mut quoted) = (false, false);
    let mut it = exec.chars();
    while let Some(c) = it.next() {
        match c {
            '"' => (in_quotes, quoted) = (!in_quotes, true),
            '\\' if in_quotes => cur.extend(it.next()),
            ' ' | '\t' if !in_quotes => {
                if !cur.is_empty() || quoted {
                    out.push(crate::sys::mem::take(&mut cur));
                }
                quoted = false;
            }
            // Codes inside quotes are undefined by the spec: keep them as written.
            '%' if in_quotes => match it.next() {
                Some('%') | None => cur.push('%'),
                Some(n) => cur.extend(['%', n]),
            },
            '%' => match it.next() {
                Some('%') => cur.push('%'),
                Some('c') => cur.push_str(name),
                Some('k') => cur.push_str(file),
                _ => {}
            },
            _ => cur.push(c),
        }
    }
    if !cur.is_empty() || quoted {
        out.push(cur);
    }
    out
}

/// The program `argv` starts, past `env`, its options and its assignments: Wine writes `env "WINEPREFIX=..." wine`. It is
/// `env` itself when what follows changes where the program is looked for, or which one it is (`-S`, `-P`, `PATH=`).
pub fn program(argv: &[String]) -> Option<&str> {
    let first = argv.first()?;
    if first.rsplit('/').next() != Some("env") {
        return Some(first);
    }
    let mut value = false; // the word after `-u` or `-C` belongs to it
    for a in &argv[1..] {
        let short = a.starts_with('-') && !a.starts_with("--");
        if a == "PATH" || a.starts_with("PATH=") || a.starts_with("--s") || short && a.contains(['S', 'P']) {
            break;
        }
        let skip = crate::sys::mem::replace(&mut value, matches!(a.as_str(), "-u" | "--unset" | "-C" | "--chdir"));
        if !skip && !a.starts_with('-') && !a.contains('=') {
            return Some(a);
        }
    }
    Some(first)
}

#[cfg(test)]
mod tests {
    use super::{argv, program};

    fn a(s: &str) -> Vec<String> {
        argv(s, "Brave", "/x/brave.desktop")
    }

    #[test]
    fn drops_file_codes_and_keeps_quoted_spaces() {
        assert_eq!(a(r#"env A=1 "/opt/My App/bin" %U"#), ["env", "A=1", "/opt/My App/bin"]);
        assert_eq!(a("app --file %f --x"), ["app", "--file", "--x"]);
    }

    #[test]
    fn program_is_past_env() {
        let p = |s: &str| program(&a(s)).map(str::to_owned);
        assert_eq!(p(r#"env "WINEPREFIX=/h/.wine" wine start %f"#).as_deref(), Some("wine"));
        assert_eq!(p("/usr/bin/env -i A=1 app").as_deref(), Some("app"));
        assert_eq!(p("env -u DISPLAY -C /opt A=1 app").as_deref(), Some("app"));
        for other in
            ["env PATH=/x git", "env -S/x/git git", "env -iS x git", "env --split-string=/x/git git", "env -u PATH git"]
        {
            assert_eq!(p(other).as_deref(), Some("env"), "{other}: not the git on PATH");
        }
        assert_eq!((p("env").as_deref(), p("app A=1 x").as_deref(), p("")), (Some("env"), Some("app"), None));
    }

    #[test]
    fn expands_name_file_and_percent() {
        assert_eq!(a("app --title=%c %k 100%%"), ["app", "--title=Brave", "/x/brave.desktop", "100%"]);
    }

    #[test]
    fn escapes_inside_quotes_and_empty_argument() {
        assert_eq!(a(r#"sh -c "echo \"hi\" \$HOME" """#), ["sh", "-c", r#"echo "hi" $HOME"#, ""]);
        assert_eq!(a(r#"sh -c "date +%s""#), ["sh", "-c", "date +%s"]);
    }
}

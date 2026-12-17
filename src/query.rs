//! `lanza query [words]`: what is installed, for scripts and agents. No window, no X connection, no font: it runs
//! over ssh, in a container or in an agent's sandbox. It ranks apps and `PATH` programs together, the way the
//! launcher does, and prints one JSON object per line, best first:
//!
//! ```text
//! {"kind":"app","name":"Brave Web Browser","generic":"Web Browser","id":"brave-browser.desktop","bin":"/usr/bin/brave",…}
//! {"kind":"cmd","name":"brave","path":"/usr/bin/brave","exact":true,"tier":0}
//! ```
//!
//! Every path is checked on the spot, so a stale cache never shows a program that is gone. Exit status: 0 when
//! something matched, 1 when nothing did, so `lanza query gimp > /dev/null && …` works.

use crate::{
    cmds, desktop, exec,
    item::{Action, Item},
    rank,
};
use std::{
    fmt::Write as _,
    io::{self, BufWriter, Write},
};

/// JSON string body: quotes, backslashes and control chars escaped.
fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '"' => o += "\\\"",
            '\\' => o += "\\\\",
            '\n' => o += "\\n",
            '\t' => o += "\\t",
            c if c < ' ' => {
                let _ = write!(o, "\\u{:04x}", c as u32);
            }
            c => o.push(c),
        }
    }
    o
}

fn opt(s: Option<&str>) -> String {
    s.map_or_else(|| "null".into(), |s| format!("\"{}\"", esc(s)))
}

/// The JSON line for one match, or `None` for a program the cache listed that no longer runs. `exact`: the name is the
/// query itself, case and accents aside; `cupsd` matches `cupsdisable` too, and an agent must tell them apart.
pub fn line(it: &Item, dirs: &[String], tier: u8, exact: bool) -> Option<String> {
    let name = esc(&it.name);
    match &it.action {
        Action::App { exec: e, terminal, file, .. } => {
            let argv = exec::argv(e, &it.name, file);
            let bin = argv.first().and_then(|p| cmds::which(p));
            let id = it.key.strip_prefix("app:").unwrap_or(&it.key);
            Some(format!(
                "{{\"kind\":\"app\",\"name\":\"{name}\",\"generic\":\"{}\",\"id\":\"{}\",\"bin\":{},\"exec\":\"{}\",\
                 \"file\":\"{}\",\"terminal\":{terminal},\"exact\":{exact},\"tier\":{tier}}}",
                esc(&it.sub),
                esc(id),
                opt(bin.as_deref()),
                esc(e),
                esc(file)
            ))
        }
        Action::Cmd { dir } => {
            let path = cmds::verify(&it.name, dirs, *dir)?;
            Some(format!(
                "{{\"kind\":\"cmd\",\"name\":\"{name}\",\"path\":\"{}\",\"exact\":{exact},\"tier\":{tier}}}",
                esc(&path)
            ))
        }
        Action::Win(_) | Action::Line => None,
    }
}

/// Prints the matches for `words` and returns the exit status.
pub fn run(words: &[String]) -> io::Result<i32> {
    let cmds =
        cmds::scan().into_iter().map(|(c, dir)| Item::new(c, String::new(), "", String::new(), Action::Cmd { dir }));
    let items: Vec<Item> = desktop::scan().into_iter().chain(cmds).collect();
    let toks = rank::tokens(&words.join(" "));
    let whole = toks.join(" ");
    let dirs = cmds::path_dirs();
    let mut out = BufWriter::new(io::stdout().lock());
    let mut any = false;
    for i in rank::filter(&items, &toks) {
        let it = &items[i as usize];
        // filter only returns matches, so tier is Some.
        if let Some(l) = rank::tier(it, &toks).and_then(|t| line(it, &dirs, t, it.fname == whole)) {
            writeln!(out, "{l}")?;
            any = true;
        }
    }
    out.flush()?;
    Ok(i32::from(!any))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_json() {
        assert_eq!(esc("a\"b\\c\nd\u{1}é"), "a\\\"b\\\\c\\nd\\u0001é");
    }

    #[test]
    fn app_line_has_its_live_binary() {
        let it = Item::new(
            "Shell \"quoted\"".into(),
            "Terminal".into(),
            "",
            "app:sh.desktop".into(),
            Action::App { exec: "sh -c true".into(), terminal: false, dir: None, file: "/x/sh.desktop".into() },
        );
        let l = line(&it, &[], 0, false).unwrap();
        assert!(
            l.starts_with(r#"{"kind":"app","name":"Shell \"quoted\"","generic":"Terminal","id":"sh.desktop","bin":"/"#),
            "{l}"
        );
        assert!(l.ends_with(r#""file":"/x/sh.desktop","terminal":false,"exact":false,"tier":0}"#), "{l}");
        let gone = Item::new("nope-xyz".into(), String::new(), "", String::new(), Action::Cmd { dir: 0 });
        assert!(line(&gone, &[], 0, true).is_none(), "a program no longer in PATH is not reported");
    }
}

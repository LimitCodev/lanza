//! `lsinstalled [-a] [--json] [--] [words]`: what is installed, for agents and scripts. No window, no X connection, no
//! font: it runs over ssh, in a container or in an agent's sandbox. It ranks apps and `PATH` programs together, the
//! way the launcher does, exact names first, and prints one line per match: tab-separated by default, the fewest bytes
//! (and tokens) that answer "is it installed, where, from which package and version"; every field with `--json`.
//!
//! ```text
//! exact  kind  name               path            package    version    id         (tabs between fields)
//! 1      cmd   brave              /usr/bin/brave  brave-bin  1.73.97-1  -
//! 0      app   Brave Web Browser  /usr/bin/brave  brave-bin  1.73.97-1  brave-browser.desktop
//! ```
//!
//! At most `CAP` lines unless `-a`; a last `# N more` line says what was left out. Every path is checked on the spot,
//! so a stale cache never shows a program that is gone. Exit status: 0 when something matched, 1 when nothing did.

use crate::{
    cmds, desktop, exec,
    item::{Action, Item},
    pkg, rank,
};
use std::{
    fmt::Write as _,
    io::{self, BufWriter, Write},
};

const CAP: usize = 20;

/// What a match answers, checked on the spot. `None` for a program the cache listed that no longer runs.
struct Hit<'a> {
    it: &'a Item,
    exact: bool,
    tier: u8,
    /// `app`, `cmd`, `shadowed` (runs, but an earlier `PATH` directory has the same name) or `noexec` (there, but
    /// this user cannot run it).
    kind: &'static str,
    /// The program that runs: the file itself, or for an app the program its `Exec` starts (`None` when absent).
    path: Option<String>,
}

fn hit<'a>(it: &'a Item, dirs: &[String], tier: u8, exact: bool) -> Option<Hit<'a>> {
    let (path, kind) = match &it.action {
        Action::App { exec: e, file, .. } => {
            (exec::argv(e, &it.name, file).first().and_then(|p| cmds::which(p)), "app")
        }
        Action::Cmd { dir } => (Some(cmds::verify(&it.name, dirs, *dir)?), "cmd"),
        Action::Win(_) | Action::Line => return None,
    };
    Some(Hit { it, exact, tier, kind, path })
}

/// A TSV field: tabs, newlines and backslashes escaped, `-` for nothing.
fn tsv(s: Option<&str>) -> String {
    match s {
        None | Some("") => "-".into(),
        Some(s) => s.replace('\\', "\\\\").replace('\t', "\\t").replace('\n', "\\n").replace('\r', "\\r"),
    }
}

fn tsv_line(h: &Hit, owner: Option<&(String, String)>) -> String {
    let kind = h.kind;
    let id = match &h.it.action {
        Action::App { .. } => Some(h.it.key.strip_prefix("app:").unwrap_or(&h.it.key)),
        _ => None,
    };
    let f = [Some(&h.it.name[..]), h.path.as_deref(), owner.map(|o| &o.0[..]), owner.map(|o| &o.1[..]), id].map(tsv);
    format!("{}\t{kind}\t{}", u8::from(h.exact), f.join("\t"))
}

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

fn json_line(h: &Hit, owner: Option<&(String, String)>) -> String {
    let (it, exact, tier) = (h.it, h.exact, h.tier);
    let common = format!(
        "\"name\":\"{}\",\"package\":{},\"version\":{},\"exact\":{exact},\"tier\":{tier}",
        esc(&it.name),
        opt(owner.map(|o| &o.0[..])),
        opt(owner.map(|o| &o.1[..]))
    );
    match &it.action {
        Action::App { exec: e, terminal, file, .. } => format!(
            "{{\"kind\":\"app\",{common},\"generic\":\"{}\",\"id\":\"{}\",\"bin\":{},\"exec\":\"{}\",\"file\":\"{}\",\
             \"terminal\":{terminal}}}",
            esc(&it.sub),
            esc(it.key.strip_prefix("app:").unwrap_or(&it.key)),
            opt(h.path.as_deref()),
            esc(e),
            esc(file)
        ),
        _ => format!("{{\"kind\":\"{}\",{common},\"path\":{}}}", h.kind, opt(h.path.as_deref())),
    }
}

/// The files named `w` that the ranked `hits` left out: the other copies in `PATH`, shadowed or not runnable by this
/// user, and when nothing has that name, the programs of a package of that name (`ripgrep` finds `rg`).
fn same_name(w: &str, dirs: &[String], hits: &[Hit], has_exact: bool) -> Vec<(String, &'static str)> {
    let shown: Vec<&str> = hits.iter().filter_map(|h| h.path.as_deref()).collect();
    let copies = cmds::copies(w, dirs);
    let first = copies.iter().position(|c| c.1);
    let kind = |i, run| match (run, Some(i) == first) {
        (false, _) => "noexec",
        (true, true) => "cmd",
        (true, false) => "shadowed",
    };
    let e: Vec<_> = copies
        .into_iter()
        .enumerate()
        .filter(|(_, (p, _))| !shown.contains(&p.as_str()))
        .map(|(i, (p, run))| (p, kind(i, run)))
        .collect();
    if has_exact || !e.is_empty() {
        return e;
    }
    pkg::provides(w).into_iter().filter(|p| cmds::which(p).is_some()).map(|p| (p, "cmd")).collect()
}

fn has_ignoring_case(hay: &[u8], t: &[u8]) -> bool {
    t.is_empty() || hay.windows(t.len()).any(|w| w.eq_ignore_ascii_case(t))
}

/// Prints the matches for `args` (flags and words) and returns the exit status.
/// English only, whatever the locale: its readers are agents and scripts.
const HELP: &str = "\
usage: lsinstalled [-a] [--json] [--] [words...]
Installed apps (.desktop files) and PATH programs matching every word (any case, any part of the name, generic name
or keywords, translated or not), exact names first. Paths are checked live. No display needed.
output: a header, then one tab-separated line per match, at most 20, then '# N more: ...' if cut. Comment lines
('# ...') say when nothing matched or nothing has the exact name. Fields:
  exact(1|0) kind name path package version id    '-' marks an empty field
  kind: app | cmd | shadowed (runs, but an earlier PATH entry of that name is what runs) | noexec (there, not
  runnable by this user)
  one word also matches a package name (ripgrep finds rg); with an exact match, only exact lines are printed
  -a, --all   every match
  --json      one JSON object per line, all fields, null for an empty one
exit: 0 something runnable matched, 1 nothing did, 2 bad usage";

pub fn run(args: &[String]) -> io::Result<i32> {
    let (mut all, mut json, mut words, mut flags) = (false, false, Vec::new(), true);
    for a in args {
        match a.as_str() {
            "-a" | "--all" if flags => all = true,
            "--json" if flags => json = true,
            "--" if flags => flags = false,
            "-h" | "--help" if flags => {
                println!("{HELP}");
                return Ok(0);
            }
            f if flags && f.starts_with('-') && f.len() > 1 => {
                eprintln!("lsinstalled: unknown option {f} (lsinstalled --help)");
                return Ok(2);
            }
            w => words.push(w),
        }
    }
    let toks = rank::tokens(&words.join(" "));
    // A program matches by its name alone: most names cannot, so no item is built for them. Folding an ASCII name is
    // lowercasing it; other names go to `rank::tier` as they are.
    let may = |n: &str| !n.is_ascii() || toks.iter().all(|t| has_ignoring_case(n.as_bytes(), t.as_bytes()));
    let cmds = cmds::scan()
        .into_iter()
        .filter(|(c, _)| may(c))
        .map(|(c, dir)| Item::new(c, String::new(), "", String::new(), Action::Cmd { dir }));
    let items: Vec<Item> = desktop::scan().into_iter().chain(cmds).collect();
    let whole = toks.join(" ");
    let mut found = rank::filter(&items, &toks);
    // Exact names first: "is X installed" is answered by the first line.
    found.sort_by_key(|&i| items[i as usize].fname() != whole);
    let dirs = cmds::path_dirs();
    // An exact name answers the question: then only exact lines, unless -a.
    let exact = found.iter().take_while(|&&i| items[i as usize].fname() == whole).count();
    let cap = if all {
        usize::MAX
    } else if exact > 0 {
        exact
    } else {
        CAP
    };
    let mut rest = found.iter().map(|&i| &items[i as usize]);
    // filter only returns matches, so tier is Some.
    let mut hits: Vec<Hit> = rest
        .by_ref()
        .filter_map(|it| rank::tier(it, &toks).and_then(|t| hit(it, &dirs, t, it.fname() == whole)))
        .take(cap)
        .collect();
    let extra = match words[..] {
        [w] if !w.contains('/') => same_name(w, &dirs, &hits, exact > 0),
        _ => Vec::new(),
    };
    // Lines about the exact name make the partial matches noise, as an exact match does.
    let mut dropped = 0;
    if !extra.is_empty() && exact == 0 && !all {
        dropped = hits.len();
        hits.clear();
    }
    let extra: Vec<(Item, String, &str)> = extra
        .into_iter()
        .map(|(p, kind)| {
            let name = p.rsplit('/').next().unwrap_or(&p).to_owned();
            (Item::new(name, String::new(), "", String::new(), Action::Line), p, kind)
        })
        .collect();
    hits.extend(extra.iter().map(|(it, p, kind)| Hit { it, exact: true, tier: 0, path: Some(p.clone()), kind }));
    if !all && hits.len() > CAP {
        dropped += hits.len() - CAP;
        hits.truncate(CAP);
    }
    let owners = pkg::owners(&hits.iter().filter_map(|h| h.path.as_deref()).collect::<Vec<_>>());
    let mut owners = owners.iter();
    let mut out = BufWriter::new(io::stdout().lock());
    // Said, not left to inference: an empty output, or a list of partial matches, reads as "not installed" only to
    // a reader that knows the rules.
    let asked = words.join(" ");
    if !json && hits.is_empty() {
        writeln!(out, "# no match: {asked}")?;
    } else if !json {
        if !hits.iter().any(|h| h.exact) {
            writeln!(out, "# nothing is named {asked:?}; partial matches:")?;
        }
        writeln!(out, "exact\tkind\tname\tpath\tpackage\tversion\tid")?;
    }
    for h in &hits {
        let owner = h.path.as_ref().and_then(|_| owners.next()?.as_ref());
        writeln!(out, "{}", if json { json_line(h, owner) } else { tsv_line(h, owner) })?;
    }
    let more = rest.count() + dropped;
    if more > 0 && !json {
        // After exact lines, what is left out can only be partial matches: said, so no one reruns with -a to check.
        let what = if hits.iter().any(|h| h.exact) { "partial matches not shown" } else { "more" };
        writeln!(out, "# {more} {what}: lsinstalled -a {asked}")?;
    }
    out.flush()?;
    Ok(i32::from(hits.iter().all(|h| h.kind == "noexec")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_json() {
        assert_eq!(esc("a\"b\\c\nd\u{1}é"), "a\\\"b\\\\c\\nd\\u0001é");
    }

    #[test]
    fn lines_carry_the_live_binary_and_its_package() {
        let it = Item::new(
            "Shell \"quoted\"\tx".into(),
            "Terminal".into(),
            "",
            "app:sh.desktop".into(),
            Action::App { exec: "sh -c true".into(), terminal: false, dir: None, file: "/x/sh.desktop".into() },
        );
        let h = hit(&it, &[], 0, false).unwrap();
        let bin = h.path.clone().unwrap();
        let own = ("bash".to_owned(), "5.2-1".to_owned());
        assert_eq!(tsv_line(&h, Some(&own)), format!("0\tapp\tShell \"quoted\"\\tx\t{bin}\tbash\t5.2-1\tsh.desktop"));
        let j = json_line(&h, None);
        assert!(j.starts_with(r#"{"kind":"app","name":"Shell \"quoted\"\tx","package":null,"version":null,"#), "{j}");
        assert!(j.ends_with(r#""file":"/x/sh.desktop","terminal":false}"#), "{j}");
        let gone = Item::new("nope-xyz".into(), String::new(), "", String::new(), Action::Cmd { dir: 0 });
        assert!(hit(&gone, &[], 0, true).is_none(), "a program no longer in PATH is not reported");
    }
}

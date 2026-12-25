//! The command line: names to look up by default, `--search` and `--all` for lists. Every mode is an option, never a
//! bare word, so no program name can be mistaken for one. English only, whatever the locale: its readers are agents
//! and scripts.

use crate::sys::prelude::*;
use crate::sys::{
    error::Error,
    ffi::OsString,
    io::{self, BufWriter, Write},
};
use crate::{audit, lookup, out, search};

const HELP: &str = "\
usage: lsinstalled NAME...                       is each one installed: path, package, version
       lsinstalled --search [--all] WORDS...     apps and programs matching every word
       lsinstalled --all                         every app and program
       lsinstalled --audit [--all] [--deep]      files that are not as their package installed them
Lists what is installed on this machine. Not for a project's dependencies. Reads files only: it never runs the programs
it describes, and needs no display.

NAME is a program (rg), an app (\"LibreOffice Calc\"), a package (ripgrep, zlib) or a file (/usr/bin/git). One line per
name, in the order asked, under a header; fields separated by tabs, '-' when empty or unknown:
  query kind path package version note
  kind: cmd (a program: path is what the name runs) | app (a desktop app) | pkg (an installed package of that name;
        note lists its programs) | noexec (there, but it does not run: note says why)
        | missing
  version is the package's, as the package manager (pacman, dpkg, apk or rpm) gives it
--search and --all print: kind name path package version id    20 lines at most, unless --all

--audit prints: kind path package version note    and always ends with a line of kind total
  kind: altered (content, permissions, owner or type) | gone | unread (this user cannot tell) | unowned (a program on PATH
        of no package) | noexec | config (edited configuration: only counted, unless --all)
  dpkg records neither permissions nor owners, rpm only which files are root's: the rest of those is not compared
  Files that the kernel says nobody changed since their installation are not read; --deep reads every one

  --need      exit 1 unless every NAME is installed and usable; with --audit, unless nothing is altered, gone or unread
  --json      one JSON object per line, null for an empty field
  --          what follows is a name, even if it starts with '-'
exit: 0 answered, even if something is missing; 1 --need failed or --search found nothing; 2 bad usage";

/// Runs the command line `args` and returns the exit status.
pub fn run(args: impl Iterator<Item = OsString>) -> Result<i32, Box<dyn Error>> {
    let (mut all, mut json, mut need, mut search, mut flags) = (false, false, false, false, true);
    let (mut audit, mut deep) = (false, false);
    let mut words = Vec::new();
    for a in args {
        // Said, not converted: a name changed on the way in would be reported as missing.
        let a = a.into_string().map_err(|a| format!("not valid UTF-8: {}", a.display()))?;
        match a.as_str() {
            "-a" | "--all" if flags => all = true,
            "--audit" if flags => audit = true,
            "--deep" if flags => deep = true,
            "--json" if flags => json = true,
            "--need" if flags => need = true,
            "--search" if flags => search = true,
            "--" if flags => flags = false,
            "-h" | "--help" if flags => {
                writeln!(io::stdout(), "{HELP}")?;
                return Ok(0);
            }
            "-V" | "--version" if flags => {
                writeln!(io::stdout(), "lsinstalled {}", env!("CARGO_PKG_VERSION"))?;
                return Ok(0);
            }
            f if flags && f.starts_with('-') => return Err(format!("unknown option {f} (see --help)").into()),
            "" => return Err("empty name (see --help)".into()),
            _ => words.push(a),
        }
    }
    let wrong = match (audit, search || !words.is_empty()) {
        (true, true) => Some("--audit is of the whole machine: it takes no names"),
        (false, _) if deep => Some("--deep goes with --audit only"),
        _ => None,
    };
    let wrong = wrong.or(match (search, all, words.is_empty()) {
        (true, _, true) => Some("--search needs words"),
        (false, true, false) => Some("--all takes no names; use --search --all WORDS"),
        _ if audit => None,
        _ if need && (search || all) => Some("--need goes with names only"),
        (false, false, true) => Some("no names given"),
        _ => None,
    });
    if let Some(w) = wrong {
        return Err(format!("{w} (see --help)").into());
    }
    let mut o = BufWriter::new(io::stdout().lock());
    if audit {
        let clean = audit::run(&mut o, all, deep, json)?;
        o.flush()?;
        return Ok(i32::from(need && !clean));
    }
    if search || all {
        let n = search::run(&mut o, &words.join(" "), all, json)?;
        o.flush()?;
        return Ok(i32::from(n == 0));
    }
    let found = lookup::find(&words);
    if !json {
        writeln!(o, "query\tkind\tpath\tpackage\tversion\tnote")?;
    }
    for a in &found {
        let owner = |i: usize| a.package.as_ref().map(|p| if i == 0 { &p.0[..] } else { &p.1[..] });
        let f = [
            ("query", Some(&a.query[..])),
            ("kind", Some(a.kind)),
            ("path", a.path.as_deref()),
            ("package", owner(0)),
            ("version", owner(1)),
            ("note", a.note.as_deref()),
        ];
        writeln!(o, "{}", if json { out::json(&f) } else { out::tsv(&f) })?;
    }
    o.flush()?;
    Ok(i32::from(need && !found.iter().all(lookup::Answer::usable)))
}

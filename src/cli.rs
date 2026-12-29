//! The command line: names to look up by default, `--search` and `--all` for lists. Every mode is an option, never a
//! bare word, so no program name can be mistaken for one. English only, whatever the locale: its readers are agents
//! and scripts.

use crate::sys::prelude::*;
use crate::sys::{
    error::Error,
    ffi::OsString,
    io::{self, BufWriter, Write},
    path::Path,
};
use crate::{agents, audit, lookup, out, search, state};

const HELP: &str = "\
usage: lsinstalled NAME...                       is each one installed: path, package, version
       lsinstalled --search [--all] WORDS...     apps and programs matching every word
       lsinstalled --all                         every app and program
       lsinstalled --audit [--all] [--deep]      files that are not as their package installed them
       lsinstalled --agents [--all] [DIR...]     what coding agents start and may do unasked, by their settings
       lsinstalled --state                       a short id of what is installed now
       lsinstalled --since ID [--all]            what was installed, upgraded or removed after that id
Lists what is installed on this machine. Not for a project's dependencies. Reads files only: it never runs the programs
it describes, and needs no display.

NAME is a program (rg), an app (\"LibreOffice Calc\"), a package (ripgrep, zlib) or a file (/usr/bin/git). One line per
name, in the order asked, under a header; fields separated by tabs, '-' when empty or unknown:
  query kind path package version note
  kind: cmd (a program: path is what the name runs) | app (a desktop app) | pkg (an installed package of that name;
        note lists its programs) | noexec (there, but it does not run: note says why)
        | missing (note says where it is when it is there but not on PATH)
  version is the package's, as the package manager gives it
--search and --all print: kind name path package version id    20 lines at most, unless --all

--audit prints: kind path package version note    and always ends with a line of kind total
  kind: altered (content, permissions, owner or type) | gone | unread (this user cannot tell) | unowned (a program on PATH
        of no package) | noexec | config (edited configuration: only counted, unless --all)
  dpkg records neither permissions nor owners, rpm only which files are root's: the rest of those is not compared
  Files that the kernel says nobody changed since their installation are not read; --deep reads every one, and looks on
  every disk for programs that run with more rights than whoever starts them

--agents prints: kind path package version note    and always ends with a line of kind total
  Of this user and the system, or of the projects in DIR...: look at one before opening it. Nothing is started or judged
  kind: hook (run at some moment) | task (run when an editor opens the folder) | server (of MCP) | plugin | env (variables set
        for what it starts) | allowed (needs no question) | text (read as instructions) | unread (it could not be read)
  path is the settings file; package and version are of the program started. A command can have a password in it: its
  program and the files it names are shown, and that there is more. An agent may ask before it trusts a project

--state and --since print: kind path package version note    and always end with a line of kind state: its version is the id
  kind: added | changed (a package's note has the version it was) | removed
  Of: the packages of the system, the programs on PATH that none of them has, and what starts by itself or
  lets someone in (units, cron, shells, groups, keys, agents' hooks). Not Flatpak's apps
  The states are kept in this user's cache, the last 64; files changed inside a package are for --audit

  --root DIR  of the system in DIR, an image or a disk that is not running: with all but --agents. Paths are as that system
              has them, and its PATH the usual one. No link of it leads out of DIR, and nothing is written there. Its states
              are by content: two images, or a copy, can be compared; an id taken without --root cannot be asked with it
  --need      exit 1 unless every NAME is installed and usable; with --audit, unless nothing is altered, gone or unread;
              with --since, unless nothing changed; with --agents, unless nothing starts or is allowed
  --json      one JSON object per line, null for an empty field
  --          what follows is a name, even if it starts with '-'
  --version   the version of lsinstalled; --help, this text
exit: 0 answered, even if something is missing; 1 --need failed or --search found nothing; 2 bad usage";

/// Told with an option that is not one of them, so that whoever asked needs no other call.
const OPTIONS: &str = "--search --all --need --json --audit --deep --agents --state --since --root --version --help";

/// Runs the command line `args` and returns the exit status.
pub fn run(args: impl Iterator<Item = OsString>) -> Result<i32, Box<dyn Error>> {
    let (mut all, mut json, mut need, mut search, mut flags) = (false, false, false, false, true);
    let (mut agents, mut audit, mut deep, mut state, mut since) = (false, false, false, false, None);
    let mut root = None;
    let mut words = Vec::new();
    let mut args = args.enumerate();
    while let Some((i, a)) = args.next() {
        // Said, not converted: a name changed on the way in would be reported as missing.
        let nth = i + 1;
        let a = a.into_string().map_err(|a| format!("argument {nth} is not valid UTF-8: {}", a.display()))?;
        match a.as_str() {
            "-a" | "--all" if flags => all = true,
            "--agents" if flags => agents = true,
            "--audit" if flags => audit = true,
            "--deep" if flags => deep = true,
            "--json" if flags => json = true,
            "--need" if flags => need = true,
            "--search" if flags => search = true,
            "--state" if flags => state = true,
            "--since" if flags && since.is_some() => return Err("--since takes one id (see --help)".into()),
            "--since" if flags => {
                let id = args.next().and_then(|(_, a)| a.into_string().ok()).filter(|a| state::is_id(a));
                since = Some(id.ok_or("--since needs the 16 digits that --state gave (see --help)")?);
            }
            "--root" if flags && root.is_some() => return Err("--root takes one directory (see --help)".into()),
            "--root" if flags => {
                let dir = args.next().and_then(|(_, a)| a.into_string().ok()).filter(|a| !a.is_empty());
                root = Some(dir.ok_or("--root needs a directory (see --help)")?);
            }
            "--" if flags => flags = false,
            "-h" | "--help" if flags => {
                writeln!(io::stdout(), "{HELP}")?;
                return Ok(0);
            }
            "-V" | "--version" if flags => {
                writeln!(io::stdout(), "lsinstalled {}", env!("CARGO_PKG_VERSION"))?;
                return Ok(0);
            }
            f if flags && f.starts_with('-') => return Err(format!("unknown option {f} (there are {OPTIONS})").into()),
            "" => return Err(format!("argument {nth} is an empty name (see --help)").into()),
            _ => words.push(a),
        }
    }
    let machine = usize::from(agents) + usize::from(audit) + usize::from(state) + usize::from(since.is_some());
    let wrong = match (machine, search || !agents && !words.is_empty()) {
        (2.., _) => Some("one of --agents, --audit, --state and --since"),
        (1, true) => Some("--audit, --state and --since are of the whole machine: they take no names"),
        _ if root.is_some() && agents => Some("--root goes with names, --search, --all, --audit, --state and --since"),
        _ if deep && !audit => Some("--deep goes with --audit only"),
        _ => None,
    };
    let wrong = wrong.or(match (search, all, words.is_empty()) {
        (true, _, true) => Some("--search needs words"),
        (false, true, false) if !agents => Some("--all takes no names; use --search --all WORDS"),
        _ if state && all => Some("--state prints one line; --all lists everything"),
        _ if machine > 0 => None,
        _ if need && (search || all) => Some("--need goes with names, --audit, --since and --agents"),
        (false, false, true) => Some("no names given: lsinstalled NAME..., or lsinstalled --search WORDS..."),
        _ => None,
    });
    if let Some(w) = wrong {
        return Err(format!("{w} (see --help)").into());
    }
    if let Some(r) = root {
        crate::sys::root::enter(&r, audit)?;
    }
    if let Some(d) = words.iter().find(|d| agents && !Path::new(d).is_dir()) {
        return Err(format!("no such directory: {d}").into());
    }
    let mut o = BufWriter::new(io::stdout().lock());
    if agents {
        let clean = agents::run(&mut o, &words, all, json)?;
        o.flush()?;
        return Ok(i32::from(need && !clean));
    }
    if audit {
        let clean = audit::run(&mut o, all, deep, json)?;
        o.flush()?;
        return Ok(i32::from(need && !clean));
    }
    if state || since.is_some() {
        let same = state::run(&mut o, since.as_deref(), all, json)?;
        o.flush()?;
        return Ok(i32::from(need && !same));
    }
    if search || all {
        let n = search::run(&mut o, &words.join(" "), all, json)?;
        o.flush()?;
        return Ok(i32::from(n == 0));
    }
    let usable = names(&mut o, &words, json)?;
    o.flush()?;
    Ok(i32::from(need && !usable))
}

/// Prints what each of `words` is; whether all are installed and usable.
fn names(o: &mut impl Write, words: &[String], json: bool) -> io::Result<bool> {
    let found = lookup::find(words);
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
    Ok(found.iter().all(lookup::Answer::usable))
}

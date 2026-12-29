//! Why a file that is there does not run: its mode, its mount, or what the kernel finds inside it (an interpreter or a
//! loader that is gone, another machine's code). Read from the file's first bytes, as the kernel does; nothing is run.
//! What cannot be known (a file this user may run but not read) is not guessed.

mod binfmt;
mod elf;
mod ldcache;
mod libs;

use crate::sys::prelude::*;
use crate::sys::{
    call, fs,
    os::unix::fs::{FileExt as _, MetadataExt as _, PermissionsExt as _},
    path::Path,
    root,
};
use crate::{audit::caps, cmds, out};
use elf::Elf;
pub use libs::Libs;

/// How much of a script the kernel reads for its `#!` line (`BINPRM_BUF_SIZE`), and how many scripts deep it goes.
const HEAD: usize = 256;
const DEPTH: usize = 5;
const ELF: &[u8] = b"\x7fELF";

/// Why this user may not run `p`, which is there.
pub fn denied(p: &str) -> String {
    let Ok(m) = fs::metadata(p) else { return "there, but this user cannot run it".into() };
    let mode = m.permissions().mode() & 0o7777;
    if mode & 0o111 == 0 {
        return format!("there, but not executable: mode {mode:04o}");
    }
    if call::mounted(p.as_ref(), call::NOEXEC) {
        return "there, but on a file system mounted noexec".into();
    }
    let owner = name("/etc/passwd", m.uid());
    format!("there, but this user cannot run it: mode {mode:04o}, owner {owner}:{}", name("/etc/group", m.gid()))
}

/// The name of `id` in `/etc/passwd` or `/etc/group`, else the number.
fn name(file: &str, id: u32) -> String {
    let id = id.to_string();
    let text = fs::read_to_string(file).unwrap_or_default();
    let of = |l: &str| {
        let mut f = l.split(':');
        let n = f.next()?;
        (f.nth(1) == Some(&id)).then(|| n.to_owned())
    };
    text.lines().find_map(of).unwrap_or(id)
}

/// Why starting `p` fails although this user may run it; `None` when nothing speaks against it.
pub fn broken(p: &str, libs: &mut Libs) -> Option<String> {
    inside(p, &mut false, libs)
}

/// The same, and whether `p` is a `script`: its first bytes are read here anyway.
pub fn inside(p: &str, script: &mut bool, libs: &mut Libs) -> Option<String> {
    const LOOP: &str = "its #! lines lead from script to script without end";
    let (mut at, mut depth) = (p.to_owned(), 0);
    // More hops than any script needs: `env` starts anew for the kernel, which would count for ever.
    for _ in 0..32 {
        let f = fs::File::open(&at).ok()?;
        let mut b = [0; HEAD];
        let n = f.read_at(&mut b, 0).ok()?;
        let head = &b[..n];
        *script |= at == p && head.starts_with(b"#!");
        // Said of the file it is true of: the one asked about, or the interpreter it leads to.
        let of = |why: String| {
            if at == p { why } else { format!("its interpreter does not start: {}: {why}", out::name(&at)) }
        };
        if head.starts_with(ELF) {
            return elf(&f, &at, head, libs).or_else(|| withheld(&at)).map(of);
        }
        let Some((interp, arg)) = shebang(head) else {
            // A shell runs it as its own script, unless it looks like no text; bash and zsh tell by the first line.
            let line = head.split(|&c| c == b'\n').next()?;
            let data = !head.starts_with(b"#!") && line.contains(&0) && !binfmt::takes(&at, head);
            return data.then(|| of("it is neither a program nor a script".into()));
        };
        // A relative one depends on the directory it is started from.
        if !interp.starts_with('/') {
            return None;
        }
        if gone(&interp) {
            return Some(of(format!("its interpreter is not there: {}", out::name(&interp))));
        }
        if cmds::which(&interp).is_none() {
            return Some(of(format!("its interpreter does not run: {}", out::name(&interp))));
        }
        depth += 1;
        if depth > DEPTH {
            return Some(LOOP.into());
        }
        at = match env_program(&interp, &arg) {
            Some(prog) => {
                depth = 0;
                match cmds::which(prog) {
                    Some(p) => p,
                    None => return Some(of(format!("its interpreter is not on PATH: {}", out::name(prog)))),
                }
            }
            None => interp,
        };
    }
    Some(LOOP.into())
}

/// Whether `p` is known not to exist: not when a directory on the way cannot be searched.
fn gone(p: &str) -> bool {
    matches!(Path::new(p).try_exists(), Ok(false))
}

/// The interpreter and the rest of the `#!` line, split as the kernel does: at blanks, ending at a newline or a NUL. A
/// carriage return stays: `/bin/sh\r` is the file it looks for. `None` without `#!`, or when the name may be cut short.
fn shebang(head: &[u8]) -> Option<(String, String)> {
    let l = head.strip_prefix(b"#!")?;
    let end = l.iter().position(|&c| c == b'\n' || c == 0);
    let blank = |c: &u8| matches!(c, b' ' | b'\t');
    let l = &l[..end.unwrap_or(l.len())];
    let l = &l[l.iter().position(|c| !blank(c)).unwrap_or(l.len())..];
    let cut = l.iter().position(blank);
    if cut.is_none() && end.is_none() && head.len() == HEAD {
        return None;
    }
    let (interp, arg) = l.split_at(cut.unwrap_or(l.len()));
    Some((str::from_utf8(interp).ok()?.into(), String::from_utf8_lossy(arg).trim_matches([' ', '\t']).into()))
}

/// The program `env` is asked for, when nothing but `-S` comes before it: other options and `NAME=value` may change
/// where it is looked for. Nor a path that starts at the directory the script is started from.
fn env_program<'a>(interp: &str, arg: &'a str) -> Option<&'a str> {
    let rest = interp.ends_with("/env").then_some(arg)?;
    let split = rest.strip_prefix("-S").map(str::trim_start);
    // Without `-S` the whole rest of the line is one argument.
    let prog = split.map_or(Some(rest), |r| r.split([' ', '\t']).next())?;
    let relative = prog.contains('/') && !prog.starts_with('/');
    (!prog.is_empty() && !relative && !prog.starts_with('-') && !prog.contains(['=', '$', '\\', '"', '\'']))
        .then_some(prog)
}

/// Why the program at `p`, open as `f`, which starts with `h`, does not start here.
fn elf(f: &fs::File, p: &str, h: &[u8], libs: &mut Libs) -> Option<String> {
    const CUT: &str = "its file is cut short or damaged";
    let Some(mut e) = Elf::new(f) else { return Some(CUT.into()) };
    // A system in `--root` may be another machine's, whole.
    if let Some(own) = foreign(e.machine, e.big).filter(|_| root::dir().is_none()) {
        return (!binfmt::takes(p, h)).then(|| format!("built for {}, not for {own}", arch(e.machine)));
    }
    if e.segments().is_none() {
        return Some(CUT.into());
    }
    let Ok(loader) = e.loader() else { return Some(CUT.into()) };
    if loader.is_none() && e.library() {
        return Some("it is a library, and not a program".into());
    }
    let loader = loader.filter(|l| l.starts_with('/'))?;
    if gone(&loader) {
        return Some(format!("its loader is not there: {}", out::name(&loader)));
    }
    libs.lacking(&mut e, p, &loader)
}

/// What the kernel wants to give the program at `p` and may not. What a system in `--root` would allow is not known.
fn withheld(p: &str) -> Option<String> {
    let powers = caps::withheld(Path::new(p)).filter(|_| root::dir().is_none())?;
    Some(format!("it is marked to start with {powers}, which is not allowed here"))
}

/// This machine's name when it does not run code for `machine`; `None` when it does, or may (32-bit code on 64 bits).
fn foreign(machine: u64, big: bool) -> Option<&'static str> {
    let runs: &[u64] = match crate::sys::env::consts::ARCH {
        "x86_64" => &[62, 3],
        "x86" => &[3],
        "aarch64" => &[183, 40],
        _ => return None,
    };
    (big != cfg!(target_endian = "big") || !runs.contains(&machine)).then_some(crate::sys::env::consts::ARCH)
}

fn arch(machine: u64) -> String {
    let known = [(3, "x86"), (8, "mips"), (21, "powerpc64"), (22, "s390x"), (40, "arm"), (62, "x86_64")];
    let known = known.iter().chain(&[(183, "aarch64"), (243, "riscv64"), (258, "loongarch64")]);
    known.clone().find(|k| k.0 == machine).map_or_else(|| format!("machine {machine}"), |k| k.1.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shebang_lines_as_the_kernel_reads_them() {
        let s = |b: &str| shebang(b.as_bytes()).map(|(i, a)| format!("{i}|{a}"));
        assert_eq!(s("#!/bin/sh\nx").unwrap(), "/bin/sh|");
        assert_eq!(s("#! \t/usr/bin/env  python3 -u \nx").unwrap(), "/usr/bin/env|python3 -u");
        assert_eq!(s("#!/bin/sh\r\nx").unwrap(), "/bin/sh\r|");
        assert_eq!(s("#!\nx").unwrap(), "|");
        assert_eq!(s("#!/bin/sh").unwrap(), "/bin/sh|", "a file that ends there");
        assert_eq!(s("echo"), None);
        assert_eq!(s(&format!("#!/{}", "a".repeat(253))), None, "maybe longer than what was read");
    }

    #[test]
    fn what_env_looks_for() {
        let e = |a| env_program("/usr/bin/env", a);
        assert_eq!((e("python2"), e("-S node --x"), e("-Snode")), (Some("python2"), Some("node"), Some("node")));
        assert_eq!((e("-i python2"), e("-S A=1 node"), e("")), (None, None, None));
        assert_eq!(e("node --x"), Some("node --x"), "one argument, as the kernel passes it");
        assert_eq!(env_program("/bin/sh", "python2"), None);
        assert_eq!((e("bin/node"), e("/opt/node")), (None, Some("/opt/node")));
    }

    #[test]
    fn damaged_programs_never_panic() {
        let d = std::env::temp_dir().join(format!("lsinstalled-why-{}", std::process::id()));
        fs::create_dir(&d).unwrap();
        let p = d.join("p");
        let own = fs::read(std::env::current_exe().unwrap()).unwrap();
        let why = |b: &[u8]| {
            fs::write(&p, b).unwrap();
            broken(p.to_str().unwrap(), &mut Libs::default())
        };
        assert_eq!(why(&own), None);
        assert_eq!(why(b""), None, "a shell runs it");
        assert_eq!(why(b"echo\n\0\x01"), None, "a script that carries data after its first line");
        let none = "neither a program";
        assert!(why(&[0; 4096]).is_none_or(|w| w.contains(none)), "a hole left by a download; None in a container");
        for cut in [4, 5, 20, 63, 64, 100, 300] {
            assert!(why(&own[..cut]).unwrap().contains("cut short"), "{cut}");
        }
        // No program headers, whether the class is 32 or 64 bits.
        let mut b = own.clone();
        b[56..58].fill(0);
        assert!(why(&b).unwrap().contains("cut short"));
        for at in 4..120 {
            for x in [0, 1, 2, 0x7f, 0xff] {
                let mut b = own[..4096].to_vec();
                b[at] = x;
                why(&b);
            }
        }
        let mut b = own.clone();
        b[18..20].copy_from_slice(&22u16.to_ne_bytes());
        assert!(
            why(&b).is_none_or(|w| w.starts_with("built for s390x, not for")),
            "None where an emulator may take it"
        );
        fs::remove_dir_all(&d).unwrap();
    }
}

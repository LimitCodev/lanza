//! Why a file that is there does not run: its mode, its mount, or what the kernel finds inside it (an interpreter or a
//! loader that is gone, another machine's code). Read from the file's first bytes, as the kernel does; nothing is run.
//! What cannot be known (a file this user may run but not read) is not guessed.

use crate::cmds;
use std::{
    fs,
    os::unix::fs::{FileExt as _, MetadataExt as _, PermissionsExt as _},
    path::Path,
};

/// How much of a script the kernel reads for its `#!` line (`BINPRM_BUF_SIZE`), and how many scripts deep it goes.
const HEAD: usize = 256;
const DEPTH: usize = 5;
const ELF: &[u8] = b"\x7fELF";

/// Why this user may not run `p`, which is there.
pub fn denied(p: &str) -> String {
    let noexec = |v: rustix::fs::StatVfs| v.f_flag.contains(rustix::fs::StatVfsMountFlags::NOEXEC);
    let Ok(m) = fs::metadata(p) else { return "there, but this user cannot run it".into() };
    let mode = m.permissions().mode() & 0o7777;
    if mode & 0o111 == 0 {
        return format!("there, but not executable: mode {mode:04o}");
    }
    if rustix::fs::statvfs(p).is_ok_and(noexec) {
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
pub fn broken(p: &str) -> Option<String> {
    let mut at = p.to_owned();
    for _ in 0..DEPTH {
        let f = fs::File::open(&at).ok()?;
        let mut b = [0; HEAD];
        let n = f.read_at(&mut b, 0).ok()?;
        let head = &b[..n];
        if head.starts_with(ELF) {
            return elf(&f, head);
        }
        // Without `#!`, or with nothing after it, a shell runs it as its own script: it does start.
        let (interp, arg) = shebang(head)?;
        // A relative one depends on the directory it is started from.
        if !interp.starts_with('/') {
            return None;
        }
        if gone(&interp) {
            return Some(format!("its interpreter is not there: {interp}"));
        }
        if cmds::which(&interp).is_none() {
            return Some(format!("its interpreter does not run: {interp}"));
        }
        if let Some(prog) = env_program(&interp, &arg)
            && !cmds::exists(prog)
        {
            return Some(format!("its interpreter is not on PATH: {prog}"));
        }
        at = interp;
    }
    Some("its #! lines lead from script to script without end".into())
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
/// where it is looked for.
fn env_program<'a>(interp: &str, arg: &'a str) -> Option<&'a str> {
    let rest = interp.ends_with("/env").then_some(arg)?;
    let split = rest.strip_prefix("-S").map(str::trim_start);
    // Without `-S` the whole rest of the line is one argument.
    let prog = split.map_or(Some(rest), |r| r.split([' ', '\t']).next())?;
    (!prog.is_empty() && !prog.starts_with('-') && !prog.contains(['=', '$', '\\', '"', '\''])).then_some(prog)
}

/// Why the program in `f`, which starts with `h`, does not start here.
fn elf(f: &fs::File, h: &[u8]) -> Option<String> {
    const CUT: &str = "its file is cut short or damaged";
    let wide = h.get(4) == Some(&2);
    if h.len() < if wide { 64 } else { 52 } {
        return Some(CUT.into());
    }
    let big = h[5] == 2;
    let num = |b: &[u8], at: usize, n: usize| {
        let b = &b[at..at + n];
        let add = |a: u64, x: &u8| a << 8 | u64::from(*x);
        if big { b.iter().fold(0, add) } else { b.iter().rev().fold(0, add) }
    };
    let machine = num(h, 18, 2);
    if let Some(own) = foreign(machine, big) {
        return (!emulated(&h[18..20])).then(|| format!("built for {}, not for {own}", arch(machine)));
    }
    let (off, size, count) = if wide {
        (num(h, 32, 8), num(h, 54, 2), num(h, 56, 2))
    } else {
        (num(h, 28, 4), num(h, 42, 2), num(h, 44, 2))
    };
    let entry = if wide { 56 } else { 32 };
    if size != entry {
        return Some(CUT.into());
    }
    let mut table = vec![0; (size * count) as usize];
    if f.read_exact_at(&mut table, off).is_err() {
        return Some(CUT.into());
    }
    let p = table.chunks_exact(entry as usize).find(|p| num(p, 0, 4) == 3)?;
    let (at, len) = if wide { (num(p, 8, 8), num(p, 32, 8)) } else { (num(p, 4, 4), num(p, 16, 4)) };
    // The kernel's own limit is PATH_MAX.
    let mut loader = vec![0; usize::try_from(len).ok().filter(|l| (2..=4096).contains(l))?];
    if f.read_exact_at(&mut loader, at).is_err() {
        return Some(CUT.into());
    }
    let loader = str::from_utf8(loader.split(|&c| c == 0).next()?).ok()?;
    (loader.starts_with('/') && gone(loader)).then(|| format!("its loader is not there: {loader}"))
}

/// This machine's name when it does not run code for `machine`; `None` when it does, or may (32-bit code on 64 bits).
fn foreign(machine: u64, big: bool) -> Option<&'static str> {
    let runs: &[u64] = match std::env::consts::ARCH {
        "x86_64" => &[62, 3],
        "x86" => &[3],
        "aarch64" => &[183, 40],
        _ => return None,
    };
    (big != cfg!(target_endian = "big") || !runs.contains(&machine)).then_some(std::env::consts::ARCH)
}

fn arch(machine: u64) -> String {
    let known = [(3, "x86"), (8, "mips"), (21, "powerpc64"), (22, "s390x"), (40, "arm"), (62, "x86_64")];
    let known = known.iter().chain(&[(183, "aarch64"), (243, "riscv64"), (258, "loongarch64")]);
    known.clone().find(|k| k.0 == machine).map_or_else(|| format!("machine {machine}"), |k| k.1.into())
}

/// Whether the kernel may hand that machine's programs to an emulator (qemu): a `binfmt_misc` entry is for it, or, as
/// in a container, the entries cannot be seen.
fn emulated(machine: &[u8]) -> bool {
    let dir = "/proc/sys/fs/binfmt_misc";
    let (Ok(entries), true) = (fs::read_dir(dir), Path::new(dir).join("status").exists()) else { return true };
    let hex = format!("{:02x}{:02x}", machine[0], machine[1]);
    // A magic in hexadecimal from the file's start: the machine is its bytes 18 and 19.
    let takes = |t: &str| {
        let mut magic = t.lines().filter_map(|l| l.strip_prefix("magic "));
        t.starts_with("enabled") && magic.any(|m| m.starts_with("7f454c46") && m.get(36..40) == Some(&hex))
    };
    entries.flatten().any(|e| fs::read_to_string(e.path()).is_ok_and(|t| takes(&t)))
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
    }

    #[test]
    fn damaged_programs_never_panic() {
        let d = std::env::temp_dir().join(format!("lsinstalled-why-{}", std::process::id()));
        fs::create_dir(&d).unwrap();
        let p = d.join("p");
        let own = fs::read(std::env::current_exe().unwrap()).unwrap();
        let why = |b: &[u8]| {
            fs::write(&p, b).unwrap();
            broken(p.to_str().unwrap())
        };
        assert_eq!(why(&own), None);
        assert_eq!(why(b""), None, "a shell runs it");
        for cut in [4, 5, 20, 63, 64, 100, 300] {
            assert!(why(&own[..cut]).unwrap().contains("cut short"), "{cut}");
        }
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

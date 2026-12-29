//! The shared libraries that a program needs, and those that they need, looked for where its loader would: one that is not there, or
//! that has not the version of a symbol that is asked of it, keeps the program from starting. Read from the files; nothing is loaded.
//!
//! The rules are those of glibc's `elf/dl-load.c` and `elf/dl-version.c`, and of musl's `ldso/dynlink.c`. What is told here is that a
//! program does not start: wherever something could make it start all the same, nothing is told.

mod search;

use super::{
    elf::{Elf, Needs},
    ldcache::Cache,
};
use crate::sys::prelude::*;
use crate::sys::{
    call,
    collections::HashMap,
    env, fs,
    os::unix::fs::{OpenOptionsExt as _, PermissionsExt as _},
    path::Path,
};
use crate::{audit::caps, cache, cmds, out};

/// The loaders known here: the machine of their programs, whether of 64 bits, and the directory of Debian's libraries.
const LOADERS: [(&str, u64, bool, &str); 3] = [
    ("ld-linux-x86-64.so.2", 62, true, "x86_64-linux-gnu"),
    ("ld-linux-aarch64.so.1", 183, true, "aarch64-linux-gnu"),
    ("ld-linux.so.2", 3, false, "i386-linux-gnu"),
];
/// What musl takes for itself, after `lib`.
const MUSL: [&str; 7] = ["c.", "pthread.", "rt.", "m.", "dl.", "util.", "xnet."];
/// The most files looked for, and the most libraries loaded, for one program: 280 is the most known.
const TRIES: usize = 50_000;
const LOADED: usize = 2000;

/// What was found in one call, for the programs that come after.
#[derive(Default)]
pub struct Libs {
    /// What is at each path looked at.
    paths: HashMap<String, Found>,
    files: Vec<File>,
    /// The system's list, once it was asked for; the error, when it cannot be read.
    list: Option<Result<Cache, ()>>,
    /// Whether the program is started in an environment that is not the one here: then nothing is told.
    pub elsewhere: bool,
}

#[derive(Clone, Copy)]
enum Found {
    /// Its place in `files`.
    File(usize),
    Nothing,
    /// Closed to this user, or damaged: it says nothing.
    Unknown,
}

struct File {
    path: String,
    /// Its machine, and whether it is of 64 bits and has the highest byte of a number first.
    built: (u64, bool, bool),
    needs: Needs,
}

/// The search for one program.
struct Walk<'a> {
    libs: &'a mut Libs,
    loader: &'a str,
    musl: bool,
    built: (u64, bool, bool),
    /// What the loader has loaded, in its order: the places in `files`, and in this list the one that asked for it.
    loaded: Vec<(usize, usize)>,
    /// The places in `files` by the names they were asked for, and by those they say they have.
    names: HashMap<String, usize>,
    /// The names looked for, each with who asked, by its place in `loaded`.
    found: Vec<(String, usize)>,
    /// Where each of those in `loaded` has libraries looked for: a file can name ten thousand directories.
    dirs: HashMap<usize, Vec<String>>,
    /// `LD_LIBRARY_PATH`: whoever asks here is who would start the program.
    asked: Vec<String>,
    /// Where the loader looks last.
    last: Vec<String>,
    tries: usize,
    /// Whether something was met that says nothing: then there is nothing to tell.
    unsure: bool,
}

impl Libs {
    /// What keeps `e`, the program at `p` that has this `loader`, from starting.
    pub fn lacking(&mut self, e: &mut Elf, p: &str, loader: &str) -> Option<String> {
        let (dir, name) = loader.rsplit_once('/').filter(|_| !self.elsewhere)?;
        let musl = dir == "/lib" && name.starts_with("ld-musl-");
        let built = (e.machine, e.wide, e.big);
        let known = LOADERS.iter().find(|l| l.0 == name && ["/lib", "/lib64", "/usr/lib", "/usr/lib64"].contains(&dir));
        let debian = match known {
            Some(l) if (l.1, l.2, false) == built => l.3,
            None if musl => "",
            _ => return None,
        };
        let needs = e.needs()?;
        let own = needs.name.clone().filter(|_| !musl);
        self.files.push(File { path: p.into(), built, needs });
        let self_at = self.files.len() - 1;
        let mut w = Walk {
            loaded: vec![(self_at, 0)],
            libs: self,
            loader,
            musl,
            built,
            // glibc takes a program for a library that has its name.
            names: own.map(|n| (n, self_at)).into_iter().collect(),
            found: Vec::new(),
            dirs: HashMap::new(),
            asked: Vec::new(),
            last: Vec::new(),
            tries: TRIES,
            unsure: false,
        };
        w.places(debian);
        let why = w.library().or_else(|| w.version())?;
        (!w.unsure && !w.varies() && w.usual(p)).then_some(why)
    }
}

/// The variable `name`, when there is something in it.
fn set(name: &str) -> Option<String> {
    env::var_os(name).map(|v| v.to_string_lossy().into_owned()).filter(|v| !v.is_empty())
}

impl Walk<'_> {
    /// Loads what is needed, one after another as the loader does, up to the first that is not there.
    fn library(&mut self) -> Option<String> {
        let mut by = 0;
        while let Some(&(file, _)) = self.loaded.get(by) {
            self.unsure |= self.libs.files[file].needs.odd || self.loaded.len() > LOADED;
            if self.unsure {
                return None;
            }
            for i in 0..self.libs.files[file].needs.libraries.len() {
                let name = self.libs.files[file].needs.libraries[i].clone();
                if self.names.contains_key(&name) || self.itself(&name) {
                    continue;
                }
                self.found.push((name.clone(), by));
                let Some(found) = self.find(&name, by) else {
                    if self.unsure {
                        return None;
                    }
                    let whose = if by == 0 {
                        String::new()
                    } else {
                        format!(", which {} needs", out::name(&self.libs.files[file].path))
                    };
                    return Some(format!("a library it needs is not there: {}{whose}", out::name(&name)));
                };
                // musl goes by the name of the file alone.
                if let Some(own) = self.libs.files[found].needs.name.clone().filter(|_| !self.musl) {
                    self.names.entry(own).or_insert(found);
                }
                self.names.insert(name, found);
                if !self.loaded.iter().any(|l| l.0 == found) {
                    self.loaded.push((found, by));
                }
            }
            by += 1;
        }
        None
    }

    /// Whether the loader has `name` in itself.
    fn itself(&self, name: &str) -> bool {
        if self.musl {
            return name.strip_prefix("lib").is_some_and(|n| MUSL.iter().any(|m| n.starts_with(m)));
        }
        self.loader.rsplit('/').next() == Some(name) || self.kernels(name)
    }

    /// Whether it is what the kernel puts in every program.
    fn kernels(&self, name: &str) -> bool {
        name == if self.built.0 == 3 { "linux-gate.so.1" } else { "linux-vdso.so.1" }
    }

    /// The first version that one of those loaded asks of another in vain. musl does not look.
    fn version(&mut self) -> Option<String> {
        if self.musl || self.unsure {
            return None;
        }
        for i in 0..self.loaded.len() {
            let by = self.loaded[i].0;
            for k in 0..self.libs.files[by].needs.wants.len() {
                let name = &self.libs.files[by].needs.wants[k].0;
                if self.kernels(name) {
                    continue;
                }
                // libc comes with its loader: they are made for each other, and one file less is read for nearly every program.
                if self.itself(name) && self.libs.files[by].needs.name.as_deref() == Some("libc.so.6") {
                    continue;
                }
                let of = if self.itself(name) { self.file(self.loader.to_owned())? } else { *self.names.get(name)? };
                let (by, of) = (&self.libs.files[by], &self.libs.files[of]);
                let Some(has) = &of.needs.has else { continue };
                let wants = &by.needs.wants[k].1;
                let Some(lacks) = wants.iter().find(|w| !has.contains(&w.sum)) else { continue };
                let f = cache::open(Path::new(&by.path), u64::MAX).ok()?.0;
                let version = Elf::new(&f)?.text(lacks.name)?;
                let whose = if i == 0 { "it".into() } else { format!("its library {}", out::name(&by.path)) };
                let (version, of) = (out::name(&version), out::name(&of.path));
                return Some(format!("{whose} needs {version}, which {of} does not have"));
            }
        }
        None
    }

    /// The library at `path`, when it is for the machine of the program: the loader passes by the others.
    fn file(&mut self, path: String) -> Option<usize> {
        let Some(tries) = self.tries.checked_sub(1) else {
            self.unsure = true;
            return None;
        };
        self.tries = tries;
        let found = match self.libs.paths.get(&path) {
            Some(f) => *f,
            None => self.libs.look(path),
        };
        match found {
            Found::File(i) if self.libs.files[i].built == self.built => return Some(i),
            Found::Unknown => self.unsure = true,
            _ => {}
        }
        None
    }

    /// Whether the loader is the one its name says, and nothing is asked of it for this program that was not looked at: more
    /// libraries, or the rules for a program that starts with more rights.
    fn usual(&self, p: &str) -> bool {
        let raised =
            fs::metadata(p).map_or(true, |m| m.permissions().mode() & 0o6000 != 0) || caps::of(Path::new(p)).is_some();
        // Another one in its place, as those that run glibc's programs on musl or on NixOS, has places of its own: Nix's loader has a list
        // too, whose path ends like this one's.
        let place: &[u8] = if self.musl { b"/etc/ld-musl-" } else { b"\0/etc/ld.so.cache\0" };
        let own = |b: Vec<u8>| b.windows(place.len()).any(|w| w == place);
        let more = || fs::metadata("/etc/ld.so.preload").map_or_else(|e| !cmds::nowhere(&e), |m| m.len() > 0);
        !raised
            && !["LD_PRELOAD", "LD_AUDIT"].into_iter().any(|k| set(k).is_some())
            && (self.musl || !more())
            && cache::bytes(Path::new(self.loader), 16 << 20).is_some_and(own)
    }
}

impl Libs {
    /// Reads what is at `path`, and remembers it.
    fn look(&mut self, path: String) -> Found {
        // Asked first: opening a device can do something. If it is another by the time it is opened, nobody waits for it.
        let open = |p: &str| fs::File::options().read(true).custom_flags(call::NONBLOCK).open(p).ok();
        let found = match fs::metadata(&path) {
            Ok(m) if m.is_file() => open(&path).and_then(|f| self.read(&f, &path)),
            Err(e) if cmds::nowhere(&e) => {
                self.paths.insert(path, Found::Nothing);
                return Found::Nothing;
            }
            _ => None,
        };
        let found = found.map_or(Found::Unknown, Found::File);
        self.paths.insert(path, found);
        found
    }

    fn read(&mut self, f: &fs::File, path: &str) -> Option<usize> {
        let mut e = Elf::new(f)?;
        e.segments()?;
        let needs = (e.kind == 3).then(|| e.needs())??;
        self.files.push(File { path: path.into(), built: (e.machine, e.wide, e.big), needs });
        Some(self.files.len() - 1)
    }
}

#[cfg(test)]
mod tests;

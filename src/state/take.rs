//! What is installed now: all packages from one reading of their databases, and what is in the directories of `PATH` beside them.

use super::{
    content::{self, Sums, by_content, named},
    record::{Program, Record, State, What},
    starts,
};
use crate::sys::prelude::*;
use crate::sys::{fs, io::ErrorKind, mem, path::Path, thread::sleep, time::Duration};
use crate::{
    cache,
    cmds::{self, told},
    out, pkg,
};

/// A state, and what it was made from.
pub struct Taken {
    pub state: State,
    /// The files of packages in the directories looked at, in order, each with its package and version.
    files: Vec<(String, String, String)>,
}

impl Taken {
    pub fn owner(&self, path: &str) -> Option<(&str, &str)> {
        let i = self.files.binary_search_by(|f| f.0[..].cmp(path)).ok()?;
        Some((&self.files[i].1, &self.files[i].2))
    }
}

#[cfg(test)]
impl Taken {
    pub fn of(state: State) -> Self {
        Taken { state, files: Vec::new() }
    }
}

/// The directories of `PATH`, without links and each once: a state is of the machine, not of the order one shell has them.
pub fn dirs() -> Vec<String> {
    let full = |d: &String| match told(fs::canonicalize(d)).and_then(|p| p.to_str().map(str::to_owned)) {
        Some(d) => d,
        // Not there, or closed: at least not with two slashes, or one at the end.
        None => d.split('/').filter(|n| !matches!(*n, "" | ".")).fold(String::new(), |d, n| d + "/" + n),
    };
    // One from the directory of who asks is of no machine.
    let mut all: Vec<String> = cmds::path_dirs().iter().filter(|d| d.starts_with('/')).map(full).collect();
    all.sort();
    all.dedup();
    all
}

/// What is installed now, with the programs in `dirs` and what starts by itself for `home`; or why it could not be seen whole.
pub fn take(dirs: &[String], home: Option<&str>) -> Result<Taken, String> {
    for _ in 0..4 {
        let (began, stamps) = (cache::now(), pkg::moved());
        let mut packages = pkg::all(dirs)?;
        let mut files: Vec<_> = packages
            .iter_mut()
            .flat_map(|(n, v, files)| mem::take(files).into_iter().map(|f| (f, n.clone(), v.clone())))
            .collect();
        files.sort_unstable();
        let mut taken = Taken { state: State::new(Vec::new()), files };
        let mut records = programs(dirs, &taken)?;
        // A file changed again within a tick of the kernel's clock could keep its stamp: the state is of after that.
        let stamped = |r: &&Record| r.what == What::Program && !by_content();
        let fresh = records.iter().filter(stamped).find(|r| cache::fresh(&r.value, began));
        let wait = fresh.map(|r| if r.value.contains(".0.") { 700 } else { 25 });
        let record = |(key, value, _)| Record { what: What::Package, key, value };
        records.extend(packages.into_iter().map(record));
        records.extend(starts::all("", home));
        records.extend(home.map(|h| Record { what: What::Home, key: h.into(), value: String::new() }));
        taken.state = State::new(records);
        match wait {
            // Installed meanwhile, its programs would be told as nobody's.
            None if cmds::doubt() => return Err("a file or a directory could not be read".into()),
            None if pkg::moved() == stamps => return Ok(taken),
            _ => sleep(Duration::from_millis(wait.unwrap_or(25))),
        }
    }
    Err("packages or programs go on changing, or have dates to come".into())
}

/// The directories, and the programs in them that no package has.
fn programs(dirs: &[String], packages: &Taken) -> Result<Vec<Record>, String> {
    // One that became a link since the state was taken goes last: the programs of both are under the other's name.
    let mut order = dirs.to_vec();
    order.sort_by_key(|d| told(fs::canonicalize(d)).is_some_and(|r| *r != *Path::new(d)));
    let found = cmds::every(&order);
    if let Some(d) = found.cut {
        return Err(format!("{} could not be read", out::name(&d)));
    }
    let dir = |d: &String| Record {
        what: What::Directory,
        key: d.clone(),
        value: if found.shut.contains(d) { "shut" } else { "" }.into(),
    };
    let mut all: Vec<Record> = dirs.iter().map(dir).collect();
    // As `/bin` when a system merges it into `/usr`.
    let moved = |d: &String| Some((format!("{d}/"), told(fs::canonicalize(d)).filter(|r| **r != *Path::new(d))?));
    let moved: Vec<_> = dirs.iter().filter_map(moved).collect();
    let (mut own, mut sums) = (Vec::new(), Sums::default());
    for p in &found.paths {
        let key = named(p);
        let real = moved.iter().find_map(|(d, r)| Some(format!("{}/{}", r.display(), key.strip_prefix(&d[..])?)));
        // Nine in ten need no more.
        if packages.owner(real.as_ref().unwrap_or(&key)).is_none()
            && let Some(value) = program(p, &key, packages, &mut sums)?
        {
            own.push((key, value));
        }
    }
    if by_content() {
        content::origins(&mut own);
    }
    all.extend(own.into_iter().map(|(key, p)| Record { what: What::Program, key, value: p.text() }));
    Ok(all)
}

/// What identifies the program at `p`; `None` when it is not one.
fn program(p: &Path, path: &str, packages: &Taken, sums: &mut Sums) -> Result<Option<Program>, String> {
    let failed = |_| format!("{} could not be looked at", out::name(path));
    // Asked once: a second answer could be another.
    let m = match fs::metadata(p) {
        Ok(m) if !cmds::runnable_as(p, &m) => return Ok(None),
        Ok(m) => m,
        // What a link into a directory closed to this user leads to: said to be there, and not compared.
        Err(e) if by_content() && e.kind() == ErrorKind::PermissionDenied => {
            let target = told(fs::read_link(p)).map(|t| named(&t)).unwrap_or_default();
            return Ok(Some(Program { stamp: content::UNREAD.into(), package: None, target }));
        }
        // It leads to nothing that this user can run.
        Err(e) if cmds::closed(&e) => return Ok(None),
        Err(e) => return Err(failed(e)),
    };
    let link = fs::symlink_metadata(p).map_err(failed)?.is_symlink();
    let end = if link { Some(fs::canonicalize(p).map_err(failed)?) } else { None };
    let target = end.as_ref().map(|e| named(e)).unwrap_or_default();
    // Of a snap, a keg or a store: its file may be the same in every version.
    let package = pkg::bypath::owner(path);
    // What a package has at the other end is told with the package.
    let stamp = match packages.owner(&target) {
        Some(_) => "-".into(),
        None if by_content() => sums.of(end.as_deref().unwrap_or(p)).map_err(|e| {
            let why = if e.kind() == ErrorKind::Interrupted { "goes on changing" } else { "could not be read" };
            format!("{} {why}", out::name(path))
        })?,
        None => cache::stamp_of(&m),
    };
    Ok(Some(Program { stamp, package, target }))
}

//! Work shared by the processors, as `std::thread::scope` would share it, with processes in place of threads: each has a copy of all
//! its parent had, the heap and the statics too, so everything written for one thread holds as it is. A pipe brings back
//! what each found. Whatever goes wrong with them (none can be made, one is killed) only leaves more to do for the parent.
#![allow(unsafe_code)]

use super::{
    call::{self, Res, again, nr, syscall},
    fs::{self, File},
    io::{ErrorKind, Read as _, Write as _},
    path::Path,
    root,
    sync::atomic::{AtomicUsize, Ordering::Relaxed},
};
use alloc::{vec, vec::Vec};

/// The most processes that share the work. Measured on 16 processors, the audit of a desktop takes 853 ms with one, 230 with 4,
/// 138 with 8 and 134 with 16, which use half as much processor time again (docs/measurements.md).
pub const MOST: usize = 8;
/// How many files each must still be able to open when all the pipes are made: more than anything here has open at once.
const SPARE: usize = 8;
/// The memory that a control group must have for each process. With 1344 packages one takes 20 MB and eight take 62, and there
/// may be more packages. Where there is too little the kernel ends them all, and there is no answer.
const ROOM: usize = 32 << 20;

/// What `f` says of each of `0..jobs`, in order. It runs in several processes, one for each processor that this one may
/// use: nothing it changes is seen outside.
pub fn split(jobs: usize, f: &(dyn Fn(usize) -> Vec<u8> + Sync)) -> Vec<Vec<u8>> {
    let mut done = vec![None; jobs];
    let workers = if jobs > 1 { processors().min(MOST).min(jobs) } else { jobs };
    if let Some(next) = (workers > 1).then(shared).and_then(Result::ok) {
        // Whoever is free takes the next: some packages have a thousand times the files of others.
        let claim = || Some(next.fetch_add(1, Relaxed)).filter(|i| *i < jobs);
        let work = || core::iter::from_fn(claim).flat_map(|i| pack(i, &f(i))).collect();
        let helpers: Vec<_> = (1..workers).map_while(|_| start(work).ok()).collect();
        while let Some(i) = claim() {
            done[i] = Some(f(i));
        }
        let ids: Vec<usize> = helpers
            .into_iter()
            .map(|(id, mut from)| {
                let mut sent = Vec::new();
                // What came before an error is good.
                let _ = from.read_to_end(&mut sent);
                unpack(&sent, &mut done);
                id
            })
            .collect();
        // After the last pipe is closed: one of them may still be writing to an earlier one. From the last to the first, which is
        // number 1 where they have a space of numbers of their own (`unshare -p`): that one ends after all the others, and those
        // only when they have been waited for.
        ids.into_iter().rev().for_each(wait);
    }
    done.into_iter().enumerate().map(|(i, d)| d.unwrap_or_else(|| f(i))).collect()
}

/// The answer to job `i` as it is sent.
pub fn pack(i: usize, answer: &[u8]) -> Vec<u8> {
    [&i.to_ne_bytes(), &answer.len().to_ne_bytes(), answer].concat()
}

/// Puts each answer that came whole in its place.
pub fn unpack(mut sent: &[u8], done: &mut [Option<Vec<u8>>]) {
    while let Some((i, rest)) = sent.split_first_chunk() {
        let Some((len, rest)) = rest.split_first_chunk() else { break };
        let Some((answer, rest)) = rest.split_at_checked(usize::from_ne_bytes(*len)) else { break };
        done[usize::from_ne_bytes(*i)] = Some(answer.to_vec());
        sent = rest;
    }
}

/// How many processors this process may use.
fn processors() -> usize {
    allowed().min(root::outside(|| granted(Path::new("/"))).unwrap_or(usize::MAX))
}

/// How many of them its control groups grant it time and memory for, as `docker run --cpus 1` and `--memory` do: it sees
/// them all, and work shared by eight processes takes a fifth longer than in one there.
/// shortcut: only control groups of version 2; with the old ones it is as many as it sees.
pub fn granted(root: &Path) -> Option<usize> {
    let groups = fs::read_to_string(root.join("proc/self/cgroup")).ok()?;
    let top = root.join("sys/fs/cgroup");
    let own = top.join(groups.lines().find_map(|l| l.strip_prefix("0::/"))?);
    let time = |dir: &Path| {
        let text = fs::read_to_string(dir.join("cpu.max")).ok()?;
        let (time, of) = text.trim().split_once(' ')?;
        // `max` is no number.
        Some(time.parse::<usize>().ok()?.div_ceil(of.parse::<usize>().ok()?.max(1)))
    };
    let memory = |dir: &Path| {
        let most = fs::read_to_string(dir.join("memory.max")).ok()?.trim().parse::<usize>().ok()?;
        Some((most / ROOM).max(1))
    };
    own.ancestors().take_while(|d| d.strip_prefix(&top).is_ok()).flat_map(|d| [time(d), memory(d)]).flatten().min()
}

/// How many it may run on, whatever else runs there.
fn allowed() -> usize {
    // As many as Linux can be built for: with less room than the machine has, the call fails.
    let mut set = [0u64; 128];
    // SAFETY: the kernel writes at most the size given over `set`.
    let n = unsafe { syscall(nr::SCHED_GETAFFINITY, [0, size_of_val(&set), (&raw mut set) as usize, 0, 0, 0]) };
    n.map_or(1, |_| set.iter().map(|w| w.count_ones() as usize).sum())
}

/// A number that this process and those it makes from now on all see, for as long as any of them lives.
fn shared() -> Res<&'static AtomicUsize> {
    const READ_WRITE: usize = 3;
    const SHARED_ANONYMOUS: usize = 0x21;
    // SAFETY: at an address the kernel picks, over nothing.
    let at = unsafe { syscall(nr::MMAP, [0, size_of::<usize>(), READ_WRITE, SHARED_ANONYMOUS, usize::MAX, 0]) }?;
    // SAFETY: the start of a page of zeros, never unmapped, and used only through this type.
    Ok(unsafe { &*core::ptr::with_exposed_provenance(at) })
}

/// Makes a process that sends what `work` returns and ends: its number, and where to read that. It never outlives this one.
fn start(work: impl Fn() -> Vec<u8>) -> Res<(usize, File)> {
    // The signal that tells its parent of its end, which `clone` asks for and `fork` knows.
    const ENDED: usize = 17;
    let mut ends = [0i32; 2];
    // SAFETY: the kernel writes two numbers over `ends`.
    unsafe { syscall(nr::PIPE2, [(&raw mut ends) as usize, 0, 0, 0, 0, 0]) }?;
    let [from, mut to] = ends.map(File);
    if to.0 as usize + SPARE > most_open() {
        return Err(ErrorKind::Other.into());
    }
    let parent = call::getpid() as usize;
    // SAFETY: a copy of this process, which has one thread: nothing in it was left half done by another.
    match unsafe { syscall(nr::FORK, [ENDED, 0, 0, 0, 0, 0]) }? {
        0 => {
            // While this one could read it too, writing what nobody reads would wait for ever.
            drop(from);
            if dies_with(parent) {
                let _ = to.write_all(&work());
            }
            call::exit(0)
        }
        id => Ok((id, from)),
    }
}

/// The number that no open file may have, nor any above it.
fn most_open() -> usize {
    const FILES: usize = 7;
    let mut limit = [usize::MAX; 2];
    // SAFETY: the kernel writes two words over the two of `limit`.
    let _ = unsafe { syscall(nr::GETRLIMIT, [FILES, (&raw mut limit) as usize, 0, 0, 0, 0]) };
    limit[0]
}

/// Has the kernel kill this process when its parent ends, however that ends; false when that cannot be had.
fn dies_with(parent: usize) -> bool {
    const PDEATHSIG: usize = 1;
    const KILL: usize = 9;
    // SAFETY: no memory.
    let set = unsafe { syscall(nr::PRCTL, [PDEATHSIG, KILL, 0, 0, 0, 0]) };
    // It may have ended before that.
    // SAFETY: no arguments; it cannot fail.
    set.is_ok() && unsafe { syscall(nr::GETPPID, [0; 6]) } == Ok(parent)
}

/// Lets the process `id`, which has ended or is about to, go.
fn wait(id: usize) {
    // SAFETY: no memory. It fails when a parent that ignores its children passed that on: then the kernel has done it.
    let _ = again(|| unsafe { syscall(nr::WAIT4, [id, 0, 0, 0, 0, 0]) });
}

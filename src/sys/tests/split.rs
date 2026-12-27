//! Work shared by processes: the answers of one process, whatever becomes of the others. In a process of its own: the tests
//! have threads, and what is made of a process with threads must not touch the heap.

use super::super::split::{MOST, granted, pack, split, unpack};
use super::{Tmp, own};
use std::{collections::HashSet, fs, process};

/// As long as it is told to be, and never the same twice.
fn answer(i: usize) -> Vec<u8> {
    i.to_ne_bytes().iter().copied().cycle().take(i * 37 % 5000 + if i % 40 == 7 { 300_000 } else { 0 }).collect()
}

fn processors() -> usize {
    let all = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
    all.min(granted(own(std::path::Path::new("/"))).unwrap_or(usize::MAX))
}

#[test]
fn a_container_with_part_of_the_processors() {
    let d = Tmp::new("granted");
    let max = |dir: &str, t: &str| {
        fs::create_dir_all(d.0.join("sys/fs/cgroup").join(dir)).unwrap();
        fs::write(d.0.join("sys/fs/cgroup").join(dir).join("cpu.max"), t).unwrap();
        granted(own(&d.0))
    };
    let mine = |t: &str| {
        fs::create_dir_all(d.0.join("proc/self")).unwrap();
        fs::write(d.0.join("proc/self/cgroup"), t).unwrap();
    };
    assert_eq!(max("", "100000 100000\n"), None, "the groups are not told");
    mine("0::/\n");
    // As a container sees its own.
    for (t, want) in
        [("100000 100000", Some(1)), ("150000 100000", Some(2)), ("5000 100000", Some(1)), ("max 100000", None)]
    {
        assert_eq!(max("", &format!("{t}\n")), want, "{t}");
    }
    assert_eq!((max("", ""), max("", "1 0\n")), (None, Some(1)), "nothing the kernel says, and no harm");
    // One for each 32 MB, and never none.
    max("", "max 100000\n");
    let memory = |dir: &str, t: &str| {
        fs::write(d.0.join("sys/fs/cgroup").join(dir).join("memory.max"), t).unwrap();
        granted(own(&d.0))
    };
    for (t, want) in [("max", None), ("268435456", Some(8)), ("100000000", Some(2)), ("4096", Some(1)), ("", None)] {
        assert_eq!(memory("", &format!("{t}\n")), want, "{t}");
    }
    // The least of all the groups that it is in, and of no other.
    mine("1:cpu:/old\n0::/user/scope\n");
    max("", "max 100000\n");
    max("other", "100000 100000\n");
    assert_eq!(max("user", "300000 100000\n"), Some(3));
    assert_eq!(max("user/scope", "800000 100000\n"), Some(3));
    assert_eq!(max("user/scope", "200000 100000\n"), Some(2));
    assert_eq!((memory("user", "33554432\n"), memory("user", "max\n")), (Some(1), Some(2)));
    fs::write(d.0.join("sys/fs/cpu.max"), "1 1").unwrap();
    assert_eq!(max("user/scope", "200000 100000\n"), Some(2));
}

#[test]
#[ignore = "run by the next one, alone in its process"]
fn alone() {
    let me = process::id();
    for jobs in [0, 1, 2, 3, 500] {
        assert!(split(jobs, &answer) == (0..jobs).map(answer).collect::<Vec<_>>(), "{jobs} jobs");
    }
    // Slow enough that all of them get some.
    let slow = |_| {
        std::thread::sleep(std::time::Duration::from_millis(3));
        process::id().to_ne_bytes().to_vec()
    };
    let who: HashSet<Vec<u8>> = split(200, &slow).into_iter().collect();
    assert_eq!(who.len(), processors().min(MOST), "one for each processor, up to a number");
    // Whatever ends one of them, however far it got, what it leaves is done again: here, all of the others.
    for last in [0, 1, 30] {
        let dies = |i| {
            if process::id() != me && i >= last {
                process::abort();
            }
            answer(i)
        };
        assert!(split(300, &dies) == (0..300).map(answer).collect::<Vec<_>>(), "ended at {last}");
    }
    // Of the thread that made them.
    let left: String = fs::read_dir("/proc/self/task")
        .unwrap()
        .filter_map(|t| fs::read_to_string(t.unwrap().path().join("children")).ok())
        .collect();
    assert_eq!(left, "", "nobody is left, not even to be waited for");
}

#[test]
#[ignore = "run by the next one, where something is amiss"]
fn once() {
    assert!(split(500, &answer) == (0..500).map(answer).collect::<Vec<_>>(), "500 jobs");
}

#[test]
fn as_one_process_would_answer() {
    let can = |c: &str| process::Command::new("sh").arg("-c").arg(c).output().unwrap().status.success();
    let run = |before: &str, test: &str| {
        let own = std::env::current_exe().unwrap();
        let args = format!("{before} '{}' --exact own::tests::split::{test} --ignored --test-threads=1", own.display());
        let out = process::Command::new("sh").arg("-c").arg(args).output().unwrap();
        let said = String::from_utf8_lossy(&out.stdout).into_owned();
        assert!(
            out.status.success() && said.contains("1 passed"),
            "{before} {said} {}",
            String::from_utf8_lossy(&out.stderr)
        );
    };
    run("ulimit -c 0; exec", "alone");
    // What nobody reads any more ends who writes it.
    if can("strace -V") {
        run("timeout 20 strace -f -qq -o /dev/null -e trace=read -e inject=read:error=EIO:when=60+", "once");
    }
}

#[test]
fn a_message_cut_short_has_what_came_whole() {
    let all = [(2usize, "ab"), (0, ""), (1, "cde")];
    let sent: Vec<u8> = all.iter().flat_map(|(i, t)| pack(*i, t.as_bytes())).collect();
    for cut in 0..=sent.len() {
        let mut done = vec![None; 3];
        unpack(&sent[..cut], &mut done);
        let whole = [18, 34, 53].map(|end| cut >= end);
        let want = [(whole[1], ""), (whole[2], "cde"), (whole[0], "ab")];
        assert_eq!(done, want.map(|(there, t)| there.then(|| t.as_bytes().to_vec())), "{cut} bytes");
    }
}

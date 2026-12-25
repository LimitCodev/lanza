//! How lanza scales with the size of a machine: 3 thousand to 300 thousand programs. Not a pass/fail test; run it with
//! `cargo test --release -p lanza --test scale -- --ignored --nocapture` and compare the numbers with docs/measurements.md.

use lanza::state::{Key, Mode, State};
use lsinstalled::{
    item::{Action, Item},
    rank,
};
use std::time::{Duration, Instant};

/// Program-like names: lowercase words joined by dashes, deterministic.
fn names(n: usize) -> Vec<String> {
    const W: &[&str] = &["fire", "fox", "git", "lib", "x11", "py", "gtk", "kde", "node", "rust", "conf", "tool", "ctl"];
    let mut seed = 0x9E37_79B9_u64;
    let mut next = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed as usize
    };
    let mut v: Vec<String> = (0..n).map(|i| format!("{}-{}-{i}", W[next() % W.len()], W[next() % W.len()])).collect();
    v.sort_unstable();
    v
}

fn rss_kb() -> u64 {
    let s = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    s.lines()
        .find_map(|l| l.strip_prefix("VmRSS:"))
        .and_then(|v| v.trim().trim_end_matches(" kB").parse().ok())
        .unwrap_or(0)
}

fn median(mut v: Vec<Duration>) -> Duration {
    v.sort_unstable();
    v[v.len() / 2]
}

#[test]
#[ignore = "a measurement, not a check"]
fn scale() {
    println!("n items_ms filter_full_us keys_total_us worst_key_us rss_mb");
    for n in [3_000, 30_000, 300_000] {
        let names = names(n);
        let before = rss_kb();
        let t = Instant::now();
        let items: Vec<Item> =
            names.into_iter().map(|c| Item::new(c, String::new(), "", String::new(), Action::Cmd { dir: 0 })).collect();
        let build = t.elapsed();
        let rss = rss_kb().saturating_sub(before);
        let full = median(
            (0..5)
                .map(|_| {
                    let t = Instant::now();
                    std::hint::black_box(rank::filter(&items, &rank::tokens("f")));
                    t.elapsed()
                })
                .collect(),
        );
        let toks = rank::tokens("f");
        let t = Instant::now();
        let h = rank::hits(&items, &toks, 0..items.len() as u32);
        let th = t.elapsed();
        let t = Instant::now();
        std::hint::black_box(rank::order(&items, &h, &toks));
        println!("  first key: search {} us, order {} us, {} hits", th.as_micros(), t.elapsed().as_micros(), h.len());
        // Typing "firefox git" one key at a time, as the launcher does: each key refilters.
        let mut st = State::new(Mode::Cmds, items, None);
        let (mut total, mut worst) = (Duration::ZERO, Duration::ZERO);
        for c in "fire git".chars() {
            let t = Instant::now();
            st.key(Key::Char(c));
            let d = t.elapsed();
            total += d;
            worst = worst.max(d);
        }
        println!(
            "{n} {:.1} {} {} {} {:.1}",
            build.as_secs_f64() * 1e3,
            full.as_micros(),
            total.as_micros(),
            worst.as_micros(),
            rss as f64 / 1024.0
        );
    }
}

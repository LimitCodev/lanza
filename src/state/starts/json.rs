//! The parts of Claude Code's own file that run something. No more of JSON than where a value ends.

use super::places::KEYS;
use crate::sys::prelude::*;

/// The values of `KEYS` in `b`, wherever they are, one after another, each after the names of what it is in, as a
/// project is trusted by its name. Without empty ones: each new project adds some. All of
/// `b` when it does not end as JSON does: what cannot be followed is not told as empty.
pub fn parts(b: Vec<u8>) -> Vec<u8> {
    let (mut out, mut i) = (Vec::new(), 0);
    // The name before the value that comes, and those of what it is in.
    let (mut key, mut within) = (0..0, Vec::new());
    while i < b.len() {
        let start = i;
        let Some(end) = next(&b, i) else { return b };
        i = end;
        match depth(b[start]) {
            1 => within.push(core::mem::take(&mut key)),
            -1 => match within.pop() {
                Some(k) => key = k,
                None => return b,
            },
            _ => {}
        }
        if b[start] != b'"' {
            continue;
        }
        // A key with an escape could be any of them.
        let name = &b[start + 1..i - 1];
        let known = name.contains(&b'\\') || KEYS.iter().any(|k| k.as_bytes() == name);
        let after = b[i..].iter().position(|c| !c.is_ascii_whitespace()).map_or(b.len(), |n| i + n);
        if b.get(after) != Some(&b':') {
            continue;
        }
        if !known {
            key = start..i;
            continue;
        }
        // To the comma after it, or the end of what it is in.
        let mut inner = 0;
        i = after + 1;
        while i < b.len() && !(inner == 0 && matches!(b[i], b',' | b'}' | b']')) {
            inner += depth(b[i]);
            let Some(end) = next(&b, i) else { return b };
            i = end;
        }
        if b[after + 1..i].iter().any(|c| !c.is_ascii_whitespace() && depth(*c) == 0) {
            for k in &within {
                out.extend_from_slice(&b[k.clone()]);
            }
            out.extend_from_slice(&b[start..i]);
        }
    }
    if within.is_empty() { out } else { b }
}

fn depth(c: u8) -> i64 {
    match c {
        b'{' | b'[' => 1,
        b'}' | b']' => -1,
        _ => 0,
    }
}

/// Where what starts at `i` ends: a string as one, or a byte. `None` for a string that does not end.
fn next(b: &[u8], i: usize) -> Option<usize> {
    if b[i] != b'"' {
        return Some(i + 1);
    }
    let mut i = i + 1;
    while *b.get(i)? != b'"' {
        i += if b[i] == b'\\' { 2 } else { 1 };
    }
    Some(i + 1)
}

//! Copying, filling, comparing and the heap.
#![allow(unsafe_code)]

use super::super::{bytes, heap::Heap};
use proptest::prelude::*;
use std::alloc::{GlobalAlloc as _, Layout};

proptest! {
    #![proptest_config(ProptestConfig { cases: 4000, failure_persistence: None, ..ProptestConfig::default() })]

    #[test]
    fn copies_that_overlap(from in 0..200usize, to in 0..200usize, n in 0..300usize) {
        let mut a: Vec<u8> = (0..500).map(|i| (i % 251) as u8).collect();
        let mut b = a.clone();
        a.copy_within(from..from + n, to);
        // SAFETY: both ranges end before 500.
        unsafe { bytes::copy(b.as_mut_ptr().add(to), b.as_ptr().add(from), n) };
        prop_assert_eq!(a, b);
    }

    #[test]
    fn fills(from in 0..40usize, n in 0..300usize, c: u8) {
        let (mut a, mut b) = (vec![7u8; 400], vec![7u8; 400]);
        a[from..from + n].fill(c);
        // SAFETY: the range ends before 400.
        unsafe { bytes::fill(b.as_mut_ptr().add(from), c, n) };
        prop_assert_eq!(a, b);
    }

    #[test]
    fn comparisons(a in prop::collection::vec(any::<u8>(), 0..80), at in 0..80usize, x: u8, y: u8) {
        let mut b = a.clone();
        for (i, v) in [(at, x), (at / 2, y)] {
            if let Some(c) = b.get_mut(i) { *c = v; }
        }
        // SAFETY: both are `a.len()` bytes long.
        let said = unsafe { bytes::compare(a.as_ptr(), b.as_ptr(), a.len()) };
        prop_assert_eq!(said.cmp(&0), a.cmp(&b));
        let text: Vec<u8> = a.iter().map(|&c| c.max(1)).chain([0, 9]).collect();
        // SAFETY: it has a NUL.
        prop_assert_eq!(unsafe { bytes::length(text.as_ptr()) }, a.len());
    }
}

/// Blocks of every size asked for, grown, shrunk and freed in a random order: each keeps what was written in it, so no two
/// share a byte, and starts where its type needs.
#[test]
fn the_heap_gives_each_block_its_own_memory() {
    let heap = Heap::new();
    let mut seed = 1u64;
    let mut next = |n: usize| {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 33) as usize % n
    };
    let mut live: Vec<(*mut u8, Layout, u8)> = Vec::new();
    // SAFETY, for the whole test: every block is used within its size and given back once, with its layout.
    let holds = |p: *mut u8, n: usize, c: u8| unsafe { std::slice::from_raw_parts(p, n) }.iter().all(|&b| b == c);
    for i in 0..60_000 {
        let most = if next(200) == 0 { 3 << 20 } else { 2 << next(12) };
        let size = 1 + next(most);
        let mark = i as u8;
        match next(5) {
            0 | 1 => {
                let l = Layout::from_size_align(size, 1 << next(5)).unwrap();
                let zero = next(2) == 0;
                let p = unsafe { if zero { heap.alloc_zeroed(l) } else { heap.alloc(l) } };
                assert!(!p.is_null() && (p as usize).is_multiple_of(16) && (!zero || holds(p, size, 0)));
                unsafe { p.write_bytes(mark, size) };
                live.push((p, l, mark));
            }
            2 if !live.is_empty() => {
                let k = next(live.len());
                let (p, l, c) = live[k];
                let q = unsafe { heap.realloc(p, l, size) };
                assert!(!q.is_null() && holds(q, size.min(l.size()), c), "grown or shrunk with what it had");
                unsafe { q.write_bytes(mark, size) };
                live[k] = (q, Layout::from_size_align(size, l.align()).unwrap(), mark);
            }
            _ if !live.is_empty() => {
                let (p, l, c) = live.swap_remove(next(live.len()));
                assert!(holds(p, l.size(), c), "nobody else wrote there");
                unsafe { heap.dealloc(p, l) };
            }
            _ => {}
        }
    }
    let l = Layout::from_size_align(10, 4096).unwrap();
    assert_eq!(unsafe { heap.alloc(l) } as usize % 4096, 0);
    assert!(unsafe { heap.alloc(Layout::from_size_align(10, 8192).unwrap()) }.is_null(), "more than it can promise");
}

/// What is freed is used again, and the last block cut grows in place but never past the piece it is in.
#[test]
fn the_heap_uses_again_and_stays_inside() {
    let heap = Heap::new();
    let of = |n| Layout::from_size_align(n, 1).unwrap();
    // SAFETY: as above.
    unsafe {
        let blocks: Vec<usize> = (0..50).map(|_| heap.alloc(of(100)) as usize).collect();
        for &p in &blocks {
            heap.dealloc(p as *mut u8, of(100));
        }
        let mut again: Vec<usize> = (0..50).map(|_| heap.alloc(of(100)) as usize).collect();
        again.sort_unstable();
        assert_eq!(again, blocks);

        let first = heap.alloc(of(1000)) as usize;
        assert_eq!(heap.realloc(first as *mut u8, of(1000), 5000) as usize, first, "the last one");
        let next = heap.alloc(of(1)) as usize;
        assert!(next >= first + 5000);
        let mut last = next;
        // Until a block of the largest size would end past the piece, which is 4 MB.
        while last + (1 << 20) <= blocks[0] + (4 << 20) {
            last = heap.alloc(of(100 << 10)) as usize;
        }
        let moved = heap.realloc(last as *mut u8, of(100 << 10), 1 << 20) as usize;
        assert!(moved != last && !(blocks[0]..blocks[0] + (4 << 20)).contains(&moved));
    }
}

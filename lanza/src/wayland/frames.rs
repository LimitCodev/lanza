//! The frames given to the compositor: two in one file in memory, so that one is written while the other is shown.

use super::wire::Wire;
use crate::{canvas::Canvas, screen::Res};
use rustix::fs::{MemfdFlags, memfd_create};
use std::{
    fs::File,
    os::{fd::AsFd as _, unix::fs::FileExt as _},
};

pub struct Frames {
    file: File,
    /// The ids of both, and whether the compositor has it.
    both: [(u32, bool); 2],
}

impl Frames {
    pub fn new(w: &mut Wire, shm: u32, cv: &Canvas) -> Res<Frames> {
        let size = cv.bytes().len() as u32;
        let file = File::from(memfd_create("lanza", MemfdFlags::CLOEXEC)?);
        file.set_len(u64::from(size) * 2)?;
        let pool = w.id();
        w.req(shm, 0, &[pool, size * 2]);
        let both = [0, size].map(|at| {
            let id = w.id();
            // ARGB, premultiplied, in the order of the machine: format 0.
            w.req(pool, 0, &[id, at, cv.w as u32, cv.h as u32, cv.w as u32 * 4, 0]);
            (id, false)
        });
        // The frames keep the memory.
        w.req(pool, 1, &[]);
        w.send(Some(file.as_fd()))?;
        Ok(Frames { file, both })
    }

    /// Writes the frame where the compositor does not read: the id of what to show.
    pub fn write(&mut self, w: &mut Wire, cv: &Canvas) -> Res<u32> {
        let i = loop {
            if let Some(i) = self.both.iter().position(|b| !b.1) {
                break i;
            }
            let ids = self.both.map(|b| b.0);
            let e = w.until(&ids)?;
            self.released(e.obj);
        };
        let b = cv.bytes();
        self.file.write_all_at(b, (b.len() * i) as u64)?;
        self.both[i].1 = true;
        Ok(self.both[i].0)
    }

    /// The compositor is done with one; false when `id` is none of them.
    pub fn released(&mut self, id: u32) -> bool {
        let one = self.both.iter_mut().find(|b| b.0 == id);
        one.map(|b| b.1 = false).is_some()
    }
}

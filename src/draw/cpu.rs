//! Frames painted on the CPU into a buffer kept between keystrokes; only the band of rows that changed is sent, with
//! `PutImage` through the X socket.

use super::{Backend, Damage};
use crate::{
    canvas::Canvas,
    font::Fonts,
    layout::Layout,
    state::State,
    view,
    xwin::{Res, Xwin},
};
use std::time::Instant;

pub struct Cpu {
    cv: Canvas,
    damage: Damage,
}

impl Cpu {
    pub fn new(l: &Layout) -> Cpu {
        Cpu { cv: Canvas::new(l.w, l.h), damage: Damage::default() }
    }
}

impl<'a> Backend<'a> for Cpu {
    fn frame(&mut self, x: &'a Xwin, f: &mut Fonts, st: &State, l: &Layout, all: bool) -> Res<()> {
        let t = Instant::now();
        let parts = self.damage.parts(st, l, all);
        for &p in &parts {
            view::paint_part(&mut self.cv, f, st, l, p);
        }
        let painted = t.elapsed();
        if let Some((y, h)) = super::band(l, &parts) {
            x.put(&self.cv, y, h)?;
        }
        super::trace(painted, t.elapsed().checked_sub(painted).unwrap());
        Ok(())
    }
}

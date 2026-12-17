//! Frames painted on the CPU into a buffer kept between keystrokes; only the band of rows that changed is sent, with
//! `PutImage` through the X socket.

use super::{Backend, Danio};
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
    danio: Danio,
}

impl Cpu {
    pub fn new(l: &Layout) -> Cpu {
        Cpu { cv: Canvas::new(l.w, l.h), danio: Danio::default() }
    }
}

impl<'a> Backend<'a> for Cpu {
    fn cuadro(&mut self, x: &'a Xwin, f: &mut Fonts, st: &State, l: &Layout, todo: bool) -> Res<()> {
        let t = Instant::now();
        let partes = self.danio.partes(st, l, todo);
        for &p in &partes {
            view::pintar(&mut self.cv, f, st, l, p);
        }
        let pintado = t.elapsed();
        if let Some((y, h)) = super::franja(l, &partes) {
            x.put(&self.cv, y, h)?;
        }
        super::traza(pintado, t.elapsed().checked_sub(pintado).unwrap());
        Ok(())
    }
}

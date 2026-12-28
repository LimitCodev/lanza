//! `Screen` for the connection of `Way`: the size of the frame, and each one given to the compositor.

use super::{Role, Way, frames::Frames, windows};
use crate::{
    canvas::Canvas,
    draw::{band, trace},
    font::Fonts,
    layout::{self, Layout},
    screen::{In, Res, Screen},
    state::State,
    view,
};
use lsinstalled::item::Item;
use std::time::Instant;

/// `l` with its size a whole number of the compositor's units, and that number.
fn whole(mut l: Layout, scale: f32) -> (Layout, (u32, u32)) {
    let units = |px: i32| (px as f32 / scale).ceil().max(1.0);
    let (w, h) = (units(l.w), units(l.h));
    (l.w, l.h) = ((w * scale).round() as i32, (h * scale).round() as i32);
    (l, (w as u32, h as u32))
}

impl Screen for Way {
    fn layout(&mut self) -> Res<Layout> {
        while !self.configured {
            if let Some(e) = self.wire.next(None)? {
                // As Sway does where no monitor is on.
                if let In::Gone = self.event(&e)? {
                    return Err("Wayland: the compositor closed the window before it was shown".into());
                }
            }
        }
        let (_, w, h, scale) = self.output;
        if self.scale <= 0.0 {
            self.scale = scale.max(1) as f32;
        }
        // Without a viewport a unit is a whole number of pixels.
        if self.viewport == 0 {
            self.scale = self.scale.ceil();
        }
        let px = |units: u32| (units as f32 * self.scale) as u16;
        let (w, h) =
            if self.room.0 > 0 && self.room.1 > 0 { (px(self.room.0), px(self.room.1)) } else { (w as u16, h as u16) };
        // A monitor of which nothing is known: any today has these.
        let (w, h) = if w == 0 || h == 0 { (1280, 720) } else { (w, h) };
        let l = Layout::new(layout::scale(Some(self.scale * 96.0), self.wanted.as_deref()), w, h);
        let (l, size) = whole(l, self.scale);
        self.size = Some(size);
        Ok(l)
    }

    fn next(&mut self) -> Res<In> {
        if std::mem::take(&mut self.expose) {
            return Ok(In::Expose);
        }
        self.wire.flush()?;
        match self.wire.next(self.kb.wait())? {
            Some(e) => self.event(&e),
            None => self.kb.again(),
        }
    }

    fn frame(&mut self, f: &mut Fonts, st: &State, l: &Layout, all: bool) -> Res<()> {
        let t = Instant::now();
        let first = self.cv.is_none();
        let parts = self.damage.parts(st, l, all);
        let Some((y, h)) = band(l, &parts) else { return Ok(()) };
        if first {
            let cv = Canvas::new(l.w, l.h);
            let frames = Frames::new(&mut self.wire, self.shm, &cv)?;
            self.cv = Some((cv, frames));
        }
        let Some((cv, frames)) = &mut self.cv else { return Ok(()) };
        for &p in &parts {
            view::paint_part(cv, f, st, l, p);
        }
        let painted = t.elapsed();
        let id = frames.write(&mut self.wire, cv)?;
        if let Some((w, h)) = self.size.filter(|_| first) {
            if let Role::Layer(layer) = self.role {
                // From the four sides to the middle.
                self.wire.req(layer, 1, &[0]);
                self.wire.req(layer, 0, &[w, h]);
            }
            if self.viewport == 0 {
                self.wire.req(self.surface, 8, &[self.scale as u32]);
            } else {
                self.wire.req(self.viewport, 2, &[w, h]);
            }
        }
        self.wire.req(self.surface, 1, &[id, 0, 0]);
        self.wire.req(self.surface, 9, &[0, y.cast_unsigned(), l.w.cast_unsigned(), h.cast_unsigned()]);
        self.wire.req(self.surface, 6, &[]);
        self.wire.flush()?;
        trace(painted, t.elapsed().saturating_sub(painted));
        Ok(())
    }

    fn windows(&mut self) -> Res<Vec<Item>> {
        windows::list(self)
    }

    fn activate(&mut self, window: u32) -> Res<()> {
        windows::activate(self, window)
    }
}

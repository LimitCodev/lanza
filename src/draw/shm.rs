//! Frames painted on the CPU like `cpu`, but handed over through a MIT-SHM segment the server reads in place,
//! instead of pushed through the X socket. The segment is a memfd written with `write_at`: no mmap, no unsafe.

use super::{Backend, Damage};
use crate::{
    canvas::Canvas,
    font::Fonts,
    layout::Layout,
    state::State,
    view,
    xwin::{Res, Xwin},
};
use std::{fs::File, os::unix::fs::FileExt, time::Instant};
use x11rb::{
    connection::Connection,
    cookie::Cookie,
    protocol::{
        shm::ConnectionExt as _,
        xproto::{ConnectionExt as _, GetInputFocusReply, ImageFormat},
    },
    rust_connection::RustConnection,
};

pub struct Shm<'a> {
    cv: Canvas,
    damage: Damage,
    file: File,
    seg: u32,
    /// A request sent after the last frame: once answered, the server has read the segment and it can be written again.
    read_back: Option<Cookie<'a, RustConnection, GetInputFocusReply>>,
}

impl<'a> Shm<'a> {
    /// `None` when the server has no MIT-SHM or cannot attach a segment (a remote display, say).
    pub fn new(x: &'a Xwin, l: &Layout) -> Option<Shm<'a>> {
        x.conn.shm_query_version().ok()?.reply().ok()?;
        let fd = rustix::fs::memfd_create("lanza", rustix::fs::MemfdFlags::CLOEXEC).ok()?;
        let file = File::from(fd);
        file.set_len(u64::from(x.w) * u64::from(x.h) * 4).ok()?;
        let seg = x.conn.generate_id().ok()?;
        x.conn.shm_attach_fd(seg, file.try_clone().ok()?, true).ok()?.check().ok()?;
        Some(Shm { cv: Canvas::new(l.w, l.h), damage: Damage::default(), file, seg, read_back: None })
    }
}

impl<'a> Backend<'a> for Shm<'a> {
    fn frame(&mut self, x: &'a Xwin, f: &mut Fonts, st: &State, l: &Layout, all: bool) -> Res<()> {
        let t = Instant::now();
        let parts = self.damage.parts(st, l, all);
        for &p in &parts {
            view::paint_part(&mut self.cv, f, st, l, p);
        }
        let painted = t.elapsed();
        if let Some((y, h)) = super::band(l, &parts) {
            if let Some(c) = self.read_back.take() {
                c.reply()?;
            }
            let stride = x.w as usize * 4;
            let off = y as usize * stride;
            self.file.write_all_at(&self.cv.bytes()[off..off + h as usize * stride], off as u64)?;
            let z = ImageFormat::Z_PIXMAP.into();
            x.conn.shm_put_image(
                x.win, x.gc, x.w, x.h, 0, y as u16, x.w, h as u16, 0, y as i16, x.depth, z, false, self.seg, 0,
            )?;
            self.read_back = Some(x.conn.get_input_focus()?);
            x.conn.flush()?;
        }
        super::trace(painted, t.elapsed().checked_sub(painted).unwrap());
        Ok(())
    }
}

//! The X server paints the frame with the RENDER extension: glyphs are uploaded once and drawn by id, rectangles are
//! filled through masks kept on the server, so a keystroke sends a few hundred bytes instead of pixels.

use super::{Backend, Damage, Part};
use crate::{
    canvas::{Brush, Canvas, Glyph},
    font::Fonts,
    layout::Layout,
    state::State,
    view,
    xwin::{RenderAsk, Res, Xwin},
};
use std::{collections::HashMap, time::Instant};
use x11rb::{
    connection::{Connection, RequestConnection},
    protocol::{
        render::{Color, ConnectionExt as _, CreatePictureAux, Glyphinfo, PictOp, PictType, Picture},
        xproto::{ConnectionExt as _, ImageFormat, Rectangle},
    },
};

pub struct Render<'a> {
    x: &'a Xwin,
    damage: Damage,
    /// Whole frames (the first, Expose) are painted here and sent as pixels: they come once, and would otherwise
    /// upload a mask the size of the window.
    cv: Canvas,
    /// The window as a RENDER picture.
    win: Picture,
    a8: u32,
    glyphs: u32,
    uploaded: Vec<bool>,
    /// A solid fill per color used.
    colors: HashMap<u32, Picture>,
    /// A coverage mask per rounded rectangle size: width, height, radius bits.
    masks: HashMap<(i32, i32, u32), Picture>,
    /// Glyphs waiting to be drawn: color, x, baseline, id. Sent in one request per run of a color.
    queue: Vec<(u32, i32, i32, u32)>,
    error: Option<Box<dyn std::error::Error>>,
}

fn color(rgb: u32, alpha: u16) -> Color {
    let c = |sh: u32| ((rgb >> sh) & 0xff) as u16 * 0x101;
    Color { red: c(16), green: c(8), blue: c(0), alpha }
}

impl<'a> Render<'a> {
    /// Fails when the server has no RENDER or no picture format for the window.
    pub fn new(ask: RenderAsk, x: &'a Xwin, l: &Layout) -> Res<Render<'a>> {
        let (version, formats) = ask?;
        version.reply(&x.conn)?;
        let f = formats.reply(&x.conn)?;
        let a8 = f.formats.iter().find(|p| p.type_ == PictType::DIRECT && p.depth == 8 && p.direct.alpha_mask == 0xff);
        let a8 = a8.ok_or("RENDER has no A8 format")?.id;
        let visuals = f.screens.iter().flat_map(|s| &s.depths).flat_map(|d| &d.visuals);
        let fmt =
            visuals.clone().find(|v| v.visual == x.visual).ok_or("RENDER has no format for the window visual")?.format;
        let win = x.conn.generate_id()?;
        x.conn.render_create_picture(win, x.win, fmt, &CreatePictureAux::new())?;
        let glyphs = x.conn.generate_id()?;
        x.conn.render_create_glyph_set(glyphs, a8)?;
        let (colors, masks) = (HashMap::new(), HashMap::new());
        Ok(Render {
            x,
            damage: Damage::default(),
            cv: Canvas::new(l.w, l.h),
            win,
            a8,
            glyphs,
            uploaded: Vec::new(),
            colors,
            masks,
            queue: Vec::new(),
            error: None,
        })
    }

    fn solid(&mut self, rgb: u32) -> Res<Picture> {
        if let Some(&p) = self.colors.get(&rgb) {
            return Ok(p);
        }
        let p = self.x.conn.generate_id()?;
        self.x.conn.render_create_solid_fill(p, color(rgb, 0xffff))?;
        self.colors.insert(rgb, p);
        Ok(p)
    }

    /// The coverage of a `w`×`h` rectangle with corners of radius `r`, painted by `Canvas` so both backends agree.
    fn mask(&mut self, w: i32, h: i32, r: f32) -> Res<Picture> {
        if let Some(&p) = self.masks.get(&(w, h, r.to_bits())) {
            return Ok(p);
        }
        let mut cv = Canvas::new(w, h);
        cv.round_rect(0, 0, w, h, r, 0);
        // Rows of a depth-8 image are padded to 4 bytes.
        let stride = (w as usize).div_ceil(4) * 4;
        let mut a = vec![0u8; stride * h as usize];
        for (y, fila) in cv.px.chunks(w as usize).enumerate() {
            fila.iter().enumerate().for_each(|(i, p)| a[y * stride + i] = (p >> 24) as u8);
        }
        let (c, pm, p, gc) = (&self.x.conn, c_id(self)?, c_id(self)?, c_id(self)?);
        c.create_pixmap(8, pm, self.x.win, w as u16, h as u16)?;
        c.create_gc(gc, pm, &x11rb::protocol::xproto::CreateGCAux::default())?;
        let rows = ((c.maximum_request_bytes() - 64) / stride).max(1);
        for (i, part) in a.chunks(rows * stride).enumerate() {
            let y = (i * rows) as i16;
            c.put_image(ImageFormat::Z_PIXMAP, pm, gc, w as u16, (part.len() / stride) as u16, 0, y, 0, 8, part)?;
        }
        c.render_create_picture(p, pm, self.a8, &CreatePictureAux::new())?;
        c.free_gc(gc)?;
        c.free_pixmap(pm)?;
        self.masks.insert((w, h, r.to_bits()), p);
        Ok(p)
    }

    fn upload(&mut self, g: &Glyph) -> Res<()> {
        let i = g.id as usize;
        if self.uploaded.get(i) == Some(&true) {
            return Ok(());
        }
        let h = g.cov.len() / g.w as usize;
        let stride = (g.w as usize).div_ceil(4) * 4;
        let mut data = vec![0u8; stride * h];
        g.cov
            .chunks(g.w as usize)
            .enumerate()
            .for_each(|(y, f)| data[y * stride..y * stride + f.len()].copy_from_slice(f));
        let info =
            Glyphinfo { width: g.w as u16, height: h as u16, x: -g.left as i16, y: -g.top as i16, x_off: 0, y_off: 0 };
        self.x.conn.render_add_glyphs(self.glyphs, &[g.id], &[info], &data)?;
        self.uploaded.resize(self.uploaded.len().max(i + 1), false);
        self.uploaded[i] = true;
        Ok(())
    }

    /// Sends the queued glyphs, one `CompositeGlyphs` per run of the same color.
    fn flush(&mut self) -> Res<()> {
        let queue = std::mem::take(&mut self.queue);
        for run in queue.chunk_by(|a, b| a.0 == b.0) {
            let src = self.solid(run[0].0)?;
            let (mut cmds, mut pos) = (Vec::with_capacity(run.len() * 12), (0, 0));
            for &(_, x, y, id) in run {
                let (dx, dy) = ((x - pos.0) as i16, (y - pos.1) as i16);
                cmds.extend_from_slice(&[1, 0, 0, 0]);
                cmds.extend_from_slice(&dx.to_ne_bytes());
                cmds.extend_from_slice(&dy.to_ne_bytes());
                cmds.extend_from_slice(&id.to_ne_bytes());
                pos = (x, y);
            }
            // No mask format: each glyph is blended on its own, as the CPU backends do.
            self.x.conn.render_composite_glyphs32(
                PictOp::OVER,
                src,
                self.win,
                x11rb::NONE,
                self.glyphs,
                0,
                0,
                &cmds,
            )?;
        }
        Ok(())
    }

    fn attempt(&mut self, f: impl FnOnce(&mut Self) -> Res<()>) {
        if self.error.is_none()
            && let Err(e) = f(self)
        {
            self.error = Some(e);
        }
    }
}

fn c_id(r: &Render) -> Res<u32> {
    Ok(r.x.conn.generate_id()?)
}

/// `view` paints through this; the first failure is kept and returned at the end of the frame.
impl Brush for Render<'_> {
    fn clear(&mut self) {
        self.attempt(|s| {
            s.queue.clear();
            let all = Rectangle { x: 0, y: 0, width: s.x.w, height: s.x.h };
            s.x.conn.render_fill_rectangles(PictOp::SRC, s.win, color(0, 0), &[all])?;
            Ok(())
        });
    }

    fn round_rect(&mut self, x: i32, y: i32, w: i32, h: i32, r: f32, rgb: u32) {
        self.attempt(|s| {
            s.flush()?;
            if r <= 0.0 {
                let rect = Rectangle { x: x as i16, y: y as i16, width: w as u16, height: h as u16 };
                s.x.conn.render_fill_rectangles(PictOp::SRC, s.win, color(rgb, 0xffff), &[rect])?;
                return Ok(());
            }
            let (src, m) = (s.solid(rgb)?, s.mask(w, h, r)?);
            s.x.conn.render_composite(
                PictOp::OVER,
                src,
                m,
                s.win,
                0,
                0,
                0,
                0,
                x as i16,
                y as i16,
                w as u16,
                h as u16,
            )?;
            Ok(())
        });
    }

    fn glyph_at(&mut self, g: &Glyph, x: i32, base: i32, rgb: u32) {
        if g.cov.is_empty() {
            return;
        }
        self.attempt(|s| {
            s.upload(g)?;
            s.queue.push((rgb, x, base, g.id));
            Ok(())
        });
    }
}

impl<'a> Backend<'a> for Render<'a> {
    fn frame(&mut self, x: &'a Xwin, f: &mut Fonts, st: &State, l: &Layout, all: bool) -> Res<()> {
        let t = Instant::now();
        let parts = self.damage.parts(st, l, all);
        if parts == [Part::All] {
            view::paint_part(&mut self.cv, f, st, l, Part::All);
            x.put(&self.cv, 0, l.h)?;
            super::trace(t.elapsed(), std::time::Duration::ZERO);
            return Ok(());
        }
        for &p in &parts {
            view::paint_part(self, f, st, l, p);
        }
        self.attempt(Self::flush);
        if let Some(e) = self.error.take() {
            return Err(e);
        }
        let painted = t.elapsed();
        x.conn.flush()?;
        super::trace(painted, t.elapsed().checked_sub(painted).unwrap());
        Ok(())
    }
}

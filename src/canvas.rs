//! The frame in memory: premultiplied ARGB pixels, filled rectangles with antialiased round corners, and blending.

/// What `view` paints on: the frame in memory (`Canvas`), or a window the X server paints (`draw::xrender`).
pub trait Pincel {
    /// Makes every pixel clear.
    fn limpiar(&mut self);
    /// A filled rectangle with antialiased corners of radius `r`; opaque `rgb` over what is there.
    fn round_rect(&mut self, x: i32, y: i32, w: i32, h: i32, r: f32, rgb: u32);
    /// The glyph `g` in opaque `rgb`, its origin at `x` on baseline `base`.
    fn glifo(&mut self, g: &Glifo, x: i32, base: i32, rgb: u32);
}

/// A glyph's coverage, 0-255 per pixel, rows of `w`; `left` and `top` place it from the pen on the baseline.
pub struct Glifo {
    /// Unique per char and size, for a server that keeps glyphs.
    pub id: u32,
    pub left: i32,
    pub top: i32,
    pub w: i32,
    pub adv: f32,
    pub cov: Vec<u8>,
}

pub struct Canvas {
    pub w: i32,
    pub h: i32,
    pub px: Vec<u32>,
}

impl Canvas {
    pub fn new(w: i32, h: i32) -> Self {
        Canvas { w, h, px: vec![0; (w * h) as usize] }
    }

    /// Paints opaque `rgb` over the pixel at coverage `a` (0-255).
    #[inline]
    pub fn blend(&mut self, x: i32, y: i32, rgb: u32, a: u32) {
        if a == 0 || x < 0 || y < 0 || x >= self.w || y >= self.h {
            return;
        }
        let p = &mut self.px[(y * self.w + x) as usize];
        if a >= 255 {
            *p = 0xff00_0000 | rgb;
            return;
        }
        let d = *p;
        let mix = |sh: u32, s: u32| ((s * a + ((d >> sh) & 0xff) * (255 - a) + 127) / 255) << sh;
        *p = mix(24, 255) | mix(16, (rgb >> 16) & 0xff) | mix(8, (rgb >> 8) & 0xff) | mix(0, rgb & 0xff);
    }

    /// The frame as a binary PPM (P6): RGB over black, which for premultiplied pixels is the color bytes as they are.
    pub fn ppm(&self) -> Vec<u8> {
        let mut out = format!("P6\n{} {}\n255\n", self.w, self.h).into_bytes();
        out.extend(self.px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]));
        out
    }

    /// The pixels as bytes, in the host's order, for the X server. One of the two unsafe blocks, with `font::map`:
    /// copying instead would cost a pass over every pixel sent.
    #[allow(unsafe_code)]
    pub fn bytes(&self) -> &[u8] {
        // SAFETY: u32 has no padding and u8 has no alignment needs; the slice covers exactly the Vec's memory.
        unsafe { std::slice::from_raw_parts(self.px.as_ptr().cast(), self.px.len() * 4) }
    }
}

impl Pincel for Canvas {
    fn limpiar(&mut self) {
        self.px.fill(0);
    }

    /// A filled rectangle; rows clear of the corners are filled whole, only corner pixels pay for a distance.
    fn round_rect(&mut self, x: i32, y: i32, w: i32, h: i32, r: f32, rgb: u32) {
        let ri = r.ceil() as i32;
        for yy in 0..h {
            let py = y + yy;
            if py < 0 || py >= self.h {
                continue;
            }
            if yy >= ri && yy < h - ri {
                let (a, b) = (x.clamp(0, self.w), (x + w).clamp(0, self.w));
                let row = (py * self.w) as usize;
                self.px[row + a as usize..row + b as usize].fill(0xff00_0000 | rgb);
                continue;
            }
            let fy = yy as f32 + 0.5;
            let cy = fy.clamp(r, h as f32 - r);
            for xx in 0..w {
                let fx = xx as f32 + 0.5;
                let cx = fx.clamp(r, w as f32 - r);
                let d = ((fx - cx).powi(2) + (fy - cy).powi(2)).sqrt();
                let cov = (r - d + 0.5).clamp(0.0, 1.0);
                self.blend(x + xx, py, rgb, (cov * 255.0 + 0.5) as u32);
            }
        }
    }

    fn glifo(&mut self, g: &Glifo, x: i32, base: i32, rgb: u32) {
        for (i, &a) in g.cov.iter().enumerate() {
            let i = i as i32;
            self.blend(x + g.left + i % g.w, base + g.top + i / g.w, rgb, u32::from(a));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Canvas, Pincel};

    #[test]
    fn round_corners_are_clear_and_middle_is_solid() {
        let mut c = Canvas::new(20, 20);
        c.round_rect(0, 0, 20, 20, 6.0, 0x123456);
        assert_eq!(c.px[0], 0, "corner pixel left clear");
        assert_eq!(c.px[10 * 20 + 10], 0xff12_3456);
        assert_eq!(c.px[10 * 20], 0xff12_3456, "edge outside the corners is solid");
        let half = c.px[20 + 1] >> 24;
        assert!(half > 0 && half < 255, "corner edge is antialiased: alpha {half}");
    }

    #[test]
    fn blend_is_premultiplied_over() {
        let mut c = Canvas::new(1, 1);
        c.blend(0, 0, 0xff0000, 128);
        assert_eq!(c.px[0], 0x8080_0000);
    }
}

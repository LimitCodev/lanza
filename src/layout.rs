//! Sizes for this screen: the theme's 96 dpi sizes times the scale from `Xft.dpi`, fit to the monitor lanza opens on.

use crate::theme::*;

/// `Xft.dpi` from the root window's `RESOURCE_MANAGER` text, as `xrdb -query` prints it.
pub fn dpi_from_resources(rm: &str) -> Option<f32> {
    rm.lines().find_map(|l| l.strip_prefix("Xft.dpi:")).and_then(|v| v.trim().parse().ok())
}

/// The scale: `LANZA_SCALE` if it is a number, else `Xft.dpi` / 96, else 1; kept within 0.5–4.
pub fn scale(dpi: Option<f32>, env: Option<&str>) -> f32 {
    let ok = |v: f32| (v.is_finite() && v > 0.0).then(|| v.clamp(0.5, 4.0));
    env.and_then(|e| e.trim().parse().ok()).and_then(ok).or_else(|| dpi.and_then(|d| ok(d / 96.0))).unwrap_or(1.0)
}

#[derive(Debug, Clone, PartialEq)]
pub struct Layout {
    pub scale: f32,
    pub w: i32,
    pub h: i32,
    pub rows: usize,
    pub border: i32,
    pub pad: i32,
    pub input_h: i32,
    pub row_h: i32,
    pub row_gap: i32,
    pub gap: i32,
    pub tabs_h: i32,
    pub radius: f32,
    pub text_px: f32,
    pub small_px: f32,
}

impl Layout {
    /// Sizes at `scale` on a `mon_w` × `mon_h` monitor: at most 90 % of its width, and as many of the 8 rows as fit in
    /// 70 % of its height, never fewer than 3. When even 3 rows would not fit, the scale itself shrinks.
    pub fn new(scale: f32, mon_w: u16, mon_h: u16) -> Layout {
        let (mon_w, mon_h) = (i32::from(mon_w.max(200)), i32::from(mon_h.max(200)));
        let min = Self::at(1.0, 3);
        let s = scale.min(mon_h as f32 / min.h as f32).min(mon_w as f32 * 0.9 / 300.0);
        let base = Self::at(s, 0);
        let room = (mon_h as f32 * 0.7) as i32 - base.h + base.row_gap;
        let rows = (room / (base.row_h + base.row_gap)).clamp(3, ROWS as i32) as usize;
        let mut l = Self::at(s, rows);
        l.w = l.w.min(mon_w * 9 / 10);
        l
    }

    /// Every theme size times `s`, rounded, for `rows` rows; `h` with zero rows is the frame without the list.
    fn at(s: f32, rows: usize) -> Layout {
        let px = |v: u32| (v as f32 * s).round() as i32;
        let (row_h, row_gap) = (px(ROW_H), px(ROW_GAP));
        let list = rows as i32 * (row_h + row_gap) - row_gap;
        let (border, pad, input_h, gap, tabs_h) = (px(BORDER), px(PAD), px(INPUT_H), px(GAP), px(TABS_H));
        Layout {
            scale: s,
            w: px(WIDTH),
            h: 2 * border + 2 * pad + input_h + gap + list + gap + tabs_h,
            rows,
            border,
            pad,
            input_h,
            row_h,
            row_gap,
            gap,
            tabs_h,
            radius: RADIUS * s,
            text_px: TEXT_PX * s,
            small_px: SMALL_PX * s,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_dpi_from_resources() {
        assert_eq!(dpi_from_resources("Xcursor.size:\t24\nXft.dpi:\t144\n"), Some(144.0));
        assert_eq!(dpi_from_resources("Xcursor.size:\t24\n"), None);
    }

    #[test]
    fn invalid_dpi_gives_scale_1() {
        for bad in ["0", "abc", "-96", "NaN", "inf"] {
            assert_eq!(scale(dpi_from_resources(&format!("Xft.dpi: {bad}\n")), None), 1.0, "{bad}");
        }
        assert_eq!(scale(Some(9999.0), None), 4.0);
        assert_eq!(scale(Some(20.0), None), 0.5);
    }

    #[test]
    fn env_overrides_dpi() {
        assert_eq!(scale(None, Some("1.5")), 1.5);
        assert_eq!(scale(Some(192.0), Some("abc")), 2.0);
    }

    #[test]
    fn layout_full_hd() {
        let l = Layout::new(1.0, 1920, 1080);
        assert_eq!((l.w, l.rows, l.h), (640, 8, 373));
        let l = Layout::new(2.0, 1920, 1080);
        assert_eq!((l.w, l.rows), (1280, 8));
    }

    #[test]
    fn layout_fits_small_monitor() {
        let l = Layout::new(2.0, 800, 600);
        assert!(l.w <= 720 && l.h <= 600 && l.rows >= 3, "{l:?}");
        let l = Layout::new(4.0, 640, 480);
        assert!(l.w <= 576 && l.h <= 480 && l.rows >= 3, "{l:?}");
    }
}

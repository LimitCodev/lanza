//! Sizes for this screen: the theme's 96 dpi sizes times the scale from `Xft.dpi`, fit to the monitor lanza opens on.

use crate::theme::*;

/// `Xft.dpi` from the root window's `RESOURCE_MANAGER` text, as `xrdb -query` prints it.
pub fn dpi_de_recursos(rm: &str) -> Option<f32> {
    rm.lines().find_map(|l| l.strip_prefix("Xft.dpi:")).and_then(|v| v.trim().parse().ok())
}

/// The scale: `LANZA_ESCALA` if it is a number, else `Xft.dpi` / 96, else 1; kept within 0.5–4.
pub fn escala(dpi: Option<f32>, env: Option<&str>) -> f32 {
    let ok = |v: f32| (v.is_finite() && v > 0.0).then(|| v.clamp(0.5, 4.0));
    env.and_then(|e| e.trim().parse().ok()).and_then(ok).or_else(|| dpi.and_then(|d| ok(d / 96.0))).unwrap_or(1.0)
}

#[derive(Debug, Clone, PartialEq)]
pub struct Layout {
    pub escala: f32,
    pub w: i32,
    pub h: i32,
    pub filas: usize,
    pub borde: i32,
    pub pad: i32,
    pub input_h: i32,
    pub fila_h: i32,
    pub fila_gap: i32,
    pub gap: i32,
    pub tabs_h: i32,
    pub radio: f32,
    pub texto_px: f32,
    pub chico_px: f32,
}

impl Layout {
    /// Sizes at `escala` on a `mon_w` × `mon_h` monitor: at most 90 % of its width, and as many of the 8 rows as fit in
    /// 70 % of its height, never fewer than 3. When even 3 rows would not fit, the scale itself shrinks.
    pub fn new(escala: f32, mon_w: u16, mon_h: u16) -> Layout {
        let (mon_w, mon_h) = (i32::from(mon_w.max(200)), i32::from(mon_h.max(200)));
        let min = Self::at(1.0, 3);
        let s = escala.min(mon_h as f32 / min.h as f32).min(mon_w as f32 * 0.9 / 300.0);
        let base = Self::at(s, 0);
        let room = (mon_h as f32 * 0.7) as i32 - base.h + base.fila_gap;
        let filas = (room / (base.fila_h + base.fila_gap)).clamp(3, ROWS as i32) as usize;
        let mut l = Self::at(s, filas);
        l.w = l.w.min(mon_w * 9 / 10);
        l
    }

    /// Every theme size times `s`, rounded, for `filas` rows; `h` with zero rows is the frame without the list.
    fn at(s: f32, filas: usize) -> Layout {
        let px = |v: u32| (v as f32 * s).round() as i32;
        let (fila_h, fila_gap) = (px(ROW_H), px(ROW_GAP));
        let list = filas as i32 * (fila_h + fila_gap) - fila_gap;
        let (borde, pad, input_h, gap, tabs_h) = (px(BORDER), px(PAD), px(INPUT_H), px(GAP), px(TABS_H));
        Layout {
            escala: s,
            w: px(WIDTH),
            h: 2 * borde + 2 * pad + input_h + gap + list + gap + tabs_h,
            filas,
            borde,
            pad,
            input_h,
            fila_h,
            fila_gap,
            gap,
            tabs_h,
            radio: RADIUS * s,
            texto_px: TEXT_PX * s,
            chico_px: SMALL_PX * s,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dpi_from_resources() {
        assert_eq!(dpi_de_recursos("Xcursor.size:\t24\nXft.dpi:\t144\n"), Some(144.0));
        assert_eq!(dpi_de_recursos("Xcursor.size:\t24\n"), None);
    }

    #[test]
    fn dpi_invalido_da_escala_1() {
        for bad in ["0", "abc", "-96", "NaN", "inf"] {
            assert_eq!(escala(dpi_de_recursos(&format!("Xft.dpi: {bad}\n")), None), 1.0, "{bad}");
        }
        assert_eq!(escala(Some(9999.0), None), 4.0);
        assert_eq!(escala(Some(20.0), None), 0.5);
    }

    #[test]
    fn env_overrides_dpi() {
        assert_eq!(escala(None, Some("1.5")), 1.5);
        assert_eq!(escala(Some(192.0), Some("abc")), 2.0);
    }

    #[test]
    fn layout_full_hd() {
        let l = Layout::new(1.0, 1920, 1080);
        assert_eq!((l.w, l.filas, l.h), (640, 8, 373));
        let l = Layout::new(2.0, 1920, 1080);
        assert_eq!((l.w, l.filas), (1280, 8));
    }

    #[test]
    fn layout_cabe_en_monitor_chico() {
        let l = Layout::new(2.0, 800, 600);
        assert!(l.w <= 720 && l.h <= 600 && l.filas >= 3, "{l:?}");
        let l = Layout::new(4.0, 640, 480);
        assert!(l.w <= 576 && l.h <= 480 && l.filas >= 3, "{l:?}");
    }
}

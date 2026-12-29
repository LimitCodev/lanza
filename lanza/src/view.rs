//! The frame: where the query box, the rows and the mode tabs sit, how each is drawn, and what a click lands on.

use crate::{
    canvas::{Brush, Canvas},
    draw::Part,
    font::Fonts,
    layout::Layout,
    state::{Mode, State},
    theme::*,
};
use lsinstalled::rank;

/// The icons of the mode tabs, in the order of `Msg::tabs`.
const ICONS: [char; 3] = ['\u{f00a}', '\u{f120}', '\u{f2d0}'];
/// The search icon before the query.
const SEARCH_ICON: char = '\u{f002}';

/// `text` with its icon in front, or alone when the font has no such icon (only Nerd Fonts do).
fn label(f: &Fonts, icon: char, text: &str) -> String {
    if f.has(icon) { format!("{icon}  {text}") } else { text.to_string() }
}

/// Where things sit, derived once per frame from the layout.
struct G {
    inn: i32,
    list_y: i32,
    step: i32,
    tabs_y: i32,
    inner_w: i32,
}

fn geo(l: &Layout) -> G {
    let inn = l.border + l.pad;
    G {
        inn,
        list_y: inn + l.input_h + l.gap,
        step: l.row_h + l.row_gap,
        tabs_y: l.h - inn - l.tabs_h,
        inner_w: l.w - 2 * inn,
    }
}

/// A theme length in pixels at this layout's scale.
fn px(l: &Layout, v: i32) -> i32 {
    (v as f32 * l.scale).round() as i32
}

pub fn paint(cv: &mut Canvas, f: &mut Fonts, st: &State, l: &Layout) {
    paint_part(cv, f, st, l, Part::All);
}

/// Paints one part over whatever the canvas holds there, so it can be painted alone.
pub fn paint_part(cv: &mut impl Brush, f: &mut Fonts, st: &State, l: &Layout, p: Part) {
    let g = geo(l);
    if p == Part::All {
        cv.clear();
        let b = l.border;
        cv.round_rect(0, 0, l.w, l.h, l.radius + b as f32, NEON);
        cv.round_rect(b, b, l.w - 2 * b, l.h - 2 * b, l.radius, BG);
        input(cv, f, st, l, &g);
        (0..l.rows).for_each(|r| row(cv, f, st, l, &g, r));
        scrollbar(cv, st, l, &g);
        if st.mode != Mode::Dmenu {
            tabs(cv, f, st, l, &g);
        }
    } else {
        let (x, y, w, h) = rect(l, p);
        cv.round_rect(x, y, w, h, 0.0, BG);
        match p {
            Part::Input => input(cv, f, st, l, &g),
            Part::Row(r) => row(cv, f, st, l, &g, r),
            _ => scrollbar(cv, st, l, &g),
        }
    }
}

/// The rectangle `p` covers: x, y, width, height.
pub fn rect(l: &Layout, p: Part) -> (i32, i32, i32, i32) {
    let g = geo(l);
    match p {
        Part::All => (0, 0, l.w, l.h),
        Part::Input => (g.inn, g.inn, g.inner_w, l.input_h),
        Part::Row(r) => (g.inn, g.list_y + r as i32 * g.step, g.inner_w, l.row_h),
        Part::Bar => (g.inn + g.inner_w, g.list_y, l.pad, l.rows as i32 * g.step - l.row_gap),
    }
}

fn input(cv: &mut impl Brush, f: &mut Fonts, st: &State, l: &Layout, g: &G) {
    let (h, inn) = (l.input_h, g.inn);
    cv.round_rect(inn, inn, g.inner_w, h, l.radius, PANEL);
    let base = f.baseline(l.text_px, inn, h);
    let right = inn + g.inner_w - l.pad;
    let count = if st.secret { String::new() } else { format!("{} / {}", st.shown.len(), st.list().len()) };
    let count_x = right - f.width(l.small_px, &count);
    f.draw(cv, count_x, base, l.small_px, &count, DIM, &[], DIM, right);
    let search_icon = if f.has(SEARCH_ICON) { SEARCH_ICON.to_string() } else { String::new() };
    let prompt = st.prompt.as_deref().unwrap_or(&search_icon);
    let x = inn + l.pad;
    let x = if prompt.is_empty() {
        x
    } else {
        f.draw(cv, x, base, l.text_px, prompt, NEON, &[], NEON, count_x) + px(l, 10)
    };
    let end = count_x - px(l, 16);
    let x = if st.query.is_empty() {
        let hint = if st.secret { st.msg.password } else { st.msg.search };
        f.draw(cv, x, base, l.text_px, hint, DIM, &[], DIM, end);
        x
    } else {
        // Of a long query, the end: where one types.
        let dots = st.secret.then(|| "•".repeat(st.query.chars().count()));
        let query = f.end(l.text_px, dots.as_ref().unwrap_or(&st.query), end - x);
        f.draw(cv, x, base, l.text_px, &query, TEXT, &[], TEXT, end)
    };
    let (a, d) = f.metrics(l.text_px);
    cv.round_rect(x + 1, base - a.round() as i32, px(l, 2).max(1), (a - d).round() as i32, 0.0, NEON);
}

fn row(cv: &mut impl Brush, f: &mut Fonts, st: &State, l: &Layout, g: &G, r: usize) {
    if st.secret {
        return;
    }
    let (inn, right) = (g.inn, g.inn + g.inner_w - l.pad);
    let y = g.list_y + r as i32 * g.step;
    if st.shown.is_empty() || st.error.is_some() {
        if r == 0 {
            let base = f.baseline(l.text_px, y, l.row_h);
            let (text, color) = st.error.as_deref().map_or((st.msg.no_results, DIM), |e| (e, TEXT));
            f.draw(cv, inn + l.pad, base, l.text_px, text, color, &[], color, right);
        }
        return;
    }
    let Some(&i) = st.shown.get(st.top + r) else { return };
    let it = &st.list()[i as usize];
    let (fg, sub, lit) = if st.top + r == st.sel {
        cv.round_rect(inn, y, g.inner_w, l.row_h, l.radius, NEON);
        (ON_NEON, ON_NEON, ON_NEON)
    } else {
        (TEXT, DIM, NEON)
    };
    let base = f.baseline(l.text_px, y, l.row_h);
    let marks = rank::marks(it.fname(), &st.toks);
    let x = f.draw(cv, inn + l.pad, base, l.text_px, &it.name, fg, &marks, lit, right);
    if !it.sub.is_empty() && x + px(l, 40) < right {
        f.draw(cv, x + px(l, 14), base, l.small_px, &it.sub, sub, &[], sub, right);
    }
}

/// A thin bar on the right edge when the list is longer than the rows.
fn scrollbar(cv: &mut impl Brush, st: &State, l: &Layout, g: &G) {
    let (n, rows) = (st.shown.len(), l.rows);
    if n <= rows || st.error.is_some() {
        return;
    }
    let track = rows as i32 * g.step - l.row_gap;
    let len = (track * rows as i32 / n as i32).max(px(l, 12));
    let y = g.list_y + (track - len) * st.top as i32 / (n - rows) as i32;
    let bw = px(l, 3).max(1);
    cv.round_rect(g.inn + g.inner_w + (l.pad - bw) / 2, y, bw, len, bw as f32 / 2.0, LINE);
}

fn tabs(cv: &mut impl Brush, f: &mut Fonts, st: &State, l: &Layout, g: &G) {
    let gap = px(l, 6);
    let w = (g.inner_w - 2 * gap) / 3;
    for (i, (m, (icon, text))) in Mode::TABS.iter().zip(ICONS.into_iter().zip(st.msg.tabs)).enumerate() {
        let label = &label(f, icon, text);
        let x = g.inn + i as i32 * (w + gap);
        let on = *m == st.mode;
        cv.round_rect(x, g.tabs_y, w, l.tabs_h, l.radius, if on { ACTIVE } else { PANEL });
        let base = f.baseline(l.small_px, g.tabs_y, l.tabs_h);
        let tx = x + (w - f.width(l.small_px, label)) / 2;
        f.draw(cv, tx, base, l.small_px, label, if on { NEON } else { DIM }, &[], DIM, x + w);
    }
}

pub enum Hit {
    Outside,
    Row(usize),
    Tab(Mode),
    Nothing,
}

/// What a click at window coordinates `(x, y)` lands on.
pub fn hit(x: i32, y: i32, st: &State, l: &Layout) -> Hit {
    let g = geo(l);
    if x < 0 || y < 0 || x >= l.w || y >= l.h {
        return Hit::Outside;
    }
    let across = (g.inn..g.inn + g.inner_w).contains(&x);
    if across && y >= g.list_y && (y - g.list_y) % g.step < l.row_h {
        let r = ((y - g.list_y) / g.step) as usize;
        if r < l.rows && st.top + r < st.shown.len() {
            return Hit::Row(st.top + r);
        }
    }
    if st.mode != Mode::Dmenu && across && (g.tabs_y..g.tabs_y + l.tabs_h).contains(&y) {
        return Hit::Tab(Mode::TABS[(((x - g.inn) * 3 / g.inner_w) as usize).min(2)]);
    }
    Hit::Nothing
}

#[cfg(test)]
mod tests {
    use super::*;

    fn font(name: &str) -> Option<Fonts> {
        let p = crate::font::CANDIDATES.iter().find(|p| p.ends_with(name) && std::path::Path::new(p).is_file())?;
        Fonts::load(std::path::Path::new(p)).ok()
    }

    #[test]
    fn icons_only_when_the_font_has_them() {
        let Some(f) = font("DejaVuSansMono.ttf") else { return eprintln!("no DejaVu Sans Mono: test skipped") };
        assert_eq!(label(&f, '\u{f120}', "commands"), "commands");
        if let Some(n) = font("JetBrainsMonoNerdFont-Regular.ttf") {
            assert_eq!(label(&n, '\u{f120}', "commands"), "\u{f120}  commands");
        }
    }
}

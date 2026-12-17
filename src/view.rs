//! The frame: where the query box, the rows and the mode tabs sit, how each is drawn, and what a click lands on.

use crate::{canvas::Canvas, font::Fonts, rank, state::{Mode, State}, theme::*};

const IN: i32 = (BORDER + PAD) as i32;
const LIST_Y: i32 = IN + INPUT_H as i32 + GAP as i32;
const STEP: i32 = (ROW_H + ROW_GAP) as i32;
const LABELS: [&str; 3] = ["\u{f00a}  apps", "\u{f120}  comandos", "\u{f2d0}  ventanas"];

pub const W: i32 = WIDTH as i32;
pub const H: i32 = height(ROWS as u32) as i32;
const TABS_Y: i32 = H - IN - TABS_H as i32;
const INNER_W: i32 = W - 2 * IN;

pub fn paint(cv: &mut Canvas, f: &mut Fonts, st: &State) {
    cv.px.fill(0);
    let b = BORDER as i32;
    cv.round_rect(0, 0, W, H, RADIUS + b as f32, NEON);
    cv.round_rect(b, b, W - 2 * b, H - 2 * b, RADIUS, BG);
    input(cv, f, st);
    rows(cv, f, st);
    if st.mode != Mode::Dmenu {
        tabs(cv, f, st.mode);
    }
}

fn input(cv: &mut Canvas, f: &mut Fonts, st: &State) {
    let h = INPUT_H as i32;
    cv.round_rect(IN, IN, INNER_W, h, RADIUS, PANEL);
    let base = f.baseline(TEXT_PX, IN, h);
    let right = IN + INNER_W - PAD as i32;
    let count = format!("{} / {}", st.shown.len(), st.list().len());
    let count_x = right - f.width(SMALL_PX, &count);
    f.draw(cv, count_x, base, SMALL_PX, &count, DIM, &[], DIM, right);
    let prompt = st.prompt.as_deref().unwrap_or("\u{f002}");
    let x = f.draw(cv, IN + PAD as i32, base, TEXT_PX, prompt, NEON, &[], NEON, count_x) + 10;
    let end = count_x - 16;
    let x = if st.query.is_empty() {
        f.draw(cv, x, base, TEXT_PX, "buscar…", DIM, &[], DIM, end);
        x
    } else {
        // shortcut: a long query shows its start and an ellipsis; scroll it to show the end if that ever matters.
        f.draw(cv, x, base, TEXT_PX, &st.query, TEXT, &[], TEXT, end)
    };
    let (a, d) = f.metrics(TEXT_PX);
    cv.round_rect(x + 1, base - a.round() as i32, 2, (a - d).round() as i32, 0.0, NEON);
}

fn rows(cv: &mut Canvas, f: &mut Fonts, st: &State) {
    let list = st.list();
    if st.shown.is_empty() {
        let base = f.baseline(TEXT_PX, LIST_Y, ROW_H as i32);
        f.draw(cv, IN + PAD as i32, base, TEXT_PX, "sin resultados", DIM, &[], DIM, IN + INNER_W);
        return;
    }
    for (r, &i) in st.shown.iter().skip(st.top).take(ROWS).enumerate() {
        let it = &list[i as usize];
        let y = LIST_Y + r as i32 * STEP;
        let selected = st.top + r == st.sel;
        let (fg, sub, lit) = if selected {
            cv.round_rect(IN, y, INNER_W, ROW_H as i32, RADIUS, NEON);
            (ON_NEON, ON_NEON, ON_NEON)
        } else {
            (TEXT, DIM, NEON)
        };
        let base = f.baseline(TEXT_PX, y, ROW_H as i32);
        let right = IN + INNER_W - PAD as i32;
        let marks = rank::marks(&it.fname, &st.toks);
        let x = f.draw(cv, IN + PAD as i32, base, TEXT_PX, &it.name, fg, &marks, lit, right);
        if !it.sub.is_empty() && x + 40 < right {
            f.draw(cv, x + 14, base, SMALL_PX, &it.sub, sub, &[], sub, right);
        }
    }
    scrollbar(cv, st);
}

/// A thin bar on the right edge when the list is longer than the rows.
fn scrollbar(cv: &mut Canvas, st: &State) {
    let n = st.shown.len();
    if n <= ROWS {
        return;
    }
    let track = ROWS as i32 * STEP - ROW_GAP as i32;
    let len = (track * ROWS as i32 / n as i32).max(12);
    let y = LIST_Y + (track - len) * st.top as i32 / (n - ROWS) as i32;
    cv.round_rect(IN + INNER_W + (PAD as i32 - 3) / 2, y, 3, len, 1.5, LINE);
}

fn tabs(cv: &mut Canvas, f: &mut Fonts, mode: Mode) {
    let gap = 6;
    let w = (INNER_W - 2 * gap) / 3;
    for (i, (m, label)) in Mode::TABS.iter().zip(LABELS).enumerate() {
        let x = IN + i as i32 * (w + gap);
        let on = *m == mode;
        cv.round_rect(x, TABS_Y, w, TABS_H as i32, RADIUS, if on { ACTIVE } else { PANEL });
        let base = f.baseline(SMALL_PX, TABS_Y, TABS_H as i32);
        let tx = x + (w - f.width(SMALL_PX, label)) / 2;
        f.draw(cv, tx, base, SMALL_PX, label, if on { NEON } else { DIM }, &[], DIM, x + w);
    }
}

pub enum Hit {
    Outside,
    Row(usize),
    Tab(Mode),
    Nothing,
}

/// What a click at window coordinates `(x, y)` lands on.
pub fn hit(x: i32, y: i32, st: &State) -> Hit {
    if x < 0 || y < 0 || x >= W || y >= H {
        return Hit::Outside;
    }
    if (IN..IN + INNER_W).contains(&x) && y >= LIST_Y && (y - LIST_Y) % STEP < ROW_H as i32 {
        let i = st.top + ((y - LIST_Y) / STEP) as usize;
        if (y - LIST_Y) / STEP < ROWS as i32 && i < st.shown.len() {
            return Hit::Row(i);
        }
    }
    if st.mode != Mode::Dmenu && y >= TABS_Y && y < TABS_Y + TABS_H as i32 && (IN..IN + INNER_W).contains(&x) {
        return Hit::Tab(Mode::TABS[(((x - IN) * 3 / INNER_W) as usize).min(2)]);
    }
    Hit::Nothing
}

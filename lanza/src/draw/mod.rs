//! Drawing a frame on screen. `Damage` works out which parts of the frame changed since the last one, so a keystroke
//! repaints and sends only those.

use crate::{
    layout::Layout,
    state::{Mode, State},
};

/// A part of the frame that can be painted on its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    /// Everything: border, query box, rows, scroll bar and tabs.
    All,
    /// The query box: prompt, query, cursor and counter.
    Input,
    /// The visible row at this position from the top.
    Row(usize),
    /// The scroll bar's column.
    Bar,
}

/// What a frame showed, to compare the next one with.
#[derive(PartialEq)]
struct Seen {
    mode: Mode,
    query: String,
    error: Option<String>,
    total: usize,
    /// Per visible row: the item shown there, if any, and whether it is selected.
    rows: Vec<(Option<u32>, bool)>,
    /// First visible row and number of matches: where the scroll bar sits.
    bar: (usize, usize),
}

#[derive(Default)]
pub struct Damage {
    prev: Option<Seen>,
}

impl Damage {
    /// The parts to paint so the screen shows `st`; `all` asks for the whole frame (first frame, Expose).
    pub fn parts(&mut self, st: &State, l: &Layout, all: bool) -> Vec<Part> {
        let v = Seen {
            mode: st.mode,
            query: st.query.clone(),
            error: st.error.clone(),
            total: st.list().len(),
            rows: (st.top..st.top + l.rows).map(|i| (st.shown.get(i).copied(), i == st.sel)).collect(),
            bar: (st.top, st.shown.len()),
        };
        let parts = match &self.prev {
            Some(p) if !all && p.mode == v.mode && p.error == v.error && p.rows.len() == v.rows.len() => {
                // A new query changes the counter and may change every row's highlighted letters.
                let changed = p.query != v.query || p.total != v.total;
                let rows = (0..v.rows.len()).filter(|&r| changed || p.rows[r] != v.rows[r]).map(Part::Row);
                let input_part = changed.then_some(Part::Input);
                let bar = (changed || p.bar != v.bar).then_some(Part::Bar);
                input_part.into_iter().chain(rows).chain(bar).collect()
            }
            _ => vec![Part::All],
        };
        self.prev = Some(v);
        parts
    }
}

pub mod cpu;
pub mod xrender;

use crate::{
    font::Fonts,
    msg::get as msg,
    xwin::{RenderAsk, Res, Xwin},
};
use std::{sync::LazyLock, time::Duration};

/// One way of putting frames on screen.
pub trait Backend<'a> {
    /// Shows `st`: only what changed since the last frame, or everything when `all`.
    fn frame(&mut self, x: &'a Xwin, f: &mut Fonts, st: &State, l: &Layout, all: bool) -> Res<()>;
}

/// The backend `LANZA_BACKEND` names: xrender by default, the cheapest per key at every scale
/// (docs/measurements.md); cpu when asked, or when the X server has no RENDER.
pub fn choose<'a>(name: Option<&str>, ask: Option<RenderAsk>, x: &'a Xwin, l: &Layout) -> Box<dyn Backend<'a> + 'a> {
    match name {
        Some("cpu") => {}
        None | Some("xrender") => {
            match ask.ok_or_else(|| "not asked".into()).and_then(|a| xrender::Render::new(a, x, l)) {
                Ok(r) => return Box::new(r),
                Err(e) => eprintln!("lanza: {} ({e}); {}", msg().no_xrender, msg().using_cpu),
            }
        }
        Some(other) => eprintln!("lanza: {}: LANZA_BACKEND={other}; {}", msg().no_backend, msg().using_cpu),
    }
    Box::new(cpu::Cpu::new(l))
}

/// `LANZA_TRACE=1` prints `T <paint µs> <send µs>` to stderr for each frame, for `bench/`.
static TRACE: LazyLock<bool> = LazyLock::new(|| std::env::var_os("LANZA_TRACE").is_some_and(|v| v == "1"));

pub fn trace(painted: Duration, sent: Duration) {
    if *TRACE {
        eprintln!("T {} {}", painted.as_micros(), sent.as_micros());
    }
}

/// The rows of the frame, top and height, that cover every part in `parts`.
pub fn band(l: &Layout, parts: &[Part]) -> Option<(i32, i32)> {
    let ys = parts.iter().map(|&p| crate::view::rect(l, p)).map(|(_, y, _, h)| (y, y + h));
    ys.reduce(|a, b| (a.0.min(b.0), a.1.max(b.1))).map(|(a, b)| (a, b - a))
}

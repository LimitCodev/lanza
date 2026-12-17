//! Drawing a frame on screen. `Danio` works out which parts of the frame changed since the last one, so a keystroke
//! repaints and sends only those.

use crate::{
    layout::Layout,
    state::{Mode, State},
};

/// A part of the frame that can be painted on its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Parte {
    /// Everything: border, query box, rows, scroll bar and tabs.
    Todo,
    /// The query box: prompt, query, cursor and counter.
    Entrada,
    /// The visible row at this position from the top.
    Fila(usize),
    /// The scroll bar's column.
    Barra,
}

/// What a frame showed, to compare the next one with.
#[derive(PartialEq)]
struct Visto {
    mode: Mode,
    query: String,
    total: usize,
    /// Per visible row: the item shown there, if any, and whether it is selected.
    filas: Vec<(Option<u32>, bool)>,
    /// First visible row and number of matches: where the scroll bar sits.
    barra: (usize, usize),
}

#[derive(Default)]
pub struct Danio {
    prev: Option<Visto>,
}

impl Danio {
    /// The parts to paint so the screen shows `st`; `todo` asks for the whole frame (first frame, Expose).
    pub fn partes(&mut self, st: &State, l: &Layout, todo: bool) -> Vec<Parte> {
        let v = Visto {
            mode: st.mode,
            query: st.query.clone(),
            total: st.list().len(),
            filas: (st.top..st.top + l.filas).map(|i| (st.shown.get(i).copied(), i == st.sel)).collect(),
            barra: (st.top, st.shown.len()),
        };
        let partes = match &self.prev {
            Some(p) if !todo && p.mode == v.mode && p.filas.len() == v.filas.len() => {
                // A new query changes the counter and may change every row's highlighted letters.
                let nueva = p.query != v.query || p.total != v.total;
                let filas = (0..v.filas.len()).filter(|&r| nueva || p.filas[r] != v.filas[r]).map(Parte::Fila);
                let entrada = nueva.then_some(Parte::Entrada);
                let barra = (nueva || p.barra != v.barra).then_some(Parte::Barra);
                entrada.into_iter().chain(filas).chain(barra).collect()
            }
            _ => vec![Parte::Todo],
        };
        self.prev = Some(v);
        partes
    }
}

pub mod cpu;
pub mod shm;
pub mod xrender;

use crate::{
    font::Fonts,
    msg::get as msg,
    xwin::{Res, Xwin},
};
use std::{sync::LazyLock, time::Duration};

/// One way of putting frames on screen.
pub trait Backend<'a> {
    /// Shows `st`: only what changed since the last frame, or everything when `todo`.
    fn cuadro(&mut self, x: &'a Xwin, f: &mut Fonts, st: &State, l: &Layout, todo: bool) -> Res<()>;
}

/// The backend `LANZA_BACKEND` names; `cpu` when unset or when the one named cannot run here.
pub fn elegir<'a>(nombre: Option<&str>, x: &'a Xwin, l: &Layout) -> Box<dyn Backend<'a> + 'a> {
    match nombre {
        None | Some("cpu") => {}
        Some("shm") => match shm::Shm::new(x, l) {
            Some(s) => return Box::new(s),
            None => eprintln!("lanza: {}; {}", msg().no_shm, msg().using_cpu),
        },
        Some("xrender") => match xrender::Render::new(x, l) {
            Ok(r) => return Box::new(r),
            Err(e) => eprintln!("lanza: {} ({e}); {}", msg().no_xrender, msg().using_cpu),
        },
        Some(otro) => eprintln!("lanza: {}: LANZA_BACKEND={otro}; {}", msg().no_backend, msg().using_cpu),
    }
    Box::new(cpu::Cpu::new(l))
}

/// `LANZA_TRACE=1` prints `T <paint µs> <send µs>` to stderr for each frame, for `bench/`.
static TRAZA: LazyLock<bool> = LazyLock::new(|| std::env::var_os("LANZA_TRACE").is_some_and(|v| v == "1"));

pub fn traza(pintado: Duration, enviado: Duration) {
    if *TRAZA {
        eprintln!("T {} {}", pintado.as_micros(), enviado.as_micros());
    }
}

/// The rows of the frame, top and height, that cover every part in `partes`.
pub fn franja(l: &Layout, partes: &[Parte]) -> Option<(i32, i32)> {
    let ys = partes.iter().map(|&p| crate::view::rect(l, p)).map(|(_, y, _, h)| (y, y + h));
    ys.reduce(|a, b| (a.0.min(b.0), a.1.max(b.1))).map(|(a, b)| (a, b - a))
}

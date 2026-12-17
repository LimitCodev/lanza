//! lanza: opens over the monitor under the pointer, takes a few keys, starts what was picked and exits. Nothing stays
//! running between uses.

use lanza::{
    cmds, desktop, draw, exec, font, history,
    item::{Action, Item},
    keys, layout, state, theme, view, wm, xwin,
};
use state::{Mode, Out, State};
use std::{
    error::Error,
    io::{self, BufRead, Write},
    os::unix::process::CommandExt,
    process::{Command, Stdio},
    thread,
};
use x11rb::{connection::Connection, protocol::Event};

const HELP: &str = "lanza: lanzador de apps para X11

uso: lanza [apps|comandos|ventanas] [--fuente RUTA]
     lanza dmenu [-p texto] < lineas    imprime la linea elegida

teclas: escribir filtra · ↑↓ Ctrl+j/k mover · Enter abrir · Ctrl+Enter en terminal
        Shift+Enter ejecuta lo escrito (comandos, dmenu) · Tab cambia de modo · Esc cierra

entorno: LANZA_FUENTE=ruta · LANZA_ESCALA=1.5 (si no, Xft.dpi/96)";

fn main() {
    match run() {
        Ok(code) => std::process::exit(code),
        Err(e) => {
            eprintln!("lanza: {e}");
            std::process::exit(2)
        }
    }
}

fn run() -> Result<i32, Box<dyn Error>> {
    let (mut mode, mut prompt, mut fuente) = (Mode::Apps, None, None);
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "apps" | "drun" => mode = Mode::Apps,
            "comandos" | "run" => mode = Mode::Cmds,
            "ventanas" | "window" => mode = Mode::Wins,
            "dmenu" | "-dmenu" => mode = Mode::Dmenu,
            "-p" => prompt = args.next(),
            "--fuente" => fuente = Some(args.next().ok_or("--fuente necesita una ruta")?),
            "-h" | "--help" => {
                println!("{HELP}");
                return Ok(0);
            }
            "-V" | "--version" => {
                println!("lanza {}", env!("CARGO_PKG_VERSION"));
                return Ok(0);
            }
            // dmenu's other flags (-i, -l 10, -fn …) are accepted and ignored, so scripts written for it run.
            _ if mode == Mode::Dmenu => {}
            _ => return Err(format!("argumento desconocido: {a} (ver lanza --help)").into()),
        }
    }

    // LANZA_LISTA=1 prints the list and exits without a window: scripts/apps-vs-glib.sh compares it with GLib's.
    if std::env::var_os("LANZA_LISTA").is_some() {
        for it in load(mode) {
            println!("{}", it.name);
        }
        return Ok(0);
    }
    // The font is found before the window opens, so a missing one never flashes an empty window.
    let font = font::buscar(fuente.as_deref(), std::env::var("LANZA_FUENTE").ok().as_deref())?;
    // The list is read on a second thread while the window opens; it ends before the first frame.
    let loader = thread::spawn(move || load(mode));
    let pant = xwin::connect()?;
    let (_, _, mw, mh) = pant.monitor;
    let dpi = layout::dpi_de_recursos(&pant.recursos);
    let l = layout::Layout::new(layout::escala(dpi, std::env::var("LANZA_ESCALA").ok().as_deref()), mw, mh);
    let x = xwin::create(pant, l.w as u16, l.h as u16)?;
    let mut fonts = font::Fonts::load(&font)?;
    let items = if mode == Mode::Wins {
        wm::list(&x.conn, x.root)?
    } else {
        fonts.warm(&[l.texto_px, l.chico_px], || loader.is_finished());
        loader.join().map_err(|_| "el hilo que lee la lista falló")?
    };
    let mut st = State::new(mode, items, prompt);
    st.filas = l.filas;
    let mut dibujo = draw::elegir(std::env::var("LANZA_DIBUJO").ok().as_deref(), &x, &l);

    loop {
        let out = match x.conn.wait_for_event()? {
            Event::Expose(e) if e.count == 0 => {
                dibujo.cuadro(&x, &mut fonts, &st, &l, true)?;
                Out::Same
            }
            Event::KeyPress(k) => match keys::key(x.keymap.sym(k.detail, k.state.into()), k.state.into()) {
                Some(key) => st.key(key),
                None => Out::Same,
            },
            Event::ButtonPress(b) => click(&mut st, &l, b.detail, b.root_x - x.x, b.root_y - x.y),
            _ => Out::Same,
        };
        match out {
            Out::Same => {}
            Out::Redraw => dibujo.cuadro(&x, &mut fonts, &st, &l, false)?,
            Out::Switch(m) => {
                if st.lists[m as usize].is_none() {
                    st.lists[m as usize] = Some(if m == Mode::Wins { wm::list(&x.conn, x.root)? } else { load(m) });
                }
                st.set_mode(m);
                dibujo.cuadro(&x, &mut fonts, &st, &l, false)?;
            }
            Out::Quit => return Ok(i32::from(st.mode == Mode::Dmenu)),
            Out::Raw(text) => return raw(st.mode, &text).map(|()| 0),
            Out::Pick { idx, term } => return pick(&x, &st.list()[idx], term).map(|()| 0),
        }
    }
}

fn click(st: &mut State, l: &layout::Layout, button: u8, x: i16, y: i16) -> Out {
    match (button, view::hit(x.into(), y.into(), st, l)) {
        (4, _) => st.key(state::Key::Up),
        (5, _) => st.key(state::Key::Down),
        (_, view::Hit::Outside) => Out::Quit,
        (1, view::Hit::Row(i)) => Out::Pick { idx: st.shown[i] as usize, term: false },
        (1, view::Hit::Tab(m)) if m != st.mode => Out::Switch(m),
        _ => Out::Same,
    }
}

fn load(mode: Mode) -> Vec<Item> {
    let mut items = match mode {
        Mode::Apps => desktop::scan(),
        Mode::Cmds => cmds::scan()
            .into_iter()
            .map(|c| Item::new(c.clone(), String::new(), "", format!("cmd:{c}"), Action::Cmd))
            .collect(),
        Mode::Dmenu => io::stdin()
            .lock()
            .lines()
            .map_while(Result::ok)
            .map(|l| Item::new(l, String::new(), "", String::new(), Action::Line))
            .collect(),
        Mode::Wins => Vec::new(),
    };
    if matches!(mode, Mode::Apps | Mode::Cmds) {
        let h = history::load();
        for it in &mut items {
            it.uses = h.get(&it.key).copied().unwrap_or(0);
        }
    }
    items
}

fn pick(x: &xwin::Xwin, it: &Item, term: bool) -> Result<(), Box<dyn Error>> {
    let (argv, in_term, dir) = match &it.action {
        Action::Win(w) => return wm::activate(&x.conn, x.root, *w),
        Action::Line => return Ok(writeln!(io::stdout(), "{}", it.name)?),
        Action::Cmd => (vec![it.name.clone()], term, None),
        Action::App { exec, terminal, dir, file } => {
            (exec::argv(exec, &it.name, file), *terminal || term, dir.as_deref())
        }
    };
    let argv = if in_term { [theme::TERMINAL.into(), "-e".into()].into_iter().chain(argv).collect() } else { argv };
    spawn(&argv, dir)?;
    // History is written after the app is on its way, so it never delays it; losing one count is harmless.
    let _ = history::bump(&it.key);
    Ok(())
}

fn raw(mode: Mode, text: &str) -> Result<(), Box<dyn Error>> {
    if mode == Mode::Dmenu {
        return Ok(writeln!(io::stdout(), "{text}")?);
    }
    spawn(&["sh".into(), "-c".into(), text.into()], None)
}

/// Starts the program in its own process group with no stdio, so it outlives lanza and never writes into it.
fn spawn(argv: &[String], dir: Option<&str>) -> Result<(), Box<dyn Error>> {
    let (prog, rest) = argv.split_first().ok_or("Exec vacío")?;
    let mut c = Command::new(prog);
    c.args(rest).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).process_group(0);
    if let Some(d) = dir {
        c.current_dir(d);
    }
    c.spawn().map_err(|e| format!("{prog}: {e}"))?;
    Ok(())
}

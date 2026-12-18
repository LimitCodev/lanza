//! lanza: opens over the monitor under the pointer, takes a few keys, starts what was picked and exits. Nothing stays
//! running between uses.

use lanza::{
    cmds, desktop, draw, exec, font, history,
    item::{Action, Item},
    keys, layout, msg, state, theme, view, wm, xwin,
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
    let m = msg::get();
    let (mut mode, mut prompt, mut font_arg) = (Mode::Apps, None, None);
    let mut args = std::env::args().skip(1);
    // Before anything that needs a display or a font: query runs without either.
    if matches!(std::env::args().nth(1).as_deref(), Some("query" | "q")) {
        return Ok(lanza::query::run(&args.skip(1).collect::<Vec<_>>())?);
    }
    while let Some(a) = args.next() {
        match a.as_str() {
            "apps" | "drun" => mode = Mode::Apps,
            "commands" | "comandos" | "run" => mode = Mode::Cmds,
            "windows" | "ventanas" | "window" => mode = Mode::Wins,
            "dmenu" | "-dmenu" => mode = Mode::Dmenu,
            "-p" => prompt = args.next(),
            "--font" | "--fuente" => font_arg = Some(args.next().ok_or(m.font_needs_path)?),
            "-h" | "--help" => {
                println!("{}", m.help);
                return Ok(0);
            }
            "-V" | "--version" => {
                println!("lanza {}", env!("CARGO_PKG_VERSION"));
                return Ok(0);
            }
            // dmenu's other flags (-i, -l 10, -fn …) are accepted and ignored, so scripts written for it run.
            _ if mode == Mode::Dmenu => {}
            _ => return Err(format!("{}: {a} ({})", m.unknown_arg, m.see_help).into()),
        }
    }

    // LANZA_LIST=1 prints the list and exits without a window: scripts/apps-vs-glib.sh compares it with GLib's.
    if std::env::var_os("LANZA_LIST").is_some() {
        for it in load(mode) {
            println!("{}", it.name);
        }
        return Ok(0);
    }
    // The font is found before the window opens, so a missing one never flashes an empty window.
    let font = font::find(font_arg.as_deref(), env("LANZA_FONT").as_deref())?;
    // The list is read on a second thread while the window opens; it ends before the first frame.
    let loader = thread::spawn(move || load(mode));
    let backend_name = env("LANZA_BACKEND");
    let disp = xwin::connect(matches!(backend_name.as_deref(), None | Some("xrender")))?;
    let (_, _, mw, mh) = disp.monitor;
    let dpi = layout::dpi_from_resources(&disp.resources);
    let l = layout::Layout::new(layout::scale(dpi, env("LANZA_SCALE").as_deref()), mw, mh);
    let mut x = xwin::create(disp, l.w as u16, l.h as u16)?;
    let mut fonts = font::Fonts::load(&font)?;
    fonts.load_cache();
    let items = if mode == Mode::Wins {
        wm::list(&x.conn, x.root)?
    } else {
        fonts.warm(&[l.text_px, l.small_px], || loader.is_finished());
        loader.join().map_err(|_| m.loader_failed)?
    };
    let mut st = State::new(mode, items, prompt);
    st.msg = m;
    st.rows = l.rows;
    let render = x.render.take();
    let mut grab = x.take_grab();
    let mut backend = draw::choose(backend_name.as_deref(), render, &x, &l);

    let code = loop {
        let out = match x.conn.wait_for_event()? {
            Event::Expose(e) if e.count == 0 => {
                backend.frame(&x, &mut fonts, &st, &l, true)?;
                // Only now: started from a key binding, the keyboard stays the window manager's until that key is
                // released (80 ms or more), and the window must not wait for it to be drawn.
                x.grabbed(&mut grab)?;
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
            Out::Redraw => backend.frame(&x, &mut fonts, &st, &l, false)?,
            Out::Switch(m) => {
                if st.lists[m as usize].is_none() {
                    st.lists[m as usize] = Some(if m == Mode::Wins { wm::list(&x.conn, x.root)? } else { load(m) });
                }
                st.set_mode(m);
                backend.frame(&x, &mut fonts, &st, &l, false)?;
            }
            Out::Quit => break Ok(i32::from(st.mode == Mode::Dmenu)),
            Out::Raw(text) => break raw(st.mode, &text).map(|()| 0),
            Out::Pick { idx, term } => break pick(&x, &st.list()[idx], term).map(|()| 0),
        }
    };
    // After the pick is running: saving never delays it.
    fonts.save_cache(&[l.text_px, l.small_px]);
    code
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

/// A setting from the environment; set but empty counts as unset, as `VAR= lanza` means.
fn env(k: &str) -> Option<String> {
    std::env::var(k).ok().filter(|v| !v.is_empty())
}

fn load(mode: Mode) -> Vec<Item> {
    let mut items = match mode {
        Mode::Apps => desktop::scan(),
        Mode::Cmds => cmds::scan()
            .into_iter()
            .map(|(c, dir)| Item::new(c, String::new(), "", String::new(), Action::Cmd { dir }))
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
        history::apply(&mut items);
    }
    items
}

fn pick(x: &xwin::Xwin, it: &Item, term: bool) -> Result<(), Box<dyn Error>> {
    let (argv, in_term, dir) = match &it.action {
        Action::Win(w) => return wm::activate(&x.conn, x.root, *w),
        Action::Line => return Ok(writeln!(io::stdout(), "{}", it.name)?),
        Action::Cmd { .. } => (vec![it.name.clone()], term, None),
        Action::App { exec, terminal, dir, file } => {
            (exec::argv(exec, &it.name, file), *terminal || term, dir.as_deref())
        }
    };
    let argv = if in_term { [theme::TERMINAL.into(), "-e".into()].into_iter().chain(argv).collect() } else { argv };
    spawn(&argv, dir)?;
    // History is written after the app is on its way, so it never delays it; losing one count is harmless.
    let _ = history::bump(&it.history_key());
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
    let (prog, rest) = argv.split_first().ok_or(msg::get().empty_exec)?;
    let mut c = Command::new(prog);
    c.args(rest).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).process_group(0);
    if let Some(d) = dir {
        c.current_dir(d);
    }
    c.spawn().map_err(|e| format!("{prog}: {e}"))?;
    Ok(())
}

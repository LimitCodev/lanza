//! lanza: opens over the monitor under the pointer, takes a few keys, starts what was picked and exits. Nothing stays
//! running between uses.
//!
//! `no_main`: see `lsinstalled::entry` for what std's own entry point costs.
// Tests keep std's entry: the harness needs its own `main`, and the C one, with all it calls, is left out.
#![cfg_attr(not(test), no_main)]
#![cfg_attr(test, allow(dead_code))]

use lanza::{
    args::{self, Asked},
    font, history, layout, msg,
    screen::{In, Screen},
    state, term, view, wayland, x11, xwin,
};
use lsinstalled::{
    cmds, desktop, exec,
    item::{Action, Item},
    out,
};
use state::{Mode, Out, State};
use std::{
    error::Error,
    io::{self, IsTerminal as _, Read as _, Write},
    os::unix::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

/// The C `main`, called by the C library's start code. The arguments are the ones it is given: std finds them by itself only
/// with glibc.
// SAFETY: `no_mangle` is unsafe because a second symbol of the same name would clash; this is the binary's only `main`.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
#[cfg(not(test))]
extern "C" fn main(count: i32, given: *const *const std::ffi::c_char) -> i32 {
    // SAFETY: the C library gives `count` texts ended by a NUL, which stay as long as the process.
    let arg = |i| unsafe { std::ffi::CStr::from_ptr(*given.add(i)) };
    // One that is not UTF-8 loses only its odd bytes.
    let args = (0..usize::try_from(count).unwrap_or(0)).map(|i| arg(i).to_string_lossy().into_owned());
    lsinstalled::entry::start("lanza", || run(args))
}

fn run(args: impl Iterator<Item = String>) -> Result<i32, Box<dyn Error>> {
    let m = msg::get();
    let (mode, prompt, secret, font_arg) = match args::parse(args, m)? {
        Asked::Open { mode, prompt, secret, font } => (mode, prompt, secret, font),
        Asked::Help => {
            println!("{}", m.help);
            return Ok(0);
        }
        Asked::Version => {
            println!("lanza {}", env!("CARGO_PKG_VERSION"));
            return Ok(0);
        }
    };

    // All of stdin before the window: lanza takes the keyboard with the window, and a slow producer would leave the
    // whole desktop without one until it ended.
    // A password is not picked from any: nothing is read.
    let lines = if mode == Mode::Dmenu && !secret { Some(lines(m)?) } else { None };

    // The font is found before the window opens, so a missing one never flashes an empty window.
    let font = font::find(font_arg.as_deref(), env("LANZA_FONT").as_deref())?;
    let start = Start { mode, prompt, secret, lines, font };
    let (backend, scale) = (env("LANZA_BACKEND"), env("LANZA_SCALE"));
    // Under Wayland an X11 window would open too, but without the keyboard.
    if matches!(backend.as_deref(), None | Some("wayland"))
        && let Some(s) = wayland::connect(env("XDG_RUNTIME_DIR"), env("WAYLAND_DISPLAY"))
    {
        let _alone = wayland::alone(env("XDG_RUNTIME_DIR").as_deref(), env("WAYLAND_DISPLAY").as_deref())?;
        return serve(&mut wayland::Way::new(s, scale)?, start);
    }
    if backend.as_deref() == Some("wayland") {
        return Err(msg::get().no_compositor.into());
    }
    let disp = xwin::connect(matches!(backend.as_deref(), None | Some("xrender")))?;
    let (_, _, mw, mh) = disp.monitor;
    let l = layout::Layout::new(layout::scale(layout::dpi_from_resources(&disp.resources), scale.as_deref()), mw, mh);
    let mut x = xwin::create(disp, l.w as u16, l.h as u16)?;
    serve(&mut x11::X11::new(&mut x, l, backend.as_deref()), start)
}

/// What the command line asked for.
struct Start {
    mode: Mode,
    prompt: Option<String>,
    secret: bool,
    lines: Option<Vec<Item>>,
    font: PathBuf,
}

/// Shows the list and takes keys until something is picked: the exit code.
fn serve(screen: &mut dyn Screen, start: Start) -> Result<i32, Box<dyn Error>> {
    // The window is asked for already: it opens while lanza reads the font and the list. A second thread for the
    // list bought nothing once both were cached, and cost 0.2 MB.
    let mut fonts = font::Fonts::load(&start.font)?;
    fonts.load_cache();
    let items = match start.lines {
        Some(l) => l,
        None if start.mode == Mode::Wins => screen.windows()?,
        None => load(start.mode),
    };
    let mut st = State::new(start.mode, items, start.prompt);
    let l = screen.layout()?;
    (st.msg, st.secret) = (msg::get(), start.secret);
    st.rows = l.rows;

    let mut failed = false;
    let code = loop {
        let out = match screen.next()? {
            In::Expose => {
                screen.frame(&mut fonts, &st, &l, true)?;
                Out::Same
            }
            In::Key(key) => st.key(key),
            In::Paste(text) => st.paste(&text),
            In::Click(button, x, y) => click(&mut st, &l, button, x, y),
            In::Gone => Out::Quit,
            In::Nothing => Out::Same,
        };
        match out {
            Out::Same => {}
            Out::Redraw => screen.frame(&mut fonts, &st, &l, false)?,
            Out::Switch(m) => {
                let known = st.lists[m as usize].is_some();
                match if m == Mode::Wins && !known { screen.windows() } else { Ok(Vec::new()) } {
                    // The mode that was there goes on: the compositor may tell of no windows.
                    Err(e) => st.error = Some(e.to_string()),
                    Ok(wins) => {
                        if !known {
                            st.lists[m as usize] = Some(if m == Mode::Wins { wins } else { load(m) });
                        }
                        st.set_mode(m);
                    }
                }
                screen.frame(&mut fonts, &st, &l, false)?;
            }
            Out::Quit => break i32::from(st.mode == Mode::Dmenu || failed),
            Out::Raw(_) | Out::Pick { .. } => {
                let done = match out {
                    Out::Pick { idx, term } => pick(screen, &st.list()[idx], term),
                    Out::Raw(text) => raw(st.mode, &text),
                    _ => Ok(()),
                };
                let Err(e) = done else { break 0 };
                // Whoever asked for the line has to know.
                if st.mode == Mode::Dmenu {
                    return Err(e);
                }
                // Started from a key binding, nobody sees what is written to stderr.
                eprintln!("lanza: {}", out::tsv(&[("", Some(&e.to_string()))]));
                (st.error, failed) = (Some(e.to_string()), true);
                screen.frame(&mut fonts, &st, &l, false)?;
            }
        }
    };
    // After the pick is running: saving never delays it.
    fonts.save_cache(&[l.text_px, l.small_px]);
    Ok(code)
}

fn click(st: &mut State, l: &layout::Layout, button: u8, x: i32, y: i32) -> Out {
    let hidden = st.error.take().is_some();
    match (button, view::hit(x, y, st, l)) {
        (1, view::Hit::Row(_)) if hidden => Out::Redraw,
        (4, _) => st.key(state::Key::Up),
        (5, _) => st.key(state::Key::Down),
        (_, view::Hit::Outside) => Out::Quit,
        (1, view::Hit::Row(i)) => Out::Pick { idx: st.shown[i] as usize, term: false },
        (1, view::Hit::Tab(m)) if m != st.mode => Out::Switch(m),
        _ if hidden => Out::Redraw,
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
        Mode::Dmenu | Mode::Wins => return Vec::new(),
    };
    history::apply(&mut items);
    items
}

/// The lines on stdin, one item each. One that is not UTF-8 loses only its odd bytes; it used to end the list.
fn lines(m: &msg::Msg) -> Result<Vec<Item>, Box<dyn Error>> {
    let mut stdin = io::stdin().lock();
    if stdin.is_terminal() {
        return Err(m.no_lines.into());
    }
    let mut b = Vec::new();
    stdin.read_to_end(&mut b)?;
    let text = String::from_utf8_lossy(&b);
    Ok(text.lines().map(|l| Item::new(l.into(), String::new(), "", String::new(), Action::Line)).collect())
}

fn pick(screen: &mut dyn Screen, it: &Item, term: bool) -> Result<(), Box<dyn Error>> {
    let (argv, in_term, dir) = match &it.action {
        Action::Win(w) => return screen.activate(*w),
        Action::Line => return Ok(writeln!(io::stdout(), "{}", it.name)?),
        Action::Cmd { .. } => (vec![it.name.clone()], term, None),
        Action::App { exec, terminal, dir, file } => {
            (exec::argv(exec, &it.name, file), *terminal || term, dir.as_deref())
        }
    };
    let argv = if in_term {
        term::wrap(argv, env("TERMINAL").as_deref(), cmds::exists).ok_or(msg::get().no_terminal)?
    } else {
        argv
    };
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
        // Else the program would seem to be what is missing.
        if !Path::new(d).is_dir() {
            return Err(format!("{}: {d}", msg::get().no_directory).into());
        }
        c.current_dir(d);
    }
    c.spawn().map_err(|e| format!("{prog}: {e}"))?;
    Ok(())
}

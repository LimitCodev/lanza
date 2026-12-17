//! The X11 side: the connection, a borderless window centered on the monitor under the pointer, the keyboard and
//! pointer grab, and putting a frame on screen.

use crate::{canvas::Canvas, keys::Keymap, theme::BG};
use std::{error::Error, thread, time::Duration};
use x11rb::{
    connection::{Connection, RequestConnection as _},
    protocol::{randr::ConnectionExt as _, xproto::*},
    rust_connection::RustConnection,
    wrapper::ConnectionExt as _,
};

pub struct Xwin {
    pub conn: RustConnection,
    pub root: Window,
    pub win: Window,
    pub(crate) gc: Gcontext,
    pub(crate) depth: u8,
    pub(crate) visual: Visualid,
    pub x: i16,
    pub y: i16,
    pub(crate) w: u16,
    pub(crate) h: u16,
    pub keymap: Keymap,
}

pub type Res<T> = Result<T, Box<dyn Error>>;

/// What lanza learns from the server before it knows its size: the monitor under the pointer, `RESOURCE_MANAGER`
/// (for `Xft.dpi`), the keymap and the visual to draw with.
pub struct Pantalla {
    conn: RustConnection,
    root: Window,
    /// x, y, width and height of the monitor under the pointer.
    pub monitor: (i16, i16, u16, u16),
    /// The root's `RESOURCE_MANAGER` text, empty when unset.
    pub recursos: String,
    keymap: Keymap,
    pub(crate) depth: u8,
    visual: Visualid,
    argb: bool,
}

pub fn connect() -> Res<Pantalla> {
    let (conn, n) = RustConnection::connect(None)?;
    let setup = conn.setup();
    let screen = &setup.roots[n];
    let (root, (min, max)) = (screen.root, (setup.min_keycode, setup.max_keycode));
    // Everything asked at once; the replies are read after: a few round trips in all.
    conn.prefetch_maximum_request_bytes();
    let pointer = conn.query_pointer(root)?;
    let monitors = conn.randr_get_monitors(root, true)?;
    let kb = conn.get_keyboard_mapping(min, max - min + 1)?;
    let rm = conn.get_property(false, root, AtomEnum::RESOURCE_MANAGER, AtomEnum::STRING, 0, 1 << 16)?;
    let argb = screen
        .allowed_depths
        .iter()
        .filter(|d| d.depth == 32)
        .flat_map(|d| &d.visuals)
        .find(|v| v.class == VisualClass::TRUE_COLOR);
    let (sw, sh) = (screen.width_in_pixels, screen.height_in_pixels);
    let (depth, visual) = argb.map_or((screen.root_depth, screen.root_visual), |v| (32, v.visual_id));

    let p = pointer.reply()?;
    let inside = |m: &x11rb::protocol::randr::MonitorInfo| {
        (m.x..m.x.saturating_add(m.width as i16)).contains(&p.root_x)
            && (m.y..m.y.saturating_add(m.height as i16)).contains(&p.root_y)
    };
    let mon = monitors
        .reply()
        .ok()
        .and_then(|r| r.monitors.iter().find(|m| inside(m)).map(|m| (m.x, m.y, m.width, m.height)));
    let kb = kb.reply()?;
    let keymap = Keymap { min, per: kb.keysyms_per_keycode as usize, syms: kb.keysyms };
    // Resources are a nicety: a failed read means 96 dpi, never a failed start.
    let recursos = rm.reply().map(|r| String::from_utf8_lossy(&r.value).into_owned()).unwrap_or_default();
    Ok(Pantalla {
        conn,
        root,
        monitor: mon.unwrap_or((0, 0, sw, sh)),
        recursos,
        keymap,
        depth,
        visual,
        argb: depth == 32,
    })
}

/// Opens the window, `w` × `h`, centered on the monitor, and grabs the keyboard.
pub fn create(p: Pantalla, w: u16, h: u16) -> Res<Xwin> {
    let Pantalla { conn, root, monitor: (mx, my, mw, mh), keymap, depth, visual, argb, .. } = p;
    let x = mx + (mw.saturating_sub(w) / 2) as i16;
    let y = my + (mh.saturating_sub(h) / 2) as i16;
    // A 32-bit visual lets a compositor show the round corners as clear; without one the corners show black.
    let win = conn.generate_id()?;
    let aux = CreateWindowAux::new().override_redirect(1).event_mask(EventMask::EXPOSURE).border_pixel(0);
    let aux = if argb {
        let cmap = conn.generate_id()?;
        conn.create_colormap(ColormapAlloc::NONE, cmap, root, visual)?;
        aux.colormap(cmap).background_pixel(0)
    } else {
        aux.background_pixel(BG)
    };
    conn.create_window(depth, win, root, x, y, w, h, 0, WindowClass::INPUT_OUTPUT, visual, &aux)?;
    conn.change_property8(PropMode::REPLACE, win, AtomEnum::WM_CLASS, AtomEnum::STRING, b"lanza\0Lanza\0")?;
    conn.change_property8(PropMode::REPLACE, win, AtomEnum::WM_NAME, AtomEnum::STRING, b"lanza")?;
    let gc = conn.generate_id()?;
    conn.create_gc(gc, win, &CreateGCAux::new().graphics_exposures(0))?;
    conn.map_window(win)?;
    grab(&conn, root)?;
    Ok(Xwin { conn, root, win, gc, depth, visual, x, y, w, h, keymap })
}

/// The keyboard is grabbed on the root, which is always viewable, so it does not wait for the map. The key that
/// started lanza may still hold i3's grab for a moment: try for up to 200 ms, as rofi does, then give up.
fn grab(c: &RustConnection, root: Window) -> Res<()> {
    let ptr = c.grab_pointer(
        false,
        root,
        EventMask::BUTTON_PRESS,
        GrabMode::ASYNC,
        GrabMode::ASYNC,
        x11rb::NONE,
        x11rb::NONE,
        x11rb::CURRENT_TIME,
    )?;
    for _ in 0..200 {
        let r = c.grab_keyboard(false, root, x11rb::CURRENT_TIME, GrabMode::ASYNC, GrabMode::ASYNC)?.reply()?;
        if r.status == GrabStatus::SUCCESS {
            // The pointer grab only lets a click outside close lanza: not getting it is fine.
            let _ = ptr.reply();
            return Ok(());
        }
        thread::sleep(Duration::from_millis(1));
    }
    Err("no se pudo tomar el teclado (otro programa lo tiene)".into())
}

impl Xwin {
    /// Sends the full-width band of `h` rows starting at row `y`: contiguous in the canvas, so nothing is copied.
    pub fn put(&self, cv: &Canvas, y: i32, h: i32) -> Res<()> {
        // shortcut: pixels are sent in the host's byte order; a server of the other order (none on x86/ARM) shows wrong colors.
        let stride = self.w as usize * 4;
        let rows = ((self.conn.maximum_request_bytes() - 64) / stride).clamp(1, self.h as usize);
        let band = &cv.bytes()[y as usize * stride..(y + h) as usize * stride];
        for (i, part) in band.chunks(rows * stride).enumerate() {
            let (py, ph) = (y as i16 + (i * rows) as i16, (part.len() / stride) as u16);
            self.conn.put_image(ImageFormat::Z_PIXMAP, self.win, self.gc, self.w, ph, 0, py, 0, self.depth, part)?;
        }
        self.conn.flush()?;
        Ok(())
    }
}

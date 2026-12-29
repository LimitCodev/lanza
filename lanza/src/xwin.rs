//! The X11 side: the connection, a borderless window centered on the monitor under the pointer, the keyboard and
//! pointer grab, and putting a frame on screen.

use crate::{canvas::Canvas, keys::Keymap, theme::BG};
use std::{error::Error, io::IoSlice, marker::PhantomData, thread, time::Duration};
use x11rb::{
    connection::{Connection, RequestConnection as _, SequenceNumber},
    cookie::Cookie,
    protocol::{
        randr::ConnectionExt as _,
        render::{self, ConnectionExt as _, QueryPictFormatsReply, QueryVersionReply},
        xproto::*,
    },
    rust_connection::RustConnection,
    wrapper::ConnectionExt as _,
    x11_utils::TryParse,
};

/// A reply read later, after other work: a cookie borrows the connection, which moves into `Xwin`, so only its
/// sequence number is kept. `forget` keeps the cookie's drop from discarding the reply.
pub struct Later<R>(SequenceNumber, PhantomData<R>);

impl<R: TryParse> Later<R> {
    fn new(c: Cookie<'_, RustConnection, R>) -> Self {
        let s = c.sequence_number();
        std::mem::forget(c);
        Later(s, PhantomData)
    }

    pub fn reply(self, c: &RustConnection) -> Res<R> {
        Ok(R::try_parse(&c.wait_for_reply_or_error(self.0)?)?.0)
    }
}

/// RENDER's version and picture formats, asked with everything else at connect time; `Err` when the server has no
/// RENDER.
/// The keyboard and pointer grabs asked for at connect time.
pub type Grab = (Later<GrabKeyboardReply>, Later<GrabPointerReply>);

pub type RenderAsk = Res<(Later<QueryVersionReply>, Later<QueryPictFormatsReply>)>;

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
    /// Taken by the xrender backend; `None` when another backend was asked for.
    pub render: Option<RenderAsk>,
    grab: Option<Grab>,
}

pub type Res<T> = Result<T, Box<dyn Error>>;

/// What lanza learns from the server before it knows its size: the monitor under the pointer, `RESOURCE_MANAGER`
/// (for `Xft.dpi`), the keymap and the visual to draw with.
pub struct Display {
    conn: RustConnection,
    root: Window,
    /// x, y, width and height of the monitor under the pointer.
    pub monitor: (i16, i16, u16, u16),
    /// The root's `RESOURCE_MANAGER` text, empty when unset.
    pub resources: String,
    keymap: Keymap,
    pub(crate) depth: u8,
    visual: Visualid,
    argb: bool,
    render: Option<RenderAsk>,
    grab: Option<Grab>,
}

const XKB: &str = "XKEYBOARD";

/// Tells the server that lanza knows XKB, so that a key's state says which layout is on, and asks for the syms of every key.
/// By hand: two requests out of the hundreds in x11rb's `xkb`.
fn keyboard(c: &RustConnection, first: u8, codes: u8) -> Res<Cookie<'_, RustConnection, GetKeyboardMappingReply>> {
    let op = c.extension_information(XKB)?.ok_or("the X server has no XKEYBOARD")?.major_opcode;
    let send = |b: &[u8]| c.send_request_with_reply::<GetKeyboardMappingReply>(&[IoSlice::new(b)], Vec::new());
    // UseExtension 1.0. Its answer is of no interest: every server has that version.
    let [one, seven, two] = [1u16, 7, 2].map(u16::to_ne_bytes);
    drop(send(&[op, 0, two[0], two[1], one[0], one[1], 0, 0])?);
    // GetMap of the core keyboard (0x100): of all its parts, the syms (2), for `codes` keys from the first.
    let mut get = [0; 28];
    get[..4].copy_from_slice(&[op, 8, seven[0], seven[1]]);
    get[4..6].copy_from_slice(&0x100u16.to_ne_bytes());
    get[8..10].copy_from_slice(&two);
    get[12..14].copy_from_slice(&[first, codes]);
    Ok(send(&get)?)
}

/// `render`: ask for RENDER's formats too, for the xrender backend.
pub fn connect(render: bool) -> Res<Display> {
    let (conn, n) = RustConnection::connect(None)?;
    let setup = conn.setup();
    let screen = &setup.roots[n];
    let (root, first, codes) = (screen.root, setup.min_keycode, setup.max_keycode - setup.min_keycode + 1);
    // Everything asked at once; the replies are read after: a few round trips in all. An extension's requests wait
    // for its opcode, so all are asked for first.
    conn.prefetch_extension_information(x11rb::protocol::randr::X11_EXTENSION_NAME)?;
    conn.prefetch_extension_information(XKB)?;
    if render {
        conn.prefetch_extension_information(render::X11_EXTENSION_NAME)?;
    }
    conn.prefetch_maximum_request_bytes();
    // The keyboard is grabbed on the root, which is always viewable, so it needs no window: asked first, its reply is
    // read in `Xwin::grabbed`, after the window, the font and the list.
    let ptr = conn.grab_pointer(
        false,
        root,
        EventMask::BUTTON_PRESS,
        GrabMode::ASYNC,
        GrabMode::ASYNC,
        x11rb::NONE,
        x11rb::NONE,
        x11rb::CURRENT_TIME,
    )?;
    let grab = Some((Later::new(grab_keyboard(&conn, root)?), Later::new(ptr)));
    let pointer = conn.query_pointer(root)?;
    // A server without RANDR has one monitor: the whole screen.
    let monitors = conn.randr_get_monitors(root, true).ok();
    let kb = keyboard(&conn, first, codes)?;
    let rm = conn.get_property(false, root, AtomEnum::RESOURCE_MANAGER, AtomEnum::STRING, 0, 1 << 16)?;
    let ask = |c: &RustConnection| -> RenderAsk {
        Ok((Later::new(c.render_query_version(0, 11)?), Later::new(c.render_query_pict_formats()?)))
    };
    let render = render.then(|| ask(&conn));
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
        .and_then(|m| m.reply().ok())
        .and_then(|r| r.monitors.iter().find(|m| inside(m)).map(|m| (m.x, m.y, m.width, m.height)));
    let keymap = Keymap(kb.raw_reply()?);
    // Resources are a nicety: a failed read means 96 dpi, never a failed start.
    let resources = rm.reply().map(|r| String::from_utf8_lossy(&r.value).into_owned()).unwrap_or_default();
    Ok(Display {
        conn,
        root,
        monitor: mon.unwrap_or((0, 0, sw, sh)),
        resources,
        keymap,
        depth,
        visual,
        argb: depth == 32,
        render,
        grab,
    })
}

/// Opens the window, `w` × `h`, centered on the monitor, and grabs the keyboard.
pub fn create(p: Display, w: u16, h: u16) -> Res<Xwin> {
    let Display { conn, root, monitor: (mx, my, mw, mh), keymap, depth, visual, argb, render, grab, .. } = p;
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
    // Sent now, so the server works while lanza loads the font: x11rb would hold them until the first wait.
    conn.flush()?;
    Ok(Xwin { conn, root, win, gc, depth, visual, x, y, w, h, keymap, render, grab })
}

fn grab_keyboard(c: &RustConnection, root: Window) -> Res<Cookie<'_, RustConnection, GrabKeyboardReply>> {
    Ok(c.grab_keyboard(false, root, x11rb::CURRENT_TIME, GrabMode::ASYNC, GrabMode::ASYNC)?)
}

impl Xwin {
    /// The grabs asked for in `connect`, for `grabbed`.
    pub fn take_grab(&mut self) -> Option<Grab> {
        self.grab.take()
    }

    /// Waits for the keyboard grab in `g`; does nothing once it holds. The key binding that started lanza holds the
    /// keyboard until its key is released: try for up to a second, then give up.
    pub fn grabbed(&self, g: &mut Option<Grab>) -> Res<()> {
        let Some((mut kb, ptr)) = g.take() else { return Ok(()) };
        for _ in 0..1000 {
            if kb.reply(&self.conn)?.status == GrabStatus::SUCCESS {
                // The pointer grab only lets a click outside close lanza: not getting it is fine.
                let _ = ptr.reply(&self.conn);
                return Ok(());
            }
            thread::sleep(Duration::from_millis(1));
            kb = Later::new(grab_keyboard(&self.conn, self.root)?);
        }
        Err(crate::msg::get().no_keyboard.into())
    }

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

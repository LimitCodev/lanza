//! `Screen` on X11: the window of `xwin`, painted by one of the backends of `draw`.

use crate::{
    draw::{self, Backend},
    font::Fonts,
    keys,
    layout::Layout,
    screen::{In, Res, Screen},
    state::{Key, State},
    wm,
    xwin::{Grab, RenderAsk, Xwin},
};
use lsinstalled::item::Item;
use x11rb::{
    connection::Connection as _,
    protocol::{
        Event,
        xproto::{AtomEnum, ConnectionExt as _, SelectionNotifyEvent, Timestamp},
    },
};

pub struct X11<'a> {
    x: &'a Xwin,
    l: Layout,
    /// The backend asked for by name.
    name: Option<&'a str>,
    render: Option<RenderAsk>,
    grab: Option<Grab>,
    backend: Option<Box<dyn Backend<'a> + 'a>>,
}

impl<'a> X11<'a> {
    pub fn new(x: &'a mut Xwin, l: Layout, name: Option<&'a str>) -> Self {
        let (render, grab) = (x.render.take(), x.take_grab());
        X11 { x, l, name, render, grab, backend: None }
    }
}

/// How much of a text is pasted: 4 KB, in the units of four bytes that the server counts.
const PASTED: u32 = 1024;

impl X11<'_> {
    /// Asks whoever has the selection for its text. The answer comes as an event, or never: nothing waits for it.
    fn ask(&self, primary: bool, time: Timestamp) -> Res<In> {
        let (c, win) = (&self.x.conn, self.x.win);
        let atom = |name: &[u8]| Res::Ok(c.intern_atom(false, name)?.reply()?.atom);
        let from = if primary { AtomEnum::PRIMARY.into() } else { atom(b"CLIPBOARD")? };
        // Any property of this window does to put it in.
        c.convert_selection(win, from, atom(b"UTF8_STRING")?, AtomEnum::CUT_BUFFE_R0, time)?;
        c.flush()?;
        Ok(In::Nothing)
    }

    /// The text that came. None without an owner, or from one that has no text or sends it piece by piece, as a very long one.
    fn pasted(&self, e: &SelectionNotifyEvent) -> Res<In> {
        if e.property != u32::from(AtomEnum::CUT_BUFFE_R0) {
            return Ok(In::Nothing);
        }
        let r = self.x.conn.get_property(true, self.x.win, e.property, e.target, 0, PASTED)?.reply()?;
        // Up to the first bytes that are no text: the last ones, when it was cut.
        Ok(In::Paste(r.value.utf8_chunks().next().map_or("", |c| c.valid()).to_owned()))
    }
}

impl Screen for X11<'_> {
    fn layout(&mut self) -> Res<Layout> {
        Ok(self.l.clone())
    }

    fn next(&mut self) -> Res<In> {
        // Only once the first frame is drawn: started from a key binding, the keyboard stays the window manager's until
        // that key is released (80 ms or more), and the window must not wait for it to be drawn.
        if self.backend.is_some() {
            self.x.grabbed(&mut self.grab)?;
        }
        Ok(match self.x.conn.wait_for_event()? {
            Event::Expose(e) if e.count == 0 => In::Expose,
            Event::KeyPress(k) => {
                let state = k.state.into();
                match keys::key(self.x.keymap.sym(k.detail, state), state) {
                    Some(Key::Paste { primary }) => self.ask(primary, k.time)?,
                    key => key.map_or(In::Nothing, In::Key),
                }
            }
            Event::SelectionNotify(e) => self.pasted(&e)?,
            Event::ButtonPress(b) => In::Click(b.detail, (b.root_x - self.x.x).into(), (b.root_y - self.x.y).into()),
            _ => In::Nothing,
        })
    }

    fn frame(&mut self, f: &mut Fonts, st: &State, l: &Layout, all: bool) -> Res<()> {
        let (x, name, render) = (self.x, self.name, &mut self.render);
        self.backend.get_or_insert_with(|| draw::choose(name, render.take(), x, l)).frame(x, f, st, l, all)
    }

    fn windows(&mut self) -> Res<Vec<Item>> {
        wm::list(&self.x.conn, self.x.root)
    }

    fn activate(&mut self, window: u32) -> Res<()> {
        wm::activate(&self.x.conn, self.x.root, window)
    }
}

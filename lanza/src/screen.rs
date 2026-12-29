//! What lanza needs of a screen, on X11 (`x11`) and on Wayland (`wayland`).

use crate::{font::Fonts, layout::Layout, state::Key, state::State};
use lsinstalled::item::Item;
use std::error::Error;

pub type Res<T> = Result<T, Box<dyn Error>>;

/// What happened.
pub enum In {
    /// Nothing that lanza answers to.
    Nothing,
    /// The whole frame has to be drawn.
    Expose,
    Key(Key),
    /// What `Key::Paste` asked for. Only X11 gives it.
    Paste(String),
    /// A button of the pointer, numbered as X11 does (4 and 5 are the wheel), and where in the frame, in pixels.
    Click(u8, i32, i32),
    /// The screen took the window away.
    Gone,
}

pub trait Screen {
    /// The sizes for the monitor lanza opens on. Asked for after the font and the list are read: the screen works meanwhile.
    fn layout(&mut self) -> Res<Layout>;
    /// Waits for what happens next.
    fn next(&mut self) -> Res<In>;
    /// Shows `st`: only what changed since the last frame, or everything when `all`.
    fn frame(&mut self, f: &mut Fonts, st: &State, l: &Layout, all: bool) -> Res<()>;
    /// The open windows, newest first.
    fn windows(&mut self) -> Res<Vec<Item>>;
    /// Shows and focuses one of them.
    fn activate(&mut self, window: u32) -> Res<()>;
}

//! lanza as a library: every module, so the binary and the tests in `tests/` see the same code. The lists of apps and
//! programs, and the matching, come from `lsinstalled`.

pub mod args;
pub mod canvas;
pub mod draw;
pub mod face;
pub mod font;
pub mod glyphcache;
pub mod history;
pub mod keys;
pub mod keytext;
pub mod layout;
pub mod msg;
pub mod screen;
pub mod state;
pub mod term;
pub mod theme;
pub mod view;
pub mod wayland;
pub mod wm;
pub mod x11;
pub mod xwin;

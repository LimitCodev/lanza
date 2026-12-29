//! The keyboard and the pointer of a Wayland seat. The client repeats a held key itself, and reads the keymap: here not
//! before the first key.

use super::wire::Event;
use crate::{
    keys, keytext,
    screen::{In, Res},
};
use std::{
    fs::File,
    os::{fd::OwnedFd, unix::fs::FileExt as _},
    time::{Duration, Instant},
};

#[derive(Default)]
pub struct Keyboard {
    /// The keymap as it came, until a key needs it.
    file: Option<(OwnedFd, u32)>,
    text: String,
    mods: u32,
    layout: u32,
    /// Keys a second, and the wait before the first repeat.
    rate: u32,
    delay: Duration,
    /// The key held, and when it types again.
    held: Option<(u32, Instant)>,
}

impl Keyboard {
    /// The keymap: a file and its length, which counts a final zero.
    pub fn keymap(&mut self, file: OwnedFd, len: u32) {
        (self.file, self.held) = (Some((file, len)), None);
    }

    /// How long to wait for the next event; `None`, for ever: nothing is held.
    pub fn wait(&self) -> Option<Duration> {
        self.held.map(|(_, at)| at.saturating_duration_since(Instant::now()))
    }

    /// The key held types again.
    pub fn again(&mut self) -> Res<In> {
        let Some((code, at)) = &mut self.held else { return Ok(In::Nothing) };
        // From now, not from when it was due: after a slow frame the keys missed do not come at once.
        *at = Instant::now() + Duration::from_secs(1) / self.rate.max(1);
        let code = *code;
        let typed = self.typed(code)?;
        // With the modifiers of now it types nothing.
        if let In::Nothing = typed {
            self.held = None;
        }
        Ok(typed)
    }

    pub fn event(&mut self, e: &Event) -> Res<In> {
        match e.op {
            // Left: whoever has the keyboard now gets its release.
            2 => self.held = None,
            3 => {
                // X's codes, which keymaps use, are the kernel's and 8 more.
                let code = e.u(2).saturating_add(8);
                if e.u(3) == 1 {
                    let typed = self.typed(code)?;
                    // A modifier is held to be used, not to type, and the key held before it goes on.
                    if let In::Key(_) = typed {
                        self.held = (self.rate > 0).then(|| (code, Instant::now() + self.delay));
                    }
                    return Ok(typed);
                }
                self.held = self.held.filter(|h| h.0 != code);
            }
            4 => (self.mods, self.layout) = (e.u(1) | e.u(2) | e.u(3), e.u(4)),
            5 => (self.rate, self.delay) = (e.u(0).min(1000), Duration::from_millis(e.u(1).into())),
            _ => {}
        }
        Ok(In::Nothing)
    }

    fn typed(&mut self, code: u32) -> Res<In> {
        if let Some((f, len)) = self.file.take() {
            let mut b = vec![0; len.saturating_sub(1) as usize];
            // At its place 0: the compositor may share one file, and its position, among all.
            File::from(f).read_exact_at(&mut b, 0)?;
            self.text = String::from_utf8_lossy(&b).into_owned();
        }
        let sym = keytext::sym(&self.text, code, self.mods, self.layout);
        let key = keys::key(sym, self.mods as u16);
        eprintln!("K code {code} sym {sym:x} mods {} text {}", self.mods, self.text.len());
        Ok(key.map_or(In::Nothing, In::Key))
    }
}

#[derive(Default)]
pub struct Pointer {
    x: f32,
    y: f32,
    /// What the wheel turned and no row used yet.
    turned: f32,
}

/// What a notch of a wheel is, about, in the units of an axis: a row for each.
const NOTCH: f32 = 10.0;

impl Pointer {
    /// `scale`: pixels of the frame for each unit of the surface.
    pub fn event(&mut self, e: &Event, scale: f32) -> In {
        let click = |s: &Self, button| In::Click(button, (s.x * scale) as i32, (s.y * scale) as i32);
        match e.op {
            0 => (self.x, self.y) = (e.fixed(2), e.fixed(3)),
            2 => (self.x, self.y) = (e.fixed(1), e.fixed(2)),
            // Left, right and middle, from linux/input-event-codes.h, pressed.
            3 if e.u(3) == 1 => match e.u(2) {
                0x110 => return click(self, 1),
                0x111 => return click(self, 3),
                0x112 => return click(self, 2),
                _ => {}
            },
            4 if e.u(1) == 0 => {
                self.turned += e.fixed(2);
                if self.turned.abs() >= NOTCH {
                    let button = if self.turned < 0.0 { 4 } else { 5 };
                    self.turned = 0.0;
                    return click(self, button);
                }
            }
            _ => {}
        }
        In::Nothing
    }
}

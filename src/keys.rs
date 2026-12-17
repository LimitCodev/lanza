//! Keys: an X keycode and modifier state turned into a keysym through the server's keyboard map, then into a `Key`.

use crate::state::Key;

pub struct Keymap {
    pub min: u8,
    pub per: usize,
    pub syms: Vec<u32>,
}

const SHIFT: u16 = 1;
const LOCK: u16 = 2;
const CTRL: u16 = 4;
// shortcut: AltGr is taken to be Mod5, as XKB sets it by default; read the modifier map if a layout moves it.
const ALTGR: u16 = 0x80;

impl Keymap {
    /// Columns 0-1 are levels 1-2, columns 4-5 `AltGr`'s levels 3-4: how XKB lays out the core protocol's table.
    pub fn sym(&self, code: u8, state: u16) -> u32 {
        let i = code.wrapping_sub(self.min) as usize * self.per;
        let row = self.syms.get(i..i + self.per).unwrap_or_default();
        let at = |n: usize| row.get(n).copied().unwrap_or(0);
        let base = if state & ALTGR != 0 && at(4) != 0 { 4 } else { 0 };
        let (lower, upper) = (at(base), at(base + 1));
        let caps = state & LOCK != 0 && char_of(lower).is_some_and(char::is_alphabetic);
        if (state & SHIFT != 0) != caps && upper != 0 { upper } else { lower }
    }
}

/// The char a keysym types: Latin-1 keysyms are their code, Unicode ones are 0x1000000 plus it; keypad keys too.
pub fn char_of(sym: u32) -> Option<char> {
    match sym {
        0x20..=0x7e | 0xa0..=0xff => char::from_u32(sym),
        0x0100_0100..=0x0110_ffff => char::from_u32(sym - 0x0100_0000),
        0xffb0..=0xffb9 => char::from_u32(sym - 0xffb0 + '0' as u32),
        0xffaa => Some('*'),
        0xffab => Some('+'),
        0xffad => Some('-'),
        0xffae => Some('.'),
        0xffaf => Some('/'),
        _ => None,
    }
}

pub fn key(sym: u32, state: u16) -> Option<Key> {
    let (ctrl, shift) = (state & CTRL != 0, state & SHIFT != 0);
    Some(match sym {
        0xff1b => Key::Quit,
        0xff0d | 0xff8d => Key::Enter { ctrl, shift },
        0xff08 => Key::Back,
        0xff09 if shift => Key::PrevMode,
        0xff09 => Key::NextMode,
        0xfe20 => Key::PrevMode,
        0xff52 => Key::Up,
        0xff54 => Key::Down,
        0xff55 => Key::PageUp,
        0xff56 => Key::PageDown,
        0xff50 => Key::Home,
        0xff57 => Key::End,
        _ if ctrl => match char_of(sym)?.to_ascii_lowercase() {
            'c' | 'g' | '[' => Key::Quit,
            'u' => Key::Clear,
            'w' => Key::DelWord,
            'h' => Key::Back,
            'p' | 'k' => Key::Up,
            'n' | 'j' => Key::Down,
            'm' => Key::Enter { ctrl: false, shift },
            _ => return None,
        },
        _ => Key::Char(char_of(sym)?),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_caps_and_altgr() {
        // keycode 24 (q): q Q, group 2 unused, AltGr @.
        let m = Keymap { min: 24, per: 6, syms: vec!['q' as u32, 'Q' as u32, 0, 0, '@' as u32, 0x0100_03a9] };
        assert_eq!(m.sym(24, 0), 'q' as u32);
        assert_eq!(m.sym(24, SHIFT), 'Q' as u32);
        assert_eq!(m.sym(24, LOCK), 'Q' as u32);
        assert_eq!(m.sym(24, LOCK | SHIFT), 'q' as u32);
        assert_eq!(m.sym(24, ALTGR), '@' as u32);
        assert_eq!(char_of(m.sym(24, ALTGR | SHIFT)), Some('Ω'));
        assert_eq!(m.sym(99, 0), 0);
    }

    #[test]
    fn keys() {
        assert_eq!(key(0xf1, 0), Some(Key::Char('ñ')));
        assert_eq!(key('w' as u32, CTRL), Some(Key::DelWord));
        assert_eq!(key(0xff0d, CTRL), Some(Key::Enter { ctrl: true, shift: false }));
        assert_eq!(key(0xffe1, 0), None);
    }
}

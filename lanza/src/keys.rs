//! Keys: an X keycode and modifier state turned into a keysym through the server's keyboard map, then into a `Key`.

use crate::state::Key;

/// The answer to XKB's `GetMap` with the keysyms, as it came. The core protocol's table does not say how many levels a layout has,
/// so with two of them nobody can tell which column is whose.
pub struct Keymap(pub Vec<u8>);

const SHIFT: u16 = 1;
const LOCK: u16 = 2;
const CTRL: u16 = 4;
// shortcut: NumLock is taken to be Mod2 and AltGr Mod5, as XKB sets them by default; read the modifier map if a layout moves them.
const NUM: u16 = 0x10;
const ALTGR: u16 = 0x80;

impl Keymap {
    /// The keysyms of `code`: how many layouts it has, how many levels each, and its syms, layout by layout.
    fn key(&self, code: u8) -> Option<(usize, usize, &[[u8; 4]])> {
        let first = *self.0.get(17)?;
        let mut rest = self.0.get(40..)?;
        for _ in 0..code.checked_sub(first)? {
            let n = u16::from_ne_bytes([*rest.get(6)?, *rest.get(7)?]);
            rest = rest.get(8 + 4 * usize::from(n)..)?;
        }
        let n = u16::from_ne_bytes([*rest.get(6)?, *rest.get(7)?]);
        let syms = rest.get(8..8 + 4 * usize::from(n))?;
        // Four bits say what to do with a layout past the last: as nearly always, begin again.
        Some((usize::from(rest[4] & 15), usize::from(rest[5]), syms.as_chunks().0))
    }

    /// Levels 1 and 2 are without and with Shift, 3 and 4 the same with `AltGr`.
    pub fn sym(&self, code: u8, state: u16) -> u32 {
        // Codes past the last one asked for have no key.
        let Some((layouts @ 1.., levels @ 1.., syms)) = self.key(code) else { return 0 };
        let at = |layout: usize, level: usize| {
            let sym = syms.get(layout * levels + level).filter(|_| level < levels);
            sym.map_or(0, |s| u32::from_ne_bytes(*s))
        };
        let mut layout = usize::from(state >> 13 & 3) % layouts;
        // Ctrl+W is the same key in Russian, where it types another letter.
        if state & CTRL != 0 && !(0x20..0x7f).contains(&at(layout, 0)) {
            layout = (0..layouts).find(|l| (0x20..0x7f).contains(&at(*l, 0))).unwrap_or(layout);
        }
        let base = if state & ALTGR != 0 && at(layout, 2) != 0 { 2 } else { 0 };
        let (lower, upper) = (at(layout, base), at(layout, base + 1));
        let case = |s, f: fn(char) -> bool| char_of(s).is_some_and(f);
        let lock = if (KP_FIRST..=KP_LAST).contains(&upper) {
            state & NUM != 0
        } else {
            state & LOCK != 0 && case(lower, char::is_lowercase) && case(upper, char::is_uppercase)
        };
        if (state & SHIFT != 0) != lock && upper != 0 { upper } else { lower }
    }
}

/// The keypad's keysyms that type: `*` to `9`.
const KP_FIRST: u32 = 0xffaa;
const KP_LAST: u32 = 0xffb9;

/// Keysyms older than Unicode, which layouts still use: the first byte, and what the second types from 0xa0 on.
/// From X.Org's `keysymdef.h`.
#[rustfmt::skip]
const OLDER: [(u32, &str); 5] = [
    // Latin 2.
    (1, " Ą˘Ł ĽŚ  ŠŞŤŹ ŽŻ ą˛ł ľśˇ šşťź˝žżŔ  Ă ĹĆ Č Ę Ě  ĎĐŃŇ  Ő  ŘŮ Ű  Ţ ŕ  ă ĺć č ę ě  ďđńň  ő  řů ű  ţ˙"),
    // Latin 3.
    (2, " Ħ    Ĥ  İ ĞĴ    ħ    ĥ  ı ğĵ        ĊĈ              Ġ  Ĝ    ŬŜ      ċĉ              ġ  ĝ    ŭŝ"),
    // Latin 4.
    (3, "  ĸŖ ĨĻ   ĒĢŦ      ŗ ĩļ   ēģŧŊ ŋĀ      Į    Ė  Ī ŅŌĶ     Ų   ŨŪ ā      į    ė  ī ņōķ     ų   ũū"),
    // Cyrillic.
    (6, " ђѓёєѕіїјљњћќґўџ№ЂЃЁЄЅІЇЈЉЊЋЌҐЎЏюабцдефгхийклмнопярстужвьызшэщчъЮАБЦДЕФГХИЙКЛМНОПЯРСТУЖВЬЫЗШЭЩЧЪ"),
    // Greek.
    (7, " ΆΈΉΊΪ ΌΎΫ Ώ  ΅― άέήίϊΐόύϋΰώ     ΑΒΓΔΕΖΗΘΙΚΛΜΝΞΟΠΡΣ ΤΥΦΧΨΩ       αβγδεζηθικλμνξοπρσςτυφχψω"),
];

/// The char a keysym types: Latin-1 keysyms are their code, Unicode ones are 0x1000000 plus it; keypad keys too.
pub fn char_of(sym: u32) -> Option<char> {
    match sym {
        // The signs of money too.
        0x20..=0x7e | 0xa0..=0xff | 0x20a0..=0x20ac => char::from_u32(sym),
        // Some layouts say those of Latin-1 this way too: × in the French one.
        0x0100_0020..=0x0110_ffff => char::from_u32(sym - 0x0100_0000).filter(|c| !c.is_control()),
        0x13bc => Some('Œ'),
        0x13bd => Some('œ'),
        0x13be => Some('Ÿ'),
        // Arabic, Hebrew and Thai lie as in Unicode.
        0x5ac..=0x5f2 => char::from_u32(sym + 0x60),
        0xce0..=0xcfa => char::from_u32(sym - 0xce0 + 0x5d0),
        0xda1..=0xdf9 => char::from_u32(sym - 0xda1 + 0xe01),
        0x1a0..=0x7ff => {
            let page = OLDER.iter().find(|p| p.0 == sym >> 8)?.1;
            page.chars().nth((sym as usize & 0xff).checked_sub(0xa0)?).filter(|c| *c != ' ')
        }
        0xffb0..=KP_LAST => char::from_u32(sym - 0xffb0 + '0' as u32),
        KP_FIRST => Some('*'),
        0xffab => Some('+'),
        0xffac => Some(','),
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
        // Each with its twin on the keypad.
        0xff52 | 0xff97 => Key::Up,
        0xff54 | 0xff99 => Key::Down,
        0xff55 | 0xff9a => Key::PageUp,
        0xff56 | 0xff9b => Key::PageDown,
        0xff50 | 0xff95 => Key::Home,
        0xff57 | 0xff9c => Key::End,
        0xff63 | 0xff9e if shift => Key::Paste { primary: true },
        _ if ctrl => match char_of(sym)?.to_ascii_lowercase() {
            'c' | 'g' | '[' => Key::Quit,
            'u' => Key::Clear,
            'w' => Key::DelWord,
            'h' => Key::Back,
            'p' | 'k' => Key::Up,
            'n' | 'j' => Key::Down,
            'v' => Key::Paste { primary: false },
            // As in dmenu.
            'y' => Key::Paste { primary: !shift },
            'm' => Key::Enter { ctrl: false, shift },
            _ => return None,
        },
        _ => Key::Char(char_of(sym)?),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The server's answer for keys from code 24 on, each with the syms of its layouts.
    fn map(keys: &[&[&[u32]]]) -> Keymap {
        let mut b = vec![0; 40];
        b[17] = 24;
        for layouts in keys {
            let width = layouts.iter().map(|l| l.len()).max().unwrap_or(0);
            let n = (width * layouts.len()) as u16;
            b.extend([0, 0, 0, 0, layouts.len() as u8, width as u8]);
            b.extend(n.to_ne_bytes());
            for l in *layouts {
                b.extend((0..width).flat_map(|i| l.get(i).copied().unwrap_or(0).to_ne_bytes()));
            }
        }
        Keymap(b)
    }

    /// The bits in which XKB says which layout is on.
    const SECOND: u16 = 1 << 13;
    const THIRD: u16 = 2 << 13;

    #[test]
    fn levels_caps_and_altgr() {
        let m = map(&[&[], &[&['q' as u32, 'Q' as u32, '@' as u32, 0x0100_03a9]], &[&[0xe9, '2' as u32]]]);
        assert_eq!(m.sym(25, 0), 'q' as u32);
        assert_eq!(m.sym(25, SHIFT), 'Q' as u32);
        assert_eq!(m.sym(25, LOCK), 'Q' as u32);
        assert_eq!(m.sym(25, LOCK | SHIFT), 'q' as u32);
        assert_eq!(m.sym(25, ALTGR), '@' as u32);
        assert_eq!(char_of(m.sym(25, ALTGR | SHIFT)), Some('Ω'));
        assert_eq!(m.sym(26, LOCK), 0xe9, "in French 2 is not the capital of é");
        for none in [0, 23, 24, 27, 255] {
            assert_eq!(m.sym(none, 0), 0);
        }
        assert_eq!(Keymap(m.0[..50].to_vec()).sym(25, 0), 0, "an answer cut short");
    }

    #[test]
    fn each_layout_has_its_own_levels() {
        // us,gr,ru as the server has it: q is ; in Greek, with a third level, and Cyrillic_shorti in Russian.
        let m = map(&[&[&['q' as u32, 'Q' as u32], &[0x3b, 0x3a, 0xb7], &[0x6ca, 0x6ea]], &[&[0x20]]]);
        assert_eq!(char_of(m.sym(24, 0)), Some('q'));
        assert_eq!(char_of(m.sym(24, SECOND)), Some(';'));
        assert_eq!(char_of(m.sym(24, SECOND | ALTGR)), Some('·'));
        assert_eq!(char_of(m.sym(24, THIRD)), Some('й'));
        assert_eq!(char_of(m.sym(24, THIRD | LOCK)), Some('Й'));
        assert_eq!(char_of(m.sym(24, ALTGR)), Some('q'), "no third level: AltGr changes nothing");
        assert_eq!(char_of(m.sym(24, THIRD | CTRL)), Some('q'), "a shortcut is the same key in every layout");
        assert_eq!(m.sym(25, THIRD), 0x20, "a key with one layout has it in all");
    }

    #[test]
    fn the_keypad_types_with_num_lock() {
        let m = map(&[&[&[0xff95, 0xffb7]]]);
        assert_eq!(key(m.sym(24, 0), 0), Some(Key::Home));
        assert_eq!(key(m.sym(24, NUM), NUM), Some(Key::Char('7')));
        assert_eq!(m.sym(24, NUM | SHIFT), 0xff95);
        assert_eq!(m.sym(24, SHIFT), 0xffb7);
    }

    #[test]
    fn older_keysyms() {
        let typed: String =
            [0x1b3, 0x1a3, 0x2b9, 0x3bf, 0x6c1, 0x6ff, 0x7e1, 0x7f9, 0xce0, 0x5c7, 0xda1, 0x20ac, 0x13bd]
                .iter()
                .filter_map(|s| char_of(*s))
                .collect();
        assert_eq!(typed, "łŁıŋаЪαωאاก€œ");
        assert_eq!([0x0100_00d7, 0x0100_0007, 0x0100_0085].map(char_of), [Some('×'), None, None]);
        // Dead keys, a hole in a page, one before it, and pages that are not here.
        for none in [0xfe50, 0x1a4 - 0x20, 0x1a4 + 1 + 0xffff_0000, 0x7a0, 0x690, 0x4b1, 0xffff_ffff, 0] {
            assert_eq!(char_of(none), None, "{none:#x}");
        }
    }

    #[test]
    fn keys() {
        assert_eq!(key(0xf1, 0), Some(Key::Char('ñ')));
        assert_eq!(key('w' as u32, CTRL), Some(Key::DelWord));
        assert_eq!(key(0xff0d, CTRL), Some(Key::Enter { ctrl: true, shift: false }));
        assert_eq!(key(0xffe1, 0), None);
        let paste = [('v' as u32, CTRL), ('Y' as u32, CTRL | SHIFT), ('y' as u32, CTRL), (0xff63, SHIFT)];
        let primary = paste.map(|(sym, state)| key(sym, state) == Some(Key::Paste { primary: true }));
        assert_eq!((primary, key(0xff63, 0)), ([false, false, true, true], None));
    }
}

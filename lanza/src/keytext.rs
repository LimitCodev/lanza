//! What a key types, read from the text of a keymap, which is how a Wayland compositor tells it (format `xkb_v1`). Nothing
//! is read before a key is pressed: lanza opens without knowing the keyboard, and each key costs one search of the text.

use crate::keys::char_of;

/// The names of the keysyms that type or that lanza answers to: each with its char, or with its number when it is one of
/// those `keys` tells apart. From libxkbcommon's list.
const NAMES: &str = include_str!("keysyms.txt");

const LOCK: u32 = 2;
const CTRL: u32 = 4;

/// One layout of a key: the name of its type, when the text gives it, and those of its keysyms, by level.
#[derive(Default, Clone)]
struct Group<'a> {
    kind: Option<&'a str>,
    names: Vec<&'a str>,
}

/// The keysym that the key `code` types with the modifiers `mods` in `layout`, as `keys::key` takes it; 0 for none.
pub fn sym(text: &str, code: u32, mods: u32, layout: u32) -> u32 {
    let groups = key(text, code).unwrap_or_default();
    let Some(mut g) = (layout as usize).checked_rem(groups.len()).map(|i| &groups[i]) else { return 0 };
    let ascii = |g: &Group| g.names.first().is_some_and(|n| (0x20..0x7f).contains(&number(n)));
    // Ctrl+W is the same key in Russian, where it types another letter.
    if mods & CTRL != 0 && !ascii(g) {
        g = groups.iter().find(|g| ascii(g)).unwrap_or(g);
    }
    let (level, used) = level(text, g.kind.unwrap_or_else(|| usual(&g.names)), mods);
    let s = g.names.get(level).map_or(0, |n| number(n));
    // Caps Lock where the type says nothing of it: the capital, if there is one.
    match char_of(s).filter(|_| mods & LOCK & !used != 0).map(char::to_uppercase) {
        _ if s == 0xdf && mods & LOCK & !used != 0 => keysym('ẞ'),
        Some(mut up) if up.len() == 1 => up.next().map_or(s, keysym),
        _ => s,
    }
}

/// The layouts of the key `code`.
fn key(text: &str, code: u32) -> Option<Vec<Group<'_>>> {
    let (codes, rest) = text.split_once("xkb_symbols")?;
    // `<AD01> = 24;`. An `alias <LatQ> = <AD01>;` has no number.
    let name = codes.lines().find_map(|l| {
        let (name, n) = l.trim().strip_suffix(';')?.split_once('=')?;
        (n.trim().parse() == Ok(code)).then(|| name.trim().strip_prefix('<'))?
    })?;
    let mut body = rest.split("key <").find_map(|k| k.strip_prefix(name))?.trim_start().strip_prefix('{')?;
    let mut out: Vec<Group> = Vec::new();
    let mut kind = None;
    // Lists alone, `[ q, Q ]`, or after what they are: `symbols[2]= [ q, Q ]`, `actions[1]= [ … ]`, `type= "ALPHABETIC"`.
    loop {
        body = body.trim_start_matches(|c: char| c.is_whitespace() || c == ',');
        if body.is_empty() || body.starts_with('}') {
            out.retain(|g| !g.names.is_empty());
            for g in &mut out {
                g.kind = g.kind.or(kind);
            }
            return Some(out);
        }
        let (mut what, mut place) = ("symbols", Some(out.len()));
        if !body.starts_with('[') {
            let (left, value) = body.split_once('=')?;
            let (name, at) = left.trim().split_once('[').unwrap_or((left.trim(), ""));
            (what, place) = (name, at.strip_suffix(']').and_then(nth));
            body = value.trim_start();
        }
        let value;
        if let Some(list) = body.strip_prefix('[') {
            (value, body) = list.split_once(']')?;
        } else {
            (value, body) = body.split_at(body.find([',', '}'])?);
        }
        let quoted = value.trim().trim_matches('"');
        // Four layouts are the most there are.
        match (what, place) {
            ("type", None) => kind = Some(quoted),
            ("type" | "symbols", Some(i @ 0..4)) => {
                out.resize(out.len().max(i + 1), Group::default());
                if what == "type" {
                    out[i].kind = Some(quoted);
                } else {
                    out[i].names = value.split(',').map(str::trim).collect();
                }
            }
            _ => {}
        }
    }
}

/// `2`, or `Group2` and `Level2` as libxkbcommon wrote them before 1.8: the second, from 0.
fn nth(s: &str) -> Option<usize> {
    s.trim_start_matches(char::is_alphabetic).parse::<usize>().ok()?.checked_sub(1)
}

/// The type of a key when the text leaves it out, by what it types.
fn usual(names: &[&str]) -> &'static str {
    let at = |i: usize| names.get(i).copied().unwrap_or_default();
    let letters = |i| {
        let is = |n, other: fn(char) -> bool| char_of(number(n)).is_some_and(other);
        is(at(i), |c| !c.to_uppercase().eq([c])) && is(at(i + 1), |c| !c.to_lowercase().eq([c]))
    };
    let pad = at(0).starts_with("KP_") || at(1).starts_with("KP_");
    match names.len() {
        0 | 1 => "ONE_LEVEL",
        2 if letters(0) => "ALPHABETIC",
        2 if pad => "KEYPAD",
        2 => "TWO_LEVEL",
        _ if letters(0) && letters(2) => "FOUR_LEVEL_ALPHABETIC",
        _ if letters(0) => "FOUR_LEVEL_SEMIALPHABETIC",
        _ if pad => "FOUR_LEVEL_KEYPAD",
        _ => "FOUR_LEVEL",
    }
}

/// The level, from 0, to which `mods` lead in the type `kind`, and the modifiers that the type uses for it.
fn level(text: &str, kind: &str, mods: u32) -> (usize, u32) {
    let Some(body) = text.split("type \"").find_map(|t| t.strip_prefix(kind)?.strip_prefix('"')) else { return (0, 0) };
    let body = body.split_once("};").map_or(body, |b| b.0);
    let (mut on, mut used, mut at) = (0, 0, 0);
    // `modifiers= Shift+Lock;` first, then `map[Shift+Lock]= 2;` and `preserve[Lock]= Lock;`.
    for (what, value) in body.split(';').filter_map(|l| l.trim_start_matches(['{', ' ', '\t', '\n']).split_once('=')) {
        let (what, value) = (what.trim(), value.trim());
        let of = |name: &str| what.strip_prefix(name).is_some_and(|w| mask(w.trim_matches(['[', ']'])) == on);
        if what == "modifiers" {
            used = mask(value);
            on = mods & used;
        } else if of("map") {
            at = nth(value).unwrap_or(0);
        } else if of("preserve") {
            used &= !mask(value);
        }
    }
    (at, used)
}

/// The bits of `Shift+LevelThree`.
// shortcut: virtual modifiers are where xkeyboard-config puts them, not where the text's `modifier_map` might move them.
fn mask(names: &str) -> u32 {
    let bit = |n: &str| match n.trim() {
        "Shift" => 1,
        "Lock" => LOCK,
        "Control" => CTRL,
        "Mod1" | "Alt" | "Meta" => 8,
        "Mod2" | "NumLock" => 0x10,
        "Mod3" | "LevelFive" => 0x20,
        "Mod4" | "Super" => 0x40,
        "Mod5" | "LevelThree" => 0x80,
        _ => 0,
    };
    names.split('+').map(bit).fold(0, |a, b| a | b)
}

fn keysym(c: char) -> u32 {
    if c < '\u{100}' { c.into() } else { 0x0100_0000 | u32::from(c) }
}

/// The keysym with this name; 0 for what types nothing.
fn number(name: &str) -> u32 {
    let one = |s: &str| {
        let mut c = s.chars();
        c.next().filter(|_| c.as_str().is_empty()).map(keysym)
    };
    let hex = |s| u32::from_str_radix(s, 16).ok();
    if let Some(s) = one(name) {
        return s;
    }
    if let Some(s) = name.strip_prefix('U').filter(|h| h.len() >= 4).and_then(hex).and_then(char::from_u32) {
        return keysym(s);
    }
    // Xkb writes so what has no name.
    if let Some(s) = name.strip_prefix("0x") {
        return hex(s).unwrap_or(0);
    }
    let value = NAMES.lines().filter_map(|l| l.split_once(' ')).find(|l| l.0 == name);
    value.and_then(|(_, v)| one(v).or_else(|| hex(v))).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Cut down from what libxkbcommon 1.13 says of the layouts `us,ru`, and a key of the French one and of `de(neo)`.
    const NEW: &str = r#"xkb_keymap {
xkb_keycodes "evdev" { minimum = 8;
	<AE01> = 10;
	<AD01> = 24;
	<AD02> = 25;
	<KP7> = 79;
	alias <LatQ> = <AD01>;
};
xkb_types "complete" {
	type "ALPHABETIC" { modifiers= Shift+Lock; map[Shift]= 2; map[Lock]= 2; level_name[1]= "Base"; };
	type "KEYPAD" { modifiers= NumLock; map[NumLock]= 2; };
	type "FOUR_LEVEL_X" { modifiers= Shift+Lock+LevelThree; map[Shift]= 2; map[LevelThree]= 3; map[Shift+LevelThree]= 4;
		preserve[Lock+LevelThree]= Lock; map[Lock+LevelThree]= 3; };
};
xkb_symbols "pc" {
	name[1]="English (US)";
	key <AE01> { type= "FOUR_LEVEL_X", symbols[1]= [ eacute, 2, 0x010000d7, U20AC ], actions[1]= [ NoAction(), NoAction() ] };
	key <AD01> { symbols[1]= [ q, Q ], symbols[2]= [ Cyrillic_shorti, Cyrillic_SHORTI ] };
	key <AD02> { repeat= No, [ { a, b }, NoSymbol ] };
	key <KP7> { [ KP_Home, KP_7 ] };
	modifier_map Mod2 { <NMLK> };
};
};"#;

    fn typed(text: &str, code: u32, mods: u32, layout: u32) -> Option<char> {
        char_of(sym(text, code, mods, layout))
    }

    #[test]
    fn layouts_levels_and_types() {
        // As libxkbcommon wrote it before 1.8.
        let old =
            NEW.replace("symbols[", "symbols[Group").replace("]= 2;", "]= Level2;").replace("]= 3;", "]= Level3;");
        for t in [NEW, &old] {
            assert_eq!(typed(t, 24, 0, 0), Some('q'));
            assert_eq!(typed(t, 24, LOCK, 0), Some('Q'));
            assert_eq!(typed(t, 24, 1 | LOCK, 0), Some('q'), "the type has no level for both");
            assert_eq!((typed(t, 24, 0, 1), typed(t, 24, 1, 1)), (Some('й'), Some('Й')));
            assert_eq!(typed(t, 24, 0, 2), Some('q'), "past the last layout, from the first");
            assert_eq!(typed(t, 24, CTRL, 1), Some('q'), "a shortcut is the same key in every layout");
            assert_eq!((sym(t, 79, 0, 1), sym(t, 79, 0x10, 0)), (0xff95, 0xffb7), "the keypad and Num Lock");
            assert_eq!(
                (typed(t, 10, 1, 0), typed(t, 10, 0x80, 0), typed(t, 10, 0x81, 0)),
                (Some('2'), Some('×'), Some('€'))
            );
        }
    }

    #[test]
    fn caps_lock_makes_capitals_where_the_type_leaves_it() {
        assert_eq!(typed(NEW, 10, LOCK, 0), Some('é'), "the type uses it, for the first level");
        let kept = NEW.replace("preserve[Lock+LevelThree]= Lock;", "preserve[Lock]= Lock;");
        assert_eq!(typed(&kept, 10, LOCK, 0), Some('É'));
    }

    #[test]
    fn what_types_nothing_or_makes_no_sense() {
        for (code, layout) in [(25, 0), (25, 1), (8, 0), (0, 0), (u32::MAX, 0), (24, u32::MAX)] {
            assert!(typed(NEW, code, 0, layout).is_none_or(|c| "qй".contains(c)), "{code} {layout}");
        }
        // Cut anywhere, or with a byte of another kind, it still ends.
        for n in (0..NEW.len()).filter(|n| NEW.is_char_boundary(*n)) {
            for c in ["", "[", "]", "{", "=", "\"", "<", "é"] {
                let odd = format!("{}{c}{}", &NEW[..n], &NEW[(n + c.len()).min(NEW.len())..]);
                sym(&odd, 24, 1, 1);
                sym(&NEW[..n], 10, 0x82, 0);
            }
        }
    }
}

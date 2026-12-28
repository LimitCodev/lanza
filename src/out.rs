//! One record as a line: tab-separated fields, or a JSON object. Names come from files on disk, so control characters
//! are escaped in both: no name can break a line or reach the terminal as an escape sequence.

use crate::sys::fmt::Write as _;
use crate::sys::prelude::*;

/// Characters a reader cannot see and that change what it sees: C1 controls, which some terminals obey as escape sequences;
/// line separators; marks that reorder text; zero-width and blank ones; tags and variation selectors, which spell text
/// only a language model reads. Not the joiners U+200C and U+200D, which Persian and emoji need, nor the selectors U+FE0E
/// and U+FE0F, which choose between a symbol and its emoji.
pub fn hidden(c: char) -> bool {
    matches!(c, '\u{80}'..='\u{9f}' | '\u{61c}' | '\u{200b}' | '\u{200e}' | '\u{200f}' | '\u{2028}'..='\u{202e}'
        | '\u{2060}'..='\u{206f}' | '\u{feff}' | '\u{e0000}'..='\u{e007f}' | '\u{ad}' | '\u{34f}' | '\u{115f}'
        | '\u{1160}' | '\u{180e}' | '\u{3164}' | '\u{ffa0}' | '\u{fff9}'..='\u{fffb}' | '\u{fe00}'..='\u{fe0d}'
        | '\u{e0100}'..='\u{e01ef}')
}

/// The values in order, `-` for an empty one; tab, newline, carriage return and backslash as `\t`, `\n`, `\r`, `\\`;
/// other control characters as `\xNN`, hidden ones as `\u{NNNN}`.
pub fn tsv(fields: &[(&str, Option<&str>)]) -> String {
    let mut o = String::new();
    for (i, (_, v)) in fields.iter().enumerate() {
        if i > 0 {
            o.push('\t');
        }
        match v {
            None | Some("") => o.push('-'),
            Some(v) => v.chars().for_each(|c| match c {
                '\\' => o += "\\\\",
                '\t' => o += "\\t",
                '\n' => o += "\\n",
                '\r' => o += "\\r",
                c if c.is_ascii_control() => {
                    let _ = write!(o, "\\x{:02x}", c as u32);
                }
                c if hidden(c) => {
                    let _ = write!(o, "\\u{{{:x}}}", c as u32);
                }
                c => o.push(c),
            }),
        }
    }
    o
}

/// `words` as they can be given to a shell after an option, quoted when they hold anything it reads as its own. Without a
/// backslash: `tsv` doubles it, and the quotes would end elsewhere.
pub fn shell(words: &str) -> String {
    let plain = |c: char| c.is_alphanumeric() || " ._+@%/:,=-".contains(c);
    let end = if words.split(' ').any(|w| w.starts_with('-')) { "-- " } else { "" };
    if words.chars().all(plain) {
        format!("{end}{words}")
    } else {
        format!("{end}'{}'", words.replace('\'', "'\"'\"'"))
    }
}

/// An object with every key, `null` for an empty value.
pub fn json(fields: &[(&str, Option<&str>)]) -> String {
    let mut o = String::from("{");
    for (i, (k, v)) in fields.iter().enumerate() {
        let _ = write!(o, "{}\"{k}\":", if i > 0 { "," } else { "" });
        let Some(v) = v.filter(|v| !v.is_empty()) else {
            o += "null";
            continue;
        };
        o.push('"');
        for c in v.chars() {
            match c {
                '"' => o += "\\\"",
                '\\' => o += "\\\\",
                '\n' => o += "\\n",
                '\t' => o += "\\t",
                c if c.is_ascii_control() || hidden(c) => {
                    for u in c.encode_utf16(&mut [0; 2]) {
                        let _ = write!(o, "\\u{u:04x}");
                    }
                }
                c => o.push(c),
            }
        }
        o.push('"');
    }
    o + "}"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_what_would_break_a_line() {
        let f = [("a", Some("x\ty\\z\n\u{1b}é\"")), ("b", None), ("c", Some(""))];
        assert_eq!(tsv(&f), "x\\ty\\\\z\\n\\x1bé\"\t-\t-");
        assert_eq!(json(&f), "{\"a\":\"x\\ty\\\\z\\n\\u001bé\\\"\",\"b\":null,\"c\":null}");
    }

    #[test]
    fn escapes_what_a_reader_cannot_see() {
        let f = [("a", Some("a\u{9b}31m\u{202e}b\u{2028}\u{e0041}\u{200b}"))];
        assert_eq!(tsv(&f), "a\\u{9b}31m\\u{202e}b\\u{2028}\\u{e0041}\\u{200b}");
        assert_eq!(json(&f), "{\"a\":\"a\\u009b31m\\u202eb\\u2028\\udb40\\udc41\\u200b\"}");
        assert_eq!(tsv(&[("a", Some("x\u{e0161}\u{ad}\u{3164}"))]), "x\\u{e0161}\\u{ad}\\u{3164}");
        let plain = "Café 日本語 می\u{200c}خواهم 👩\u{200d}💻 ❤\u{fe0f}";
        assert_eq!(tsv(&[("a", Some(plain))]), plain);
    }
}

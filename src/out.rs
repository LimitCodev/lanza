//! One record as a line: tab-separated fields, or a JSON object. Names come from files on disk, so control characters
//! are escaped in both: no name can break a line or reach the terminal as an escape sequence.

use std::fmt::Write as _;

/// The values in order, `-` for an empty one; tab, newline, carriage return and backslash as `\t`, `\n`, `\r`, `\\`.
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
                c => o.push(c),
            }),
        }
    }
    o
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
                c if c.is_ascii_control() => {
                    let _ = write!(o, "\\u{:04x}", c as u32);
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
}

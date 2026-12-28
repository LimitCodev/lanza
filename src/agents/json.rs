//! Every value of a settings file with the names it is under: JSON, with the comments and commas too many that some agents
//! allow, and TOML, which has the same values and other names around them.

use crate::sys::prelude::*;

/// Deeper than any settings are: a file made to be deep must not use up the stack.
const DEEP: usize = 64;

/// Bytes of names, counted again for each value under them: long ones over many values must not use up the memory.
const ROOM: usize = 64 << 20;

pub struct Value {
    /// The names and places in lists that lead to it.
    pub at: Vec<String>,
    /// Without its quotes.
    pub text: String,
    /// Whether it had them: `5` and `null` are no text. What is empty, `{}` and `[]`, is a value without text here.
    pub quoted: bool,
}

/// `None` when `t` is not JSON to its end: what cannot be followed is not told as empty.
pub fn json(t: &str) -> Option<Vec<Value>> {
    let mut p = Parser::new(t.trim_start_matches('\u{feff}'), false);
    p.value()?;
    p.peek().is_none().then_some(())?;
    p.done()
}

pub fn toml(t: &str) -> Option<Vec<Value>> {
    let mut p = Parser::new(t, true);
    let mut tables = 0;
    while let Some(c) = p.peek() {
        if c != b'[' {
            p.member(0)?;
            continue;
        }
        p.at.clear();
        p.i += 1;
        let list = p.peek()? == b'[';
        p.i += usize::from(list);
        p.names()?;
        for _ in 0..=usize::from(list) {
            p.eat(b']')?;
        }
        if list {
            tables += 1;
            p.at.push(tables.to_string());
        }
    }
    p.done()
}

struct Parser<'t> {
    t: &'t str,
    i: usize,
    toml: bool,
    at: Vec<String>,
    out: Vec<Value>,
    /// Each name with the number of its object; in TOML, where a table is written in parts, with all that leads to it.
    names: Vec<(usize, String)>,
    objects: usize,
    room: usize,
    /// A comment that not every reader ends in the same place, which is not the end of the file.
    lost: bool,
}

impl<'t> Parser<'t> {
    fn new(t: &'t str, toml: bool) -> Self {
        Self { t, i: 0, toml, at: Vec::new(), out: Vec::new(), names: Vec::new(), objects: 0, room: ROOM, lost: false }
    }

    /// Not with a name twice in one place: readers differ in which of the two they take.
    fn done(mut self) -> Option<Vec<Value>> {
        self.names.sort_unstable();
        (!self.lost && self.names.windows(2).all(|w| w[0] != w[1])).then_some(self.out)
    }

    /// The names that lead here.
    fn here(&mut self) -> Option<Vec<String>> {
        self.room = self.room.checked_sub(self.at.iter().map(|a| a.len() + size_of::<String>()).sum())?;
        Some(self.at.clone())
    }

    /// The next byte that is neither blank nor in a comment.
    fn peek(&mut self) -> Option<u8> {
        loop {
            let rest = &self.t[self.i..];
            let c = *rest.as_bytes().first()?;
            if c.is_ascii_whitespace() {
                self.i += 1;
            } else if self.toml && c == b'#' || !self.toml && rest.starts_with("//") {
                let line = &rest[..rest.find('\n').unwrap_or(rest.len())];
                // Where some readers end the line and others do not.
                let ends = |c| matches!(c, '\r' | '\u{2028}' | '\u{2029}');
                self.lost |= line.strip_suffix('\r').unwrap_or(line).contains(ends);
                self.i += line.len();
            } else if !self.toml && rest.starts_with("/*") {
                let end = rest[2..].find("*/");
                self.lost |= end.is_none();
                self.i += end? + 4;
            } else {
                return Some(c);
            }
        }
    }

    fn eat(&mut self, c: u8) -> Option<()> {
        (self.peek()? == c).then(|| self.i += 1)
    }

    fn value(&mut self) -> Option<()> {
        if self.at.len() > DEEP {
            return None;
        }
        let (before, names) = (self.out.len(), self.names.len());
        match self.peek()? {
            b'{' => {
                self.i += 1;
                self.objects += usize::from(!self.toml);
                let this = self.objects;
                loop {
                    match self.peek()? {
                        b'}' => break self.i += 1,
                        b',' => self.i += 1,
                        _ => self.member(this)?,
                    }
                }
            }
            b'[' => {
                self.i += 1;
                let mut n = 0;
                loop {
                    match self.peek()? {
                        b']' => break self.i += 1,
                        b',' => self.i += 1,
                        _ => {
                            self.at.push(n.to_string());
                            self.value()?;
                            self.at.pop();
                            n += 1;
                        }
                    }
                }
            }
            b'"' | b'\'' => {
                let (at, text) = (self.here()?, self.string()?);
                self.out.push(Value { at, text, quoted: true });
            }
            _ => {
                let (at, text) = (self.here()?, self.word(true)?);
                self.out.push(Value { at, text, quoted: false });
            }
        }
        if self.out.len() == before && self.names.len() == names {
            let at = self.here()?;
            self.out.push(Value { at, text: String::new(), quoted: false });
        }
        Some(())
    }

    /// A name of the object `of` and its value.
    fn member(&mut self, of: usize) -> Option<()> {
        let above = self.at.len();
        self.names()?;
        let name = if self.toml { self.here()?.join("\0") } else { self.at[above].clone() };
        self.names.push((of, name));
        self.eat(if self.toml { b'=' } else { b':' })?;
        self.value()?;
        self.at.truncate(above);
        Some(())
    }

    /// A name, which in TOML can be several with dots between them, and without quotes.
    fn names(&mut self) -> Option<()> {
        loop {
            let name = match self.peek()? {
                b'"' | b'\'' => self.string()?,
                _ if self.toml => self.word(false)?,
                _ => return None,
            };
            // Not to be taken for a place in a list.
            let number = !name.is_empty() && name.bytes().all(|b| b.is_ascii_digit());
            self.at.push(if number { format!("\"{name}\"") } else { name });
            if !self.toml || self.peek()? != b'.' {
                return Some(());
            }
            self.i += 1;
        }
    }

    /// A number, a date or `true`, which can have dots; or a name of TOML, where a dot ends it.
    fn word(&mut self, dots: bool) -> Option<String> {
        let rest = &self.t[self.i..];
        let fits = |c: char| c.is_ascii_alphanumeric() || "+-_:".contains(c) || dots && c == '.';
        let n = rest.find(|c| !fits(c)).unwrap_or(rest.len());
        self.i += n;
        (n > 0).then(|| rest[..n].into())
    }

    fn string(&mut self) -> Option<String> {
        let rest = &self.t[self.i..];
        let quote = &rest[..1];
        if quote == "'" && !self.toml {
            return None;
        }
        let long = quote.repeat(3);
        let end = if self.toml && rest.starts_with(&long) { long } else { quote.into() };
        let (mut out, mut i) = (String::new(), end.len());
        if end.len() == 3 {
            // A line that ends there is not of the text.
            i += ["\r\n", "\n"].iter().find(|n| rest[i..].starts_with(**n)).map_or(0, |n| n.len());
        }
        while !rest[i..].starts_with(&end) {
            let odd = |c: u8| matches!(c, b'"' | b'\'' | b'\\' | b'\n' | b'\r');
            let plain = rest[i..].bytes().position(odd).unwrap_or(rest.len() - i);
            if plain > 0 {
                out += &rest[i..i + plain];
                i += plain;
                continue;
            }
            let c = rest[i..].chars().next()?;
            i += c.len_utf8();
            // A string that is on one line ends with it for some readers.
            if matches!(c, '\n' | '\r') && end.len() == 1 {
                return None;
            }
            if c != '\\' || quote == "'" {
                out.push(c);
                continue;
            }
            let c = rest[i..].chars().next()?;
            i += c.len_utf8();
            match c {
                'n' => out.push('\n'),
                't' => out.push('\t'),
                'r' => out.push('\r'),
                'b' => out.push('\u{8}'),
                'f' => out.push('\u{c}'),
                '"' | '\\' => out.push(c),
                '/' if !self.toml => out.push(c),
                'e' if self.toml => out.push('\u{1b}'),
                'x' | 'U' if self.toml => {
                    let n = if c == 'x' { 2 } else { 8 };
                    out.push(char::from_u32(u32::from_str_radix(rest.get(i..i + n)?, 16).ok()?)?);
                    i += n;
                }
                // The end of a line, and the blanks that the next one starts with.
                _ if self.toml && end.len() == 3 && c.is_whitespace() => {
                    let blank = &rest[i - c.len_utf8()..];
                    let after = blank.trim_start();
                    let skipped = &blank[..blank.len() - after.len()];
                    skipped.contains('\n').then_some(())?;
                    i += skipped.len() - c.len_utf8();
                }
                'u' => {
                    let mut n = u32::from_str_radix(rest.get(i..i + 4)?, 16).ok()?;
                    i += 4;
                    if let (0xd800..0xdc00, Some(low)) = (n, rest[i..].strip_prefix("\\u")) {
                        let low = u32::from_str_radix(low.get(..4)?, 16).ok()?;
                        n = 0x1_0000 + ((n - 0xd800) << 10) + low.checked_sub(0xdc00)?;
                        i += 6;
                    }
                    out.push(char::from_u32(n).unwrap_or('\u{fffd}'));
                }
                // Another reader could take it for something else.
                _ => return None,
            }
        }
        i += end.len();
        // Two quotes more can be the last of the text.
        for _ in 0..if end.len() == 3 { 2 } else { 0 } {
            if rest[i..].starts_with(quote) {
                out += quote;
                i += 1;
            }
        }
        self.i += i;
        Some(out)
    }
}

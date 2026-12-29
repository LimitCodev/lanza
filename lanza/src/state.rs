//! What the launcher shows (mode, query, matching items, selection) and what each key does to it.

use crate::theme::ROWS;
use lsinstalled::{item::Item, rank};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Apps,
    Cmds,
    Wins,
    Dmenu,
}

impl Mode {
    /// The modes the tab keys walk through; dmenu stands alone.
    pub const TABS: [Mode; 3] = [Mode::Apps, Mode::Cmds, Mode::Wins];
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Key {
    Char(char),
    Back,
    DelWord,
    Clear,
    Up,
    Down,
    PageUp,
    PageDown,
    Home,
    End,
    NextMode,
    PrevMode,
    /// ctrl: in a terminal; shift: the query as typed.
    Enter {
        ctrl: bool,
        shift: bool,
    },
    /// The primary selection, what is selected in some window, or else the clipboard. The screen answers later, with the text.
    Paste {
        primary: bool,
    },
    Quit,
}

#[derive(Debug, PartialEq)]
pub enum Out {
    Same,
    Redraw,
    Quit,
    Pick { idx: usize, term: bool },
    Raw(String),
    Switch(Mode),
}

pub struct State {
    pub mode: Mode,
    pub query: String,
    pub prompt: Option<String>,
    /// The query is a password: shown as dots, and what Enter gives whatever it is. The binary sets it.
    pub secret: bool,
    /// One list per mode, filled when the mode is first shown.
    pub lists: [Option<Vec<Item>>; 4],
    pub shown: Vec<u32>,
    /// The matches of `hits_for`'s query in its mode, by index: typing more can only drop some, so the next key
    /// searches these instead of the whole list.
    hits: Vec<(u8, u32)>,
    hits_for: Option<(Mode, String)>,
    pub sel: usize,
    pub top: usize,
    pub toks: Vec<String>,
    /// Rows the window shows; paging and scrolling move by it.
    pub rows: usize,
    /// Why the last pick did not start, in place of the list until the next key.
    pub error: Option<String>,
    /// The words to show; English until the binary sets the locale's, so frame tests never depend on it.
    pub msg: &'static crate::msg::Msg,
}

impl State {
    pub fn new(mode: Mode, items: Vec<Item>, prompt: Option<String>) -> Self {
        let mut s = State {
            mode,
            query: String::new(),
            prompt,
            secret: false,
            lists: Default::default(),
            shown: Vec::new(),
            hits: Vec::new(),
            hits_for: None,
            sel: 0,
            top: 0,
            toks: Vec::new(),
            rows: ROWS,
            error: None,
            msg: &crate::msg::EN,
        };
        s.lists[mode as usize] = Some(items);
        s.refilter();
        s
    }

    pub fn list(&self) -> &[Item] {
        self.lists[self.mode as usize].as_deref().unwrap_or_default()
    }

    pub fn set_mode(&mut self, m: Mode) {
        self.mode = m;
        self.refilter();
    }

    fn refilter(&mut self) {
        self.toks = rank::tokens(&self.query);
        let narrower =
            self.hits_for.as_ref().is_some_and(|(m, q)| *m == self.mode && self.query.starts_with(q.as_str()));
        let items = self.lists[self.mode as usize].as_deref().unwrap_or_default();
        self.hits = if narrower {
            rank::hits(items, &self.toks, self.hits.iter().map(|&(_, i)| i))
        } else {
            rank::hits(items, &self.toks, 0..items.len() as u32)
        };
        self.hits_for = Some((self.mode, self.query.clone()));
        self.shown = rank::order(items, &self.hits, &self.toks);
        (self.sel, self.top) = (0, 0);
    }

    fn select(&mut self, i: usize) -> Out {
        self.sel = i;
        self.top = self.top.min(i).max((i + 1).saturating_sub(self.rows));
        Out::Redraw
    }

    /// Moves by `d` rows; single steps wrap around the ends, pages stop there.
    fn step(&mut self, d: isize) -> Out {
        let n = self.shown.len() as isize;
        if n == 0 {
            return Out::Same;
        }
        let to = self.sel as isize + d;
        let to = if d.abs() == 1 { to.rem_euclid(n) } else { to.clamp(0, n - 1) };
        self.select(to as usize)
    }

    fn edited(&mut self) -> Out {
        self.refilter();
        Out::Redraw
    }

    fn tab(&self, d: isize) -> Out {
        if self.mode == Mode::Dmenu {
            return Out::Same;
        }
        let i = Mode::TABS.iter().position(|&m| m == self.mode).unwrap_or(0) as isize;
        Out::Switch(Mode::TABS[(i + d).rem_euclid(3) as usize])
    }

    pub fn key(&mut self, k: Key) -> Out {
        // The list comes back, and the key does what it says.
        let hidden = self.error.take().is_some();
        match self.press(k) {
            Out::Same if hidden => Out::Redraw,
            out => out,
        }
    }

    /// Types the first line of `text`, but for its control characters.
    pub fn paste(&mut self, text: &str) -> Out {
        self.error = None;
        let line = text.lines().next().unwrap_or_default();
        self.query.extend(line.chars().filter(|c| *c == '\t' || !c.is_control()));
        self.edited()
    }

    fn press(&mut self, k: Key) -> Out {
        let raw_ok = matches!(self.mode, Mode::Cmds | Mode::Dmenu) && !self.query.trim().is_empty();
        match k {
            Key::Char(c) => {
                self.query.push(c);
                self.edited()
            }
            Key::Back => match self.query.pop() {
                Some(_) => self.edited(),
                None => Out::Same,
            },
            Key::DelWord => {
                let t = self.query.trim_end();
                let cut = t.rfind(char::is_whitespace).map_or(0, |i| i + 1);
                self.query.truncate(cut);
                self.edited()
            }
            Key::Clear => {
                self.query.clear();
                self.edited()
            }
            Key::Up => self.step(-1),
            Key::Down => self.step(1),
            Key::PageUp => self.step(-(self.rows as isize)),
            Key::PageDown => self.step(self.rows as isize),
            Key::Home => self.step(-(self.sel as isize)),
            Key::End => self.step(self.shown.len() as isize),
            Key::NextMode => self.tab(1),
            Key::PrevMode => self.tab(-1),
            Key::Enter { .. } if self.secret => Out::Raw(self.query.clone()),
            Key::Enter { shift: true, .. } if raw_ok => Out::Raw(self.query.clone()),
            Key::Enter { ctrl, .. } => match self.shown.get(self.sel) {
                Some(&i) => Out::Pick { idx: i as usize, term: ctrl },
                None if raw_ok => Out::Raw(self.query.clone()),
                None => Out::Same,
            },
            Key::Paste { .. } => Out::Same,
            Key::Quit => Out::Quit,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lsinstalled::item::Action;

    fn st(mode: Mode, n: usize) -> State {
        let items =
            (0..n).map(|i| Item::new(format!("item{i:02}"), String::new(), "", String::new(), Action::Line)).collect();
        State::new(mode, items, None)
    }

    #[test]
    fn typing_filters_and_resets_selection() {
        let mut s = st(Mode::Dmenu, 20);
        s.key(Key::Down);
        for c in "item1".chars() {
            s.key(Key::Char(c));
        }
        assert_eq!((s.shown.len(), s.sel), (10, 0));
        s.key(Key::DelWord);
        assert_eq!((s.query.as_str(), s.shown.len()), ("", 20));
    }

    #[test]
    fn of_what_is_pasted_the_first_line_is_typed() {
        let mut s = st(Mode::Dmenu, 20);
        s.key(Key::Char('i'));
        assert_eq!(s.paste("te\u{1b}m1\t\r\nitem2\n"), Out::Redraw);
        assert_eq!((s.query.as_str(), s.shown.len()), ("item1\t", 10));
        s.paste("");
        assert_eq!(s.query, "item1\t");
    }

    #[test]
    fn an_error_goes_with_the_next_key() {
        let mut s = st(Mode::Cmds, 3);
        for (k, out) in [(Key::Back, Out::Redraw), (Key::Down, Out::Redraw), (Key::Quit, Out::Quit)] {
            s.error = Some("no".into());
            assert_eq!((s.key(k), s.error.take()), (out, None), "{k:?}");
        }
        assert_eq!((s.key(Key::Back), s.sel), (Out::Same, 1));
    }

    #[test]
    fn steps_wrap_pages_stop_and_scroll_follows() {
        let mut s = st(Mode::Dmenu, 20);
        s.key(Key::Up);
        assert_eq!((s.sel, s.top), (19, 19 + 1 - ROWS));
        s.key(Key::Down);
        assert_eq!((s.sel, s.top), (0, 0));
        s.key(Key::PageUp);
        assert_eq!(s.sel, 0);
        s.key(Key::End);
        assert_eq!(s.sel, 19);
    }

    #[test]
    fn pages_and_scroll_follow_visible_rows() {
        let mut s = st(Mode::Dmenu, 20);
        s.rows = 3;
        s.key(Key::PageDown);
        assert_eq!((s.sel, s.top), (3, 1));
        s.key(Key::Up);
        s.key(Key::Up);
        s.key(Key::Up);
        s.key(Key::Up);
        assert_eq!((s.sel, s.top), (19, 17));
    }

    #[test]
    fn enter_picks_or_runs_what_was_typed() {
        let mut s = st(Mode::Cmds, 3);
        assert_eq!(s.key(Key::Enter { ctrl: true, shift: false }), Out::Pick { idx: 0, term: true });
        for c in "zz top".chars() {
            s.key(Key::Char(c));
        }
        assert_eq!(s.key(Key::Enter { ctrl: false, shift: false }), Out::Raw("zz top".into()));
        let mut a = st(Mode::Apps, 0);
        a.key(Key::Char('x'));
        assert_eq!(a.key(Key::Enter { ctrl: false, shift: false }), Out::Same);
        assert_eq!(a.key(Key::PrevMode), Out::Switch(Mode::Wins));
    }
}

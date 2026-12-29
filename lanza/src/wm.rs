//! The windows mode: the open windows from the window manager's `_NET_CLIENT_LIST`, raised with `_NET_ACTIVE_WINDOW`.

use lsinstalled::item::{Action, Item};
use std::error::Error;
use x11rb::{connection::Connection, protocol::xproto::*, rust_connection::RustConnection};

x11rb::atom_manager! {
    pub Atoms: AtomsCookie { _NET_CLIENT_LIST, _NET_ACTIVE_WINDOW, _NET_WM_NAME, UTF8_STRING, }
}

/// Every managed window, newest first: its title, and its class dimmed after it.
pub fn list(c: &RustConnection, root: Window) -> Result<Vec<Item>, Box<dyn Error>> {
    let a = Atoms::new(c)?.reply()?;
    let wins: Vec<u32> = c
        .get_property(false, root, a._NET_CLIENT_LIST, AtomEnum::WINDOW, 0, 4096)?
        .reply()?
        .value32()
        .into_iter()
        .flatten()
        .collect();
    // All requests first, then the replies: one round trip for every window.
    let mut asks = Vec::with_capacity(wins.len());
    for &w in wins.iter().rev() {
        asks.push((
            w,
            c.get_property(false, w, a._NET_WM_NAME, a.UTF8_STRING, 0, 256)?,
            c.get_property(false, w, AtomEnum::WM_NAME, AtomEnum::ANY, 0, 256)?,
            c.get_property(false, w, AtomEnum::WM_CLASS, AtomEnum::STRING, 0, 256)?,
        ));
    }
    let mut out = Vec::with_capacity(asks.len());
    for (w, name, old, class) in asks {
        let text = |v: Vec<u8>| String::from_utf8_lossy(&v).into_owned();
        let class = class.reply().map(|r| text(r.value)).unwrap_or_default();
        // WM_CLASS is "instance\0Class\0": the class reads better.
        let class = class.split('\0').nth(1).unwrap_or_default().to_owned();
        let title = name.reply().map(|r| text(r.value)).unwrap_or_default();
        let title = if title.is_empty() { old.reply().map(|r| old_title(&r.value)).unwrap_or_default() } else { title };
        let title = if title.is_empty() { class.clone() } else { title };
        out.push(Item::new(title, class, "", String::new(), Action::Win(w)));
    }
    Ok(out)
}

/// The title in a `WM_NAME`, which older programs set alone: Latin-1 by the book, UTF-8 in many. None when it changes to another
/// character set midway (`COMPOUND_TEXT`), which begins with an escape.
fn old_title(b: &[u8]) -> String {
    let b = b.split(|b| *b == 0).next().unwrap_or_default();
    match std::str::from_utf8(b) {
        _ if b.contains(&0x1b) => String::new(),
        Ok(s) => s.to_owned(),
        Err(_) => b.iter().map(|b| char::from(*b)).collect(),
    }
}

/// Asks the window manager to show and focus `w`. Source 2 (a pager): i3 then switches workspace instead of only
/// marking the window urgent.
pub fn activate(c: &RustConnection, root: Window, w: Window) -> Result<(), Box<dyn Error>> {
    let a = Atoms::new(c)?.reply()?;
    let ev = ClientMessageEvent::new(32, w, a._NET_ACTIVE_WINDOW, [2, x11rb::CURRENT_TIME, 0, 0, 0]);
    c.send_event(false, root, EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY, ev)?;
    c.flush()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn older_titles() {
        let titles: [&[u8]; 5] = [b"xterm\0", b"caf\xe9", "café".as_bytes(), b"\x1b$(B8l", b""];
        assert_eq!(titles.map(super::old_title), ["xterm", "café", "café", "", ""]);
    }
}

//! The windows mode on Wayland: the windows that the compositor tells of with `wlr-foreign-toplevel-management`, which Sway,
//! Hyprland, labwc and others have. GNOME and KDE do not.

use super::Way;
use crate::screen::Res;
use lsinstalled::item::{Action, Item};

const MANAGER: &str = "zwlr_foreign_toplevel_manager_v1";

pub fn list(w: &mut Way) -> Res<Vec<Item>> {
    let Some(manager) = w.bind(MANAGER, 1) else { return Err(crate::msg::get().no_windows.into()) };
    // All windows are told at once, before the answer to this.
    let done = w.wire.sync();
    w.wire.flush()?;
    // The id of each, its title and its app.
    let mut all: Vec<(u32, String, String)> = Vec::new();
    let mut objs = vec![done, manager];
    loop {
        let e = w.wire.until(&objs)?;
        let of = all.iter_mut().find(|a| a.0 == e.obj);
        match (of, e.op) {
            _ if e.obj == done => break,
            (None, 0) => {
                all.push((e.u(0), String::new(), String::new()));
                objs.push(e.u(0));
            }
            (Some(a), 0) => a.1 = e.text(0),
            (Some(a), 1) => a.2 = e.text(0),
            _ => {}
        }
    }
    let item = |(id, title, app): (u32, String, String)| {
        let title = if title.is_empty() { app.clone() } else { title };
        Item::new(title, app, "", String::new(), Action::Win(id))
    };
    Ok(all.into_iter().rev().map(item).collect())
}

pub fn activate(w: &mut Way, window: u32) -> Res<()> {
    // lanza goes first: a compositor may give no window the keyboard while this one has it.
    w.wire.req(w.surface, 1, &[0, 0, 0]);
    w.wire.req(w.surface, 6, &[]);
    w.wire.req(window, 4, &[w.seat]);
    // lanza ends after this: what is not read yet by then would be lost with the connection.
    let done = w.wire.sync();
    w.wire.flush()?;
    w.wire.until(&[done]).map(drop)
}

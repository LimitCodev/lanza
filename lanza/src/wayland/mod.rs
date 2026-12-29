//! `Screen` on Wayland, without libwayland: a surface above all the others with `wlr-layer-shell`, or a window like any other
//! where the compositor has none of that (GNOME). The frame is painted here and given in shared memory.

pub mod frames;
pub mod input;
mod place;
mod show;
pub mod windows;
pub mod wire;

use crate::{
    canvas::Canvas,
    draw::Damage,
    screen::{In, Res},
};
use frames::Frames;
use input::{Keyboard, Pointer};
pub use place::{alone, connect};
use std::os::unix::net::UnixStream;
use wire::{Args, DISPLAY, Event, Wire};

/// How the compositor holds the surface.
enum Role {
    Layer(u32),
    /// The surface of a window, the window, and whom to answer that lanza is alive.
    Window(u32, u32, u32),
}

/// The ids of what this end of the connection has; 0 for what the compositor lacks: no event comes from it.
pub struct Way {
    wire: Wire,
    registry: u32,
    /// The number, the interface and the version of all that the compositor offers.
    globals: Vec<(u32, String, u32)>,
    surface: u32,
    role: Role,
    shm: u32,
    seat: u32,
    keyboard: u32,
    pointer: u32,
    cursor: u32,
    fraction: u32,
    viewport: u32,
    kb: Keyboard,
    ptr: Pointer,
    /// The first monitor: its id, its pixels and its scale. What the compositor says of the surface itself goes first.
    output: (u32, u32, u32, u32),
    /// The room there is, in the compositor's units, and the pixels in each of them.
    room: (u32, u32),
    scale: f32,
    /// The size of the frame in those units; none before `layout`.
    size: Option<(u32, u32)>,
    configured: bool,
    /// The first frame is asked for.
    expose: bool,
    /// The scale of the text, over the monitor's: `LANZA_SCALE`.
    wanted: Option<String>,
    cv: Option<(Canvas, Frames)>,
    damage: Damage,
}

impl Way {
    /// Asks for the surface; its size is known in `layout`.
    pub fn new(s: UnixStream, wanted: Option<String>) -> Res<Way> {
        let mut wire = Wire::new(s);
        let registry = wire.id();
        wire.req(DISPLAY, 1, &[registry]);
        let done = wire.sync();
        wire.flush()?;
        let mut globals = Vec::new();
        loop {
            let e = wire.until(&[registry, done])?;
            if e.obj == done {
                break;
            }
            if e.op == 0 {
                let name = e.text(1);
                globals.push((e.u(0), name.clone(), e.u(2 + name.len() / 4 + 1)));
            }
        }
        let mut w = Way {
            wire,
            registry,
            globals,
            surface: 0,
            role: Role::Layer(0),
            shm: 0,
            seat: 0,
            keyboard: 0,
            pointer: 0,
            cursor: 0,
            fraction: 0,
            viewport: 0,
            kb: Keyboard::default(),
            ptr: Pointer::default(),
            output: (0, 0, 0, 0),
            room: (0, 0),
            scale: 0.0,
            size: None,
            configured: false,
            expose: true,
            wanted,
            cv: None,
            damage: Damage::default(),
        };
        w.open()?;
        Ok(w)
    }

    /// Takes one of what the compositor offers, in version `most` or the one it has; its id.
    fn bind(&mut self, name: &str, most: u32) -> Option<u32> {
        let (number, _, version) = self.globals.iter().find(|g| g.1 == name)?;
        let id = self.wire.id();
        let a = Args::default().u(*number).text(name).u(most.min(*version)).u(id);
        self.wire.args(self.registry, 0, &a);
        Some(id)
    }

    fn need(&mut self, name: &str, most: u32) -> Res<u32> {
        self.bind(name, most).ok_or_else(|| format!("Wayland: the compositor has no {name}").into())
    }

    fn open(&mut self) -> Res<()> {
        // 6: it says the scale of a surface before it is shown.
        let compositor = self.need("wl_compositor", 6)?;
        self.shm = self.need("wl_shm", 1)?;
        self.seat = self.need("wl_seat", 4)?;
        self.output.0 = self.bind("wl_output", 2).unwrap_or(0);
        self.surface = self.wire.id();
        self.wire.req(compositor, 0, &[self.surface]);
        // A part of a pixel for each unit: the frame is painted in pixels, and the viewport says how many units it takes.
        if let Some(v) = self.bind("wp_viewporter", 1) {
            self.viewport = self.wire.id();
            self.wire.req(v, 1, &[self.viewport, self.surface]);
            if let Some(f) = self.bind("wp_fractional_scale_manager_v1", 1) {
                self.fraction = self.wire.id();
                self.wire.req(f, 1, &[self.fraction, self.surface]);
            }
        }
        if let Some(shell) = self.bind("zwlr_layer_shell_v1", 1) {
            let layer = self.wire.id();
            // No monitor asked for: the compositor takes the one in use. 3: over everything.
            self.wire.args(shell, 0, &Args::default().u(layer).u(self.surface).u(0).u(3).text("lanza"));
            // Tied to the four sides, over bars too: the answer is the size of the monitor.
            self.wire.req(layer, 1, &[15]);
            self.wire.req(layer, 2, &[u32::MAX]);
            // The keyboard is this surface's while it is there.
            self.wire.req(layer, 4, &[1]);
            self.role = Role::Layer(layer);
        } else {
            let base = self.need("xdg_wm_base", 1)?;
            let (xdg, window) = (self.wire.id(), self.wire.id());
            self.wire.req(base, 2, &[xdg, self.surface]);
            self.wire.req(xdg, 1, &[window]);
            self.wire.args(window, 2, &Args::default().text("lanza"));
            self.wire.args(window, 3, &Args::default().text("lanza"));
            self.role = Role::Window(xdg, window, base);
        }
        self.wire.req(self.surface, 6, &[]);
        self.wire.flush()
    }

    fn event(&mut self, e: &Event) -> Res<In> {
        eprintln!("E {} op {} [{} {} {} {}] kb {} seat {}", e.obj, e.op, e.u(0), e.u(1), e.u(2), e.u(3), self.keyboard, self.seat);
        let (Role::Layer(shell) | Role::Window(shell, ..)) = self.role;
        match (e.obj, e.op) {
            (o, 0) if o == shell => {
                let ack = if let Role::Layer(_) = self.role {
                    if !self.configured {
                        self.room = (e.u(1), e.u(2));
                    }
                    6
                } else {
                    4
                };
                self.wire.req(shell, ack, &[e.u(0)]);
                // The first is answered with the first frame.
                if self.configured {
                    self.wire.req(self.surface, 6, &[]);
                }
                self.configured = true;
            }
            (o, 1) if o == shell => return Ok(In::Gone),
            // shortcut: a scale that changes once the frame is painted is left to the compositor, which stretches it.
            (o, 0) if o == self.fraction && self.size.is_none() => self.scale = e.u(0) as f32 / 120.0,
            (o, 2) if o == self.surface && self.fraction == 0 && self.size.is_none() => self.scale = e.u(0) as f32,
            // The mode in use.
            (o, 1) if o == self.output.0 && e.u(0) & 1 != 0 => (self.output.1, self.output.2) = (e.u(1), e.u(2)),
            (o, 3) if o == self.output.0 => self.output.3 = e.u(0),
            (o, 0) if o == self.seat => self.devices(e.u(0)),
            (o, 0) if o == self.keyboard => {
                let f = self.wire.file()?;
                // 1: a text of xkb. The other format has no keymap.
                if e.u(0) == 1 {
                    self.kb.keymap(f, e.u(1));
                }
            }
            (o, _) if o == self.keyboard => return self.kb.event(e),
            (o, op) if o == self.pointer => {
                // On entering, whose pointer it is has to say how it looks. 1: the usual arrow.
                if op == 0 && self.cursor != 0 {
                    self.wire.req(self.cursor, 1, &[e.u(0), 1]);
                }
                return Ok(self.ptr.event(e, self.scale));
            }
            (o, _) if self.cv.as_mut().is_some_and(|c| c.1.released(o)) => {}
            (o, op) => match self.role {
                Role::Window(_, window, _) if (o, op) == (window, 1) => return Ok(In::Gone),
                Role::Window(_, _, base) if (o, op) == (base, 0) => self.wire.req(base, 3, &[e.u(0)]),
                _ => {}
            },
        }
        Ok(In::Nothing)
    }

    /// The seat has these: 1, a pointer; 2, a keyboard. One that was unplugged is asked for again when it is back.
    fn devices(&mut self, has: u32) {
        if has & 2 == 0 {
            self.keyboard = 0;
            self.kb = Keyboard::default();
        } else if self.keyboard == 0 {
            self.keyboard = self.wire.id();
            self.wire.req(self.seat, 1, &[self.keyboard]);
        }
        if has & 1 == 0 {
            (self.pointer, self.cursor) = (0, 0);
        } else if self.pointer == 0 {
            self.pointer = self.wire.id();
            self.wire.req(self.seat, 0, &[self.pointer]);
            if let Some(shapes) = self.bind("wp_cursor_shape_manager_v1", 1) {
                self.cursor = self.wire.id();
                self.wire.req(shapes, 1, &[self.cursor, self.pointer]);
            }
        }
    }
}

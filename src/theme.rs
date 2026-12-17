//! The look: colors, sizes, font and terminal, as constants. Change a value here and build again (about 2 s).

/// The font file, read directly: no fontconfig lookup at start.
pub const FONT: &str = "/usr/share/fonts/TTF/JetBrainsMonoNerdFont-Regular.ttf";
/// Em sizes in pixels: 11 pt and 9 pt at 96 dpi, as rofi draws them.
pub const TEXT_PX: f32 = 14.67;
pub const SMALL_PX: f32 = 12.0;

/// Program that runs `Terminal=true` apps: it is given `-e` and the command.
pub const TERMINAL: &str = "i3-sensible-terminal";

/// Sizes in pixels at 96 dpi; `layout` scales them by `Xft.dpi` and fits them to the monitor.
pub const WIDTH: u32 = 640;
pub const ROWS: usize = 8;
pub const ROW_H: u32 = 30;
pub const ROW_GAP: u32 = 3;
pub const PAD: u32 = 12;
pub const BORDER: u32 = 2;
pub const INPUT_H: u32 = 36;
pub const TABS_H: u32 = 28;
pub const GAP: u32 = 10;
pub const RADIUS: f32 = 6.0;

// Neon Azul: the palette of herdr, LazyVim and ZapFast. 0xRRGGBB.
pub const BG: u32 = 0x0A0E1A;
pub const PANEL: u32 = 0x141C30;
pub const ACTIVE: u32 = 0x16294D;
pub const LINE: u32 = 0x2A3757;
pub const TEXT: u32 = 0xD6E2FF;
pub const DIM: u32 = 0x8FA3C8;
pub const NEON: u32 = 0x00E5FF;
pub const ON_NEON: u32 = 0x060A14;

pub const fn height(rows: u32) -> u32 {
    let list = if rows == 0 { ROW_H } else { rows * (ROW_H + ROW_GAP) - ROW_GAP };
    2 * BORDER + 2 * PAD + INPUT_H + GAP + list + GAP + TABS_H
}

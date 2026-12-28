//! What every key of a keymap types by `keytext`, in the form of tests/keymaps.c, for tests/keymaps.sh.
use lanza::{keys, keytext};
fn main() {
    for f in std::env::args().skip(1) {
        let text = std::fs::read_to_string(&f).unwrap();
        let groups = text.matches("\tname[").count().max(1) as u32;
        for g in 0..groups {
            for m in [0u32, 1, 2, 3, 0x80, 0x81, 0x82, 0x10, 0x11, 0x90] {
                print!("{f} {g} {m:x}");
                for c in 9..256 {
                    print!(" {:x}", keys::char_of(keytext::sym(&text, c, m, g)).map_or(0, u32::from));
                }
                println!();
            }
        }
    }
}

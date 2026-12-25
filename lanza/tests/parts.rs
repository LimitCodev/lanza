//! Painting only what changed must give the very same pixels as painting the whole frame, after any keys.

mod common;
use lanza::{canvas::Canvas, draw::Damage, state::Key, view};

const KEYS: [Key; 12] = [
    Key::Char('a'),
    Key::Char('n'),
    Key::Char('r'),
    Key::Char('o'),
    Key::Char('x'),
    Key::Back,
    Key::Up,
    Key::Down,
    Key::PageDown,
    Key::PageUp,
    Key::Home,
    Key::End,
];

#[test]
fn parts_equal_full_frame() {
    let mut f = common::fonts();
    let mut seed = 0x2545_f491_u32;
    for scale in [1.0, 1.5] {
        for _ in 0..20 {
            let (mut st, mut d) = (common::state(""), Damage::default());
            let (full, l) = common::frame(scale, &mut st, &mut f);
            let mut cv = Canvas::new(l.w, l.h);
            d.parts(&st, &l, true).into_iter().for_each(|p| view::paint_part(&mut cv, &mut f, &st, &l, p));
            assert!(cv.px == full.px, "the first frame differs");
            for n in 0..25 {
                seed ^= seed << 13;
                seed ^= seed >> 17;
                seed ^= seed << 5;
                let k = KEYS[seed as usize % KEYS.len()];
                st.key(k);
                d.parts(&st, &l, false).into_iter().for_each(|p| view::paint_part(&mut cv, &mut f, &st, &l, p));
                let (full, _) = common::frame(scale, &mut st, &mut f);
                assert!(cv.px == full.px, "differs after key {n} ({k:?}), query {:?}, sel {}", st.query, st.sel);
            }
        }
    }
}

#[test]
fn moving_repaints_two_rows() {
    let mut f = common::fonts();
    let (mut st, mut d) = (common::state(""), Damage::default());
    let (_, l) = common::frame(1.0, &mut st, &mut f);
    d.parts(&st, &l, true);
    st.key(Key::Down);
    assert_eq!(d.parts(&st, &l, false), vec![lanza::draw::Part::Row(0), lanza::draw::Part::Row(1)]);
    assert_eq!(d.parts(&st, &l, false), vec![]);
}

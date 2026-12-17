//! Painting only what changed must give the very same pixels as painting the whole frame, after any keys.

mod comun;
use lanza::{canvas::Canvas, draw::Danio, state::Key, view};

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
fn partes_igual_a_completo() {
    let mut f = comun::fonts();
    let mut seed = 0x2545_f491_u32;
    for escala in [1.0, 1.5] {
        for _ in 0..20 {
            let (mut st, mut d) = (comun::state(""), Danio::default());
            let (full, l) = comun::frame(escala, &mut st, &mut f);
            let mut cv = Canvas::new(l.w, l.h);
            d.partes(&st, &l, true).into_iter().for_each(|p| view::pintar(&mut cv, &mut f, &st, &l, p));
            assert!(cv.px == full.px, "el primer cuadro difiere");
            for n in 0..25 {
                seed ^= seed << 13;
                seed ^= seed >> 17;
                seed ^= seed << 5;
                let k = KEYS[seed as usize % KEYS.len()];
                st.key(k);
                d.partes(&st, &l, false).into_iter().for_each(|p| view::pintar(&mut cv, &mut f, &st, &l, p));
                let (full, _) = comun::frame(escala, &mut st, &mut f);
                assert!(cv.px == full.px, "difiere tras la tecla {n} ({k:?}), consulta {:?}, sel {}", st.query, st.sel);
            }
        }
    }
}

#[test]
fn moving_repaints_two_rows() {
    let mut f = comun::fonts();
    let (mut st, mut d) = (comun::state(""), Danio::default());
    let (_, l) = comun::frame(1.0, &mut st, &mut f);
    d.partes(&st, &l, true);
    st.key(Key::Down);
    assert_eq!(d.partes(&st, &l, false), vec![lanza::draw::Parte::Fila(0), lanza::draw::Parte::Fila(1)]);
    assert_eq!(d.partes(&st, &l, false), vec![]);
}

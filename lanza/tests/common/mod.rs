//! A fixed scene for frame tests: twelve apps, the query "na", the second match selected, drawn with the `DejaVu` Sans
//! Mono kept in `tests/fonts` so every machine draws the same pixels.

use lanza::{
    canvas::Canvas,
    font::Fonts,
    layout::Layout,
    state::{Key, Mode, State},
    view,
};
use lsinstalled::item::{Action, Item};
use std::path::Path;

pub const APPS: [(&str, &str); 12] = [
    ("Firefox", "Navegador web"),
    ("Thunar", "Gestor de archivos"),
    ("Neovim", "Editor de texto"),
    ("Alacritty", "Terminal"),
    ("GIMP", "Editor de imágenes"),
    ("Inkscape", "Gráficos vectoriales"),
    ("Navegador Tor", ""),
    ("Calculadora", ""),
    ("Mapas", "Mapas del mundo"),
    ("Pavucontrol", "Control de volumen"),
    ("Visor de documentos", ""),
    ("Transmission", "Cliente BitTorrent"),
];

pub fn fonts() -> Fonts {
    Fonts::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fonts/DejaVuSansMono.ttf")).unwrap()
}

pub fn state(query: &str) -> State {
    let items =
        APPS.iter().map(|(n, s)| Item::new(n.to_string(), s.to_string(), "", String::new(), Action::Line)).collect();
    let mut st = State::new(Mode::Apps, items, None);
    for c in query.chars() {
        st.key(Key::Char(c));
    }
    st
}

pub fn frame(scale: f32, st: &mut State, f: &mut Fonts) -> (Canvas, Layout) {
    let l = Layout::new(scale, 1920, 1080);
    st.rows = l.rows;
    let mut cv = Canvas::new(l.w, l.h);
    view::paint(&mut cv, f, st, &l);
    (cv, l)
}

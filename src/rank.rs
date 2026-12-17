//! Which items match the query and in what order: every word must appear; the name beats the generic name and keywords.

use crate::{fold::fold, item::Item};
use std::cmp::Reverse;

pub fn tokens(query: &str) -> Vec<String> {
    query.split_whitespace().map(|w| fold(w).into_iter().collect()).collect()
}

fn at_word_start(hay: &str, t: &str) -> bool {
    hay.match_indices(t).any(|(i, _)| hay[..i].chars().next_back().is_none_or(|c| !c.is_alphanumeric()))
}

/// 0 best: the name starts with the word; 1 a word of the name does; 2 the name has it; 3 the generic name; 4 keywords.
/// An item ranks by its worst word, and drops out when one word is nowhere.
pub fn tier(it: &Item, toks: &[String]) -> Option<u8> {
    toks.iter().try_fold(0, |worst, t| {
        let r = if it.fname.starts_with(t.as_str()) {
            0
        } else if at_word_start(&it.fname, t) {
            1
        } else if it.fname.contains(t.as_str()) {
            2
        } else if it.fsub.contains(t.as_str()) {
            3
        } else if it.fkeys.contains(t.as_str()) {
            4
        } else {
            return None;
        };
        Some(worst.max(r))
    })
}

/// Indexes of the matching items, best first; ties by picks, then by the order given (by name).
pub fn filter(items: &[Item], toks: &[String]) -> Vec<u32> {
    let mut hits: Vec<(u8, u32)> =
        (0..items.len() as u32).filter_map(|i| Some((tier(&items[i as usize], toks)?, i))).collect();
    hits.sort_by_key(|&(t, i)| (t, Reverse(items[i as usize].uses)));
    hits.into_iter().map(|(_, i)| i).collect()
}

/// Which chars of the name the query matched, to draw them lit.
pub fn marks(fname: &str, toks: &[String]) -> Vec<bool> {
    let mut m = vec![false; fname.chars().count()];
    for t in toks {
        if let Some(b) = fname.find(t.as_str()) {
            let start = fname[..b].chars().count();
            m[start..start + t.chars().count()].fill(true);
        }
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::item::Action;

    fn items() -> Vec<Item> {
        let mk = |n: &str, s: &str, k: &str| Item::new(n.into(), s.into(), k, String::new(), Action::Line);
        vec![
            mk("Configuración de red", "Network", ""),
            mk("LibreOffice Calc", "Hoja de cálculo", "excel"),
            mk("Navegador Brave", "Navegador web", "internet"),
            mk("Red Eclipse", "Juego", ""),
            mk("Xterm", "Terminal", "consola"),
        ]
    }

    #[test]
    fn accents_case_and_tiers() {
        let v = items();
        let names = |q: &str| filter(&v, &tokens(q)).iter().map(|&i| v[i as usize].name.as_str()).collect::<Vec<_>>();
        assert_eq!(names("RED"), ["Red Eclipse", "Configuración de red"]);
        assert_eq!(names("configuracion"), ["Configuración de red"]);
        assert_eq!(names("calculo"), ["LibreOffice Calc"]);
        assert_eq!(names("consola"), ["Xterm"]);
        assert_eq!(names("lib calc"), ["LibreOffice Calc"]);
        assert_eq!(names("lib brave"), Vec::<&str>::new());
        assert_eq!(names("").len(), 5);
    }

    #[test]
    fn picks_break_ties() {
        let mut v = items();
        v[2].uses = 5;
        assert_eq!(filter(&v, &tokens("a"))[0], 2);
    }

    #[test]
    fn marks_are_char_positions() {
        let v = items();
        let m = marks(&v[0].fname, &tokens("cion red"));
        let lit: String = v[0].name.chars().zip(m).filter(|p| p.1).map(|p| p.0).collect();
        assert_eq!(lit, "ciónred");
    }
}

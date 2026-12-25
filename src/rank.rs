//! Which items match the query and in what order: every word must appear; the name beats the generic name and keywords.

use crate::sys::cmp::Reverse;
use crate::sys::prelude::*;
use crate::{fold::fold, item::Item};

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
        // One search of the name settles tiers 0 and 2, and leaves 1 to the rare mid-name match.
        let r = match it.fname().find(t.as_str()) {
            Some(0) => 0,
            Some(_) if at_word_start(it.fname(), t) => 1,
            Some(_) => 2,
            None if it.fsub.contains(t.as_str()) => 3,
            None if it.fkeys.contains(t.as_str()) => 4,
            None => return None,
        };
        Some(worst.max(r))
    })
}

/// The items among `among` (indexes, ascending) that match, as (tier, index), still ascending.
pub fn hits(items: &[Item], toks: &[String], among: impl Iterator<Item = u32>) -> Vec<(u8, u32)> {
    among.filter_map(|i| Some((tier(&items[i as usize], toks)?, i))).collect()
}

/// Hits best first: a name that is the whole query, then by tier, then by picks, then by the order given (by name).
/// Linear: one bucket per tier, filled in index order, and only the few items ever picked get sorted.
pub fn order(items: &[Item], hits: &[(u8, u32)], toks: &[String]) -> Vec<u32> {
    let mut picked: Vec<(u8, Reverse<u32>, u32)> = Vec::new();
    let mut tiers: [Vec<u32>; 5] = Default::default();
    for &(t, i) in hits {
        match items[i as usize].uses {
            0 => tiers[usize::from(t).min(4)].push(i),
            u => picked.push((t, Reverse(u), i)),
        }
    }
    picked.sort_unstable();
    let mut out = Vec::with_capacity(hits.len());
    for (t, list) in tiers.iter().enumerate() {
        out.extend(picked.iter().filter(|p| usize::from(p.0) == t).map(|p| p.2));
        out.extend(list);
    }
    // Else `git` and Enter would start a `github-desktop` picked more often.
    let whole = toks.join(" ");
    let exact = |&i: &u32| items[i as usize].fname() == whole;
    if !whole.is_empty() && out.iter().any(exact) {
        out.sort_by_key(|i| !exact(i));
    }
    out
}

/// Indexes of the matching items, best first.
pub fn filter(items: &[Item], toks: &[String]) -> Vec<u32> {
    order(items, &hits(items, toks, 0..items.len() as u32), toks)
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
    fn the_whole_name_beats_more_picks_and_better_tiers() {
        let mk = |n: &str, uses| {
            let mut i = Item::new(n.into(), String::new(), "", String::new(), Action::Line);
            i.uses = uses;
            i
        };
        let v = vec![mk("git", 0), mk("git gui", 3), mk("github-desktop", 5), mk("GUI git", 9), mk("legit", 7)];
        let names = |q: &str| filter(&v, &tokens(q)).iter().map(|&i| v[i as usize].name.as_str()).collect::<Vec<_>>();
        assert_eq!(names("git"), ["git", "github-desktop", "git gui", "GUI git", "legit"]);
        assert_eq!(names("gui  GIT"), ["GUI git", "git gui"]);
        assert_eq!(names("")[0], "GUI git", "nothing typed: by picks");
    }

    #[test]
    fn marks_are_char_positions() {
        let v = items();
        let m = marks(v[0].fname(), &tokens("cion red"));
        let lit: String = v[0].name.chars().zip(m).filter(|p| p.1).map(|p| p.0).collect();
        assert_eq!(lit, "ciónred");
    }
}

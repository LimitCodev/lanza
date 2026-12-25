//! Which names can match the words asked, without looking at each of the thousands that cannot. A first look only: it lets
//! through every name that could match, and `rank` or the caller decides.

use crate::sys::prelude::*;

/// What is asked for: a name fits when it may match every word of any one of these lists. An empty list fits all.
pub type Asked = [Vec<String>];

/// Asks for every name.
pub const ALL: &Asked = &[Vec::new()];

/// Whether `name` can match every one of `toks` (from `rank::tokens`). Folding an ASCII name is lowercasing it; any other
/// name passes, as accents are for the search itself.
pub fn may(name: &str, toks: &[String]) -> bool {
    let has = |t: &[u8]| {
        let (Some(first), hay) = (t.first(), name.as_bytes()) else { return true };
        let ends = hay.len().saturating_sub(t.len() - 1);
        (0..ends).any(|i| hay[i].to_ascii_lowercase() == *first && hay[i..i + t.len()].eq_ignore_ascii_case(t))
    };
    toks.iter().all(|t| has(t.as_bytes())) || !name.is_ascii()
}

/// Whether an item with these texts can fit `asked`: each word may be in another of them.
pub fn fit(texts: &[&str], asked: &Asked) -> bool {
    let has = |t: &String| texts.iter().any(|s| may(s, crate::sys::slice::from_ref(t)));
    asked.iter().any(|toks| toks.iter().all(has))
}

/// The lines of `text` whose name, what follows a marker of one byte, fits `asked`: in order, once each.
pub fn lines<'a>(text: &'a str, asked: &Asked) -> Vec<&'a str> {
    if asked.iter().any(Vec::is_empty) {
        return text.lines().collect();
    }
    let hay = text.as_bytes();
    let mut found = Vec::new();
    for toks in asked {
        // The longest word is the rarest; the others are looked for only in the lines that have it.
        let Some(word) = toks.iter().max_by_key(|t| t.len()) else { continue };
        let mut from = 0;
        while let Some(at) = next(hay, word.as_bytes(), from) {
            let start = hay[..at].iter().rposition(|&b| b == b'\n').map_or(0, |n| n + 1);
            let end = hay[at..].iter().position(|&b| b == b'\n').map_or(hay.len(), |n| at + n);
            if text[start..end].get(1..).is_some_and(|name| may(name, toks)) {
                found.push((start, end));
            }
            from = end + 1;
        }
    }
    if asked.len() > 1 {
        found.sort_unstable();
        found.dedup();
    }
    found.into_iter().map(|(s, e)| &text[s..e]).collect()
}

/// How many places are looked at together: the compiler turns a block into a few vector instructions.
const BLOCK: usize = 32;

/// The first place from `from` where `word` may start in `hay`: its first and last bytes are there, in either case. Or
/// where a byte that is not ASCII is, whose name has to be folded to know.
fn next(hay: &[u8], word: &[u8], from: usize) -> Option<usize> {
    // A letter and its capital differ in this bit. Without it a few other bytes look alike, and `may` tells them apart.
    let (first, last) = (word.first()? | 0x20, word.last()? | 0x20);
    // Numbers, not a chain of conditions: nothing for the compiler to branch on.
    let here = |a: u8, b: u8| u8::from(a | 0x20 == first) & u8::from(b | 0x20 == last) | (a >> 7);
    // Past the end of `hay` no word ends, but a name that is not ASCII may still be there.
    let tail = from + word.len() - 1;
    let (heads, tails) = (hay.get(from..)?.as_chunks::<BLOCK>().0, hay.get(tail..).unwrap_or_default());
    let mut blocks = heads.iter().zip(tails.as_chunks::<BLOCK>().0);
    let empty = |(a, b): (&[u8; BLOCK], &[u8; BLOCK])| a.iter().zip(b).fold(0, |hit, (&a, &b)| hit | here(a, b)) == 0;
    let whole = heads.len().min(tails.len() / BLOCK);
    let at = from + BLOCK * blocks.position(|b| !empty(b)).unwrap_or(whole);
    (at..hay.len()).find(|&i| here(hay[i], hay.get(i + word.len() - 1).copied().unwrap_or(b'\n')) != 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rank::tokens;

    #[test]
    fn the_first_look_drops_no_name_that_could_match() {
        let may = |n: &str, w: &str| may(n, &tokens(w));
        assert!(may("Ripgrep", "rip") && may("ripgrep", "GREP") && may("rg", "rg") && may("rg", ""));
        assert!(may("Éditor", "editor"), "accents are for the search itself");
        assert!(!may("rg", "rgx") && !may("ripgrep", "rip zz") && !may("ab", "ba"));
    }

    /// Every line that fits, found the slow way.
    fn slow<'a>(text: &'a str, asked: &Asked) -> Vec<&'a str> {
        text.lines().filter(|l| l.get(1..).is_some_and(|n| asked.iter().any(|t| may(n, t)))).collect()
    }

    #[test]
    fn a_search_in_blocks_finds_what_one_name_at_a_time_does() {
        // Every name at every distance from the edge of a block, and the ones that only seem to match.
        let names = ["git", "Git-LFS", "gxt", "tig", "x", "é", "Grün gt", "a[b", "A{B", "libreoffice calc", "g", "t"];
        let asks = ["git", "g", "gt", "[", "a{", "calc lib", "é", "zz", "x", "libreoffice-calc", "ж", "t"];
        for pad in 0..70 {
            let mut text = format!("X{}\n", "-".repeat(pad));
            for n in names {
                text.extend(["X", n, "\nN", n, "\n\n"]);
            }
            for text in [text.trim_end(), &text] {
                for a in asks {
                    let asked = [tokens(a)];
                    assert_eq!(lines(text, &asked), slow(text, &asked), "{a} after {pad}");
                }
                let all: Vec<_> = asks.map(tokens).into();
                assert_eq!(lines(text, &all), slow(text, &all), "several, after {pad}");
            }
        }
        assert_eq!(lines("Xa\nNb", ALL), ["Xa", "Nb"]);
        assert_eq!(lines("Xa", &[]), [""; 0]);
    }

    #[test]
    fn an_app_fits_by_any_of_its_texts() {
        let fit = |w: &[&str]| fit(&["Brave", "Web Browser", ""], &w.iter().map(|w| tokens(w)).collect::<Vec<_>>());
        assert!(fit(&["brave web"]) && fit(&["zz", "browser"]) && fit(&[""]) && !fit(&["brave zz"]) && !fit(&[]));
    }
}

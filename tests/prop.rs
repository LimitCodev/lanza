//! Property tests: the parsers and the ranking hold for any input, not only the hand-picked cases of the unit tests.

use lanza::{
    desktop,
    exec::argv,
    item::{Action, Item},
    rank,
    state::{Key, Mode, State},
};
use proptest::prelude::*;

proptest! {
    /// Any text, valid or not, parses to an app or to nothing; it never panics.
    #[test]
    fn parse_never_panics(text in "(\\[Desktop Entry\\]\n)?([A-Za-z\\[\\]@_.=-]{0,12}=?[^\n]{0,30}\n){0,12}") {
        let _ = desktop::parse(&text, &["es_PE".into(), "es".into()], &["i3".into()]);
    }

    /// Quoting each argument and joining them with spaces gives those same arguments back.
    #[test]
    fn argv_round_trips_quoted_args(args in prop::collection::vec("[^\"\\\\%]{0,10}", 1..6)) {
        let exec = args.iter().map(|a| format!("\"{a}\"")).collect::<Vec<_>>().join(" ");
        prop_assert_eq!(argv(&exec, "N", "/f"), args);
    }

    /// filter returns each matching item exactly once and nothing else.
    #[test]
    fn filter_returns_each_match_once(
        names in prop::collection::vec("[a-zñá ]{0,12}", 0..20),
        query in "[a-zñá ]{0,6}",
    ) {
        let items: Vec<Item> =
            names.iter().map(|n| Item::new(n.clone(), String::new(), "", String::new(), Action::Line)).collect();
        let toks = rank::tokens(&query);
        let mut got = rank::filter(&items, &toks);
        got.sort_unstable();
        let want: Vec<u32> = (0..items.len() as u32).filter(|&i| rank::tier(&items[i as usize], &toks).is_some()).collect();
        prop_assert_eq!(got, want);
    }

    /// The ASCII shortcut in `Item::new` folds exactly as `fold` does, for ASCII and for anything else.
    #[test]
    fn item_folds_like_fold(name in "\\PC{0,20}") {
        let it = Item::new(name.clone(), String::new(), "", String::new(), Action::Line);
        prop_assert_eq!(it.fname(), lanza::fold::fold(&name).into_iter().collect::<String>());
    }

    /// Searching only the last matches as the query grows gives exactly what searching every item gives, after any
    /// keys: typing, spaces, deleting a char or a word, clearing.
    #[test]
    fn narrowing_equals_full_search(
        names in prop::collection::vec("[abc ]{1,6}", 0..40),
        keys in prop::collection::vec(0u8..7, 0..25),
    ) {
        let mk = |n: &String| Item::new(n.clone(), String::new(), "", String::new(), Action::Line);
        let items: Vec<Item> = names.iter().map(mk).collect();
        let mut st = State::new(Mode::Dmenu, names.iter().map(mk).collect(), None);
        for k in keys {
            st.key(match k {
                0 => Key::Char('a'),
                1 => Key::Char('b'),
                2 => Key::Char('c'),
                3 => Key::Char(' '),
                4 => Key::Back,
                5 => Key::DelWord,
                _ => Key::Clear,
            });
            prop_assert_eq!(&st.shown, &rank::filter(&items, &rank::tokens(&st.query)), "query {:?}", st.query);
        }
    }
}

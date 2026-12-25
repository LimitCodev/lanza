//! Property test of the filter as keys are typed.

use lanza::state::{Key, Mode, State};
use lsinstalled::{
    item::{Action, Item},
    rank,
};
use proptest::prelude::*;

proptest! {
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

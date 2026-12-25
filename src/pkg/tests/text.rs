//! The cache as text: lines found by halving, and a file cut short.

use super::super::*;

#[test]
fn finds_each_line_by_halving_and_nothing_else() {
    let names: Vec<String> = (0..40).map(|i| format!("/usr/bin/p{i}")).collect();
    for n in 0..names.len() {
        let mut lines: Vec<String> = names[..n].iter().map(|p| format!("{p}{SEP}of {p}\n")).collect();
        lines.sort_unstable();
        let text = lines.concat();
        for (i, p) in names.iter().enumerate() {
            let want = (i < n).then(|| format!("of {p}"));
            assert_eq!(find(&text, &format!("{p}{SEP}")), want.as_deref(), "{p} of {n}");
        }
    }
}

#[test]
fn a_cache_cut_short_is_not_used() {
    let text = format!("{MAGIC}\nst\n\n/usr/bin/a{SEP}a{SEP}1.E\n/usr/bin/b{SEP}b{SEP}2\nE\n");
    let want = HashSet::from(["/usr/bin/b"]);
    assert_eq!(lookup(&text, "st", &want).unwrap().len(), 1);
    for end in 0..text.len() {
        assert_eq!(lookup(&text[..end], "st", &want), None, "cut at {end}: it would say nobody owns b");
    }
}

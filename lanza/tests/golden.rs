//! Frames compared with the accepted ones. A frame is kept as the FNV-1a hash of its PPM in `tests/golden/`, so a
//! visual change shows in the diff and is accepted on purpose: `LANZA_GOLDEN=update cargo test -p lanza --test golden`
//! writes the new hashes, and the frames themselves go to `target/golden/` to be looked at.

mod common;
use lanza::state::Key;
use std::{fs, path::Path};

fn fnv(b: &[u8]) -> u64 {
    b.iter().fold(0xcbf2_9ce4_8422_2325, |h, &x| (h ^ u64::from(x)).wrapping_mul(0x100_0000_01b3))
}

fn check(name: &str, scale: f32, query: &str) {
    let mut f = common::fonts();
    let mut st = common::state(query);
    st.key(Key::Down);
    let (cv, _) = common::frame(scale, &mut st, &mut f);
    let ppm = cv.ppm();
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let out = root.join("../target/golden");
    fs::create_dir_all(&out).unwrap();
    fs::write(out.join(format!("{name}.ppm")), &ppm).unwrap();
    let file = root.join(format!("tests/golden/{name}.fnv"));
    let got = format!("{:016x}\n", fnv(&ppm));
    match fs::read_to_string(&file) {
        Ok(want) if std::env::var("LANZA_GOLDEN").as_deref() != Ok("update") => {
            assert_eq!(
                got, want,
                "frame {name} changed: look at target/golden/{name}.ppm and, if it is right, run with LANZA_GOLDEN=update"
            );
        }
        _ => {
            fs::write(&file, got).unwrap();
            panic!("golden written, check target/golden/{name}.ppm");
        }
    }
}

#[test]
fn golden_scale_1() {
    check("scale-1", 1.0, "na");
}

#[test]
fn golden_scale_2() {
    check("scale-2", 2.0, "na");
}

#[test]
fn golden_long_query() {
    check("long-query", 1.0, &"the end is where one types ".repeat(4));
}

#[test]
fn missing_glyph_does_not_crash() {
    let mut f = common::fonts();
    let mut st = common::state("🙂 漢字 \u{f002}");
    common::frame(1.0, &mut st, &mut f);
}

#[test]
fn long_text_stays_inside() {
    let mut f = common::fonts();
    let (a, l) = common::frame(1.0, &mut common::state("z"), &mut f);
    let (b, _) = common::frame(1.0, &mut common::state(&"z".repeat(500)), &mut f);
    // Both match nothing, so the counter reads the same; everything right of where the query must stop is equal.
    let right = |cv: &lanza::canvas::Canvas| -> Vec<u32> {
        (0..cv.h)
            .flat_map(|y| (l.w - 80..l.w).map(move |x| (x, y)))
            .map(|(x, y)| cv.px[(y * cv.w + x) as usize])
            .collect()
    };
    assert!(right(&a) == right(&b), "the long query drew over the counter or the border");
}

#[test]
fn a_password_is_dots() {
    let mut f = common::fonts();
    let mut frame = |q: &str, secret| {
        let mut st = common::state(q);
        st.secret = secret;
        common::frame(1.0, &mut st, &mut f).0.px
    };
    assert!(frame("na", true) == frame("zñ", true), "the frame tells two passwords of one length apart");
    assert!(frame("na", true) != frame("nav", true), "nobody sees that a key was taken");
    assert!(frame("••", true) != frame("••", false), "a list is shown");
}

#[test]
fn a_long_query_shows_its_end() {
    let mut f = common::fonts();
    let mut frame = |q: String| common::frame(1.0, &mut common::state(&q), &mut f).0.px;
    let z = "z".repeat(200);
    assert!(frame(format!("{z}a")) != frame(format!("{z}b")), "the last letter is not seen");
    assert!(frame(format!("a{z}")) == frame(format!("b{z}")), "the first letter is still there");
}

//! Frames compared with the accepted ones. A frame is kept as the FNV-1a hash of its PPM in `tests/golden/`, so a
//! visual change shows in the diff and is accepted on purpose: `LANZA_GOLDEN=actualizar cargo test --test golden`
//! writes the new hashes, and the frames themselves go to `target/golden/` to be looked at.

mod comun;
use lanza::state::Key;
use std::{fs, path::Path};

fn fnv(b: &[u8]) -> u64 {
    b.iter().fold(0xcbf2_9ce4_8422_2325, |h, &x| (h ^ u64::from(x)).wrapping_mul(0x100_0000_01b3))
}

fn check(name: &str, escala: f32) {
    let mut f = comun::fonts();
    let mut st = comun::state("na");
    st.key(Key::Down);
    let (cv, _) = comun::frame(escala, &mut st, &mut f);
    let ppm = cv.ppm();
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let out = root.join("target/golden");
    fs::create_dir_all(&out).unwrap();
    fs::write(out.join(format!("{name}.ppm")), &ppm).unwrap();
    let file = root.join(format!("tests/golden/{name}.fnv"));
    let got = format!("{:016x}\n", fnv(&ppm));
    match fs::read_to_string(&file) {
        Ok(want) if std::env::var("LANZA_GOLDEN").as_deref() != Ok("actualizar") => {
            assert_eq!(
                got, want,
                "el cuadro {name} cambió: míralo en target/golden/{name}.ppm y, si está bien, LANZA_GOLDEN=actualizar"
            );
        }
        _ => {
            fs::write(&file, got).unwrap();
            panic!("golden escrito, revisar target/golden/{name}.ppm");
        }
    }
}

#[test]
fn golden_escala_1() {
    check("escala-1", 1.0);
}

#[test]
fn golden_escala_2() {
    check("escala-2", 2.0);
}

#[test]
fn glifo_ausente_no_cae() {
    let mut f = comun::fonts();
    let mut st = comun::state("🙂 漢字 \u{f002}");
    comun::frame(1.0, &mut st, &mut f);
}

#[test]
fn texto_largo_no_cruza_borde() {
    let mut f = comun::fonts();
    let (a, l) = comun::frame(1.0, &mut comun::state("z"), &mut f);
    let (b, _) = comun::frame(1.0, &mut comun::state(&"z".repeat(500)), &mut f);
    // Both match nothing, so the counter reads the same; everything right of where the query must stop is equal.
    let right = |cv: &lanza::canvas::Canvas| -> Vec<u32> {
        (0..cv.h)
            .flat_map(|y| (l.w - 80..l.w).map(move |x| (x, y)))
            .map(|(x, y)| cv.px[(y * cv.w + x) as usize])
            .collect()
    };
    assert!(right(&a) == right(&b), "la consulta larga pisó el contador o el borde");
}

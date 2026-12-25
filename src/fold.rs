//! Text folded for matching: lower case and without accents, one char for one char, so match positions map back.

use crate::sys::prelude::*;

/// Lower case, accents dropped (`Configuración` -> `configuracion`). Always one char out for one char in.
pub fn fold_char(c: char) -> char {
    let c = c.to_lowercase().next().unwrap_or(c);
    match c {
        'á' | 'à' | 'ä' | 'â' | 'ã' | 'å' | 'ā' => 'a',
        'é' | 'è' | 'ë' | 'ê' | 'ē' | 'ę' | 'ě' => 'e',
        'í' | 'ì' | 'ï' | 'î' | 'ī' => 'i',
        'ó' | 'ò' | 'ö' | 'ô' | 'õ' | 'ø' | 'ō' => 'o',
        'ú' | 'ù' | 'ü' | 'û' | 'ū' | 'ů' => 'u',
        'ñ' | 'ń' | 'ň' => 'n',
        'ç' | 'ć' | 'č' => 'c',
        'ý' | 'ÿ' => 'y',
        'š' | 'ś' => 's',
        'ž' | 'ź' | 'ż' => 'z',
        'ł' => 'l',
        'ř' => 'r',
        _ => c,
    }
}

pub fn fold(s: &str) -> Vec<char> {
    s.chars().map(fold_char).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drops_accents_and_case_one_to_one() {
        let s = "Configuración Ñandú";
        let f: String = fold(s).into_iter().collect();
        assert_eq!(f, "configuracion nandu");
        assert_eq!(f.chars().count(), s.chars().count());
    }
}

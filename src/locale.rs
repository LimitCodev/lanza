//! The user's language, as the translated keys of a `.desktop` file name it.

use crate::sys::env;
use crate::sys::prelude::*;

/// The locale for messages, as the first of these that is set: `es_PE.UTF-8`, `C`, or empty. `LANGUAGE` may be several, `es:en`, and
/// goes first whatever the others say, as in `GLib`.
pub fn locale() -> String {
    ["LANGUAGE", "LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .find_map(|k| env::var(k).ok().filter(|v| !v.is_empty()))
        .unwrap_or_default()
}

/// Locale keys to try for the languages of `var`, best first. `es_PE.UTF-8` gives `es_PE`, `es` (spec: `lang_COUNTRY@MOD`, `lang_COUNTRY`, `lang@MOD`, `lang`).
pub fn locales(var: &str) -> Vec<String> {
    var.split(':').flat_map(keys).collect()
}

fn keys(var: &str) -> Vec<String> {
    let (base, modi) = match var.split_once('@') {
        Some((b, m)) => (b, Some(m)),
        None => (var, None),
    };
    let base = base.split('.').next().unwrap_or("");
    let (lang, country) = match base.split_once('_') {
        Some((l, c)) => (l, Some(c)),
        None => (base, None),
    };
    if lang.is_empty() || lang == "C" || lang == "POSIX" {
        return Vec::new();
    }
    let mut out = Vec::new();
    if let (Some(c), Some(m)) = (country, modi) {
        out.push(format!("{lang}_{c}@{m}"));
    }
    if let Some(c) = country {
        out.push(format!("{lang}_{c}"));
    }
    if let Some(m) = modi {
        out.push(format!("{lang}@{m}"));
    }
    out.push(lang.to_owned());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locales_from_lang() {
        assert_eq!(locales("es_PE.UTF-8"), ["es_PE", "es"]);
        assert_eq!(locales("sr_RS@latin"), ["sr_RS@latin", "sr_RS", "sr@latin", "sr"]);
        assert_eq!(locales("C.UTF-8"), Vec::<String>::new());
        assert_eq!(locales("es_PE:C:pt"), ["es_PE", "es", "pt"]);
    }
}

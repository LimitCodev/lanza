//! How often each item was picked, in `$XDG_STATE_HOME/lanza/historial`: one `count<TAB>key` line per item.

use std::{collections::HashMap, env, fmt::Write, fs, io, path::PathBuf};

fn path() -> Option<PathBuf> {
    let base = match env::var_os("XDG_STATE_HOME").filter(|v| !v.is_empty()) {
        Some(v) => PathBuf::from(v),
        None => PathBuf::from(env::var_os("HOME")?).join(".local/state"),
    };
    Some(base.join("lanza/historial"))
}

pub fn load() -> HashMap<String, u32> {
    let text = path().and_then(|p| fs::read_to_string(p).ok()).unwrap_or_default();
    parse(&text)
}

fn parse(text: &str) -> HashMap<String, u32> {
    text.lines()
        .filter_map(|l| l.split_once('\t'))
        .filter_map(|(n, k)| Some((k.to_owned(), n.parse().ok()?)))
        .collect()
}

/// Adds one pick of `key`. Written to a temporary file and renamed, so a crash never leaves half a file.
pub fn bump(key: &str) -> io::Result<()> {
    let Some(p) = path() else { return Ok(()) };
    let mut h = load();
    *h.entry(key.to_owned()).or_default() += 1;
    let mut rows: Vec<_> = h.into_iter().collect();
    rows.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let text: String = rows.iter().fold(String::new(), |mut s, (k, n)| {
        let _ = writeln!(s, "{n}\t{k}");
        s
    });
    fs::create_dir_all(p.parent().unwrap_or(&p))?;
    let tmp = p.with_extension("tmp");
    fs::write(&tmp, text)?;
    fs::rename(tmp, p)
}

#[cfg(test)]
mod tests {
    #[test]
    fn parses_counts_and_skips_bad_lines() {
        let h = super::parse("3\tapp:brave.desktop\nbasura\nx\tcmd:ls\n1\tcmd:htop\n");
        assert_eq!(h.len(), 2);
        assert_eq!(h["app:brave.desktop"], 3);
    }
}

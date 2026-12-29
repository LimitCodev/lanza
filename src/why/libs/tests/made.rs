//! A library, or a program, made up byte by byte from what it is to say of itself.

pub const MACHINE: u16 = if cfg!(target_arch = "aarch64") { 183 } else { 62 };
/// Where the one segment of these files is loaded: not where it is in the file.
const BASE: u64 = 0x1000;

/// What a made-up file says of itself.
#[derive(Clone, Copy, Default)]
pub struct Made<'a> {
    pub needs: &'a [&'a str],
    pub name: &'a str,
    pub rpath: &'a str,
    pub runpath: &'a str,
    /// The sums of its versions.
    pub has: &'a [u32],
    /// Library, name of the version, sum and whether it is only a wish.
    pub wants: &'a [(&'a str, &'a str, u32, bool)],
    /// More of what it asks of the loader.
    pub more: &'a [(u64, u64)],
    pub narrow: bool,
    pub big: bool,
}

impl Made<'_> {
    pub fn bytes(&self) -> Vec<u8> {
        let word = if self.narrow { 4 } else { 8 };
        let put = |b: &mut Vec<u8>, n: u64, size: usize| {
            if self.big { b.extend(&n.to_be_bytes()[8 - size..]) } else { b.extend(&n.to_le_bytes()[..size]) }
        };
        let (mut texts, mut tags) = (vec![0], self.more.to_vec());
        let mut text = |t: &str| {
            texts.extend(t.bytes().chain([0]));
            (texts.len() - t.len() - 1) as u64
        };
        self.needs.iter().for_each(|n| tags.push((1, text(n))));
        for (tag, t) in [(14, self.name), (15, self.rpath), (29, self.runpath)] {
            if !t.is_empty() {
                tags.push((tag, text(t)));
            }
        }
        let head = if self.narrow { 52 + 2 * 32 } else { 64 + 2 * 56 };
        let (mut body, at) = (Vec::new(), BASE + head);
        if !self.has.is_empty() {
            tags.push((0x6fff_fffc, at));
            for (i, sum) in self.has.iter().enumerate() {
                for (n, size) in [(1, 2), (0, 2), (i as u64, 2), (1, 2), (u64::from(*sum), 4), (20, 4)] {
                    put(&mut body, n, size);
                }
                put(&mut body, if i + 1 == self.has.len() { 0 } else { 20 }, 4);
            }
        }
        if !self.wants.is_empty() {
            tags.push((0x6fff_fffe, at + body.len() as u64));
            for (i, (library, version, sum, weak)) in self.wants.iter().enumerate() {
                let next = if i + 1 == self.wants.len() { 0 } else { 32 };
                for (n, size) in [(1, 2), (1, 2), (text(library), 4), (16, 4), (next, 4)] {
                    put(&mut body, n, size);
                }
                for (n, size) in [(u64::from(*sum), 4), (u64::from(*weak) * 2, 2), (2, 2), (text(version), 4), (0, 4)] {
                    put(&mut body, n, size);
                }
            }
        }
        tags.push((5, at + body.len() as u64));
        body.extend(&texts);
        tags.push((0, 0));
        let dynamic = head + body.len() as u64;
        for (tag, value) in &tags {
            put(&mut body, *tag, word);
            put(&mut body, *value, word);
        }
        let len = (tags.len() * 2 * word) as u64;
        let mut b = b"\x7fELF".to_vec();
        b.extend([2 - u8::from(self.narrow), 1 + u8::from(self.big), 1]);
        b.resize(16, 0);
        for (n, size) in [
            (3, 2),
            (u64::from(MACHINE), 2),
            (1, 4),
            (0, word),
            (head - if self.narrow { 64 } else { 112 }, word),
            (0, word),
        ] {
            put(&mut b, n, size);
        }
        let (own, entry) = if self.narrow { (52, 32) } else { (64, 56) };
        for (n, size) in [(0, 4), (own, 2), (entry, 2), (2, 2), (0, 2), (0, 2), (0, 2)] {
            put(&mut b, n, size);
        }
        for (kind, off, size) in [(1, 0, head + body.len() as u64), (2, dynamic, len)] {
            put(&mut b, kind, 4);
            if !self.narrow {
                put(&mut b, 4, 4);
            }
            for n in [off, BASE + off, BASE + off, size, size] {
                put(&mut b, n, word);
            }
            if self.narrow {
                put(&mut b, 4, 4);
            }
            put(&mut b, 1, word);
        }
        assert_eq!(b.len() as u64, head);
        b.extend(body);
        b
    }
}

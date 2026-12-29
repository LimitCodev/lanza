//! What rpm recorded of its files, in each package's header: type, permissions, size, digest, where a link leads, and which
//! are configuration, optional or left out. Owners are names there: only `root` is known to be the same number everywhere.

use super::{
    caps::written,
    check::{Audit, File, Is},
    digest::{Algo, Digest},
    times::Installed,
};
use crate::pkg::rpm::{self, Header};
use crate::sys::prelude::*;

const INSTALL_TIME: u32 = 1008;
const SIZES: u32 = 1028;
const STATES: u32 = 1029;
const MODES: u32 = 1030;
const DIGESTS: u32 = 1035;
const LINKS: u32 = 1036;
const FLAGS: u32 = 1037;
const USERS: u32 = 1039;
const GROUPS: u32 = 1040;
const VERIFY: u32 = 1045;
/// The powers of root that each gives, as `cap_to_text` writes them; not there when none gives any.
const POWERS: u32 = 5010;
const ALGO: u32 = 5011;

/// What a file is to its package: meant to be edited; allowed to be missing; named, but not brought.
const CONFIG: u32 = 1;
const MAY_MISS: u32 = 8;
const GHOST: u32 = 64;
/// What its package wants compared: some say that it changes.
const CHECK_DIGEST: u32 = 1;
const CHECK_SIZE: u32 = 2;
const CHECK_LINK: u32 = 4;
const CHECK_USER: u32 = 8;
const CHECK_GROUP: u32 = 16;
const CHECK_MODE: u32 = 64;
const CHECK_POWERS: u32 = 256;

pub fn audit(a: &mut Audit) {
    let Some(db) = rpm::open(a.root) else { return };
    a.busy |= db.at_work(a.root);
    let (rows, whole) = rpm::rows(&db);
    a.whole &= whole;
    a.split(&rows, |r| r.1, |a, r| a.whole &= rpm::header(&db, r.0, |h| package(a, h)).is_some());
}

pub fn package(a: &mut Audit, h: &Header) -> Option<()> {
    let (name, ver) = rpm::name(h)?;
    let algo = match h.numbers(ALGO).and_then(|mut n| n.next()) {
        None | Some(1) => Some(Algo::Md5),
        Some(2) => Some(Algo::Sha1),
        Some(8) => Some(Algo::Sha256),
        _ => None,
    };
    let column = |tag| h.numbers(tag).into_iter().flatten().map(Some).chain(core::iter::repeat(None));
    let words = |tag| h.bytes(tag).into_iter().flatten().chain(core::iter::repeat(&b""[..]));
    let (mut sizes, mut modes, mut flags) = (column(SIZES), column(MODES), column(FLAGS));
    let (mut states, mut verify) = (column(STATES), column(VERIFY));
    let (mut digests, mut links) = (words(DIGESTS), words(LINKS));
    let (mut users, mut groups, mut powers) = (words(USERS), words(GROUPS), words(POWERS));
    let (mut files, mut may_miss, mut unusable) = (Vec::new(), Vec::new(), false);
    for (dir, base) in rpm::files(h)? {
        let (size, mode, flag) = (sizes.next()?, modes.next()??, flags.next()?.unwrap_or(0));
        let (state, check) = (states.next()?.unwrap_or(0), verify.next()?.unwrap_or(u32::MAX));
        let (digest, link) = (digests.next()?, links.next()?);
        let (user, group, power) = (users.next()?, groups.next()?, powers.next()?);
        // Any state but 0: left out, replaced by another package's, or of another architecture.
        if flag & GHOST != 0 || state != 0 {
            continue;
        }
        let path = [dir.strip_prefix(b"/").unwrap_or(dir), base].concat();
        if flag & MAY_MISS != 0 {
            may_miss.push(path.clone());
        }
        let is = match (mode >> 12, algo) {
            (0o4, _) => Is::Dir,
            (0o12, _) if check & CHECK_LINK != 0 => Is::Link(link.into()),
            (0o10, Some(algo)) if check & CHECK_DIGEST != 0 && !digest.is_empty() => {
                Is::File(Digest::Hex(algo, digest))
            }
            (0o10, _) => {
                unusable |= check & CHECK_DIGEST != 0 && !digest.is_empty();
                Is::Plain
            }
            _ => Is::There,
        };
        let mode = (check & CHECK_MODE != 0).then_some(mode & 0o7777);
        let size = size.filter(|_| check & CHECK_SIZE != 0).map(u64::from);
        let root = |name: &[u8], bit| (check & bit != 0 && name == b"root").then_some(0);
        let owner = (root(user, CHECK_USER), root(group, CHECK_GROUP));
        let powers = core::str::from_utf8(power).ok().filter(|_| check & CHECK_POWERS != 0).and_then(written);
        files.push(File { path: path.into(), is, mode, owner, size, powers, config: flag & CONFIG != 0 });
    }
    // Written after the last file, in whole seconds. When it began is not told: one that took longer is read.
    let to = h.numbers(INSTALL_TIME).and_then(|mut n| n.next());
    let installed = to.map(|t| Installed::just_before((i64::from(t), 999_999_999), 10));
    let before = a.unknown_files;
    a.package((name, &ver), installed, &files, |p| may_miss.iter().any(|m| m == p));
    if unusable && a.unknown_files > before {
        a.undigested.push(name.into());
    }
    Some(())
}

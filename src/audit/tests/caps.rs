//! File capabilities, as the kernel keeps them.

use crate::audit::caps::{lacking, more, read, written};

#[test]
fn each_form_of_the_attribute_is_told() {
    let of = |w: &[u32]| {
        let b: Vec<u8> = w.iter().flat_map(|w| w.to_le_bytes()).collect();
        read(&b).map(|(powers, whose)| powers + &whose)
    };
    let two = |low, inherited, high| of(&[0x0200_0001, low, inherited, high, 0]);
    assert_eq!(two(1 << 7 | 1 << 13, 0, 0).unwrap(), "cap_setuid,cap_net_raw");
    assert_eq!(two(1, 0, 1 << 8 | 1 << 30).unwrap(), "cap_chown,cap_checkpoint_restore,cap_62");
    assert_eq!(two(u32::MAX, 0, 0x1ff).unwrap(), "every capability");
    assert_eq!(two(0, 1 << 7, 0), None, "only for who has it already");
    assert_eq!(of(&[0x0100_0000, 1 << 21, 0]).unwrap(), "cap_sys_admin");
    assert_eq!(of(&[0x0300_0001, 1 << 10, 0, 0, 0, 1000]).unwrap(), "cap_net_bind_service in containers of user 1000");
    for odd in [&[0x0400_0000, 1, 0, 0, 0][..], &[0x0200_0000, 1], &[0x0300_0000, 1, 0, 0, 0]] {
        assert_eq!(of(odd).unwrap(), "capabilities of a form not known here");
    }
    assert_eq!(of(&[]), None);
}

#[test]
fn powers_as_rpm_writes_them() {
    let every = (1 << 41) - 1;
    for (t, want) in [
        ("", Some(0)),
        ("cap_setuid=ep", Some(1 << 7)),
        ("cap_net_raw=p", Some(1 << 13)),
        ("= cap_net_admin,cap_net_raw+ep", Some(3 << 12)),
        ("cap_net_raw+ei", Some(0)),
        ("cap_net_raw=i", Some(0)),
        ("=ep", Some(every)),
        ("=ep cap_net_raw-ep", Some(every & !(1 << 13))),
        ("cap_chown=ep-p+e cap_kill=p", Some(1 << 5)),
        ("41,cap_chown=ep", Some(1 << 41 | 1)),
        ("cap_not_known=ep", None),
        ("64=ep", None),
        ("words", None),
    ] {
        assert_eq!(written(t), want, "{t}");
    }
}

#[test]
fn powers_that_no_package_recorded() {
    let of = |low: u32, was| more(&[0x0200_0001, low, 0, 0, 0].map(u32::to_le_bytes).concat(), was);
    assert_eq!(of(1 << 13, 0).unwrap(), "has cap_net_raw, which its package did not record");
    assert_eq!(of(3 << 12, 1 << 13).unwrap(), "has cap_net_admin, which its package did not record");
    assert_eq!((of(1 << 13, 1 << 13), of(0, 1 << 13)), (None, None), "as recorded, and an image packed without them");
    assert_eq!(more(&[0x0200_0001, u32::MAX, 0, u32::MAX, 0].map(u32::to_le_bytes).concat(), (1 << 41) - 1), None);
    assert_eq!(more(&[], 0), None);
}

#[test]
fn powers_that_the_kernel_would_refuse() {
    const NET: u32 = 1 << 12 | 1 << 13;
    let of =
        |w: &[u32], most, handed| lacking(&w.iter().flat_map(|w| w.to_le_bytes()).collect::<Vec<u8>>(), most, handed);
    let two = [0x0200_0001, NET, 0, 0, 0];
    assert_eq!(of(&two, u64::MAX, 0), None);
    assert_eq!(of(&two, 1 << 13, 0), Some(1 << 12));
    assert_eq!(of(&[0x0200_0000, NET, 0, 0, 0], 0, 0), None, "not from the start: it runs with less");
    assert_eq!(of(&[0x0200_0001, NET, NET, 0, 0], 0, 1 << 12), Some(1 << 13), "handed on by who starts it");
    assert_eq!(of(&two, 0, u64::MAX), Some(u64::from(NET)), "it does not take what it is handed");
    assert_eq!(of(&[0x0200_0001, 0, 0, 1 << 7, 0], u64::from(u32::MAX), 0), Some(1 << 39));
    assert_eq!(of(&[0x0100_0001, NET, 0], 0, 0), Some(u64::from(NET)));
    assert_eq!(of(&[0x0300_0001, NET, 0, 0, 0, 1000], 0, 0), None, "of another container");
    assert_eq!((of(&[0x0400_0001, NET], 0, 0), of(&[], 0, 0)), (None, None));
}

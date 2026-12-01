use super::*;

/// `S-1-5-21-<n>`.
fn sid(n: u32) -> Sid {
    let mut bytes = vec![1, 2, 0, 0, 0, 0, 0, 5, 21, 0, 0, 0];
    bytes.extend(n.to_le_bytes());
    Sid::from_bytes(&bytes).unwrap()
}

fn dacl(aces: &[Ace]) -> Dacl {
    Dacl {
        aces: aces.to_vec(),
        ..Dacl::default()
    }
}

fn grant(n: u32, allow: bool, right: Right, on: bool) -> DaclEdit {
    DaclEdit::Grant {
        sid: sid(n),
        allow,
        right,
        on,
    }
}

fn shown(dacl: &Dacl, n: u32, allow: bool) -> Vec<Right> {
    let mask = dacl.granted(&sid(n), allow).all();
    Right::ALL
        .into_iter()
        .filter(|right| right.is_in(mask, allow))
        .collect()
}

#[test]
fn a_sid_is_written_like_windows_writes_it() {
    let admins = [1, 2, 0, 0, 0, 0, 0, 5, 32, 0, 0, 0, 32, 2, 0, 0, 99];
    let sid = Sid::from_bytes(&admins).unwrap();
    assert_eq!(sid.to_string(), "S-1-5-32-544");
    assert_eq!(sid.as_bytes().len(), 16, "the trailing byte is not part");
    assert_eq!(Sid::from_bytes(&admins[..12]), None);
    assert_eq!(Sid::from_bytes(&[1]), None);
}

#[test]
fn bytes_survive_a_round_trip_including_unknown_entries() {
    let callback = Ace(vec![9, 0, 8, 0, 1, 2, 3, 4]);
    let list = dacl(&[Ace::new(true, 3, FULL, &sid(1)), callback]);
    let bytes = list.to_bytes().unwrap();
    assert_eq!(bytes.len() % 4, 0);
    assert_eq!(Dacl::parse(&bytes), Some(list.clone()));
    assert_eq!(list.accounts(), [sid(1)]);
    assert_eq!(
        Dacl::parse(&Dacl::default().to_bytes().unwrap()),
        Some(Dacl::default())
    );
}

#[test]
fn object_entries_raise_the_revision() {
    let object = Ace(vec![5, 0, 8, 0, 0, 0, 0, 0]);
    assert_eq!(dacl(&[object]).to_bytes().unwrap()[0], 4);
    assert_eq!(Dacl::default().to_bytes().unwrap()[0], 2);
}

#[test]
fn malformed_lists_are_rejected() {
    let good = dacl(&[Ace::new(true, 0, READ, &sid(1))])
        .to_bytes()
        .unwrap();
    assert_eq!(Dacl::parse(&good[..good.len() - 1]), None, "truncated");
    assert_eq!(Dacl::parse(&[2, 0]), None);
    let broken = |at: usize, value: u8| {
        let mut bytes = good.clone();
        bytes[at] = value;
        Dacl::parse(&bytes)
    };
    assert_eq!(broken(4, 2), None, "more entries than there are");
    assert_eq!(broken(10, 2), None, "entry smaller than its header");
    assert_eq!(broken(10, 200), None, "entry larger than the list");
    assert_eq!(broken(17, 200), None, "SID larger than the entry");
    assert_eq!(broken(2, 4), None, "list smaller than its header");
}

#[test]
fn a_list_too_large_for_its_size_field_is_refused() {
    let ace = Ace::new(true, 0, READ, &sid(1));
    assert_eq!(dacl(&vec![ace; 4000]).to_bytes(), None);
}

#[test]
fn inherited_generic_and_inherit_only_entries_are_told_apart() {
    let list = dacl(&[
        Ace::new(true, 0, 0x4000_0000, &sid(1)),
        Ace::new(true, INHERITED, 0x8000_0000, &sid(1)),
        Ace::new(true, INHERIT_ONLY | OBJECT_INHERIT, FULL, &sid(1)),
    ]);
    let granted = list.granted(&sid(1), true);
    assert!(Right::Write.is_in(granted.own, true));
    assert!(Right::Read.is_in(granted.inherited, true));
    assert!(!Right::Full.is_in(granted.all(), true));
    assert_eq!(list.granted(&sid(2), true), Granted::default());
}

#[test]
fn granting_goes_before_inherited_entries_and_refusing_first() {
    let inherited = Ace::new(true, INHERITED, READ, &sid(9));
    let own = Ace::new(true, 0, READ, &sid(8));
    let start = dacl(&[own.clone(), inherited.clone()]);
    let edits = [
        grant(1, true, Right::Modify, true),
        grant(2, false, Right::Write, true),
    ];
    let planned = plan(&start, &edits, true);
    let flags = OBJECT_INHERIT | CONTAINER_INHERIT;
    assert_eq!(
        planned.aces,
        [
            Ace::new(false, flags, WRITE & !SYNCHRONIZE, &sid(2)),
            own,
            Ace::new(true, flags, MODIFY, &sid(1)),
            inherited,
        ]
    );
    let file = plan(&Dacl::default(), &edits[..1], false);
    assert_eq!(file.aces[0].flags(), 0, "files hand nothing down");
}

#[test]
fn granting_widens_the_existing_entry() {
    let start = dacl(&[Ace::new(true, 0, READ, &sid(1))]);
    let planned = plan(&start, &[grant(1, true, Right::Write, true)], false);
    assert_eq!(planned.aces.len(), 1);
    assert_eq!(shown(&planned, 1, true), [Right::Read, Right::Write]);
}

#[test]
fn unchecking_takes_only_what_the_right_adds() {
    let full = dacl(&[Ace::new(true, 0, FULL, &sid(1))]);
    let without = |right| {
        shown(
            &plan(&full, &[grant(1, true, right, false)], false),
            1,
            true,
        )
    };
    use Right::{Modify, Read, ReadExecute, Write};
    assert_eq!(without(Right::Full), [Modify, ReadExecute, Read, Write]);
    assert_eq!(without(Modify), [ReadExecute, Read, Write]);
    assert_eq!(without(ReadExecute), [Read, Write]);
    assert_eq!(without(Write), [ReadExecute, Read]);
    assert_eq!(without(Read), [Write], "writing does not need reading");
}

#[test]
fn an_entry_without_rights_is_dropped() {
    let start = dacl(&[Ace::new(true, 0, WRITE, &sid(1))]);
    let planned = plan(&start, &[grant(1, true, Right::Write, false)], false);
    assert_eq!(planned, Dacl::default());
}

#[test]
fn edits_that_change_no_box_leave_the_list_alone() {
    let start = dacl(&[Ace::new(true, INHERITED, FULL, &sid(1))]);
    let edits = [
        grant(1, true, Right::Read, true),
        grant(1, true, Right::Read, false),
        grant(2, false, Right::Read, false),
        DaclEdit::Add(sid(1)),
        DaclEdit::Remove(sid(1)),
    ];
    assert_eq!(plan(&start, &edits, true), start);
}

#[test]
fn adding_starts_with_read_and_execute_and_removing_keeps_inherited() {
    let added = plan(&Dacl::default(), &[DaclEdit::Add(sid(1))], false);
    assert_eq!(shown(&added, 1, true), [Right::ReadExecute, Right::Read]);
    assert!(added.has_own_entry(&sid(1)) && !added.has_own_entry(&sid(2)));
    let start = dacl(&[
        Ace::new(false, 0, WRITE, &sid(1)),
        Ace::new(true, INHERITED, READ, &sid(1)),
        Ace::new(true, 0, READ, &sid(2)),
    ]);
    let removed = plan(&start, &[DaclEdit::Remove(sid(1))], false);
    assert_eq!(removed.aces, start.aces[1..]);
    assert_eq!(DaclEdit::Remove(sid(1)).sid(), &sid(1));
}

#[test]
fn only_inheritable_permissions_hand_down_access() {
    let both = OBJECT_INHERIT | CONTAINER_INHERIT;
    assert!(dacl(&[Ace::new(true, both, FULL, &sid(1))]).hands_down_access());
    assert!(!dacl(&[Ace::new(true, 0, FULL, &sid(1))]).hands_down_access());
    assert!(!dacl(&[Ace::new(false, both, FULL, &sid(1))]).hands_down_access());
    assert!(!dacl(&[Ace::new(true, OBJECT_INHERIT, FULL, &sid(1))]).hands_down_access());
}

#[test]
fn a_large_authority_is_written_in_full() {
    let sid = Sid::from_bytes(&[1, 0, 0, 0, 0, 0, 1, 2]).unwrap();
    assert_eq!(sid.to_string(), "S-1-258");
}

#[test]
fn generic_bits_expand_beside_the_specific_ones() {
    const GENERIC_READ: u32 = 0x8000_0000;
    // Bit 0 is part of read already; 0x40 is not.
    let list = dacl(&[Ace::new(true, 0, GENERIC_READ | 0x41, &sid(1))]);
    assert_eq!(list.granted(&sid(1), true).own, READ | 0x40);
}

#[test]
fn refusals_do_not_allow_and_both_origins_add_up() {
    assert!(Ace::new(true, 0, READ, &sid(1)).allows());
    assert!(!Ace::new(false, 0, READ, &sid(1)).allows());
    let granted = Granted {
        own: 0b011,
        inherited: 0b110,
    };
    assert_eq!(granted.all(), 0b111);
}

#[test]
fn an_unknown_entry_needs_at_least_its_header() {
    let list = |size: u8| Dacl::parse(&[2, 0, 12, 0, 1, 0, 0, 0, 9, 0, size, 0]);
    assert_eq!(list(4).map(|l| l.aces.len()), Some(1));
    assert_eq!(list(2), None);
}

#[test]
fn granting_what_is_there_and_adding_a_known_account_change_nothing() {
    let list = dacl(&[Ace::new(true, 0, FULL, &sid(1))]);
    let same = |edit| assert_eq!(plan(&list, &[edit], false), list);
    same(grant(1, true, Right::Full, true));
    let refused = dacl(&[Ace::new(false, 0, WRITE, &sid(1))]);
    assert_eq!(plan(&refused, &[DaclEdit::Add(sid(1))], false), refused);
}

#[test]
fn a_word_is_read_up_to_the_last_byte_and_not_past_it() {
    assert_eq!(word(&[9, 1, 0], 1), Some(1));
    assert_eq!(word(&[0, 0, 0, 0, 7, 0], 4), Some(7));
    assert_eq!(word(&[0, 0, 0, 0, 7], 4), None);
    assert_eq!(word(&[0, 0, 0, 5], 3), None);
    assert_eq!(word(&[], 0), None);
}

#[test]
fn granting_what_the_entry_has_in_part_keeps_all_of_it() {
    let start = dacl(&[Ace::new(true, 0, MODIFY, &sid(1))]);
    let planned = plan(&start, &[grant(1, true, Right::Read, true)], false);
    assert_eq!(planned.aces.len(), 1);
    assert_eq!(expand(planned.aces[0].mask()), expand(MODIFY));
}

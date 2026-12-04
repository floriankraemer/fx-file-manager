use super::*;

const OFFLINE: u32 = 0x1000;
const RECALL_ON_OPEN: u32 = 0x4_0000;
const PINNED: u32 = 0x8_0000;
const UNPINNED: u32 = 0x10_0000;
const RECALL_ON_DATA_ACCESS: u32 = 0x40_0000;
const READONLY: u32 = 0x1;

fn file(attributes: u32) -> Option<CloudStatus> {
    status_from_attributes(attributes, true)
}

#[test]
fn plain_files_and_folders_have_no_status() {
    assert_eq!(file(0), None);
    assert_eq!(file(READONLY), None);
    assert_eq!(status_from_attributes(OFFLINE | PINNED, false), None);
}

#[test]
fn each_not_downloaded_bit_means_online_only() {
    for bit in [OFFLINE, RECALL_ON_OPEN, RECALL_ON_DATA_ACCESS] {
        assert_eq!(file(bit), Some(CloudStatus::OnlineOnly), "{bit:#x}");
    }
}

#[test]
fn pin_bits_pick_always_keep_or_local() {
    assert_eq!(file(PINNED), Some(CloudStatus::AlwaysKeep));
    assert_eq!(file(UNPINNED), Some(CloudStatus::Local));
}

#[test]
fn not_downloaded_beats_the_pin_bits_and_pinned_beats_unpinned() {
    assert_eq!(file(OFFLINE | PINNED), Some(CloudStatus::OnlineOnly));
    assert_eq!(
        file(RECALL_ON_DATA_ACCESS | UNPINNED),
        Some(CloudStatus::OnlineOnly)
    );
    assert_eq!(file(PINNED | UNPINNED), Some(CloudStatus::AlwaysKeep));
}

#[test]
fn unrelated_attributes_do_not_change_the_status() {
    assert_eq!(file(READONLY | PINNED), Some(CloudStatus::AlwaysKeep));
}

#[test]
fn pinning_sets_one_bit_clears_the_other_and_keeps_the_rest() {
    assert_eq!(
        pinned_attributes(READONLY, CloudPin::Keep),
        READONLY | PINNED
    );
    assert_eq!(
        pinned_attributes(READONLY | UNPINNED, CloudPin::Keep),
        READONLY | PINNED
    );
    assert_eq!(
        pinned_attributes(READONLY | PINNED, CloudPin::FreeUp),
        READONLY | UNPINNED
    );
    assert_eq!(
        pinned_attributes(PINNED | UNPINNED, CloudPin::FreeUp),
        UNPINNED
    );
}

#[test]
fn pinning_twice_changes_nothing() {
    for pin in [CloudPin::Keep, CloudPin::FreeUp] {
        let once = pinned_attributes(OFFLINE, pin);
        assert_eq!(pinned_attributes(once, pin), once);
    }
}

#[test]
fn a_pinned_result_reads_back_as_the_requested_status() {
    assert_eq!(
        file(pinned_attributes(0, CloudPin::Keep)),
        Some(CloudStatus::AlwaysKeep)
    );
    assert_eq!(
        file(pinned_attributes(0, CloudPin::FreeUp)),
        Some(CloudStatus::Local)
    );
}

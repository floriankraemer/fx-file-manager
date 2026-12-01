use super::super::edit::Pending;
use super::super::model::Tri::{Mixed, Off, On};
use fx_core::meta::ModeChange;

fn change(set: u32, clear: u32) -> ModeChange {
    ModeChange { set, clear }
}

#[test]
fn a_uniform_box_flips_and_flipping_back_is_no_change() {
    let mut pending = Pending::default();
    let modes = [0o644];
    assert_eq!(pending.state(&modes, 0o400), On);
    pending.toggle(&modes, 0o400);
    assert_eq!(pending.state(&modes, 0o400), Off);
    assert_eq!(pending.mode, change(0, 0o400));
    pending.toggle(&modes, 0o020);
    assert_eq!(pending.mode, change(0o020, 0o400));
    pending.toggle(&modes, 0o400);
    pending.toggle(&modes, 0o020);
    assert!(pending.is_empty());
}

#[test]
fn a_mixed_box_goes_on_off_and_back_to_mixed() {
    let mut pending = Pending::default();
    let modes = [0o600, 0o640];
    let click = |pending: &mut Pending| {
        pending.toggle(&modes, 0o040);
        (pending.state(&modes, 0o040), pending.mode)
    };
    assert_eq!(pending.state(&modes, 0o040), Mixed);
    assert_eq!(click(&mut pending), (On, change(0o040, 0)));
    assert_eq!(click(&mut pending), (Off, change(0, 0o040)));
    assert_eq!(click(&mut pending), (Mixed, change(0, 0)));
}

#[test]
fn the_octal_field_follows_the_boxes_and_is_empty_while_mixed() {
    let mut pending = Pending::default();
    assert_eq!(pending.octal_text(&[0o100_644]), "0644");
    pending.toggle(&[0o100_644], 0o100);
    assert_eq!(pending.octal_text(&[0o100_644]), "0744");
    let mut mixed = Pending::default();
    assert_eq!(mixed.octal_text(&[0o600, 0o640]), "");
    mixed.toggle(&[0o600, 0o640], 0o040);
    assert_eq!(mixed.octal_text(&[0o600, 0o640]), "0640");
}

#[test]
fn a_typed_number_sets_the_boxes_and_keeps_only_differences() {
    let mut pending = Pending::default();
    let modes = [0o100_644];
    pending.type_octal(&modes, "4755");
    assert_eq!(pending.mode, change(0o4111, 0));
    assert_eq!(pending.state(&modes, 0o4000), On);
    assert_eq!(pending.octal_text(&modes), "4755");
    assert!(!pending.octal_is_invalid());
    pending.type_octal(&modes, "644");
    assert!(pending.is_empty());
    assert_eq!(pending.octal_text(&modes), "644", "as typed");
}

#[test]
fn an_incomplete_or_wrong_number_changes_no_box() {
    let mut pending = Pending::default();
    let modes = [0o644];
    pending.type_octal(&modes, "600");
    for text in ["6", "9999", ""] {
        pending.type_octal(&modes, text);
        assert!(pending.octal_is_invalid(), "{text}");
        assert_eq!(pending.octal_text(&modes), text);
        assert_eq!(pending.mode, change(0, 0o044), "the last number holds");
    }
    pending.toggle(&modes, 0o040);
    assert!(!pending.octal_is_invalid(), "a click takes the field back");
    assert_eq!(pending.octal_text(&modes), "0640");
}

#[test]
fn a_typed_number_changes_every_mixed_bit() {
    let mut pending = Pending::default();
    pending.type_octal(&[0o600, 0o640], "600");
    assert_eq!(pending.mode, change(0, 0o040));
}

#[test]
fn a_group_is_a_change_unless_all_have_it() {
    let mut pending = Pending::default();
    assert!(pending.is_empty());
    pending.choose_group(&[33, 33], 1000);
    assert_eq!(pending.group, Some(1000));
    assert!(!pending.is_empty());
    pending.choose_group(&[33, 33], 33);
    assert_eq!(pending.group, None);
    pending.choose_group(&[33, 1000], 33);
    assert_eq!(pending.group, Some(33), "the selection differs");
}

#[test]
fn a_choice_matching_the_selection_counts_only_when_it_reaches_inside() {
    let mut pending = Pending::default();
    let modes = [0o644];
    pending.toggle(&modes, 0o020);
    pending.toggle(&modes, 0o020);
    pending.toggle(&modes, 0o400);
    pending.toggle(&modes, 0o400);
    pending.choose_group(&[33], 33);
    let here = pending.permission_change(false);
    assert_eq!((here.mode, here.group), (change(0, 0), None));
    let inside = pending.permission_change(true);
    assert_eq!(
        (inside.mode, inside.group),
        (change(0o400, 0o020), Some(33))
    );
}

#[test]
fn untouched_and_released_bits_never_reach_inside() {
    let mut pending = Pending::default();
    assert_eq!(pending.permission_change(true).mode, change(0, 0));
    let mixed = [0o600, 0o640];
    for _ in 0..3 {
        pending.toggle(&mixed, 0o040);
    }
    assert_eq!(pending.permission_change(true).mode, change(0, 0));
}

#[test]
fn a_typed_number_reaches_inside_with_the_bits_it_names() {
    let mut pending = Pending::default();
    pending.type_octal(&[0o644], "644");
    assert_eq!(pending.permission_change(true).mode, change(0o644, 0o133));
    pending.type_octal(&[0o644], "0644");
    assert_eq!(pending.permission_change(true).mode, change(0o644, 0o7133));
}

#[test]
fn a_new_group_carries_the_chosen_bits_and_no_group_change_does_not() {
    let mut pending = Pending::default();
    pending.type_octal(&[0o4755], "4755");
    assert_eq!(pending.permission_change(false).mode, change(0, 0));
    pending.choose_group(&[33], 1000);
    assert_eq!(
        pending.permission_change(false).mode,
        change(0o4755, 0o3022)
    );
}

#[test]
fn what_was_chosen_adds_up_with_what_differs() {
    let mut pending = Pending::default();
    let modes = [0o600, 0o640];
    pending.toggle(&modes, 0o040);
    pending.toggle(&modes, 0o200);
    let both = pending.permission_change(true).mode;
    assert_eq!(both, change(0o040, 0o200));
}

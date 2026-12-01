//! The states of boxes that stand for one bit over several entries.

use super::model::Tri;
use fx_core::meta::ModeChange;

/// On when every mode has the bit, off when none has.
pub(super) fn shared_bit(modes: &[u32], bit: u32) -> Tri {
    let set = modes.iter().filter(|&&mode| mode & bit != 0).count();
    match set {
        0 => Tri::Off,
        n if n == modes.len() => Tri::On,
        _ => Tri::Mixed,
    }
}

/// The box of `bit` over `values` as it would be after applying `change`.
pub(super) fn state_of(change: ModeChange, values: &[u32], bit: u32) -> Tri {
    if change.set & bit != 0 {
        Tri::On
    } else if change.clear & bit != 0 {
        Tri::Off
    } else {
        shared_bit(values, bit)
    }
}

/// Where a click takes a box. One that started mixed goes on, off and back to "leave as it is".
pub(super) fn next(shown: Tri, original: Tri) -> Tri {
    match shown {
        Tri::Mixed => Tri::On,
        Tri::On => Tri::Off,
        Tri::Off if original == Tri::Mixed => Tri::Mixed,
        Tri::Off => Tri::On,
    }
}

/// A click on the box of `bit`; returns where it took the box.
pub(super) fn toggle_bit(change: &mut ModeChange, values: &[u32], bit: u32) -> Tri {
    let wanted = next(state_of(*change, values, bit), shared_bit(values, bit));
    force(change, values, bit, wanted);
    wanted
}

/// Keeps `wanted` only where it differs from the entries.
pub(super) fn force(change: &mut ModeChange, values: &[u32], bit: u32, wanted: Tri) {
    match wanted == shared_bit(values, bit) {
        true => record(change, bit, Tri::Mixed),
        false => record(change, bit, wanted),
    }
}

/// Keeps `wanted` whatever the entries have; mixed stands for "leave as it is".
pub(super) fn record(change: &mut ModeChange, bit: u32, wanted: Tri) {
    change.set &= !bit;
    change.clear &= !bit;
    match wanted {
        Tri::On => change.set |= bit,
        Tri::Off => change.clear |= bit,
        Tri::Mixed => {}
    }
}

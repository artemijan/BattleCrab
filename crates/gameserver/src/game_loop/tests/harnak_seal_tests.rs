//! Harnak Underground Ruins: the two seals after the Wraith's half HP.

use super::awakening_tests::{
    HARNAK, HARNAKS_WRAITH, HERMUNCUS, PLAYER, SEAL_CONTROL_DEVICE, cond, event_beside,
    started_at_cond_2, wraith_at_half_hp,
};
use super::*;

/// The Wraith at half HP: the seals are out.
fn seals_out() -> (World, UnboundedReceiver<bytes::Bytes>, i32, Vec<i32>) {
    let (mut world, rx) = started_at_cond_2();
    let id = wraith_at_half_hp(&mut world);
    advance_ticks(&mut world, 2);
    let seals = alive(&world, id, SEAL_CONTROL_DEVICE);
    assert_eq!(seals.len(), 2);
    (world, rx, id, seals)
}

/// J, fixed: a seal's first talk shows its release page, and releasing
/// both frees Hermuncus (Q10338 cond 3).
#[test]
fn releasing_both_seals_frees_hermuncus() {
    let (mut world, mut rx, id, seals) = seals_out();
    drain(&mut rx);
    first_talk(&mut world, PLAYER, seals[0]);
    assert_eq!(
        served_html(&mut rx).unwrap_or_default(),
        dist_page(
            "data/scripts/instances/HarnakUndergroundRuins/33548.html",
            seals[0]
        )
    );
    for &seal in &seals {
        event_beside(&mut world, seal, HARNAK, "activate_seal");
    }
    assert_eq!(cond(&world), Some(3));
    assert!(alive(&world, id, HARNAKS_WRAITH).is_empty(), "removeNpcs");
    advance_ticks(&mut world, 251);
    assert_eq!(alive(&world, id, HERMUNCUS).len(), 1);
}

/// J, fixed: each seal counts its own clock down, one step per line.
#[test]
fn each_seal_counts_its_clock_down() {
    let (mut world, _rx, _id, seals) = seals_out();
    advance_ticks(&mut world, 101);
    for &seal in &seals {
        assert_eq!(npc_var(&world, seal, "timerCount"), 1, "50 seconds said");
    }
    advance_ticks(&mut world, 100);
    for &seal in &seals {
        assert_eq!(npc_var(&world, seal, "timerCount"), 2, "40 seconds said");
    }
}

//! Harnak Underground Ruins: the two seals after the Wraith's half HP.

use super::awakening_tests::{
    HARNAK, HARNAKS_WRAITH, HERMUNCUS, KRAKIA_BATHUS, PLAYER, SEAL_CONTROL_DEVICE, at_the_wraith,
    cond, enter_harnak, event_beside, started_at_cond_2, strike_at,
};
use super::*;

/// The Wraith at half HP: the seals are out.
fn seals_out() -> (World, UnboundedReceiver<bytes::Bytes>, i32, Vec<i32>) {
    let (mut world, rx) = started_at_cond_2();
    let id = enter_harnak(&mut world);
    advance_ticks(&mut world, 101);
    world.instances.set_status(id, 2);
    world
        .instances
        .set_var(id, "waveNpcId", i64::from(KRAKIA_BATHUS));
    let wraith = at_the_wraith(&mut world, id);
    for hp in [70.0, 55.0, 45.0] {
        strike_at(&mut world, wraith, hp);
    }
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
    let count = |world: &World, seal: i32| {
        world
            .objects
            .get_component::<data::model::npc::Npc>(&seal)
            .and_then(|n| n.vars.get("timerCount").copied())
            .unwrap_or(0)
    };
    advance_ticks(&mut world, 101);
    for &seal in &seals {
        assert_eq!(count(&world, seal), 1, "50 seconds said");
    }
    advance_ticks(&mut world, 100);
    for &seal in &seals {
        assert_eq!(count(&world, seal), 2, "40 seconds said");
    }
}

//! Two boss timers that must not outlive their cause: an old wave chain of
//! Antharas, and the gatekeeper of a dead Venom.

use super::*;

use crate::game_loop::npc::bosses::antharas;

/// A beat from an earlier wave chain does nothing once a new chain is armed;
/// the new chain's own beat calls its pair.
#[test]
fn a_stale_antharas_wave_beat_spawns_nothing() {
    let (mut world, ..) = admin_world();
    let boss = NPC_OID + 120;
    register_npc_hp(&mut world, antharas::BEHEMOTH, "Monster", 85, 10_000.0);
    add_test_npc(
        &mut world,
        boss,
        antharas::ANTHARAS,
        "GrandBoss",
        85,
        0,
        0,
        0,
    );
    antharas::begin_waves(&mut world, boss);
    advance_ticks(&mut world, 100);
    antharas::begin_waves(&mut world, boss);

    // Five minutes from the first chain's start, and from the second's.
    advance_ticks(&mut world, 2900);
    assert!(
        world.npcs_with_id(antharas::BEHEMOTH).is_empty(),
        "the old chain's beat is inert"
    );
    advance_ticks(&mut world, 100);
    assert_eq!(world.npcs_with_id(antharas::BEHEMOTH).len(), 1);
}

/// The gatekeeper spawned at boot, before the global variables arrived: with
/// Venom dead, `start` takes him away as his `onSpawn` would have.
#[test]
fn venom_start_removes_the_gatekeeper_when_venom_is_dead() {
    const GATEKEEPER: i32 = 35506;
    for (venom_status, keepers) in [(0, 1), (1, 0)] {
        let (mut world, ..) = admin_world();
        register_npc_vitals(&mut world, GATEKEEPER, "Npc", 85, 1000.0, 100.0);
        crate::game_loop::npc::spawn::spawn_npc_at(&mut world, GATEKEEPER, 300, 0, -100, 0)
            .unwrap();
        crate::game_loop::upkeep::global_vars::set(&mut world, "VenomStatus", &venom_status);
        crate::scripts::ai::areas::rune::rune_castle::venom::start(&mut world);
        advance_ticks(&mut world, 1);
        assert_eq!(
            world.npcs_with_id(GATEKEEPER).len(),
            keepers,
            "VenomStatus {venom_status}"
        );
    }
}

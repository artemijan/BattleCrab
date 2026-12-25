//! Round 48 backlog, Attackable tail
//! (`parity-audit-2026-12-24-round48-backlog-ai.md`): `NpcAi.target` cleared
//! where Java clears an `Attackable`'s `_target`, the walk home's living-target
//! leg, and `Npc.isAutoAttackable` for an `Attackable` asker. Deterministic:
//! no roll decides an assertion, and no wall clock is read.

use super::*;
use data::model::components::space::Position;
use data::model::npc::{NpcAi, NpcIntention};

const ME: i32 = 4801;
const GUARD_ID: i32 = 41_800;
const MOB_ID: i32 = 41_801;
const GUARD_OID: i32 = NPC_OID + 4_800;
const GUARD2_OID: i32 = NPC_OID + 4_801;
const MOB: i32 = NPC_OID + 4_802;

fn ai_of(world: &World, npc: i32) -> NpcAi {
    *world.objects.get_component::<NpcAi>(&npc).unwrap()
}

pub(crate) fn aim(world: &mut World, npc: i32, target: i32) {
    world
        .objects
        .get_component_mut::<NpcAi>(&npc)
        .unwrap()
        .target = target;
}

/// A monster spawned at x 100 whose AI target is the player, dragged to
/// x 900, past `MaxDriftRange`.
fn drifted_world() -> World {
    let (mut world, ..) = combat_test_world();
    let _rx = ingame_caster(&mut world, 1, ME, 0, 0);
    add_test_npc(&mut world, MOB, MOB_ID, "Monster", 20, 100, 0, 0);
    world.objects.get_component_mut::<Position>(&MOB).unwrap().x = 900;
    aim(&mut world, MOB, ME);
    world
}

/// `thinkActive`'s walk home skips a mob whose AI target is a living,
/// visible creature; a hidden target, or none, sends it home.
#[test]
fn a_living_visible_target_keeps_a_drifted_mob_from_walking_home() {
    for (case, target, hidden, home) in [
        ("living target", ME, false, false),
        ("hidden target", ME, true, true),
        ("no target", 0, false, true),
    ] {
        let mut world = drifted_world();
        aim(&mut world, MOB, target);
        if hidden {
            world.objects.add_components(
                &ME,
                data::model::components::player::AdminFlags {
                    hidden: true,
                    ..Default::default()
                },
            );
        }
        ai::npc_ai_tick(&mut world);
        assert_eq!(
            ai_of(&world, MOB).intention == NpcIntention::MoveTo,
            home,
            "{case}"
        );
    }
}

/// A target id no longer in the world is no target: the mob walks home.
#[test]
fn a_target_gone_from_the_world_does_not_hold_the_mob() {
    let mut world = drifted_world();
    aim(&mut world, MOB, NPC_OID + 4_899);
    ai::npc_ai_tick(&mut world);
    assert_eq!(ai_of(&world, MOB).intention, NpcIntention::MoveTo);
}

/// The forget compares against the AI target, not the most hated: a mob
/// hating a player it never turned on keeps the grudge when the player
/// leaves its block.
#[test]
fn a_hated_player_who_is_not_the_target_is_no_forget() {
    let (mut world, ..) = combat_test_world();
    let _rx = ingame_caster(&mut world, 1, ME, 0, 0);
    add_test_npc(&mut world, MOB, MOB_ID, "Monster", 20, 100, 0, 0);
    add_hate(&mut world, MOB, ME, 100.0, 0.0);
    world.objects.get_component_mut::<Position>(&ME).unwrap().x = 3 * 2048 + 100;
    visibility::update_region(&mut world, ME);
    assert_eq!(hate_on(&world, MOB, ME), 100.0);
    assert_ne!(ai_of(&world, MOB).global_aggro, -25);
}

/// `switchRegion` with the NPC as the mover: a mob that walks out of its
/// target's block forgets it (`Attackable.setTarget(null)`: entry removed,
/// −25 calm on the emptied list).
#[test]
fn a_mob_walking_out_of_its_targets_block_forgets_it() {
    let (mut world, ..) = combat_test_world();
    let _rx = ingame_caster(&mut world, 1, ME, 0, 0);
    add_test_npc(&mut world, MOB, MOB_ID, "Monster", 20, 100, 0, 0);
    add_hate(&mut world, MOB, ME, 100.0, 0.0);
    aim(&mut world, MOB, ME);
    world.objects.get_component_mut::<Position>(&MOB).unwrap().x = 3 * 2048 + 100;
    visibility::update_npc_region(&mut world, MOB);
    let ai = ai_of(&world, MOB);
    assert_eq!(ai.target, 0);
    assert_eq!(ai.global_aggro, -25);
    assert_eq!(hate_on(&world, MOB, ME), 0.0);
}

/// A guard whose target is a monster that leaves the world (its corpse
/// decays) lets go of it (`removeVisibleObject` at the NPCs' AIs).
#[test]
fn a_despawned_target_is_forgotten_by_the_npc_holding_it() {
    let (mut world, ..) = combat_test_world();
    add_test_npc(&mut world, GUARD_OID, GUARD_ID, "Guard", 20, 0, 0, 0);
    add_test_npc(&mut world, MOB, MOB_ID, "Monster", 20, 200, 0, 0);
    add_hate(&mut world, GUARD_OID, MOB, 50.0, 0.0);
    aim(&mut world, GUARD_OID, MOB);
    crate::game_loop::npc::death::despawn_npc_by_oid(&mut world, MOB);
    let ai = ai_of(&world, GUARD_OID);
    assert_eq!(ai.target, 0);
    assert_eq!(ai.global_aggro, -25);
}

/// `Creature.teleToLocation`'s own `setTarget(null)`: the teleported mob
/// lets go of its target, and with the list emptied stands down.
#[test]
fn a_teleported_mob_drops_its_target_and_calms() {
    let mut world = drifted_world();
    add_hate(&mut world, MOB, ME, 100.0, 0.0);
    crate::game_loop::npc::relocate_npc(&mut world, MOB, 100, 0, 0, 0);
    let ai = ai_of(&world, MOB);
    assert_eq!(ai.target, 0);
    assert_eq!(ai.global_aggro, -25);
}

/// A guard and a passive monster, optionally sharing an NPC clan, with
/// `GuardAttackAggroMob` on.
fn guard_world(shared_clan: bool) -> World {
    let (mut world, ..) = combat_test_world();
    world.cfg.npc.guard_attack_aggro_mob = true;
    for (id, type_name) in [(GUARD_ID, "Guard"), (MOB_ID, "Monster")] {
        let mut t = data::npc_data::default_template(id);
        t.type_name = type_name.into();
        t.level = 20;
        t.base_hp_max = 500.0;
        t.collision_radius = 10.0;
        if shared_clan {
            t.clans = vec!["town".into()];
        }
        world.data.npc_data.insert_for_test(t);
    }
    // A player about keeps the region thinking.
    let _rx = ingame_caster(&mut world, 1, ME, 900, 0);
    add_test_npc(&mut world, GUARD_OID, GUARD_ID, "Guard", 20, 0, 0, 0);
    add_test_npc(&mut world, MOB, MOB_ID, "Monster", 20, 300, 0, 0);
    world
}

/// `Npc.isAutoAttackable` for an `Attackable` asker:
/// `!isInMyClan && (isChaos || getHating(this) > 0)`.
#[test]
fn a_guard_may_attack_only_a_monster_it_hates_outside_its_clan() {
    use crate::game_loop::combat::target::attackable::is_auto_attackable;
    let mut world = guard_world(false);
    assert!(!is_auto_attackable(&world, GUARD_OID, MOB), "unhated");
    add_hate(&mut world, GUARD_OID, MOB, 5.0, 0.0);
    assert!(is_auto_attackable(&world, GUARD_OID, MOB), "hated");

    let mut world = guard_world(true);
    add_hate(&mut world, GUARD_OID, MOB, 5.0, 0.0);
    assert!(
        !is_auto_attackable(&world, GUARD_OID, MOB),
        "hated, but in the guard's clan"
    );
}

/// `guard_mob_scan` (`GuardAttackAggroMob`): a hated monster that shares the
/// guard's clan is not taken, so no guard around is drawn in.
#[test]
fn a_guards_scan_spares_a_hated_monster_of_its_clan() {
    for shared in [false, true] {
        let mut world = guard_world(shared);
        add_test_npc(&mut world, GUARD2_OID, GUARD_ID, "Guard", 20, -100, 0, 0);
        for g in [GUARD_OID, GUARD2_OID] {
            world
                .objects
                .get_component_mut::<NpcAi>(&g)
                .unwrap()
                .global_aggro = 0;
        }
        add_hate(&mut world, GUARD_OID, MOB, 5.0, 0.0);
        ai::npc_ai_tick(&mut world);
        assert_eq!(
            hate_on(&world, GUARD2_OID, MOB) > 0.0,
            !shared,
            "shared clan {shared}"
        );
    }
}

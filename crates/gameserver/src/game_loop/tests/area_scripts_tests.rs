//! `ai/areas` — Toma's wandering spawn, the small combat scripts and
//! Eilhalder von Hellmann's night walk.

use super::*;

use crate::game_loop::npc::area::{self, TOMA};
use crate::game_loop::quests;

const TOMA_LOCS: [(i32, i32, i32); 3] = [
    (151680, -174891, -1782),
    (154153, -220105, -3402),
    (178834, -184336, -355),
];

/// Toma is script-owned (not in the spawn data): boot places exactly one at
/// one of his three haunts, and the 30-minute beat moves him — never
/// duplicates him.
#[test]
fn toma_spawns_at_boot_and_relocates_without_duplicating() {
    let (mut world, _db, _l) = combat_test_world();
    register_npc_kind(&mut world, TOMA, "Folk");

    area::spawn_at_boot(&mut world);
    let at_boot = insert_positions_for(&mut world, TOMA);
    assert_eq!(at_boot.len(), 1, "exactly one Toma after boot");
    assert!(TOMA_LOCS.contains(&at_boot[0]), "on a known haunt");

    // The beat fires (directly — the scheduled path is the same fn).
    for _ in 0..5 {
        area::relocate_toma(&mut world);
        let now = insert_positions_for(&mut world, TOMA);
        assert_eq!(now.len(), 1, "relocation never duplicates him");
        assert!(TOMA_LOCS.contains(&now[0]));
    }
}

// ---------------------------------------------------------------------------
// Slice 2 — the small combat scripts
// ---------------------------------------------------------------------------

/// Cave Maiden: a 20% kill proc swaps the corpse for a Banshee set on the
/// killer (Pytan/Knoriks is the same script shape at 5%).
#[test]
fn cave_maiden_kill_can_spring_a_banshee() {
    let (mut world, _db, _l) = combat_test_world();
    const CAVE_MAIDEN: i32 = 20134;
    const BANSHEE: i32 = 20412;
    for id in [CAVE_MAIDEN, BANSHEE] {
        world
            .data
            .npc_data
            .insert_for_test(crate::data::npc_data::default_template(id));
    }
    add_test_npc(&mut world, NPC_OID, CAVE_MAIDEN, "Monster", 40, 100, 0, 0);
    let _rx = ingame_player(&mut world, 1, 5001, 60, 0, 0);

    // Roll under 20 → the proc fires.
    world.force_roll(10);
    quests::notify_kill(&mut world, 5001, NPC_OID, CAVE_MAIDEN, false);
    assert_eq!(npc_count(&mut world, BANSHEE), 1, "banshee sprang");
    assert_eq!(npc_count(&mut world, CAVE_MAIDEN), 0, "corpse consumed");
}

/// Plains of Dion: interrupting a duelist calls every idle clansman in help
/// range onto the attacker — and only once per lizardman.
#[test]
fn plains_of_dion_calls_the_clan() {
    let (mut world, _db, _l) = combat_test_world();
    const SUPPLIER: i32 = 21104;
    let mut t = crate::data::npc_data::default_template(SUPPLIER);
    t.clan_help_range = 1000;
    world.data.npc_data.insert_for_test(t);

    add_test_npc(&mut world, NPC_OID, SUPPLIER, "Monster", 40, 100, 0, 0);
    add_test_npc(&mut world, NPC_OID + 1, SUPPLIER, "Monster", 40, 300, 0, 0);
    let _rx = ingame_player(&mut world, 1, 5001, 60, 0, 0);

    quests::notify_attack(&mut world, 5001, NPC_OID, SUPPLIER, None, false);
    let helper_hates = world
        .objects
        .get_component::<AggroList>(&(NPC_OID + 1))
        .is_some_and(|a| a.0.contains_key(&5001));
    assert!(helper_hates, "the idle clansman joins in");
}

/// Eilhalder von Hellmann: night spawns him, daybreak despawns him — unless
/// he is mid-fight, in which case the 30 s retry keeps checking.
#[test]
fn eilhalder_walks_at_night_and_vanishes_by_day() {
    let (mut world, _db, _l) = combat_test_world();
    use crate::game_loop::npc::area::{self, EILHALDER};
    world
        .data
        .npc_data
        .insert_for_test(crate::data::npc_data::default_template(EILHALDER));

    area::eilhalder_on_day_night_change(&mut world, true);
    assert_eq!(npc_count(&mut world, EILHALDER), 1, "night: he walks");

    area::eilhalder_on_day_night_change(&mut world, false);
    assert_eq!(npc_count(&mut world, EILHALDER), 0, "day: gone");

    // Night again, but this time he is fighting at daybreak.
    area::eilhalder_on_day_night_change(&mut world, true);
    let oid = find_npc_object_id(&mut world, EILHALDER).unwrap();
    let mut aggro = AggroList::default();
    aggro.0.insert(
        5001,
        model::npc::AggroInfo {
            hate: 100.0,
            damage: 0.0,
        },
    );
    world.objects.add_components(&oid, aggro);
    area::eilhalder_on_day_night_change(&mut world, false);
    assert_eq!(npc_count(&mut world, EILHALDER), 1, "fighting: he stays");

    // Fight over → the retry removes him.
    world
        .objects
        .get_component_mut::<AggroList>(&oid)
        .unwrap()
        .0
        .clear();
    area::handle_eilhalder_despawn_retry(&mut world);
    assert_eq!(
        npc_count(&mut world, EILHALDER),
        0,
        "retry finishes the job"
    );
}

/// **A pet's kill sends the avenger after the pet, not its owner.** Java's
/// `onKill(npc, killer, isSummon)` picks
/// `isSummon ? killer.getServitors()… : killer` for `addAttackPlayerDesire`;
/// aiming at the owner instead would send the banshee across the map at
/// whoever was standing behind the pet.
#[test]
fn a_summons_kill_points_the_avenger_at_the_summon() {
    use crate::model::npc::AggroList;
    const CAVE_MAIDEN: i32 = 20134;
    const BANSHEE: i32 = 20412;
    let (mut world, _db, _l) = combat_test_world();
    for id in [CAVE_MAIDEN, BANSHEE] {
        world
            .data
            .npc_data
            .insert_for_test(crate::data::npc_data::default_template(id));
    }
    add_test_npc(&mut world, NPC_OID, CAVE_MAIDEN, "Monster", 40, 100, 0, 0);
    let _rx = ingame_player(&mut world, 1, 5001, 60, 0, 0);
    // Give the player a servitor standing further off. The link is what
    // `killing_playable` resolves through; the NPC only has to exist.
    const SERVITOR_NPC: i32 = 14870;
    world
        .data
        .npc_data
        .insert_for_test(crate::data::npc_data::default_template(SERVITOR_NPC));
    add_test_npc(
        &mut world,
        NPC_OID + 5,
        SERVITOR_NPC,
        "Servitor",
        40,
        300,
        0,
        0,
    );
    let servitor = NPC_OID + 5;
    world.objects.add_components(
        &5001,
        model::components::summons::SummonRef {
            servitor: Some(servitor),
            pet: None,
        },
    );

    world.force_roll(10); // under 20 → the proc fires
    quests::notify_kill(&mut world, 5001, NPC_OID, CAVE_MAIDEN, true);

    let banshee = *npcs_of(&mut world, BANSHEE)
        .first()
        .expect("banshee sprang");
    // `addAttackPlayerDesire` seeds the hate list, which is what the AI reads.
    let hated = |world: &World, npc: i32| -> Vec<i32> {
        world
            .objects
            .get_component::<AggroList>(&npc)
            .map(|a| a.0.keys().copied().collect())
            .unwrap_or_default()
    };
    assert_eq!(
        hated(&world, banshee),
        vec![servitor],
        "the banshee goes for the servitor that landed the kill, not its owner"
    );

    // The same kill by the player themselves targets the player.
    add_test_npc(
        &mut world,
        NPC_OID + 1,
        CAVE_MAIDEN,
        "Monster",
        40,
        100,
        0,
        0,
    );
    world.force_roll(10);
    quests::notify_kill(&mut world, 5001, NPC_OID + 1, CAVE_MAIDEN, false);
    let second = npcs_of(&mut world, BANSHEE)
        .into_iter()
        .find(|&o| o != banshee)
        .expect("a second banshee");
    assert_eq!(
        hated(&world, second),
        vec![5001],
        "…and after the player when the player struck"
    );
}

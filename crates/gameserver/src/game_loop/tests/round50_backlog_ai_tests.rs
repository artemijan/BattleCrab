//! Round 50 backlog, `isAutoAttackable` class tail
//! (`parity-audit-2026-12-24-round50-backlog-ai.md`): `VillageMaster`,
//! `SiegeFlag` and `UCTower`, then the sweep over every `instance/*.java`
//! override (`Tower`, `Artefact`, `Defender`, `FortCommander`, `FriendlyMob`,
//! `Npc`'s `isTargetable`, and the `canBeAttacked` answers). Deterministic:
//! no roll and no wall clock is read.

use super::*;
use crate::game_loop::combat::target::{
    attackable::is_auto_attackable, attackable::npc_can_be_attacked,
};

const ME: i32 = 5001;
const MOB_ID: i32 = 50_900;
const NPC_ID: i32 = 50_901;
const MOB: i32 = NPC_OID + 5_000;
const NPC: i32 = NPC_OID + 5_001;
const SUMMON: i32 = NPC_OID + 5_002;
const CASTLE: i32 = 5;

fn world_with_me() -> World {
    let (mut world, ..) = combat_test_world();
    let _rx = ingame_caster(&mut world, 1, ME, 0, 0);
    world
}

fn add_summon(world: &mut World) {
    add_test_npc(world, SUMMON, 12077, "Servitor", 5, 50, 50, 0);
    world.objects.add_components(
        &SUMMON,
        data::model::components::summons::ServitorOf {
            owner_object_id: ME,
            reference_skill: 0,
            expires_at_tick: u64::MAX,
            life_time_secs: 0,
            following: false,
            defending: false,
            consume_item_id: 0,
            consume_item_count: 0,
            next_consume_tick: u64::MAX,
            summon_points: 0,
        },
    );
}

/// `VillageMaster.isAutoAttackable`: `attacker.isMonster()` → true, like a
/// merchant; a player gets the plain NPC's answer (no).
#[test]
fn a_village_master_is_open_to_a_monster() {
    let mut world = world_with_me();
    add_test_npc(&mut world, MOB, MOB_ID, "Monster", 20, 100, 0, 0);
    add_test_npc(&mut world, NPC, NPC_ID, "VillageMaster", 20, 200, 0, 0);
    assert!(is_auto_attackable(&world, MOB, NPC));
    assert!(!is_auto_attackable(&world, ME, NPC));
}

/// `SiegeFlag.isAutoAttackable` / `canBeAttacked`: `!isInvul()`, for a
/// player, a monster and a summon alike; an invulnerable flag is shut to all.
#[test]
fn a_siege_flag_is_open_to_anyone_while_not_invul() {
    let mut world = world_with_me();
    add_summon(&mut world);
    add_test_npc(&mut world, MOB, MOB_ID, "Monster", 20, 100, 0, 0);
    // The HQ template (35062) is typed `Monster`.
    add_test_npc(&mut world, NPC, NPC_ID, "Monster", 1, 200, 0, 0);
    let mut siege = data::model::siege::Siege::new(CASTLE);
    siege.add_flag(700, NPC);
    world.sieges.insert(CASTLE, siege);

    for attacker in [ME, MOB, SUMMON] {
        assert!(is_auto_attackable(&world, attacker, NPC), "{attacker}");
    }
    assert!(npc_can_be_attacked(&world, NPC));

    world.objects.add_components(
        &NPC,
        data::model::components::player::AdminFlags {
            invul: true,
            ..Default::default()
        },
    );
    for attacker in [ME, MOB, SUMMON] {
        assert!(!is_auto_attackable(&world, attacker, NPC), "{attacker}");
    }
    assert!(!npc_can_be_attacked(&world, NPC));
}

/// `Tower`, `Artefact`, `Defender` and `FortCommander` answer without
/// `super`: a guard that hates one does not find it open (no siege runs).
#[test]
fn the_classes_without_super_ignore_an_attackables_hate() {
    for (i, type_name) in [
        "ControlTower",
        "FlameTower",
        "Artefact",
        "Defender",
        "FortCommander",
    ]
    .into_iter()
    .enumerate()
    {
        let mut world = world_with_me();
        add_test_npc(&mut world, MOB, MOB_ID, "Guard", 20, 100, 0, 0);
        add_test_npc(
            &mut world,
            NPC,
            NPC_ID + 1 + i as i32,
            type_name,
            20,
            200,
            0,
            0,
        );
        add_hate(&mut world, MOB, NPC, 50.0, 10.0);
        assert!(!is_auto_attackable(&world, MOB, NPC), "{type_name}");
    }
}

/// `Tower.canBeAttacked`: while its castle's siege runs, for anyone — the
/// Ctrl-attack gate. Outside the siege it is shut.
#[test]
fn a_siege_tower_can_be_attacked_while_its_siege_runs() {
    let mut world = world_with_me();
    insert_siege_zone(&mut world, CASTLE, 0, 1000, -1000, 1000);
    add_test_npc(&mut world, NPC, NPC_ID, "ControlTower", 20, 200, 0, 0);
    world.cfg.npc.alt_attackable_npcs = false;
    world.sieges.insert(CASTLE, siege_with_attacker(CASTLE));
    assert!(!npc_can_be_attacked(&world, NPC));
    world.sieges.get_mut(&CASTLE).unwrap().in_progress = true;
    assert!(npc_can_be_attacked(&world, NPC));
    // `isAutoAttackable` stays the attackers' alone: a clanless player is
    // not one.
    assert!(!is_auto_attackable(&world, ME, NPC));
}

/// `UCTower.canBeAttacked`: `return true`, whatever `AltAttackableNpcs`.
#[test]
fn a_coliseum_tower_can_always_be_attacked() {
    let mut world = world_with_me();
    add_test_npc(&mut world, NPC, NPC_ID, "UCTower", 20, 200, 0, 0);
    world.cfg.npc.alt_attackable_npcs = false;
    assert!(npc_can_be_attacked(&world, NPC));
}

/// `FriendlyMob.isAutoAttackable`: a player only while its reputation is
/// below zero.
#[test]
fn a_friendly_mob_is_open_to_a_pk_only() {
    let mut world = world_with_me();
    add_test_npc(&mut world, NPC, NPC_ID, "FriendlyMob", 20, 200, 0, 0);
    assert!(!is_auto_attackable(&world, ME, NPC));
    world
        .objects
        .get_component_mut::<model::Player>(&ME)
        .unwrap()
        .reputation = -100;
    assert!(is_auto_attackable(&world, ME, NPC));
}

/// `Npc.isAutoAttackable`'s `!isTargetable()` closes the
/// `_isAutoAttackable` leg too: a player finds an untargetable monster shut,
/// while a summon still takes it ("Summons can attack NPCs." comes first).
#[test]
fn an_untargetable_monster_is_shut_to_a_player() {
    let mut world = world_with_me();
    add_summon(&mut world);
    let mut t = data::npc_data::default_template(MOB_ID);
    t.type_name = "Monster".into();
    t.targetable = false;
    world.data.npc_data.insert_for_test(t);
    add_test_npc(&mut world, MOB, MOB_ID, "Monster", 20, 100, 0, 0);
    assert!(!is_auto_attackable(&world, ME, MOB));
    assert!(is_auto_attackable(&world, SUMMON, MOB));
}

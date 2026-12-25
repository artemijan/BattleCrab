//! Round 51 backlog, UCTower and Door damage tail
//! (`parity-audit-2026-12-24-round51-backlog-ai.md`): `UCTower.reduceCurrentHp`
//! in full, `Artefact.reduceCurrentHp`, `Door.reduceCurrentHp`'s wall gate and
//! `DoorStatus`, and `Door.isAutoAttackable` for a script-attackable door.
//! Deterministic: no roll and no wall clock is read.

use super::*;
use crate::data::door_data::DoorOpenMethod;
use crate::game_loop::combat::{DamageHit, apply_door_damage, apply_physical_damage};
use crate::model::components::player::AdminFlags;
use crate::model::components::stats::Vitals;
use crate::model::door::Door;
use crate::network::server_packets::sm_ids;

const ME: i32 = 5101;
const NPC_ID: i32 = 50_951;
const NPC: i32 = NPC_OID + 5_101;
const GATE: i32 = 24_190_051;

fn world_with_me() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = combat_test_world();
    let rx = ingame_caster(&mut world, 1, ME, 0, 0);
    (world, rx)
}

/// A red Coliseum tower (team 2) of a registered arena, and `ME` on `team`.
fn coliseum_tower(world: &mut World, my_team: u8) {
    add_test_npc(world, NPC, NPC_ID, "UCTower", 45, 100, 0, 0);
    world
        .objects
        .get_component_mut::<model::npc::Npc>(&NPC)
        .unwrap()
        .team = 2;
    world
        .objects
        .get_component_mut::<model::Player>(&ME)
        .unwrap()
        .team = my_team;
    let mut arena = crate::model::event::ColiseumState::default();
    arena.teams[1].tower = Some(NPC);
    world.events.underground_coliseum.arenas.push(arena);
}

fn hp(world: &World, oid: i32) -> f64 {
    world.objects.get_component::<Vitals>(&oid).unwrap().cur_hp
}

fn system_messages(rx: &mut UnboundedReceiver<bytes::Bytes>) -> usize {
    drain(rx)
        .iter()
        .filter(|p| p[0] == server_packets::opcodes::SYSTEM_MESSAGE)
        .count()
}

/// `UCTower.reduceCurrentHp`: an enemy's hit comes off the HP whole — under
/// `//invul` too — with no damage message and no hate.
#[test]
fn a_coliseum_tower_takes_the_raw_hit_without_a_message() {
    let (mut world, mut rx) = world_with_me();
    coliseum_tower(&mut world, 1);
    world.objects.add_components(
        &NPC,
        AdminFlags {
            invul: true,
            ..Default::default()
        },
    );
    let start = hp(&world, NPC);
    drain(&mut rx);
    apply_physical_damage(&mut world, ME, NPC, 30.0, DamageHit::default());
    assert_eq!(hp(&world, NPC), start - 30.0);
    assert_eq!(system_messages(&mut rx), 0, "no damage message");
    assert!(
        world
            .objects
            .get_component::<model::npc::AggroList>(&NPC)
            .is_none_or(|a| !a.0.contains_key(&ME)),
        "no hate"
    );
}

/// `attacker.getTeam() == getTeam()`: its own team's hit does nothing.
#[test]
fn a_coliseum_tower_ignores_its_own_team() {
    let (mut world, mut rx) = world_with_me();
    coliseum_tower(&mut world, 2);
    let start = hp(&world, NPC);
    drain(&mut rx);
    apply_physical_damage(&mut world, ME, NPC, 30.0, DamageHit::default());
    assert_eq!(hp(&world, NPC), start);
    assert_eq!(system_messages(&mut rx), 0);
}

/// `if (amountValue < getCurrentHp()) setCurrentHp(…) else doDie(attacker)`:
/// a hit just short of the HP leaves a sliver standing (the generic path's
/// `< 0.5` death does not apply), and a hit equal to it fells the tower.
#[test]
fn a_coliseum_tower_falls_only_to_a_hit_of_its_whole_hp() {
    let (mut world, _rx) = world_with_me();
    coliseum_tower(&mut world, 1);
    let start = hp(&world, NPC);
    apply_physical_damage(&mut world, ME, NPC, start - 0.25, DamageHit::default());
    assert!(!game_loop::helpers::is_dead(&world, NPC));
    assert!((hp(&world, NPC) - 0.25).abs() < 1e-9);
    apply_physical_damage(&mut world, ME, NPC, 0.25, DamageHit::default());
    assert!(game_loop::helpers::is_dead(&world, NPC));
    assert!(
        world.events.underground_coliseum.arenas[0].teams[1]
            .tower
            .is_none(),
        "UCTower.doDie"
    );
}

/// `Artefact.reduceCurrentHp` is empty: no HP cut, no damage message.
#[test]
fn an_artefact_takes_no_damage() {
    let (mut world, mut rx) = world_with_me();
    add_test_npc(&mut world, NPC, NPC_ID, "Artefact", 80, 100, 0, 0);
    let start = hp(&world, NPC);
    drain(&mut rx);
    apply_physical_damage(&mut world, ME, NPC, 30.0, DamageHit::default());
    assert_eq!(hp(&world, NPC), start);
    assert_eq!(system_messages(&mut rx), 0);
}

fn door_hp(world: &World, door: i32) -> i32 {
    world
        .objects
        .get_component::<Door>(&door)
        .unwrap()
        .current_hp
}

/// `Door.reduceCurrentHp`: a wall's refused hit never reaches
/// `Creature.reduceCurrentHp`, so no damage message either.
#[test]
fn a_wall_refuses_a_player_without_a_message() {
    let (mut world, _tx, _db, _l) = test_world();
    let mut t = test_door(GATE, DoorOpenMethod::None);
    t.is_wall = true;
    let door = crate::game_loop::npc::doors::spawn_door_for_test(&mut world, t);
    let mut rx = ingame_player(&mut world, 1, ME, 50, 0, -100);
    drain(&mut rx);
    apply_door_damage(&mut world, ME, door, 300, DamageHit::default());
    assert_eq!(door_hp(&world, door), 1000);
    assert!(!has_sm(&drain(&mut rx), sm_ids::YOU_HIT_FOR_S1_DAMAGE));
}

/// `DoorStatus` is `CreatureStatus`: a door under `//invul` keeps its HP,
/// and the attacker still gets the damage message.
#[test]
fn an_invul_door_keeps_its_hp() {
    let (mut world, _tx, _db, _l) = test_world();
    let door = crate::game_loop::npc::doors::spawn_door_for_test(
        &mut world,
        test_door(GATE, DoorOpenMethod::None),
    );
    world.objects.add_components(
        &door,
        AdminFlags {
            invul: true,
            ..Default::default()
        },
    );
    let mut rx = ingame_player(&mut world, 1, ME, 50, 0, -100);
    drain(&mut rx);
    apply_door_damage(&mut world, ME, door, 300, DamageHit::default());
    assert_eq!(door_hp(&world, door), 1000);
    assert_eq!(system_messages(&mut rx), 1, "the damage message");
}

/// `Door.isAutoAttackable`: `if (_isAttackableDoor) return true;`, broken or
/// not. A swing that lands on it once it is broken drops (`isDead()`).
#[test]
fn a_broken_script_door_stays_attackable_but_takes_no_swing() {
    let (mut world, _tx, _db, _l) = test_world();
    let door = crate::game_loop::npc::doors::spawn_door_for_test(
        &mut world,
        test_door(GATE, DoorOpenMethod::None),
    );
    world
        .objects
        .add_components(&door, crate::model::door::AttackableDoor);
    let mut rx = ingame_player(&mut world, 1, ME, 50, 0, -100);
    world
        .objects
        .get_component_mut::<Door>(&door)
        .unwrap()
        .current_hp = 0;
    assert!(game_loop::siege::attackable_door(&world, ME, door));
    drain(&mut rx);
    game_loop::combat::handle_attack_hit(&mut world, ME, door, 300, false, false, 0);
    assert_eq!(system_messages(&mut rx), 0, "no damage message");
}

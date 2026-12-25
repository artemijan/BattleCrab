//! Parity round 12: the area sweeps see doors and static objects, as Java's
//! `forEachVisibleObjectInRange(…, Creature.class, …)` does, and the affect
//! object decides whether one is taken.

use super::*;
use crate::game_loop::skills::affect::targets_affected;
use data::door_data::DoorOpenMethod;
use data::model::skill::Skill;
use data::model::skill::target::{AffectObject, AffectScope, TargetType};

const CASTER: i32 = 2001;

/// An area skill shaped per case: bad unless the test makes it good.
fn sweep(scope: AffectScope, object: AffectObject, range: i32) -> Skill {
    Skill {
        id: 9901,
        level: 1,
        name: "Test sweep".into(),
        target_type: TargetType::Enemy,
        effect_point: -100,
        affect_scope: scope,
        affect_object: object,
        affect_range: range,
        ..Default::default()
    }
}

/// Castle 3's siege running over the whole test area.
fn siege_on(world: &mut World) {
    insert_siege_zone(world, 3, -1000, 1000, -1000, 1000);
    let mut siege = model::siege::Siege::new(3);
    siege.in_progress = true;
    world.sieges.insert(3, siege);
}

/// **A `NOT_FRIEND` area skill hits the siege gate beside its target.** The
/// gate at (100, 0) is a `Creature` in Java's sweep and `isAutoAttackable` for
/// a player while the siege runs; out of a siege it is not, and the sweep
/// passes it by. `Range` around a monster and `PointBlank` around the caster
/// alike.
#[test]
fn round12_a_not_friend_sweep_hits_a_siege_gate() {
    let (mut world, _db, _l) = cast_test_world();
    let _out = ingame_caster(&mut world, 1, CASTER, 0, 0);
    let mob = NPC_OID;
    add_test_npc(&mut world, mob, 20001, "Monster", 5, 50, 0, 0);
    let gate = crate::game_loop::npc::doors::spawn_door_for_test(
        &mut world,
        test_door(9101, DoorOpenMethod::None),
    );
    let range = sweep(AffectScope::Range, AffectObject::NotFriend, 300);
    let point_blank = sweep(AffectScope::PointBlank, AffectObject::NotFriend, 300);

    let hit = targets_affected(&mut world, CASTER, mob, &range);
    assert!(hit.contains(&mob));
    assert!(!hit.contains(&gate), "no siege: the gate is not attackable");

    siege_on(&mut world);
    let hit = targets_affected(&mut world, CASTER, mob, &range);
    assert!(hit.contains(&mob) && hit.contains(&gate), "{hit:?}");
    assert!(
        targets_affected(&mut world, CASTER, CASTER, &point_blank).contains(&gate),
        "point blank around the caster"
    );
}

/// **A monster's `NOT_FRIEND` sweep spares the gate.** `Door.isAutoAttackable`
/// opens with "Doors can't be attacked by NPCs", siege or not.
#[test]
fn round12_a_monsters_not_friend_sweep_spares_the_gate() {
    let (mut world, _db, _l) = cast_test_world();
    let _out = ingame_caster(&mut world, 1, CASTER, 0, 0);
    let mob = NPC_OID;
    add_test_npc(&mut world, mob, 20001, "Monster", 5, 50, 0, 0);
    let gate = crate::game_loop::npc::doors::spawn_door_for_test(
        &mut world,
        test_door(9101, DoorOpenMethod::None),
    );
    siege_on(&mut world);

    let point_blank = sweep(AffectScope::PointBlank, AffectObject::NotFriend, 300);
    assert!(!targets_affected(&mut world, mob, mob, &point_blank).contains(&gate));
    assert!(
        !crate::game_loop::combat::target::attackable::is_auto_attackable(&world, mob, gate),
        "an NPC never auto-attacks a door"
    );
    assert!(crate::game_loop::combat::target::attackable::is_auto_attackable(&world, CASTER, gate));
}

/// **A `FRIEND` sweep takes a door the caster may not attack, but not a
/// breached one.** `Friend.checkAffectedObject` ends in
/// `!target.isAutoAttackable(player)` for anything that is not a monster, and
/// a breached door is dead.
#[test]
fn round12_a_friend_sweep_takes_a_standing_door() {
    let (mut world, _db, _l) = cast_test_world();
    let _out = ingame_caster(&mut world, 1, CASTER, 0, 0);
    let door = crate::game_loop::npc::doors::spawn_door_for_test(
        &mut world,
        test_door(9101, DoorOpenMethod::None),
    );
    let mut breached = test_door(9102, DoorOpenMethod::None);
    breached.y = 50;
    let breached = crate::game_loop::npc::doors::spawn_door_for_test(&mut world, breached);
    world
        .objects
        .get_component_mut::<model::door::Door>(&breached)
        .unwrap()
        .current_hp = 0;

    let mut heal = sweep(AffectScope::PointBlank, AffectObject::Friend, 300);
    heal.effect_point = 100;
    heal.target_type = TargetType::Self_;
    let hit = targets_affected(&mut world, CASTER, CASTER, &heal);
    assert!(hit.contains(&door), "{hit:?}");
    assert!(!hit.contains(&breached));
}

/// **`RANGE_SORT_BY_HP` reads a door's HP off the door.** A gate at half HP
/// sorts ahead of a monster at full HP.
#[test]
fn round12_range_sort_by_hp_reads_a_doors_hp() {
    let (mut world, _db, _l) = cast_test_world();
    let _out = ingame_caster(&mut world, 1, CASTER, 0, 0);
    let mob = NPC_OID;
    add_test_npc(&mut world, mob, 20001, "Monster", 5, 50, 0, 0);
    let gate = crate::game_loop::npc::doors::spawn_door_for_test(
        &mut world,
        test_door(9101, DoorOpenMethod::None),
    );
    world
        .objects
        .get_component_mut::<model::door::Door>(&gate)
        .unwrap()
        .current_hp = 500;
    let skill = sweep(AffectScope::RangeSortByHp, AffectObject::All, 300);
    let hit = targets_affected(&mut world, CASTER, mob, &skill);
    let pos = |oid| hit.iter().position(|&o| o == oid);
    assert!(
        matches!((pos(gate), pos(mob)), (Some(g), Some(m)) if g < m),
        "{hit:?}"
    );
}

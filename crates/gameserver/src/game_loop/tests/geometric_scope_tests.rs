use super::*;
use commons::number::ToNumber;

use crate::game_loop::skills::affect::targets_affected;
use data::model::skill::Skill;
use data::model::skill::target::{AffectObject, AffectScope, OperateType, TargetType};

const CASTER: i32 = 2001;
const CID: u32 = 1;

/// `fan_range` is `unk;startDegree;radius;angle`.
fn geo_skill(scope: AffectScope, fan_range: [i32; 4], affect_range: i32) -> Skill {
    Skill {
        id: 9100,
        name: "Geo test".into(),
        operate_type: OperateType::Active,
        target_type: TargetType::Enemy,
        effect_point: -100,
        cast_range: 900,
        effect_range: 1000,
        affect_scope: scope,
        affect_object: AffectObject::NotFriend,
        affect_range,
        fan_range,
        ..Default::default()
    }
}

fn swept(heading: i32, skill: &Skill, primary: usize, mobs: &[(i32, i32)]) -> Vec<usize> {
    let (mut world, _db, _l) = cast_test_world();
    let _out = ingame_caster(&mut world, CID, CASTER, 0, 0);
    let oid = |i: usize| NPC_OID + i.to_i32();
    for (i, &(x, y)) in mobs.iter().enumerate() {
        add_test_npc(&mut world, oid(i), 20001, "Monster", 5, x, y, 0);
    }
    world.position_mut(CASTER).heading = heading;
    let hit = targets_affected(&mut world, CASTER, oid(primary), skill);
    (0..mobs.len()).filter(|&i| hit.contains(&oid(i))).collect()
}

fn heading_units(deg: f64) -> i32 {
    (deg * 182.044_444_444).round().to_i32()
}

/// The fan's geometry applies to the primary target too, unlike the radius and
/// group scopes.
#[test]
fn a_fan_sweeps_the_arc_ahead_within_its_radius() {
    let skill = geo_skill(AffectScope::Fan, [0, 0, 200, 180], 200);
    for (label, primary, mobs, hit) in [
        (
            "behind",
            0,
            &[(100, 0), (120, 40), (-100, 0)][..],
            &[0, 1][..],
        ),
        (
            "past the radius",
            0,
            &[(100, 0), (150, 0), (600, 0)],
            &[0, 1],
        ),
        ("the primary behind", 1, &[(100, 0), (-100, 0)], &[0]),
    ] {
        assert_eq!(swept(0, &skill, primary, mobs), hit, "{label}");
    }
}

/// The fan's angle test does not wrap around: a heading of 350° misses a target
/// at bearing 10°. This is intended.
#[test]
fn fan_angle_seam_quirk_is_java_faithful() {
    let skill = geo_skill(AffectScope::Fan, [0, 0, 200, 180], 200);
    let mob = [(98, 17)];
    let at_350 = swept(heading_units(350.0), &skill, 0, &mob);
    assert!(at_350.is_empty(), "|10 − 350| = 340 > 90: missed");
    let near_seam = swept(heading_units(30.0), &skill, 0, &mob);
    assert_eq!(
        near_seam,
        [0],
        "|10 − 30| = 20 ≤ 90: hit away from the seam"
    );
}

/// The fan's half angle is an integer division: a 35° fan tests against 17°.
#[test]
fn fan_half_angle_is_integer_division() {
    let skill = geo_skill(AffectScope::Fan, [0, 0, 1100, 35], 1100);
    let mobs = [(500, 0), (958, 287), (954, 298)];
    assert_eq!(swept(0, &skill, 0, &mobs), [0, 1]);
}

#[test]
fn fan_respects_the_affect_limit() {
    let mut skill = geo_skill(AffectScope::Fan, [0, 0, 400, 180], 400);
    skill.affect_limit = (2, 0);
    let hit = swept(0, &skill, 0, &[(80, 0), (100, 0), (120, 0), (140, 0)]);
    assert_eq!(hit.len(), 2, "four mobs in the arc, capped at 2: {hit:?}");
}

#[test]
fn square_is_a_forward_rectangle_that_turns_with_the_caster() {
    let skill = geo_skill(AffectScope::Square, [0, 0, 200, 100], 200);
    let mobs = [(100, 0), (150, 30), (100, 80), (-100, 0)];
    assert_eq!(swept(0, &skill, 0, &mobs), [0, 1], "facing east");
    let mobs = [(0, 100), (20, 150), (100, 0)];
    let north = heading_units(90.0);
    assert_eq!(swept(north, &skill, 0, &mobs), [0, 1], "facing north");
}

/// The ring's target is its center and is never hit.
#[test]
fn ring_range_is_a_donut_around_the_target() {
    let skill = geo_skill(AffectScope::RingRange, [0, 0, 100, 0], 270);
    for (label, x, hit) in [
        ("150 out, in the ring", 650, &[1][..]),
        ("50 out, inside the inner radius", 550, &[]),
        ("400 out, past the ring", 900, &[]),
    ] {
        let mobs = [(500, 0), (x, 0)];
        assert_eq!(swept(0, &skill, 0, &mobs), hit, "{label}");
    }
}

#[test]
fn monster_group_buffs_do_not_sweep_players_in() {
    let (mut world, _db, _l) = cast_test_world();
    let _out = ingame_caster(&mut world, CID, CASTER, 500, 50);
    let (minion_a, minion_b) = (NPC_OID, NPC_OID + 1);
    add_test_npc(&mut world, minion_a, 20001, "Monster", 5, 500, 0, 0);
    add_test_npc(&mut world, minion_b, 20001, "Monster", 5, 500, 100, 0);
    let mut buff = geo_skill(AffectScope::Range, [0; 4], 200);
    buff.effect_point = 100;
    buff.affect_object = AffectObject::All;

    let hit = targets_affected(&mut world, minion_a, minion_b, &buff);
    assert!(hit.contains(&minion_b), "the fellow monster is buffed");
    assert!(!hit.contains(&CASTER), "the bystander player is not");

    let mut nuke = buff.clone();
    nuke.effect_point = -100;
    let hit = targets_affected(&mut world, minion_a, minion_b, &nuke);
    assert!(
        hit.contains(&CASTER),
        "a monster's offensive AoE still hits players"
    );
}

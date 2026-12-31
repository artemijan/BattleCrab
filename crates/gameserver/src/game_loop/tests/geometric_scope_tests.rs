//! Geometric affect scopes (G19, `PLAN_G19_GEOMETRIC_SCOPES.md)`: FAN's
//! heading-relative arc, SQUARE's rotated rectangle, `RING_RANGE`'s annulus,
//! and the Range.java minion-buff fix folded into the same slice.

use super::*;
use commons::number::ToNumber;

use crate::game_loop::skills::affect::targets_affected;
use data::model::skill::Skill;
use data::model::skill::target::{AffectObject, AffectScope, OperateType, TargetType};

const CASTER: i32 = 2001;
const CID: u32 = 1;

/// A bare offensive `AoE` reshaped per case; geometry comes from `fan_range`
/// exactly as the parser would deliver it (`unk;startDegree;radius;angle`).
fn geo_skill(scope: AffectScope, fan_range: [i32; 4], affect_range: i32) -> Skill {
    Skill {
        id: 9100,
        name: "Geo test".into(),
        operate_type: OperateType::Active,
        target_type: TargetType::Enemy,
        effect_point: -100, // bad skill
        cast_range: 900,
        effect_range: 1000,
        affect_scope: scope,
        affect_object: AffectObject::NotFriend,
        affect_range,
        fan_range,
        ..Default::default()
    }
}

/// Monsters at `mobs`, and the skill cast at number `primary` by a player at
/// the origin facing `heading`: the numbers of those it affects.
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

/// Heading units for a given degree bearing (Java divides by 182.044444444).
fn heading_units(deg: f64) -> i32 {
    (deg * 182.044_444_444).round().to_i32()
}

// ---------------------------------------------------------------------------
// FAN
// ---------------------------------------------------------------------------

/// Sonic Buster's shape: a 180° fan of radius 200, the caster facing east
/// (heading 0).
///
/// - Both mobs ahead are swept, the primary *and* the bystander, which is what
///   a single-target fallback can't produce; the mob behind is not, though it
///   sits well inside the radius.
/// - The radius is `fan_range[2]`: a mob in the arc but past it is dropped.
/// - **The geometry applies to the primary target too**: a target behind the
///   caster is missed though the cast names it. The radius and group scopes
///   always include the primary.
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

/// Java's angle test has **no wrap-around normalization** — pinned in both
/// directions. A caster whose heading maps to 350° misses a target at bearing
/// 10° (|10 − 350| = 340 > 90) even though the target is only 20° off-axis;
/// the same 20° separation away from the seam (heading 30°) hits. The live
/// server misses across the 0°/360° seam, so the port must too.
#[test]
fn fan_angle_seam_quirk_is_java_faithful() {
    let skill = geo_skill(AffectScope::Fan, [0, 0, 200, 180], 200);
    // Bearing 10°: (cos 10°, sin 10°) × 100.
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

/// `fanHalfAngle = fanAngle / 2` is integer division: a 35° fan tests against
/// 17.0, so of two bystanders at ≈16.7° and ≈17.35° ((cos, sin) × 1000) only
/// the first is hit; 17.5 would have kept both. The primary is straight ahead.
#[test]
fn fan_half_angle_is_integer_division() {
    let skill = geo_skill(AffectScope::Fan, [0, 0, 1100, 35], 1100);
    let mobs = [(500, 0), (958, 287), (954, 298)];
    assert_eq!(swept(0, &skill, 0, &mobs), [0, 1]);
}

/// The rolled affect limit caps a fan sweep like any other scope.
#[test]
fn fan_respects_the_affect_limit() {
    let mut skill = geo_skill(AffectScope::Fan, [0, 0, 400, 180], 400);
    skill.affect_limit = (2, 0); // min-only: no RNG draw
    let hit = swept(0, &skill, 0, &[(80, 0), (100, 0), (120, 0), (140, 0)]);
    assert_eq!(hit.len(), 2, "four mobs in the arc, capped at 2: {hit:?}");
}

// ---------------------------------------------------------------------------
// SQUARE
// ---------------------------------------------------------------------------

/// A 200×100 rectangle ahead of the caster: a mob 80 units to the side is out
/// (width/2 = 50), and one behind. It turns with the caster's heading: facing
/// north, the mobs to the north are inside and the one to the east is out.
#[test]
fn square_is_a_forward_rectangle_that_turns_with_the_caster() {
    let skill = geo_skill(AffectScope::Square, [0, 0, 200, 100], 200);
    let mobs = [(100, 0), (150, 30), (100, 80), (-100, 0)];
    assert_eq!(swept(0, &skill, 0, &mobs), [0, 1], "facing east");
    let mobs = [(0, 100), (20, 150), (100, 0)];
    let north = heading_units(90.0);
    assert_eq!(swept(north, &skill, 0, &mobs), [0, 1], "facing north");
}

// ---------------------------------------------------------------------------
// RING_RANGE
// ---------------------------------------------------------------------------

/// Divine Judgment's shape: a 100..270 annulus around the target, which is
/// the **epicenter** and never hit itself — that is the donut hole.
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

// ---------------------------------------------------------------------------
// Range.java's minion-buff fix (folded-in parity)
// ---------------------------------------------------------------------------

/// `Skill.getTargetsAffected` ("Prevent monsters buffing playables"): a
/// monster's *good* skill never lands on a player. The same sweep with a
/// *bad* skill still hits the player — the gate is good-skill-from-monster
/// specifically.
#[test]
fn monster_group_buffs_do_not_sweep_players_in() {
    let (mut world, _db, _l) = cast_test_world();
    let _out = ingame_caster(&mut world, CID, CASTER, 500, 50);
    let (minion_a, minion_b) = (NPC_OID, NPC_OID + 1);
    add_test_npc(&mut world, minion_a, 20001, "Monster", 5, 500, 0, 0);
    add_test_npc(&mut world, minion_b, 20001, "Monster", 5, 500, 100, 0);
    let mut buff = geo_skill(AffectScope::Range, [0; 4], 200);
    buff.effect_point = 100; // a good skill
    buff.affect_object = AffectObject::All;

    // `minion_a` mass-buffs around `minion_b`: the player 50 units away is
    // inside the radius but must not be swept in.
    let hit = targets_affected(&mut world, minion_a, minion_b, &buff);
    assert!(hit.contains(&minion_b), "the fellow monster is buffed");
    assert!(!hit.contains(&CASTER), "the bystander player is not");

    // The same sweep as a *bad* skill hits the player: the gate is only for
    // good skills from monsters.
    let mut nuke = buff.clone();
    nuke.effect_point = -100;
    let hit = targets_affected(&mut world, minion_a, minion_b, &nuke);
    assert!(
        hit.contains(&CASTER),
        "a monster's offensive AoE still hits players"
    );
}

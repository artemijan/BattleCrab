//! Orfen: the drag, the half-HP relocation, her healers and her guards.

use super::*;

use crate::game_loop::npc::bosses::orfen::{self, ORFEN, RAIKEL_LEOS, RIBA_IREN};
use data::model::components::combat::Casting;
use data::model::skill::effects::SkillEffect;

const ORFEN_OID: i32 = NPC_OID + 90;
const PLAYER: i32 = 9970;
const CID: u32 = 1;
const PARALYSIS: i32 = 4064;
const ORFEN_HEAL: i32 = 4516;

/// The bosses' data, and Orfen at the origin.
fn orfen_world() -> World {
    let (mut world, ..) = combat_test_world();
    for (id, kind, hp) in [
        (ORFEN, "RaidBoss", 10_000.0),
        (RIBA_IREN, "Monster", 10_000.0),
        (RAIKEL_LEOS, "Monster", 1_000.0),
    ] {
        register_npc_vitals(&mut world, id, kind, 50, hp, 10_000.0);
    }
    // The two skills do different things: with the same effect list Riba
    // Iren's heal test once passed while measuring nothing.
    let paralysis = SkillEffect::BlockActions {
        allowed_skills: vec![],
    };
    for (id, abnormal_time, effect) in [
        (PARALYSIS, 60, paralysis),
        (ORFEN_HEAL, 0, SkillEffect::Heal { power: 1000.0 }),
    ] {
        world.data.skill_data.insert_for_test(Skill {
            id,
            magic_type: 1,
            abnormal_time,
            effects: vec![effect],
            ..Default::default()
        });
    }
    add_test_npc(&mut world, ORFEN_OID, ORFEN, "RaidBoss", 50, 0, 0, 0);
    world
}

/// `oid` at `share` of its HP; what that is.
fn wound_to(world: &mut World, oid: i32, share: f64) -> f64 {
    let v = world.vitals_mut(oid);
    v.cur_hp = f64::from(v.max_hp) * share;
    v.cur_hp
}

/// **The drag**: one hit in ten yanks an attacker 300 to 1000 off onto Orfen.
/// Inside 300 units she ignores you — the band is what makes this an
/// anti-ranged mechanic rather than a random yank — and beyond 1000 is out of
/// reach entirely.
#[test]
fn one_mid_range_hit_in_ten_drags_the_attacker_onto_orfen() {
    for (from, roll, dragged) in [
        (600, 0, true),
        (600, 3, false), // the roll failed
        (150, 0, false),
        (5000, 0, false),
    ] {
        let mut world = orfen_world();
        let _rx = ingame_caster(&mut world, CID, PLAYER, 0, 0);
        world.position_mut(PLAYER).x = from;
        world.force_roll(roll);

        orfen::on_orfen_attacked(&mut world, ORFEN_OID, PLAYER);
        assert_eq!(
            pos(&world, PLAYER),
            (if dragged { 0 } else { from }, 0),
            "from {from}, roll {roll}"
        );
    }
}

/// Orfen relocates the first time it drops below half — and **only** the first
/// time, or it would teleport on every subsequent hit.
#[test]
fn orfen_relocates_once_when_she_drops_below_half_health() {
    let mut world = orfen_world();
    let _rx = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    world.position_mut(PLAYER).x = 5000; // out of drag range

    wound_to(&mut world, ORFEN_OID, 0.6);
    orfen::on_orfen_attacked(&mut world, ORFEN_OID, PLAYER);
    assert_eq!(pos(&world, ORFEN_OID), (0, 0), "above half: still home");

    wound_to(&mut world, ORFEN_OID, 0.4);
    orfen::on_orfen_attacked(&mut world, ORFEN_OID, PLAYER);
    assert_eq!(pos(&world, ORFEN_OID), (43728, 17220), "to its home point");

    // Shove it elsewhere and hit it again: it must not relocate a second time.
    world.position_mut(ORFEN_OID).x = 999;
    orfen::on_orfen_attacked(&mut world, ORFEN_OID, PLAYER);
    assert_eq!(
        world.position(ORFEN_OID).x,
        999,
        "once per life, not once per hit"
    );
}

/// **Riba Iren heals Orfen when *it* is hurt, not when Orfen is** — the
/// opposite of every other healer minion, and easy to port backwards: a healthy
/// one ignores a dying master. One already mid-cast starts nothing
/// (`!isCastingNow`).
#[test]
fn riba_iren_heals_orfen_on_its_own_wounds() {
    for (label, own_share, casting, heals) in [
        ("wounded", 0.4, false, true),
        ("healthy", 1.0, false, false),
        ("wounded, mid-cast", 0.01, true, false),
    ] {
        let mut world = orfen_world();
        let minion = ORFEN_OID + 1;
        add_test_npc(&mut world, minion, RIBA_IREN, "Monster", 50, 40, 0, 0);
        wound_to(&mut world, minion, own_share);
        let before = wound_to(&mut world, ORFEN_OID, 0.1);
        if casting {
            let in_hand = data::model::CastState {
                launched: true,
                ..cast_of(9007, 0)
            };
            world.objects.add_components(&minion, Casting(in_hand));
        }

        orfen::on_riba_iren_attacked(&mut world, minion);
        if casting {
            assert_eq!(
                world.comp::<Casting>(minion).0.skill_id,
                9007,
                "{label}: the cast in hand goes on"
            );
        }
        advance_ticks(&mut world, 60);
        assert_eq!(hp(&world, ORFEN_OID) > before, heals, "{label}");
    }
}

/// The leash: dragged more than 10000 from her spawn, Orfen drops her hate (and
/// heads back); kept close, she keeps fighting.
#[test]
fn the_leash_resets_a_dragged_orfen() {
    use data::model::npc::AggroList;

    let has_hate = |world: &World, oid: i32| !world.comp::<AggroList>(oid).0.is_empty();

    // Spawned at the origin → home is (0,0,0).
    let mut world = orfen_world();
    orfen::on_orfen_spawned(&mut world, ORFEN_OID);
    add_hate(&mut world, ORFEN_OID, PLAYER, 100.0, 0.0);

    // Still near home: the leash leaves her be.
    orfen::handle_distance_check(&mut world, ORFEN_OID);
    assert!(has_hate(&world, ORFEN_OID), "at home she keeps fighting");

    // Dragged far past the 10000 leash → she drops her hate.
    world.position_mut(ORFEN_OID).x = 50_000;
    orfen::handle_distance_check(&mut world, ORFEN_OID);
    assert!(!has_hate(&world, ORFEN_OID), "dragged too far, she resets");
}

/// `OnAttackableFactionCall`'s Orfen listener, Riba Iren arm: a faction call
/// about a half-dead Orfen has a 9-in-10 chance of an immediate Orfen Heal at
/// her; a healthy caller is ignored, and the roll can miss.
#[test]
fn riba_faction_call_heals_half_dead_orfen() {
    let mut world = orfen_world();
    let riba = ORFEN_OID + 1;
    add_test_npc(&mut world, riba, RIBA_IREN, "Monster", 50, 30, 0, 0);
    let _rx = ingame_caster(&mut world, CID, PLAYER, 200, 0);

    // Healthy Orfen: nothing, no roll consumed.
    ai::on_faction_call_script(&mut world, riba, ORFEN_OID, PLAYER);
    assert!(!world.objects.has_component::<Casting>(&riba));

    // Half-dead Orfen, roll 9 (>= chance 9): the 1-in-10 miss.
    wound_to(&mut world, ORFEN_OID, 0.3);
    world.force_roll(9);
    ai::on_faction_call_script(&mut world, riba, ORFEN_OID, PLAYER);
    assert!(
        !world.objects.has_component::<Casting>(&riba),
        "roll 9 misses the 9-in-10 chance"
    );

    // Roll 0: the heal fires.
    world.force_roll(0);
    ai::on_faction_call_script(&mut world, riba, ORFEN_OID, PLAYER);
    assert!(
        world.objects.has_component::<Casting>(&riba),
        "the recruited Riba Iren heals the half-dead Orfen"
    );
}

fn guards_of(world: &mut World) -> Vec<i32> {
    npcs_of(world, RAIKEL_LEOS)
}

/// `spawnBoss`: four Raikel Leos at ±100 around her. One killed while she
/// lives is back six minutes later where it fell; once she dies the rest go
/// 20 s later.
#[test]
fn orfen_keeps_four_raikel_leos_until_she_dies() {
    let mut world = orfen_world();
    // Status 0: alive.
    world.grand_bosses.insert(ORFEN, test_grand_boss(ORFEN));
    orfen::on_orfen_spawned(&mut world, ORFEN_OID);

    let guards = guards_of(&mut world);
    assert_eq!(guards.len(), 4, "her four guards");
    let mut spots: Vec<(i32, i32)> = guards.iter().map(|&g| pos(&world, g)).collect();
    spots.sort_unstable();
    assert_eq!(
        spots,
        vec![(-100, -100), (-100, 100), (100, -100), (100, 100)]
    );
    assert!(
        guards.iter().all(|g| world
            .objects
            .has_component::<crate::game_loop::npc::minions::RaidMinion>(g)),
        "raid minions"
    );

    let fallen = guards[0];
    orfen::on_guard_killed(&mut world, fallen);
    crate::game_loop::npc::death::despawn_npc_by_oid(&mut world, fallen);
    assert_eq!(guards_of(&mut world).len(), 3);
    advance_ticks(&mut world, 3_590);
    assert_eq!(guards_of(&mut world).len(), 3, "not before six minutes");
    advance_ticks(&mut world, 20);
    assert_eq!(guards_of(&mut world).len(), 4, "the fallen guard is back");

    orfen::on_orfen_killed(&mut world);
    advance_ticks(&mut world, 210);
    assert!(guards_of(&mut world).is_empty(), "gone 20 s after her");
}

/// `check_orfen_pos`: back above 95 % after her half-HP retreat to the nest,
/// she leaves for one of the three roaming points (`getRandom(3) + 1`).
#[test]
fn a_healed_orfen_leaves_the_nest_for_a_roaming_point() {
    let mut world = orfen_world();
    orfen::on_orfen_spawned(&mut world, ORFEN_OID);
    world.comp_mut::<orfen::OrfenState>(ORFEN_OID).teleported = true;
    world.force_roll(1); // the second roaming point

    orfen::handle_check(&mut world, ORFEN_OID);

    // teleToLocation's z + 5.
    assert_eq!(at(&world, ORFEN_OID), (53504, 21248, -5481));
    let s = *world.comp::<orfen::OrfenState>(ORFEN_OID);
    assert!(!s.teleported);
    assert_eq!(s.home, (53504, 21248, -5486), "the point is her new spawn");
}

/// A fresh Orfen rolls her spawn: under 4 of 10 the first roaming point,
/// under 7 the second, else the third.
#[test]
fn orfen_respawns_at_a_rolled_roaming_point() {
    let mut world = orfen_world();
    for (roll, want) in [
        (3, (55024, 17368, -5412)),
        (4, (53504, 21248, -5486)),
        (7, (53248, 24576, -5262)),
    ] {
        world.force_roll(roll);
        assert_eq!(orfen::roll_spawn_point(&mut world), want);
    }
}

/// Whether Orfen's third line, which names who she pulled, was among the
/// packets waiting in `rx`.
pub(super) fn heard_the_third_line(rx: &mut UnboundedReceiver<bytes::Bytes>) -> bool {
    drain(rx)
        .iter()
        .any(|p| p[0] == 0x30 && p.windows(4).any(|w| w == 1_000_030i32.to_le_bytes()))
}

/// `onSkillSee`: a skill with a positive effect point, seen within 1000, one
/// time in five pulls the caster onto Orfen with a line naming them.
#[test]
fn a_seen_buff_pulls_the_caster_onto_orfen() {
    const HOSTILE: i32 = 7_001;
    let mut world = orfen_world();
    world.data.skill_data.insert_for_test(Skill {
        id: HOSTILE,
        level: 1,
        effect_point: 100,
        ..Default::default()
    });
    let mut rx = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    world.position_mut(PLAYER).x = 1_500;
    world.force_roll(0);
    orfen::on_skill_seen(&mut world, ORFEN_OID, PLAYER, false, HOSTILE, 1);
    assert_eq!(pos(&world, PLAYER), (1_500, 0), "out of range: left alone");

    world.position_mut(PLAYER).x = 200;
    drain(&mut rx);
    world.force_rolls([0, 2]);
    orfen::on_skill_seen(&mut world, ORFEN_OID, PLAYER, false, HOSTILE, 1);
    assert_eq!(pos(&world, PLAYER), (0, 0), "pulled onto her");
    assert!(
        heard_the_third_line(&mut rx),
        "the third line, naming the caster"
    );
}

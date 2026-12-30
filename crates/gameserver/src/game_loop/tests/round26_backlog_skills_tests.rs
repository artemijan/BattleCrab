//! Round 26 backlog, skills and effects: one `BuffInfo` per (skill, effector)
//! — two casters' copies of a subordinate abnormal stack, run out, tick and
//! come off on their own — an NPC's attack type read off its template, never
//! the weapon it holds, and a flying transform lifting an NPC off the
//! geodata.

use super::*;
use crate::game_loop::skills::abnormal::has_buff;
use crate::game_loop::skills::skill_by_id;
use data::model::components::skills::Buffs;
use data::model::skill::effects::SkillEffect;
use data::model::skill::target::{OperateType, TargetType};
use network::server_packets::sm_ids;

const CASTER_A: i32 = 2601;
const CASTER_B: i32 = 2602;
const VICTIM: i32 = 2603;
const POISON: i32 = 9_2601;
const SNARE: i32 = 9_2602;

/// A 9 s debuff of abnormal type `POISON`; `subordinate` gives it the
/// `POISON` subordination type the dist's poisons carry.
fn debuff(id: i32, subordinate: bool) -> Skill {
    Skill {
        id,
        level: 1,
        name: format!("R26 {id}"),
        operate_type: OperateType::Active,
        target_type: TargetType::Enemy,
        magic_type: 1,
        effect_point: -100,
        cast_range: 900,
        effect_range: 1000,
        abnormal_time: 9,
        abnormal_level: 1,
        abnormal_type: "POISON".into(),
        subordination_abnormal_type: if subordinate { "POISON" } else { "NONE" }.into(),
        activate_rate: -1,
        is_debuff: true,
        can_be_dispelled: true,
        effects: vec![SkillEffect::Root],
        ..Default::default()
    }
}

/// The world, its DB and login-link receivers, the victim's outbound packets,
/// and the casters' (kept open for the test's life).
type Three = (
    World,
    db::CmdRx,
    UnboundedReceiver<LoginLinkCommand>,
    UnboundedReceiver<bytes::Bytes>,
    [UnboundedReceiver<bytes::Bytes>; 2],
);

fn world_with_three() -> Three {
    let (mut world, db, l) = cast_test_world();
    world.data.skill_data.insert_for_test(debuff(POISON, true));
    world.data.skill_data.insert_for_test(debuff(SNARE, false));
    let a_rx = ingame_caster(&mut world, 1, CASTER_A, 0, 0);
    let b_rx = ingame_caster(&mut world, 2, CASTER_B, 0, 50);
    let victim_rx = ingame_caster(&mut world, 3, VICTIM, 50, 0);
    (world, db, l, victim_rx, [a_rx, b_rx])
}

fn land(world: &mut World, caster: i32, skill_id: i32) {
    let skill = skill_by_id(world, skill_id, 1).expect("registered");
    effects::apply_skill_effects(world, caster, VICTIM, &skill);
}

/// The effectors of the victim's entries of `skill_id`, in list order.
fn effectors(world: &World, skill_id: i32) -> Vec<i32> {
    world
        .objects
        .get_component::<Buffs>(&VICTIM)
        .map(|b| {
            b.0.iter()
                .filter(|x| x.skill_id == skill_id)
                .map(|x| x.effector_oid)
                .collect()
        })
        .unwrap_or_default()
}

/// `EffectList.addActive`: a subordinate abnormal from another caster is
/// skipped by the stacking walk even when it is the very same skill, so two
/// casters' copies of one poison are two `BuffInfo`s; the same caster's
/// re-cast still replaces its own copy.
#[test]
fn one_poison_from_two_casters_keeps_two_entries() {
    let (mut world, _db, _l, _rx, _casters) = world_with_three();
    land(&mut world, CASTER_A, POISON);
    land(&mut world, CASTER_B, POISON);
    assert_eq!(effectors(&world, POISON), vec![CASTER_A, CASTER_B]);

    land(&mut world, CASTER_A, POISON);
    assert_eq!(
        effectors(&world, POISON),
        vec![CASTER_B, CASTER_A],
        "A's re-cast replaced A's copy only"
    );
}

/// Without a subordination type the second caster's copy replaces the first:
/// "Effects of the same abnormal type don't stack."
#[test]
fn a_plain_debuff_from_a_second_caster_replaces() {
    let (mut world, _db, _l, _rx, _casters) = world_with_three();
    land(&mut world, CASTER_A, SNARE);
    land(&mut world, CASTER_B, SNARE);
    assert_eq!(effectors(&world, SNARE), vec![CASTER_B]);
}

/// Each `BuffInfo` has its own `BuffFinishTask`: the first caster's copy runs
/// out at its own time and leaves the second's, which runs out later.
#[test]
fn each_casters_copy_runs_out_on_its_own() {
    let (mut world, _db, _l, _rx, _casters) = world_with_three();
    land(&mut world, CASTER_A, POISON);
    advance_ticks(&mut world, 30);
    land(&mut world, CASTER_B, POISON);

    advance_ticks(&mut world, 61);
    assert_eq!(
        effectors(&world, POISON),
        vec![CASTER_B],
        "A's 9 s are up, B's are not"
    );
    advance_ticks(&mut world, 30);
    assert!(!has_buff(&world, VICTIM, POISON), "B's ran out too");
}

/// Taking one copy off by its effector leaves the other; by skill id alone
/// (`stopSkillEffects`) the first `BuffInfo` of the skill goes.
#[test]
fn removing_one_copy_leaves_the_other() {
    let (mut world, _db, _l, _rx, _casters) = world_with_three();
    land(&mut world, CASTER_A, POISON);
    land(&mut world, CASTER_B, POISON);

    effects::handle_buff_finish_of(
        &mut world,
        VICTIM,
        POISON,
        Some(CASTER_B),
        effects::FinishType::Removed,
    );
    assert_eq!(effectors(&world, POISON), vec![CASTER_A]);

    land(&mut world, CASTER_B, POISON);
    effects::handle_buff_expire(&mut world, VICTIM, POISON);
    assert_eq!(
        effectors(&world, POISON),
        vec![CASTER_B],
        "by skill id: the first one"
    );
}

/// Each copy owns its tick chain: removing one ends its chain and leaves the
/// other caster's ticking.
#[test]
fn each_copy_ticks_on_its_own_chain() {
    let (mut world, _db, _l, _rx, _casters) = world_with_three();
    land(&mut world, CASTER_A, POISON);
    let chain_a = effects::damage::tick_chain(&world, VICTIM, POISON);
    land(&mut world, CASTER_B, POISON);
    let chain_b = effects::damage::tick_chain(&world, VICTIM, POISON);
    assert_ne!(chain_a, chain_b);
    assert_eq!(
        effects::damage::tick_chain_owner(&world, VICTIM, POISON, chain_a),
        Some(CASTER_A)
    );
    assert_eq!(
        effects::damage::tick_chain_owner(&world, VICTIM, POISON, chain_b),
        Some(CASTER_B)
    );

    effects::handle_buff_finish_of(
        &mut world,
        VICTIM,
        POISON,
        Some(CASTER_A),
        effects::FinishType::Removed,
    );
    assert!(!effects::damage::tick_chain_live(
        &world, VICTIM, POISON, chain_a
    ));
    assert!(effects::damage::tick_chain_live(
        &world, VICTIM, POISON, chain_b
    ));
}

/// The bearer's lines follow the `BuffInfo`: a second caster's copy landing
/// beside the first removes nothing, so "The effect of S1 has been removed."
/// is not sent.
#[test]
fn a_second_casters_copy_sends_no_removal_line() {
    let (mut world, _db, _l, mut rx, _casters) = world_with_three();
    land(&mut world, CASTER_A, POISON);
    drain(&mut rx);
    land(&mut world, CASTER_B, POISON);
    assert!(!has_sm(
        &drain(&mut rx),
        sm_ids::THE_EFFECT_OF_S1_HAS_BEEN_REMOVED
    ));
}

/// `Creature.getAttackType` for an NPC: `getActiveWeaponItem()` is always
/// null, so the template's base type answers, whatever its right hand holds.
#[test]
fn an_npc_attacks_with_its_template_type_not_its_weapon() {
    use data::item_data::kinds::WeaponType;
    let mut t = data::npc_data::default_template(9_2610);
    t.rhand = 9_2611;
    assert_eq!(t.attack_type(), WeaponType::Fist, "no type named: FIST");
    t.base_attack_type = "BOW".into();
    assert_eq!(t.attack_type(), WeaponType::Bow);
}

/// A flying transform makes the NPC `isFlying()` (no geodata floor for its
/// moves and teleports), any other leaves it on the ground; the untransform
/// puts the template's flag back.
#[test]
fn a_flying_transform_makes_the_npc_fly() {
    use crate::game_loop::admin::transforms::{apply_transform, remove_transform};
    const NPC: i32 = 2610;
    const BIRD: i32 = 4251;
    const WALKER: i32 = 4252;
    let (mut world, _db, _l) = cast_test_world();
    for (id, kind) in [(BIRD, "FLYING"), (WALKER, "NON_COMBAT")] {
        world.data.transforms.insert_xml_for_test(&format!(
            r#"<list><transform id="{id}" type="{kind}"><Male></Male><Female></Female></transform></list>"#
        ));
    }
    // West of `World.GRACIA_MAX_X`, where a flying form is allowed.
    add_test_npc(&mut world, NPC, 20001, "Monster", 5, -170_000, 0, 0);
    let flying = |world: &World| game_loop::npc::npc_is_flying(world, NPC);
    assert!(!flying(&world));

    apply_transform(&mut world, NPC, BIRD);
    assert!(flying(&world), "the flying form lifts it");

    remove_transform(&mut world, NPC);
    assert!(!flying(&world), "back to the template's flag");

    apply_transform(&mut world, NPC, WALKER);
    assert!(!flying(&world), "a walking form does not");
}

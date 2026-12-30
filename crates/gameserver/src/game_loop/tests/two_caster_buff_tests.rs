//! One `BuffInfo` per (skill, effector): two casters' copies of a subordinate
//! abnormal stack, run out, tick and come off on their own.

use super::*;
use crate::game_loop::skills::abnormal::has_buff;
use data::model::components::skills::Buffs;
use data::model::skill::effects::SkillEffect;
use data::model::skill::target::TargetType;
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
        target_type: TargetType::Enemy,
        magic_type: 1,
        effect_point: -100,
        cast_range: 900,
        effect_range: 1000,
        abnormal_time: 9,
        abnormal_level: 1,
        abnormal_type: "POISON".into(),
        subordination_abnormal_type: if subordinate { "POISON" } else { "NONE" }.into(),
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
/// re-cast still replaces its own copy. Without a subordination type the last
/// one in replaces: "Effects of the same abnormal type don't stack."
#[test]
fn only_a_subordinate_debuff_keeps_one_entry_per_caster() {
    let (mut world, _db, _l, _rx, _casters) = world_with_three();
    for (skill, caster, left) in [
        (POISON, CASTER_A, vec![CASTER_A]),
        (POISON, CASTER_B, vec![CASTER_A, CASTER_B]),
        (POISON, CASTER_A, vec![CASTER_B, CASTER_A]),
    ] {
        land(&mut world, caster, VICTIM, skill);
        assert_eq!(effectors(&world, skill), left, "after {caster}'s cast");
    }

    let (mut world, _db, _l, _rx, _casters) = world_with_three();
    land(&mut world, CASTER_A, VICTIM, SNARE);
    land(&mut world, CASTER_B, VICTIM, SNARE);
    assert_eq!(effectors(&world, SNARE), vec![CASTER_B], "not subordinate");
}

/// Each `BuffInfo` has its own `BuffFinishTask`: the first caster's copy runs
/// out at its own time and leaves the second's, which runs out later.
#[test]
fn each_casters_copy_runs_out_on_its_own() {
    let (mut world, _db, _l, _rx, _casters) = world_with_three();
    land(&mut world, CASTER_A, VICTIM, POISON);
    advance_ticks(&mut world, 30);
    land(&mut world, CASTER_B, VICTIM, POISON);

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
    land(&mut world, CASTER_A, VICTIM, POISON);
    land(&mut world, CASTER_B, VICTIM, POISON);

    effects::handle_buff_finish_of(
        &mut world,
        VICTIM,
        POISON,
        Some(CASTER_B),
        effects::FinishType::Removed,
    );
    assert_eq!(effectors(&world, POISON), vec![CASTER_A]);

    land(&mut world, CASTER_B, VICTIM, POISON);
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
    land(&mut world, CASTER_A, VICTIM, POISON);
    let chain_a = effects::damage::tick_chain(&world, VICTIM, POISON);
    land(&mut world, CASTER_B, VICTIM, POISON);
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
    land(&mut world, CASTER_A, VICTIM, POISON);
    drain(&mut rx);
    land(&mut world, CASTER_B, VICTIM, POISON);
    assert!(!has_sm(
        &drain(&mut rx),
        sm_ids::THE_EFFECT_OF_S1_HAS_BEEN_REMOVED
    ));
}

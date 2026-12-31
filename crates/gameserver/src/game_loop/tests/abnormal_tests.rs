//! Crowd control (G19): the abnormal-state flags that make stun/sleep/paralyze
//! and root actually do something.

mod block_actions;
mod conditional;
mod damage_breaks;
mod gates;
mod lifecycle;
mod mastery;
mod pvp;
mod sleep;
mod stacking;
mod targeting;
mod travel;
mod triggers;
mod unlock;
mod visuals;
mod vitals;

use super::*;
use crate::game_loop::helpers::stat_add;
use crate::game_loop::skills::abnormal;
use crate::game_loop::skills::abnormal::has_buff;
use crate::game_loop::skills::skill_by_id;
use crate::game_loop::space::position::pos_of;
use data::model::components::combat::Casting;
use data::model::components::skills::Buffs;
use data::model::components::space::Movement;
use data::model::skill::effects::SkillEffect;
use data::model::skill::target::{AffectObject, AffectScope, TargetType};
use data::model::skill::{Skill, effect_flag};

const CASTER: i32 = 2001;

const VICTIM: i32 = 2002;

const CID: u32 = 1;

const VICTIM_CID: u32 = 2;

const STUN_ID: i32 = 9300;

const ROOT_ID: i32 = 9301;

/// A CC skill shaped like the real ones: no stat modifier, the mechanic is
/// entirely the state flag.
fn cc_skill(id: i32, effect: SkillEffect, abnormal: &str) -> Skill {
    Skill {
        id,
        name: format!("CC {id}"),
        target_type: TargetType::Enemy,
        magic_type: 1,
        effect_point: -100,
        cast_range: 900,
        effect_range: 1000,
        hit_time: 100,
        abnormal_time: 9,
        abnormal_level: 1,
        abnormal_type: abnormal.into(),
        is_debuff: true,
        effects: vec![effect],
        ..Default::default()
    }
}

/// What `skill_id` takes off the mob, cast at this fraction of the caster's
/// HP; every roll is the same.
fn damage_at_hp(world: &mut World, skill_id: i32, hp_fraction: f64) -> f64 {
    set_hp_pool(world, CASTER, 1000.0 * hp_fraction, 1000);
    set_hp_pool(world, NPC_OID, 1_000_000.0, 1_000_000);
    world.clear_forced_rolls();
    world.force_rolls([50; 12]);
    land(world, CASTER, NPC_OID, skill_id);
    1_000_000.0 - hp_of(world, NPC_OID)
}

/// `skill_id` does `at_full` damage at full HP and more the closer the caster
/// is to death.
#[track_caller]
fn assert_harder_the_closer_to_death(
    world: &mut World,
    skill_id: i32,
    at_full: f64,
    why_at_full: &str,
) {
    let [full, half, dying] = [1.0, 0.5, 0.01].map(|hp| damage_at_hp(world, skill_id, hp));
    assert_eq!(
        full, at_full,
        "at full HP the multiplier is 0 — {why_at_full}"
    );
    assert!(half > 0.0, "half HP: {half}");
    assert!(
        dying > half * 1.5,
        "the closer to death the harder it hits ({half} -> {dying})"
    );
}

/// The two players most of these tests need, 50 apart, and what each is sent.
fn caster_and_victim(
    world: &mut World,
) -> (
    UnboundedReceiver<bytes::Bytes>,
    UnboundedReceiver<bytes::Bytes>,
) {
    (
        ingame_caster(world, CID, CASTER, 0, 0),
        ingame_caster(world, VICTIM_CID, VICTIM, 50, 0),
    )
}

fn cc_world() -> (World, db::CmdRx, UnboundedReceiver<LoginLinkCommand>) {
    let (mut world, db, l) = cast_test_world();
    world.data.skill_data.insert_for_test(cc_skill(
        STUN_ID,
        SkillEffect::BlockActions {
            allowed_skills: vec![],
        },
        "STUN",
    ));
    world
        .data
        .skill_data
        .insert_for_test(cc_skill(ROOT_ID, SkillEffect::Root, "ROOT_PHYSICALLY"));
    (world, db, l)
}

// ---------------------------------------------------------------------------
// The flags themselves
// ---------------------------------------------------------------------------

const MUTE_ID: i32 = 9310;

const PMUTE_ID: i32 = 9311;

const DBLOCK_ID: i32 = 9312;

const CBLOCK_ID: i32 = 9313;

const TCANCEL_ID: i32 = 9314;

fn cc2_world() -> (World, db::CmdRx, UnboundedReceiver<LoginLinkCommand>) {
    // Builds on `cc_world` so the stun/root fixtures are available too — the
    // debuff-block case needs a real debuff to refuse.
    let (mut world, db, l) = cc_world();
    world
        .data
        .skill_data
        .insert_for_test(cc_skill(MUTE_ID, SkillEffect::Mute, "MUTE"));
    world.data.skill_data.insert_for_test(cc_skill(
        PMUTE_ID,
        SkillEffect::PhysicalMute,
        "PHYSICAL_MUTE",
    ));
    world.data.skill_data.insert_for_test(cc_skill(
        DBLOCK_ID,
        SkillEffect::DebuffBlock,
        "DEBUFF_BLOCK",
    ));
    world.data.skill_data.insert_for_test(cc_skill(
        CBLOCK_ID,
        SkillEffect::BlockControl,
        "BLOCK_CONTROL",
    ));
    world.data.skill_data.insert_for_test(cc_skill(
        TCANCEL_ID,
        SkillEffect::TargetCancel { chance: 100 },
        "NONE",
    ));
    (world, db, l)
}

const SLEEP_ID: i32 = 9310;

//! Alter (chain) skills: `KnockBack` and `AirBind` offer nearby Awakened
//! players a chain skill with `ExAlterSkillRequest`.
//!
//! Salvation's `handlers/skill/effects/{KnockBack,AirBind}.java`,
//! `serverpackets/ExAlterSkillRequest.java` and `Player.useMagic`'s "Alter
//! skills" step.

use super::*;
use crate::enums::FlyType;
use crate::game_loop::skills::alter::AlterSkillActive;
use crate::game_loop::skills::effects::handle_buff_expire;
use crate::model::components::combat::{AirBound, TargetRef};
use crate::model::components::skills::SkillBook;
use crate::model::skill::Skill;
use crate::model::skill::effects::SkillEffect;
use crate::model::skill::target::TargetType;

const CASTER: i32 = 3001;
const ALLY: i32 = 3002;
const VICTIM: i32 = NPC_OID;
const SHOVE: i32 = 9720;
const BIND: i32 = 9721;
/// Sigel Phoenix Knight, the first Awakened class.
const PHOENIX_KNIGHT: i32 = 148;

fn shove() -> Skill {
    Skill {
        id: SHOVE,
        level: 1,
        magic_level: 10,
        effect_point: -100,
        target_type: TargetType::EnemyOnly,
        effects: vec![SkillEffect::KnockBack {
            timing: Default::default(),
            distance: 50,
            knock_down: false,
            fly_type: FlyType::PushHorizontal,
        }],
        ..Default::default()
    }
}

fn bind() -> Skill {
    Skill {
        id: BIND,
        level: 1,
        effect_point: -100,
        target_type: TargetType::EnemyOnly,
        is_continuous: true,
        is_debuff: true,
        abnormal_time: 5,
        abnormal_level: 1,
        abnormal_type: "AIR_BIND_TEST".into(),
        effects: vec![SkillEffect::AirBind],
        ..Default::default()
    }
}

/// A caster, a monster 100 off, and an Awakened ally targeting it.
fn world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = cast_test_world();
    world.data.skill_data.insert_for_test(bind());
    world
        .data
        .categories
        .insert_for_test("SIXTH_CLASS_GROUP", &[PHOENIX_KNIGHT]);
    let _ = ingame_caster(&mut world, 1, CASTER, 0, 0);
    let ally_rx = ingame_caster(&mut world, 2, ALLY, 0, 100);
    add_test_npc(&mut world, VICTIM, 20001, "Monster", 5, 100, 0, 0);
    world
        .objects
        .get_component_mut::<Player>(&ALLY)
        .unwrap()
        .class_id = PHOENIX_KNIGHT;
    world.objects.add_components(&ALLY, TargetRef(Some(VICTIM)));
    (world, ally_rx)
}

/// `(next, current, time)` of the first `ExAlterSkillRequest` sent.
fn offer(rx: &mut UnboundedReceiver<bytes::Bytes>) -> Option<(i32, i32, i32)> {
    find_ex_opcode(rx, server_packets::opcodes::EX_ALTER_SKILL_REQUEST).map(|p| {
        let int = |at: usize| i32::from_le_bytes(p[at..at + 4].try_into().unwrap());
        (int(3), int(7), int(11))
    })
}

fn advance(world: &mut World, ms: i32) {
    for _ in 0..crate::model::ticks::ms_to_ticks(ms) {
        world.tick += 1;
        apply_due_tasks(world);
    }
}

/// A push offers the Sigel knock-back chain skill (10250) for 3 seconds, and
/// the offer is withdrawn when the time runs out.
#[test]
fn a_knock_back_offers_the_chain_skill_for_three_seconds() {
    let (mut world, mut rx) = world();
    drain(&mut rx);
    effects::apply_skill_effects(&mut world, CASTER, VICTIM, &shove());
    assert_eq!(offer(&mut rx), Some((10250, 10250, 3)));
    assert!(world.objects.has_component::<AlterSkillActive>(&ALLY));

    advance(&mut world, 3000);
    assert_eq!(offer(&mut rx), Some((-1, -1, -1)));
    assert!(!world.objects.has_component::<AlterSkillActive>(&ALLY));
}

/// No offer for a player not targeting the victim, one not Awakened, an
/// Ertheia, or one whose offer is still up.
#[test]
fn only_awakened_players_targeting_the_victim_are_offered() {
    let (mut world, mut rx) = world();
    world.objects.add_components(&ALLY, TargetRef(None));
    effects::apply_skill_effects(&mut world, CASTER, VICTIM, &shove());
    assert_eq!(offer(&mut rx), None);

    world.objects.add_components(&ALLY, TargetRef(Some(VICTIM)));
    world
        .objects
        .get_component_mut::<Player>(&ALLY)
        .unwrap()
        .class_id = 88;
    world
        .objects
        .remove_component::<crate::model::components::combat::KnockbackLock>(&VICTIM);
    effects::apply_skill_effects(&mut world, CASTER, VICTIM, &shove());
    assert_eq!(offer(&mut rx), None, "a fourth-class Duelist");

    let p = world.objects.get_component_mut::<Player>(&ALLY).unwrap();
    (p.class_id, p.race) = (PHOENIX_KNIGHT, 6);
    world
        .objects
        .remove_component::<crate::model::components::combat::KnockbackLock>(&VICTIM);
    effects::apply_skill_effects(&mut world, CASTER, VICTIM, &shove());
    assert_eq!(offer(&mut rx), None, "an Ertheia");

    world
        .objects
        .get_component_mut::<Player>(&ALLY)
        .unwrap()
        .race = 0;
    world.objects.add_components(&ALLY, AlterSkillActive);
    world
        .objects
        .remove_component::<crate::model::components::combat::KnockbackLock>(&VICTIM);
    effects::apply_skill_effects(&mut world, CASTER, VICTIM, &shove());
    assert_eq!(offer(&mut rx), None, "an offer already up");
}

/// F25: a chain skill still cooling down is not offered.
#[test]
fn a_chain_skill_on_cooldown_is_not_offered() {
    let (mut world, mut rx) = world();
    let chain = Skill {
        id: 10250,
        level: 1,
        reuse_delay: 30_000,
        ..Default::default()
    };
    world.data.skill_data.insert_for_test(chain.clone());
    world
        .objects
        .get_component_mut::<SkillBook>(&ALLY)
        .unwrap()
        .0
        .insert(10250, 1);
    crate::game_loop::skills::cast::add_time_stamp(&mut world, ALLY, &chain, 30_000);
    drain(&mut rx);
    effects::apply_skill_effects(&mut world, CASTER, VICTIM, &shove());
    assert_eq!(offer(&mut rx), None);
}

/// `EnableAlterSkills = False`: the packet writes nothing and arms nothing.
#[test]
fn alter_skills_off_sends_nothing() {
    let (mut world, mut rx) = world();
    world.cfg.character.enable_alter_skills = false;
    drain(&mut rx);
    effects::apply_skill_effects(&mut world, CASTER, VICTIM, &shove());
    assert_eq!(offer(&mut rx), None);
    assert!(!world.objects.has_component::<AlterSkillActive>(&ALLY));
}

/// `Player.useMagic`: using any skill withdraws a live offer.
#[test]
fn using_a_skill_withdraws_the_offer() {
    let (mut world, mut rx) = world();
    let any = Skill {
        id: 9722,
        level: 1,
        target_type: TargetType::Self_,
        ..Default::default()
    };
    world.data.skill_data.insert_for_test(any);
    world
        .objects
        .get_component_mut::<SkillBook>(&ALLY)
        .unwrap()
        .0
        .insert(9722, 1);
    effects::apply_skill_effects(&mut world, CASTER, VICTIM, &shove());
    drain(&mut rx);

    crate::game_loop::skills::cast::use_magic_on(&mut world, 2, ALLY, 9722, false, false, None);
    assert_eq!(offer(&mut rx), Some((-1, -1, -1)));
    assert!(!world.objects.has_component::<AlterSkillActive>(&ALLY));
}

/// An air bind offers Heavy Hit (10249) for 5 seconds. A second bind while
/// the first holds offers nothing; once it ends, the next one offers again.
#[test]
fn an_air_bind_offers_heavy_hit_once_per_bind() {
    let (mut world, mut rx) = world();
    drain(&mut rx);
    let skill = bind();
    effects::apply_skill_effects(&mut world, CASTER, VICTIM, &skill);
    assert_eq!(offer(&mut rx), Some((10249, 10249, 5)));
    assert!(world.objects.has_component::<AirBound>(&VICTIM));

    world.objects.remove_component::<AlterSkillActive>(&ALLY);
    effects::apply_skill_effects(&mut world, CASTER, VICTIM, &skill);
    assert_eq!(offer(&mut rx), None);

    handle_buff_expire(&mut world, VICTIM, BIND);
    assert!(!world.objects.has_component::<AirBound>(&VICTIM));
    effects::apply_skill_effects(&mut world, CASTER, VICTIM, &skill);
    assert_eq!(offer(&mut rx), Some((10249, 10249, 5)));
}

/// Shield Charge (10008) carries an air bind beside its damage.
#[test]
fn shield_charge_carries_air_bind() {
    let skills = dist::skills();
    let s = skills.get(10008, 1).unwrap();
    assert!(s.effects.iter().any(|e| matches!(e, SkillEffect::AirBind)));
}

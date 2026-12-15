//! `DamOverTimePercent`, `ResistSkill` and `TriggerSkillByHpPercent`, from the
//! Essence branch, and the damage-over-time toggle's lack-of-HP cancel.

use super::*;
use crate::model::skill::Skill;
use crate::model::skill::effects::SkillEffect;
use crate::model::skill::target::OperateType;

const PLAYER: i32 = 3001;

fn timed(id: i32, abnormal: &str, effects: Vec<SkillEffect>) -> Skill {
    Skill {
        id,
        level: 1,
        operate_type: OperateType::Active,
        is_continuous: true,
        abnormal_time: 600,
        abnormal_type: abnormal.into(),
        activate_rate: -1,
        effects,
        ..Default::default()
    }
}

fn land(world: &mut World, caster: i32, target: i32, skill: &Skill) {
    world.data.skill_data.insert_for_test(skill.clone());
    effects::apply_skill_effects(world, caster, target, skill);
}

fn set_hp(world: &mut World, oid: i32, max: i32, cur: f64) {
    let v = world.objects.get_component_mut::<Vitals>(&oid).unwrap();
    (v.max_hp, v.cur_hp) = (max, cur);
}

fn hp(world: &World, oid: i32) -> f64 {
    world.objects.get_component::<Vitals>(&oid).unwrap().cur_hp
}

#[test]
fn the_carriers_parse() {
    let skills = dist::skills();
    assert!(
        skills
            .get(6435, 1)
            .unwrap()
            .effects
            .iter()
            .any(|e| matches!(
                e,
                SkillEffect::DamOverTimePercent {
                    ticks: 5,
                    can_kill: false,
                    ..
                }
            ))
    );
    // Frozen Core: Java reads skillId1, 2, 3 in order, whatever the XML order.
    assert!(
        skills
            .get(9057, 1)
            .unwrap()
            .effects
            .iter()
            .any(|e| matches!(
                e,
                SkillEffect::ResistSkill { skills } if *skills == [(6662, 0), (6274, 0), (6275, 0)]
            ))
    );
    assert!(
        skills
            .get(28016, 1)
            .unwrap()
            .effects
            .iter()
            .any(|e| matches!(
                e,
                SkillEffect::TriggerSkillByHpPercent {
                    skill: (28017, 1),
                    percent_from: 0,
                    percent_to: 30
                }
            ))
    );
}

/// Each tick takes a share of the **current** HP: half the HP, half the tick.
#[test]
fn dam_over_time_percent_scales_with_current_hp() {
    let (mut world, ..) = combat_test_world();
    let _rx = ingame_caster(&mut world, 1, PLAYER, 0, 0);
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 5, 100, 0, 0);
    let curse = timed(
        9810,
        "TEST_DOT_PERCENT",
        vec![SkillEffect::DamOverTimePercent {
            power: 0.01,
            ticks: 5,
            can_kill: false,
        }],
    );
    land(&mut world, PLAYER, NPC_OID, &curse);
    let tick = |world: &mut World, start: f64| {
        set_hp(world, NPC_OID, 100_000, start);
        let chain = effects::damage::tick_chain(&*world, NPC_OID, 9810);
        effects::handle_dam_over_time_tick(world, PLAYER, NPC_OID, 9810, 1, chain);
        start - hp(world, NPC_OID)
    };
    let full = tick(&mut world, 80_000.0);
    let half = tick(&mut world, 40_000.0);
    assert!(full > 0.0);
    assert!((full / half - 2.0).abs() < 1e-9, "{full} {half}");
}

/// A damage-over-time toggle that would leave its bearer under 1 HP switches
/// itself off, with Java's lack-of-HP line.
#[test]
fn a_dot_toggle_cancels_for_lack_of_hp() {
    let (mut world, ..) = combat_test_world();
    let mut rx = ingame_caster(&mut world, 1, PLAYER, 0, 0);
    let mut toggle = timed(
        9811,
        "TEST_DOT_TOGGLE",
        vec![SkillEffect::DamOverTime {
            power: 50.0,
            ticks: 5,
            can_kill: false,
        }],
    );
    toggle.operate_type = OperateType::Toggle;
    toggle.abnormal_time = 0;
    land(&mut world, PLAYER, PLAYER, &toggle);
    assert!(crate::game_loop::abnormal::has_buff(&world, PLAYER, 9811));
    set_hp(&mut world, PLAYER, 1000, 10.0);
    drain(&mut rx);
    let chain = effects::damage::tick_chain(&world, PLAYER, 9811);
    effects::handle_dam_over_time_tick(&mut world, PLAYER, PLAYER, 9811, 1, chain);
    assert!(!crate::game_loop::abnormal::has_buff(&world, PLAYER, 9811));
    assert_eq!(hp(&world, PLAYER), 10.0);
    assert!(has_sm(
        &drain(&mut rx),
        server_packets::sm_ids::YOUR_SKILL_HAS_BEEN_CANCELED_DUE_TO_LACK_OF_HP
    ));
}

/// A bearer of `ResistSkill` takes nothing from the listed skill; others land.
#[test]
fn resist_skill_ignores_the_listed_skill() {
    let (mut world, ..) = combat_test_world();
    let _rx = ingame_caster(&mut world, 1, PLAYER, 0, 0);
    let core = timed(
        9812,
        "TEST_RESIST",
        vec![SkillEffect::ResistSkill {
            skills: vec![(9813, 0)],
        }],
    );
    land(&mut world, PLAYER, PLAYER, &core);
    let resisted = timed(9813, "TEST_RESISTED", vec![SkillEffect::Faceoff]);
    let other = timed(9814, "TEST_OTHER", vec![SkillEffect::Faceoff]);
    land(&mut world, PLAYER, PLAYER, &resisted);
    land(&mut world, PLAYER, PLAYER, &other);
    assert!(!crate::game_loop::abnormal::has_buff(&world, PLAYER, 9813));
    assert!(crate::game_loop::abnormal::has_buff(&world, PLAYER, 9814));
}

/// Inside the band the bearer casts the skill on itself; outside it the skill
/// goes.
#[test]
fn trigger_skill_by_hp_percent_follows_the_band() {
    let (mut world, ..) = combat_test_world();
    let _rx = ingame_caster(&mut world, 1, PLAYER, 0, 0);
    let fired = timed(9815, "TEST_LOW_HP", vec![SkillEffect::Faceoff]);
    world.data.skill_data.insert_for_test(fired);
    let carrier = timed(
        9816,
        "TEST_HP_WATCH",
        vec![SkillEffect::TriggerSkillByHpPercent {
            skill: (9815, 1),
            percent_from: 0,
            percent_to: 30,
        }],
    );
    land(&mut world, PLAYER, PLAYER, &carrier);
    let has = |w: &World| crate::game_loop::abnormal::has_buff(w, PLAYER, 9815);
    let change = |world: &mut World, cur: f64| {
        set_hp(world, PLAYER, 1000, cur);
        crate::game_loop::stats::passive_skills::refresh_on_hp_change(world, PLAYER);
    };
    change(&mut world, 800.0);
    assert!(!has(&world));
    change(&mut world, 250.0);
    assert!(has(&world));
    change(&mut world, 310.0);
    assert!(!has(&world));
}

/// One tick chain per buff: landing the same DoT again inside one period
/// replaces the chain (Java's new `BuffInfo` schedules its own task and the
/// old one is cancelled with the old info), so a period takes one tick, as
/// after a single landing, not two.
#[test]
fn a_relanded_dot_runs_one_tick_chain() {
    // The damage one period after the last of `landings` landings, one tick
    // apart.
    let period_damage = |landings: u32| {
        let (mut world, ..) = combat_test_world();
        let _rx = ingame_caster(&mut world, 1, PLAYER, 0, 0);
        add_test_npc(&mut world, NPC_OID, 20001, "Monster", 5, 100, 0, 0);
        let curse = timed(
            9812,
            "TEST_DOT_PERCENT",
            vec![SkillEffect::DamOverTimePercent {
                power: 0.01,
                ticks: 5,
                can_kill: false,
            }],
        );
        let interval = effects::dot_interval_ticks(5, world.cfg.character.effect_tick_ratio_ms);
        for i in 0..landings {
            if i > 0 {
                advance_ticks(&mut world, 1);
            }
            land(&mut world, PLAYER, NPC_OID, &curse);
        }
        set_hp(&mut world, NPC_OID, 100_000, 100_000.0);
        advance_ticks(&mut world, interval);
        100_000.0 - hp(&world, NPC_OID)
    };
    let single = period_damage(1);
    assert!(single > 0.0, "the chain ticked");
    assert_eq!(period_damage(2), single, "one tick per period, not two");
}

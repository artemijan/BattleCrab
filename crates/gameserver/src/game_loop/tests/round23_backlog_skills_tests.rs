//! Round 23 backlog, skills and effects: attached stance skills, the
//! transform-shadowed raise, the vitality expiry bonus, toggles replaced by a
//! grant, passive trigger carriers, `TargetMe` on a summon and the deferred
//! `ClassChange`.

use super::*;
use data::model::skill::effects::{SkillEffect, StatModifierEffect};
use data::model::skill::target::OperateType;
use data::model::stats::{Stat, StatModifierType};

const PLAYER: i32 = 3001;
const CID: u32 = 1;
const OWNER: i32 = 3002;

fn stat_skill(id: i32, level: i32, operate_type: OperateType) -> Skill {
    Skill {
        id,
        level,
        name: format!("R23 {id}"),
        operate_type,
        is_continuous: true,
        abnormal_type: format!("R23_{id}"),
        effects: vec![SkillEffect::StatModifier(StatModifierEffect {
            stat: Stat::PhysicalAttack,
            amount: 1.0,
            mode: StatModifierType::Diff,
            ..Default::default()
        })],
        ..Default::default()
    }
}

/// `attachSkillList` and `attachToggleGroupId` reach the skill: Elemental
/// Spike (11011) turns into Elemental Spike (Fire) 11012 under Fire Stance
/// 11007, and so on for the six stances.
#[test]
fn elemental_spike_carries_its_attach_list() {
    let skills = dist::skills();
    let spike = skills.get(11011, 1).expect("Elemental Spike");
    assert_eq!(spike.attach_toggle_group_id, 1);
    assert_eq!(spike.attach_skills.len(), 6);
    assert!(spike.attach_skills.contains(&(11007, 11012)));
    assert!(spike.attach_skills.contains(&(19313, 19314)));
    let stance = skills.get(11007, 1).expect("Fire Stance");
    assert_eq!(stance.toggle_group_id, spike.attach_toggle_group_id);
    // A skill without the tags keeps the defaults.
    let other = skills.get(11007, 1).unwrap();
    assert_eq!(other.attach_toggle_group_id, -1);
    assert!(other.attach_skills.is_empty());
}

/// A raise of an id a transform currently grants lands under the transform:
/// the untransform hands back the new level, not the old one.
#[test]
fn a_raise_under_a_transform_survives_the_untransform() {
    use data::model::components::skills::{SkillBook, TransformGrantedSkills};
    let mut book = SkillBook::default();
    book.0.insert(5, 1);
    let mut t = TransformGrantedSkills::default();
    t.grant(&mut book, 5, 9);
    assert_eq!(book.0.get(&5), Some(&9));
    assert!(t.learn_under(5, 2));
    assert!(!t.learn_under(6, 2), "not a granted id");
    t.restore(&mut book);
    assert_eq!(book.0.get(&5), Some(&2));
}

fn vitality_buff(id: i32) -> Skill {
    Skill {
        id,
        level: 1,
        name: format!("R23 {id}"),
        operate_type: OperateType::Active,
        is_continuous: true,
        abnormal_time: 600,
        abnormal_type: format!("R23_{id}"),
        effects: vec![SkillEffect::RecoverVitalityInPeaceZone {
            amount: 5.0,
            ticks: 0,
        }],
        ..Default::default()
    }
}

fn set_vitality(world: &mut World, points: i32) {
    world
        .objects
        .get_component_mut::<Player>(&PLAYER)
        .unwrap()
        .vitality_points = points;
}

/// `RecoverVitalityInPeaceZone`'s `amount × 100` lands when the buff runs its
/// course (J, fixed: Java's lookup in `onExit` always misses).
#[test]
fn the_vitality_bonus_is_paid_when_the_buff_runs_out() {
    let (mut world, ..) = combat_test_world();
    let _rx = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    let buff = vitality_buff(9871);
    world.data.skill_data.insert_for_test(buff.clone());
    assert!(effects::apply_continuous_effects(
        &mut world, PLAYER, PLAYER, &buff, None
    ));
    set_vitality(&mut world, 0);

    effects::handle_buff_finish(&mut world, PLAYER, 9871, effects::FinishType::Normal);

    assert_eq!(
        crate::game_loop::character::vitality::vitality_points(&world, PLAYER),
        500
    );
}

/// A dispelled carrier pays nothing.
#[test]
fn a_removed_vitality_buff_pays_no_bonus() {
    let (mut world, ..) = combat_test_world();
    let _rx = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    let buff = vitality_buff(9872);
    world.data.skill_data.insert_for_test(buff.clone());
    assert!(effects::apply_continuous_effects(
        &mut world, PLAYER, PLAYER, &buff, None
    ));
    set_vitality(&mut world, 0);

    effects::handle_buff_finish(&mut world, PLAYER, 9872, effects::FinishType::Removed);

    assert_eq!(
        crate::game_loop::character::vitality::vitality_points(&world, PLAYER),
        0
    );
}

/// `giveAvailableSkills` stops a running toggle the grant replaces, but not a
/// necessary one.
#[test]
fn a_granted_toggle_level_stops_the_running_one() {
    let (mut world, ..) = combat_test_world();
    let _rx = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    let plain = stat_skill(9873, 1, OperateType::Toggle);
    let mut necessary = stat_skill(9874, 1, OperateType::Toggle);
    necessary.necessary_toggle = true;
    for s in [&plain, &necessary] {
        world.data.skill_data.insert_for_test(s.clone());
        let mut raised = s.clone();
        raised.level = 2;
        world.data.skill_data.insert_for_test(raised);
        assert!(effects::apply_continuous_effects(
            &mut world, PLAYER, PLAYER, s, None
        ));
    }

    crate::game_loop::death::stop_replaced_toggles(&mut world, PLAYER, &[(9873, 2), (9874, 2)]);

    assert!(!crate::game_loop::skills::abnormal::has_buff(
        &world, PLAYER, 9873
    ));
    assert!(crate::game_loop::skills::abnormal::has_buff(
        &world, PLAYER, 9874
    ));
}

/// A passive whose `<passiveConditions>` fail is not a started carrier. J,
/// fixed: Java's `EffectList.addPassive` checks nothing, so its triggers
/// would listen anyway. This one wants HP at 30 % or less.
#[test]
fn a_passive_with_failing_conditions_is_not_started() {
    use data::model::skill::condition::SkillCondition;
    use data::model::skill::{AffectType, PercentType, Vital};
    const PASSIVE: i32 = 9_2375;
    let (mut world, ..) = combat_test_world();
    let _rx = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    let passive = Skill {
        passive_conditions: vec![SkillCondition::RemainVital {
            vital: Vital::Hp,
            amount: 30,
            percent: PercentType::Less,
            affect: AffectType::Caster,
        }],
        ..stat_skill(PASSIVE, 1, OperateType::Passive)
    };
    learn_skill(&mut world, PLAYER, &passive);
    let started = |world: &World| {
        effects::started_skills(world, PLAYER)
            .iter()
            .any(|s| s.id == PASSIVE)
    };

    assert!(!started(&world), "at full HP the condition fails");

    let v = world
        .objects
        .get_component_mut::<data::model::components::stats::Vitals>(&PLAYER)
        .unwrap();
    v.cur_hp = f64::from(v.max_hp) * 0.1;
    assert!(started(&world), "at 10 % HP it holds");
}

fn summon_bear(world: &mut World) -> i32 {
    const BEAR: i32 = 47311;
    let mut t = data::npc_data::default_template(BEAR);
    t.type_name = "Servitor".into();
    t.level = 5;
    t.base_hp_max = 400.0;
    t.collision_radius = 10.0;
    world.data.npc_data.insert_for_test(t);
    crate::game_loop::servitor::summon_servitor(world, OWNER, BEAR, 1, 1200, 0, 0)
        .expect("summoned")
}

/// `TargetMe` locks a summon too (`effected.isPlayable()`).
#[test]
fn target_me_locks_a_summon() {
    let (mut world, ..) = combat_test_world();
    let _c = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    let _o = ingame_caster(&mut world, 2, OWNER, 50, 0);
    let bear = summon_bear(&mut world);
    let taunt = Skill {
        id: 9875,
        level: 1,
        effects: vec![SkillEffect::TargetMe],
        ..Default::default()
    };

    effects::control::start_effects(&mut world, PLAYER, bear, &taunt);

    assert_eq!(
        world
            .objects
            .get_component::<data::model::components::combat::LockedTarget>(&bear)
            .map(|l| l.0),
        Some(PLAYER)
    );
}

/// `ClassChange.instant` switches the class 500 ms after the cast, not at
/// once.
#[test]
fn class_change_waits_half_a_second() {
    let (mut world, ..) = combat_test_world();
    let _rx = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    let change = Skill {
        id: 9876,
        level: 1,
        effects: vec![SkillEffect::ClassChange { index: 1 }],
        ..Default::default()
    };

    effects::apply_skill_effects(&mut world, PLAYER, PLAYER, &change);

    let due = world.tick + data::model::ticks::ms_to_ticks(500);
    assert!(
        world
            .scheduler
            .pending_for_test()
            .into_iter()
            .any(|(at, task)| at == due
                && task
                    == crate::game_loop::scheduler::ScheduledTask::ClassChange {
                        object_id: PLAYER,
                        index: 1,
                    })
    );
}

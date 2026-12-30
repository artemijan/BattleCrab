//! Toggles and stances: the skill attached to a stance, a toggle replaced by a
//! grant, and a passive carrier whose conditions fail.

use super::*;
use data::model::skill::effects::{SkillEffect, StatModifierEffect};
use data::model::skill::target::OperateType;
use data::model::stats::{Stat, StatModifierType};

const PLAYER: i32 = 3001;
const CID: u32 = 1;

fn stat_skill(id: i32, level: i32, operate_type: OperateType) -> Skill {
    Skill {
        id,
        level,
        operate_type,
        is_continuous: true,
        abnormal_type: format!("BUFF_{id}"),
        effects: vec![SkillEffect::StatModifier(StatModifierEffect {
            stat: Stat::PhysicalAttack,
            amount: 1.0,
            mode: StatModifierType::Diff,
            ..Default::default()
        })],
        ..Default::default()
    }
}

/// `Skill.getAttachedSkill`: with a toggle of its group up, a click casts the
/// skill attached to that toggle, at the clicked level or the attached skill's
/// highest; with none up, or one the list doesn't name, the clicked skill.
#[test]
fn a_stance_casts_the_skill_attached_to_it() {
    const SPIKE: i32 = 92_310;
    const STANCE: i32 = 92_311;
    const OTHER_STANCE: i32 = 92_312;
    const UNLISTED_STANCE: i32 = 92_313;
    const ATTACHED: i32 = 92_321;
    const OTHER_ATTACHED: i32 = 92_322;
    const GROUP: i32 = 4;
    let cast_under = |stance: Option<i32>| {
        let (mut world, ..) = combat_test_world();
        let _rx = ingame_caster(&mut world, CID, PLAYER, 0, 0);
        for id in [STANCE, OTHER_STANCE, UNLISTED_STANCE] {
            world.data.skill_data.insert_for_test(Skill {
                toggle_group_id: GROUP,
                ..stat_skill(id, 1, OperateType::Toggle)
            });
        }
        let timed = |id, level| Skill {
            hit_time: 2000,
            ..stat_skill(id, level, OperateType::Active)
        };
        let spike = Skill {
            attach_toggle_group_id: GROUP,
            attach_skills: vec![(OTHER_STANCE, OTHER_ATTACHED), (STANCE, ATTACHED)],
            ..timed(SPIKE, 3)
        };
        world.data.skill_data.insert_for_test(spike);
        for (id, levels) in [(ATTACHED, 2), (OTHER_ATTACHED, 4)] {
            for level in 1..=levels {
                world.data.skill_data.insert_for_test(timed(id, level));
            }
        }
        world
            .comp_mut::<data::model::components::skills::SkillBook>(PLAYER)
            .0
            .insert(SPIKE, 3);
        if let Some(id) = stance {
            let skill = skill_by_id(&world, id, 1).unwrap();
            effects::apply_skill_effects(&mut world, PLAYER, PLAYER, &skill);
        }
        handle_request_magic_skill_use(&mut world, CID, &magic_skill_use_body(SPIKE, false));
        world
            .objects
            .get_component::<data::model::components::combat::Casting>(&PLAYER)
            .map(|c| (c.0.skill_id, c.0.skill_level))
    };
    assert_eq!(cast_under(None), Some((SPIKE, 3)));
    assert_eq!(cast_under(Some(STANCE)), Some((ATTACHED, 2)), "its highest");
    assert_eq!(cast_under(Some(OTHER_STANCE)), Some((OTHER_ATTACHED, 3)));
    assert_eq!(cast_under(Some(UNLISTED_STANCE)), Some((SPIKE, 3)));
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

    let v = world.vitals_mut(PLAYER);
    v.cur_hp = f64::from(v.max_hp) * 0.1;
    assert!(started(&world), "at 10 % HP it holds");
}

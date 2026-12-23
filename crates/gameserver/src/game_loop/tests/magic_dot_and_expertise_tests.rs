//! `MagicalDamageOverTime` and `CrystalGradeModify`, from Salvation's Java
//! (Essence has neither), and Salvation's grade-penalty rule.

use super::*;
use crate::model::components::skills::OptionSkills;
use crate::model::components::stats::ExpertisePenalty;
use crate::model::inventory::{Inventory, OpenSlots};
use crate::model::skill::Skill;
use crate::model::skill::effects::SkillEffect;
use crate::model::skill::target::OperateType;

const PLAYER: i32 = 3001;

#[test]
fn the_carriers_parse() {
    let skills = dist::skills();
    assert!(skills.get(11139, 1).unwrap().effects.iter().any(|e| matches!(
        e,
        SkillEffect::MagicalDamageOverTime { power, ticks, .. } if *power > 0.0 && *ticks > 0
    )));
    assert!(
        skills
            .get(17569, 1)
            .unwrap()
            .effects
            .iter()
            .any(|e| matches!(e, SkillEffect::CrystalGradeModify { amount: 1 }))
    );
}

/// Each tick is a magic hit: more power, more damage.
#[test]
fn magical_damage_over_time_ticks_a_magic_hit() {
    let tick_damage = |power: f64| {
        let (mut world, ..) = combat_test_world();
        let _rx = ingame_caster(&mut world, 1, PLAYER, 0, 0);
        add_test_npc(&mut world, NPC_OID, 20001, "Monster", 1, 100, 0, 0);
        let skill = Skill {
            id: 9830,
            level: 1,
            magic_type: 1,
            operate_type: OperateType::Active,
            is_continuous: true,
            is_debuff: true,
            abnormal_time: 600,
            abnormal_type: "TEST_MAGIC_DOT".into(),
            activate_rate: -1,
            effects: vec![SkillEffect::MagicalDamageOverTime {
                power,
                ticks: 5,
                can_kill: false,
            }],
            ..Default::default()
        };
        world.data.skill_data.insert_for_test(skill.clone());
        effects::apply_skill_effects(&mut world, PLAYER, NPC_OID, &skill);
        {
            let v = world.objects.get_component_mut::<Vitals>(&NPC_OID).unwrap();
            (v.max_hp, v.cur_hp) = (1_000_000, 1_000_000.0);
        }
        // High rolls: no magic failure, the top of the random spread.
        world.force_rolls(std::iter::repeat_n(99, 50));
        let chain = effects::damage::tick_chain(&world, NPC_OID, 9830);
        effects::handle_dam_over_time_tick(&mut world, PLAYER, NPC_OID, 9830, 1, chain);
        1_000_000.0
            - world
                .objects
                .get_component::<Vitals>(&NPC_OID)
                .unwrap()
                .cur_hp
    };
    let (low, high) = (tick_damage(50.0), tick_damage(100.0));
    assert!(low > 0.0, "{low}");
    assert!(high > low, "{low} {high}");
}

fn expertise_world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = combat_test_world();
    world.data.item_data = dist::items_owned();
    world.data.skill_data = dist::skills_owned();
    let rx = ingame_caster(&mut world, 1, PLAYER, 0, 0);
    world
        .objects
        .add_components(&PLAYER, ExpertisePenalty::default());
    (world, rx)
}

fn wear(world: &mut World, items: &[i32]) {
    {
        let World { objects, data, .. } = world;
        let inv = objects.get_component_mut::<Inventory>(&PLAYER).unwrap();
        for (i, &item_id) in items.iter().enumerate() {
            let oid = 70_000 + i as i32;
            inv.add_item(&data.item_data, oid, item_id, 1);
            inv.equip_item(&data.item_data, oid, OpenSlots::BEFORE_ENTER_WORLD);
        }
    }
    crate::game_loop::skills::expertise::refresh_expertise_penalty(world, PLAYER);
}

fn penalty(world: &World) -> (i32, i32) {
    let p = world
        .objects
        .get_component::<ExpertisePenalty>(&PLAYER)
        .unwrap();
    (p.weapon, p.armor)
}

/// An expertise-less player in a D-grade Bastard Sword takes a weapon penalty
/// of 1. The D-grade Expertise Rune's passive lifts expertise a grade, and
/// the penalty goes as the passive starts.
#[test]
fn an_expertise_rune_lifts_the_grade_penalty() {
    let (mut world, _rx) = expertise_world();
    wear(&mut world, &[69]);
    assert_eq!(penalty(&world), (1, 0));

    world.objects.add_components(
        &PLAYER,
        OptionSkills([(17569, 1)].into_iter().collect(), Default::default()),
    );
    crate::game_loop::stats::passive_skills::refresh_conditioned_passives(&mut world, PLAYER);
    assert_eq!(penalty(&world), (0, 0));
}

/// Salvation counts over-grade armor pieces rather than grades over: a D
/// breastplate and D gaiters make 2.
#[test]
fn the_armor_penalty_counts_pieces() {
    let (mut world, _rx) = expertise_world();
    wear(&mut world, &[58, 59]);
    assert_eq!(penalty(&world), (0, 2));
}

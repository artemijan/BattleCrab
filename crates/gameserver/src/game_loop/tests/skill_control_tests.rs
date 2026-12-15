//! `BlockSkill`, `DisableSkill`, `SkillTurningOverTime`, `TransferHate` and
//! `HpCpHeal`, from the Essence branch.

use super::*;
use crate::model::components::combat::Casting;
use crate::model::components::stats::{PlayerVitals, Vitals};
use crate::model::npc::AggroList;
use crate::model::skill::Skill;
use crate::model::skill::effects::SkillEffect;

const PLAYER: i32 = 3001;
const OTHER: i32 = 3002;

fn world() -> (World, [UnboundedReceiver<bytes::Bytes>; 2]) {
    let (mut world, ..) = cast_test_world();
    let a = ingame_caster(&mut world, 1, PLAYER, 0, 0);
    let b = ingame_caster(&mut world, 2, OTHER, 50, 0);
    (world, [a, b])
}

fn effects_of(id: i32) -> Vec<SkillEffect> {
    dist::skills().get(id, 1).unwrap().effects.clone()
}

#[test]
fn the_carriers_parse() {
    // Identity Crisis: every magic type but 6.
    assert!(effects_of(1570).iter().any(|e| matches!(
        e,
        SkillEffect::BlockSkill { magic_types, skill_ids }
            if magic_types == &[0, 1, 2, 3, 4, 5, 7, 22] && skill_ids.is_empty()
    )));
    // Final Ultimate Defense locks 10020 and 10021.
    assert!(effects_of(10017).iter().any(|e| matches!(
        e,
        SkillEffect::DisableSkill { skill_ids } if skill_ids == &[10020, 10021]
    )));
    assert!(effects_of(11262).iter().any(|e| matches!(
        e,
        SkillEffect::SkillTurningOverTime {
            chance: 25,
            static_chance: false,
            ticks: 1
        }
    )));
    assert!(matches!(
        effects_of(489).as_slice(),
        [SkillEffect::TransferHate { chance: 100 }] | [SkillEffect::TransferHate { .. }]
    ));
    assert!(
        dist::skills()
            .get(11755, 1)
            .unwrap()
            .effects
            .iter()
            .any(|e| matches!(e, SkillEffect::HpCpHeal { .. }))
    );
}

/// A timed copy of `effect` under its own id.
fn buff(world: &mut World, id: i32, effect: SkillEffect) -> Skill {
    let s = Skill {
        id,
        level: 1,
        abnormal_time: 60,
        abnormal_type: format!("TEST_{id}"),
        effects: vec![effect],
        ..Default::default()
    };
    world.data.skill_data.insert_for_test(s.clone());
    s
}

/// `BlockSkill` refuses a skill of a listed magic type or id, and nothing
/// else.
#[test]
fn block_skill_refuses_the_listed_skills() {
    let (mut world, _rx) = world();
    let b = buff(
        &mut world,
        9740,
        SkillEffect::BlockSkill {
            magic_types: vec![1],
            skill_ids: vec![9742],
        },
    );
    effects::apply_skill_effects(&mut world, PLAYER, PLAYER, &b);
    let magic = Skill {
        id: 9741,
        magic_type: 1,
        ..Default::default()
    };
    let listed = Skill {
        id: 9742,
        ..Default::default()
    };
    let other = Skill {
        id: 9743,
        ..Default::default()
    };
    assert!(effects::skill_use_blocked(&world, PLAYER, &magic));
    assert!(effects::skill_use_blocked(&world, PLAYER, &listed));
    assert!(!effects::skill_use_blocked(&world, PLAYER, &other));
    effects::handle_buff_expire(&mut world, PLAYER, 9740);
    assert!(!effects::skill_use_blocked(&world, PLAYER, &magic));
}

/// `DisableSkill` locks the known skills for the buff's length.
#[test]
fn disable_skill_locks_known_skills_while_it_lasts() {
    let (mut world, _rx) = world();
    let known = Skill {
        id: 9744,
        level: 1,
        reuse_delay: 0,
        ..Default::default()
    };
    learn_skill(&mut world, PLAYER, &known);
    let d = buff(
        &mut world,
        9745,
        SkillEffect::DisableSkill {
            skill_ids: vec![9744, 9746],
        },
    );
    effects::apply_skill_effects(&mut world, PLAYER, PLAYER, &d);
    assert!(crate::game_loop::skills::cast::is_skill_disabled(
        &world, PLAYER, &known
    ));
    effects::handle_buff_expire(&mut world, PLAYER, 9745);
    assert!(!crate::game_loop::skills::cast::is_skill_disabled(
        &world, PLAYER, &known
    ));
}

fn casting(world: &mut World, oid: i32, skill_id: i32) {
    world.objects.add_components(
        &oid,
        Casting(crate::model::CastState {
            skill_id,
            skill_level: 1,
            skill_sub_level: 0,
            target_object_id: PLAYER,
            seq: 1,
            launched: false,
            cancel_ms: 0,
            cool_ms: 0,
            trigger_item_object_id: 0,
            item_potion: false,
        }),
    );
}

/// `breakCast` stops only a magic skill: Wind Strike (1177) breaks, Power
/// Strike (3) does not.
#[test]
fn break_cast_stops_only_magic() {
    let (mut world, _rx) = world();
    let skills = dist::skills();
    for id in [1177, 3] {
        world
            .data
            .skill_data
            .insert_for_test(skills.get(id, 1).unwrap().clone());
    }
    casting(&mut world, OTHER, 3);
    crate::game_loop::skills::cast::break_cast(&mut world, OTHER);
    assert!(world.objects.has_component::<Casting>(&OTHER));
    casting(&mut world, OTHER, 1177);
    crate::game_loop::skills::cast::break_cast(&mut world, OTHER);
    assert!(!world.objects.has_component::<Casting>(&OTHER));
}

/// Shift Target: a mob's hate of the caster moves onto the effected. With the
/// caster all it hated, `reduceHate`'s tail clears the list first, so the
/// caster's entry is gone.
#[test]
fn shift_target_moves_the_hate() {
    let (mut world, _rx) = world();
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 5, 100, 0, 0);
    world
        .objects
        .get_component_mut::<AggroList>(&NPC_OID)
        .unwrap()
        .0
        .entry(PLAYER)
        .or_default()
        .hate = 500.0;
    let shift = Skill {
        id: 9747,
        level: 1,
        affect_range: 1000,
        effect_range: -1,
        effects: vec![SkillEffect::TransferHate { chance: 100 }],
        ..Default::default()
    };
    world.force_rolls([0; 8]);
    effects::apply_skill_effects(&mut world, PLAYER, OTHER, &shift);
    let aggro = world.objects.get_component::<AggroList>(&NPC_OID).unwrap();
    assert!(!aggro.0.contains_key(&PLAYER));
    assert_eq!(aggro.0.get(&OTHER).map(|i| i.hate), Some(500.0));
}

/// `HpCpHeal`: what HP cannot take spills into CP, each with its line.
#[test]
fn hp_cp_heal_spills_into_cp() {
    let (mut world, [mut a, mut b]) = world();
    {
        let v = world.objects.get_component_mut::<Vitals>(&OTHER).unwrap();
        (v.max_hp, v.cur_hp) = (1000, 900.0);
        let p = world
            .objects
            .get_component_mut::<PlayerVitals>(&OTHER)
            .unwrap();
        (p.max_cp, p.cur_cp) = (1000, 0.0);
    }
    let heal = Skill {
        id: 9748,
        level: 1,
        magic_type: 2, // static: no m.atk or crit terms
        effects: vec![SkillEffect::HpCpHeal { power: 300.0 }],
        ..Default::default()
    };
    assert!(heal.is_static());
    drain(&mut a);
    drain(&mut b);
    effects::apply_skill_effects(&mut world, PLAYER, OTHER, &heal);
    let hp = world
        .objects
        .get_component::<Vitals>(&OTHER)
        .unwrap()
        .cur_hp;
    let cp = world
        .objects
        .get_component::<PlayerVitals>(&OTHER)
        .unwrap()
        .cur_cp;
    assert_eq!((hp, cp), (1000.0, 200.0));
    let out = drain(&mut b);
    assert!(has_sm(
        &out,
        server_packets::sm_ids::S2_HP_HAS_BEEN_RESTORED_BY_C1
    ));
    assert!(has_sm(
        &out,
        server_packets::sm_ids::S2_CP_HAS_BEEN_RESTORED_BY_C1
    ));
}

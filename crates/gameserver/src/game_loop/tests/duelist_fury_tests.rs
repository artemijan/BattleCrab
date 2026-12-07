//! `DuelistFury` (from Salvation's Java; Essence has no carrier),
//! `ModifyVital` and `MagicalDamageByAbnormalSlot` (from the Essence branch).

use super::*;
use crate::model::components::stats::PlayerVitals;
use crate::model::skill::Skill;
use crate::model::skill::effects::{SkillEffect, VitalModify};
use crate::model::skill::target::OperateType;

const A: i32 = 3001;
const B: i32 = 3002;

fn effects_of(id: i32) -> Vec<SkillEffect> {
    dist::skills().get(id, 1).unwrap().effects.clone()
}

fn timed(id: i32, abnormal: &str, effect: SkillEffect, debuff: bool) -> Skill {
    Skill {
        id,
        level: 1,
        operate_type: OperateType::Active,
        is_continuous: true,
        is_debuff: debuff,
        abnormal_time: 60,
        abnormal_type: abnormal.into(),
        activate_rate: -1,
        effects: vec![effect],
        ..Default::default()
    }
}

fn fury() -> Skill {
    timed(9797, "DUELIST_SPIRIT", SkillEffect::DuelistFury, false)
}

fn faceoff() -> Skill {
    timed(9798, "FACEOFF_TEST", SkillEffect::Faceoff, false)
}

/// Lands `skill` on `oid`, then puts both players back at 4000/5000 HP and no
/// CP: a landing buff rebuilds the max pools from the template.
fn grant(world: &mut World, oid: i32, skill: &Skill) {
    world.data.skill_data.insert_for_test(skill.clone());
    effects::apply_continuous_effects(world, oid, oid, skill, None);
    reset_pools(world);
}

fn reset_pools(world: &mut World) {
    for oid in [A, B] {
        let v = world.objects.get_component_mut::<Vitals>(&oid).unwrap();
        (v.max_hp, v.cur_hp) = (5000, 4000.0);
        let pv = world
            .objects
            .get_component_mut::<PlayerVitals>(&oid)
            .unwrap();
        pv.cur_cp = 0.0;
    }
}

fn hp(world: &World, oid: i32) -> f64 {
    world.objects.get_component::<Vitals>(&oid).unwrap().cur_hp
}

fn two_players() -> (World, tokio::sync::mpsc::UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = combat_test_world();
    let rx = ingame_caster(&mut world, 1, A, 0, 0);
    let _b = ingame_caster(&mut world, 2, B, 50, 0);
    for oid in [A, B] {
        let v = world.objects.get_component_mut::<Vitals>(&oid).unwrap();
        (v.max_hp, v.cur_hp) = (5000, 4000.0);
        let pv = world
            .objects
            .get_component_mut::<PlayerVitals>(&oid)
            .unwrap();
        pv.cur_cp = 0.0;
    }
    (world, rx)
}

#[test]
fn the_carriers_parse() {
    assert!(
        effects_of(10319)
            .iter()
            .any(|e| matches!(e, SkillEffect::DuelistFury))
    );
    assert!(effects_of(16389).iter().any(|e| matches!(
        e,
        SkillEffect::ModifyVital {
            mode: VitalModify::Set,
            hp: 1,
            mp: 1,
            cp: 1
        }
    )));
    assert!(effects_of(15226).iter().any(|e| matches!(
        e,
        SkillEffect::MagicalDamageByAbnormalSlot { power, abnormals }
            if *power == 500.0 && *abnormals == ["PD_DOWN"]
    )));
}

/// The bearer takes no damage from an attacker without Faceoff, and the
/// attacker reads "blocked"; Faceoff gets through.
#[test]
fn duelist_fury_blocks_damage_unless_faced_off() {
    let (mut world, mut rx) = two_players();
    grant(&mut world, B, &fury());
    drain(&mut rx);
    let hit = crate::game_loop::combat::DamageHit::default();
    crate::game_loop::combat::apply_physical_damage(&mut world, A, B, 500.0, hit);
    assert_eq!(hp(&world, B), 4000.0);
    crate::game_loop::combat::send_damage_message(&world, A, B, 500, hit);
    assert!(has_sm(
        &drain(&mut rx),
        server_packets::sm_ids::THE_ATTACK_HAS_BEEN_BLOCKED
    ));

    grant(&mut world, A, &faceoff());
    crate::game_loop::combat::apply_physical_damage(&mut world, A, B, 500.0, hit);
    assert_eq!(hp(&world, B), 3500.0);
}

/// A player without the fury lands no debuff and no `ModifyVital` on a
/// bearer; one with it does.
#[test]
fn duelist_fury_shuts_out_players_without_it() {
    let (mut world, _rx) = two_players();
    grant(&mut world, B, &fury());
    let debuff = timed(
        9799,
        "PD_DOWN",
        SkillEffect::DuelistFury, // any body: the gate is what's tested
        true,
    );
    world.data.skill_data.insert_for_test(debuff.clone());
    let has = |w: &World| crate::game_loop::abnormal::has_buff(w, B, 9799);
    effects::apply_continuous_effects(&mut world, A, B, &debuff, None);
    assert!(!has(&world));

    let drain_hp = Skill {
        id: 9800,
        level: 1,
        effects: vec![SkillEffect::ModifyVital {
            mode: VitalModify::Set,
            hp: 1,
            mp: -1,
            cp: -1,
        }],
        ..Default::default()
    };
    effects::apply_skill_effects(&mut world, A, B, &drain_hp);
    assert_eq!(hp(&world, B), 4000.0);

    grant(&mut world, A, &fury());
    effects::apply_continuous_effects(&mut world, A, B, &debuff, None);
    assert!(has(&world));
    effects::apply_skill_effects(&mut world, A, B, &drain_hp);
    assert_eq!(hp(&world, B), 1.0);
}

/// `PER` moves only whole hundreds (Java's `int / 100`); `DIFF` adds and
/// clamps to the pool.
#[test]
fn modify_vital_percent_truncates() {
    let (mut world, _rx) = two_players();
    let per = |hp| Skill {
        id: 9801,
        level: 1,
        effects: vec![SkillEffect::ModifyVital {
            mode: VitalModify::Per,
            hp,
            mp: 0,
            cp: 0,
        }],
        ..Default::default()
    };
    effects::apply_skill_effects(&mut world, A, B, &per(50));
    assert_eq!(hp(&world, B), 4000.0, "50 / 100 is 0");
    effects::apply_skill_effects(&mut world, A, B, &per(100));
    assert_eq!(hp(&world, B), 5000.0, "+100 % of the max, clamped");
}

/// Sword Wave's shape: the nuke lands only on a target carrying one of its
/// abnormal types.
#[test]
fn magical_damage_by_abnormal_slot_needs_the_abnormal() {
    let (mut world, _rx) = two_players();
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 5, 100, 0, 0);
    let v = world.objects.get_component_mut::<Vitals>(&NPC_OID).unwrap();
    (v.max_hp, v.cur_hp) = (100_000, 100_000.0);
    let nuke = Skill {
        id: 9802,
        level: 1,
        magic_type: 1,
        effects: vec![SkillEffect::MagicalDamageByAbnormalSlot {
            power: 500.0,
            abnormals: vec!["PD_DOWN".into()],
        }],
        ..Default::default()
    };
    world.force_rolls([99; 8]);
    effects::apply_skill_effects(&mut world, A, NPC_OID, &nuke);
    world.clear_forced_rolls();
    assert_eq!(hp(&world, NPC_OID), 100_000.0);

    let mark = timed(9803, "PD_DOWN", SkillEffect::DuelistFury, false);
    world.data.skill_data.insert_for_test(mark.clone());
    effects::apply_continuous_effects(&mut world, NPC_OID, NPC_OID, &mark, None);
    effects::apply_skill_effects(&mut world, A, NPC_OID, &nuke);
    assert!(hp(&world, NPC_OID) < 100_000.0);
}

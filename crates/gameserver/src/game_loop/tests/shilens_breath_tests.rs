//! Shilen's Breath and the one-carrier effects around it (`ProtectDeathPenalty`,
//! `Recovery`, `HpCpHealCritical`, `MagicalAbnormalDispelDamage`,
//! `AddPcCafePoints`), from Salvation's Java.

use super::*;
use crate::game_loop::combat::death::{self, shilens_breath};
use crate::model::skill::effects::SkillEffect;
use crate::network::server_packets::sm_ids;

const VICTIM: i32 = 3001;
const MOB: i32 = NPC_OID + 40;

fn world_with_victim() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = combat_test_world();
    let rx = ingame_caster(&mut world, 1, VICTIM, 0, 0);
    for (id, levels) in [
        (shilens_breath::SHILENS_BREATH, 5),
        (14577, 1),
        (2286, 1),
        (19209, 1),
    ] {
        for level in 1..=levels {
            let skill = dist::skills().get(id, level).unwrap().clone();
            world.data.skill_data.insert_for_test(skill);
        }
    }
    (world, rx)
}

fn sms(rx: &mut UnboundedReceiver<bytes::Bytes>) -> Vec<i16> {
    drain(rx)
        .iter()
        .filter(|p| p.first() == Some(&0x62))
        .map(|p| sm_id(p))
        .collect()
}

fn effects_of(id: i32) -> Vec<SkillEffect> {
    dist::skills().get(id, 1).unwrap().effects.clone()
}

#[test]
fn the_carriers_parse() {
    assert!(
        effects_of(30512)
            .iter()
            .any(|e| matches!(e, SkillEffect::AttackBehind))
    );
    assert!(
        effects_of(19209)
            .iter()
            .any(|e| matches!(e, SkillEffect::HpCpHealCritical))
    );
    assert!(
        effects_of(14577)
            .iter()
            .any(|e| matches!(e, SkillEffect::ProtectDeathPenalty))
    );
    assert!(
        effects_of(239)
            .iter()
            .any(|e| matches!(e, SkillEffect::RemoveEquipPenalty))
    );
    assert!(
        effects_of(2353)
            .iter()
            .any(|e| matches!(e, SkillEffect::DetectHiddenObjects))
    );
    assert!(
        effects_of(2274)
            .iter()
            .any(|e| matches!(e, SkillEffect::ChangeFishingMastery))
    );
    assert!(
        effects_of(2841)
            .iter()
            .any(|e| matches!(e, SkillEffect::AddPcCafePoints { amount: 700 }))
    );
    assert!(
        effects_of(10526)
            .iter()
            .any(|e| matches!(e, SkillEffect::DeleteTopAgro { chance: 100 }))
    );
    assert!(effects_of(11271).iter().any(|e| matches!(
        e,
        SkillEffect::MagicalAbnormalDispelDamage { abnormal_type, .. } if abnormal_type == "MARK_DEBUF_B"
    )));
    // Noblesse Fortune: `deathPenalty -100` against raids.
    assert!(effects_of(1325).iter().any(|e| matches!(
        e,
        SkillEffect::ReduceDropPenalty { death_penalty_mul, kind: crate::model::skill::ReduceDropKind::Raid, .. }
            if *death_penalty_mul == 0.0
    )));
}

/// A death to a monster rolls `DeathPenaltyChance`; on a hit the breath lands
/// at level 1 with its notice and stays through the death (`irreplaceableBuff`).
#[test]
fn a_death_to_a_monster_brings_shilens_breath() {
    let (mut world, mut rx) = world_with_victim();
    add_test_npc(&mut world, MOB, 20001, "Monster", 1, 50, 0, 0);
    world.cfg.character.death_penalty_chance = 100;
    drain(&mut rx);
    death::player_do_die(&mut world, VICTIM, MOB);
    assert_eq!(shilens_breath::level(&world, VICTIM), 1);
    assert!(sms(&mut rx).contains(&sm_ids::YOU_VE_BEEN_AFFLICTED_BY_SHILEN_S_BREATH_LEVEL_S1));

    shilens_breath::increase(&mut world, VICTIM);
    assert_eq!(shilens_breath::level(&world, VICTIM), 2, "one level up");
    for _ in 0..5 {
        shilens_breath::increase(&mut world, VICTIM);
    }
    assert_eq!(shilens_breath::level(&world, VICTIM), 5, "capped at 5");
}

/// With the chance at 0 only an `isDeathPenalty` killer afflicts.
#[test]
fn an_is_death_penalty_npc_always_afflicts() {
    let (mut world, _rx) = world_with_victim();
    world.cfg.character.death_penalty_chance = 0;
    add_test_npc(&mut world, MOB, 20001, "Monster", 1, 50, 0, 0);
    shilens_breath::on_death(&mut world, VICTIM, MOB);
    assert_eq!(shilens_breath::level(&world, VICTIM), 0);

    let mut boss = world.data.npc_data.get(20001).unwrap().clone();
    boss.death_penalty = true;
    world.data.npc_data.insert_for_test(boss);
    shilens_breath::on_death(&mut world, VICTIM, MOB);
    assert_eq!(shilens_breath::level(&world, VICTIM), 1);
}

/// Eva's Breath (`PROTECT_DEATH_PENALTY`) spares its bearer the roll.
#[test]
fn evas_breath_protects() {
    let (mut world, _rx) = world_with_victim();
    world.cfg.character.death_penalty_chance = 100;
    add_test_npc(&mut world, MOB, 20001, "Monster", 1, 50, 0, 0);
    land_skill_on_target(&mut world, 14577, VICTIM);
    shilens_breath::on_death(&mut world, VICTIM, MOB);
    assert_eq!(shilens_breath::level(&world, VICTIM), 0);
}

/// A player killer afflicts only a victim with negative reputation.
#[test]
fn a_player_killer_afflicts_only_the_negative_reputation() {
    let (mut world, _rx) = world_with_victim();
    world.cfg.character.death_penalty_chance = 100;
    let _k = ingame_caster(&mut world, 2, 3002, 50, 0);
    shilens_breath::on_death(&mut world, VICTIM, 3002);
    assert_eq!(shilens_breath::level(&world, VICTIM), 0);
    world
        .objects
        .get_component_mut::<crate::model::Player>(&VICTIM)
        .unwrap()
        .reputation = -100;
    shilens_breath::on_death(&mut world, VICTIM, 3002);
    assert_eq!(shilens_breath::level(&world, VICTIM), 1);
}

/// F38: Scroll: Recovery lowers the breath a level, and from level 1 purifies
/// it. Java parked the lower level behind the higher and removed nothing.
#[test]
fn recovery_lowers_and_then_purifies() {
    let (mut world, mut rx) = world_with_victim();
    for _ in 0..3 {
        shilens_breath::increase(&mut world, VICTIM);
    }
    assert_eq!(shilens_breath::level(&world, VICTIM), 3);
    drain(&mut rx);
    let scroll = dist::skills().get(2286, 1).unwrap().clone();
    effects::apply_skill_effects(&mut world, VICTIM, VICTIM, &scroll);
    assert_eq!(shilens_breath::level(&world, VICTIM), 2);
    assert!(sms(&mut rx).contains(&sm_ids::YOU_VE_BEEN_AFFLICTED_BY_SHILEN_S_BREATH_LEVEL_S1));

    effects::apply_skill_effects(&mut world, VICTIM, VICTIM, &scroll);
    effects::apply_skill_effects(&mut world, VICTIM, VICTIM, &scroll);
    assert_eq!(shilens_breath::level(&world, VICTIM), 0, "gone, not hidden");
    assert!(sms(&mut rx).contains(&sm_ids::SHILEN_S_BREATH_HAS_BEEN_PURIFIED));
}

/// Divinity of Einhasad: every magic `HpCpHeal` its bearer casts crits.
#[test]
fn divinity_forces_the_hp_cp_heal_crit() {
    let (mut world, mut rx) = world_with_victim();
    let heal = dist::skills().get(11806, 1).unwrap().clone();
    let crits = (0..5)
        .filter(|_| {
            drain(&mut rx);
            effects::apply_skill_effects(&mut world, VICTIM, VICTIM, &heal);
            sms(&mut rx).contains(&sm_ids::M_CRITICAL)
        })
        .count();
    assert!(crits < 5, "without the buff a heal crits only on its roll");
    land_skill_on_target(&mut world, 19209, VICTIM);
    for _ in 0..5 {
        drain(&mut rx);
        effects::apply_skill_effects(&mut world, VICTIM, VICTIM, &heal);
        assert!(sms(&mut rx).contains(&sm_ids::M_CRITICAL));
    }
}

/// Mark Retriever hits only a target that loses the named mark to it.
#[test]
fn mark_retriever_strips_the_mark_and_hits() {
    use crate::model::components::stats::Vitals;
    let (mut world, mut rx) = world_with_victim();
    add_test_npc(&mut world, MOB, 20001, "Monster", 80, 50, 0, 0);
    if let Some(v) = world.objects.get_component_mut::<Vitals>(&MOB) {
        v.cur_hp = 1_000_000.0;
    }
    let hp = |world: &World| world.objects.get_component::<Vitals>(&MOB).unwrap().cur_hp;
    let retriever = dist::skills().get(11271, 1).unwrap().clone();
    drain(&mut rx);
    let before = hp(&world);
    effects::apply_skill_effects(&mut world, VICTIM, MOB, &retriever);
    assert_eq!(hp(&world), before, "no mark, no damage");

    let mark = model::skill::Skill {
        id: 9971,
        level: 1,
        abnormal_type: "MARK_DEBUF_B".into(),
        abnormal_time: 30,
        is_continuous: true,
        effects: vec![SkillEffect::Root],
        ..dist::skills().get(14577, 1).unwrap().clone()
    };
    world.data.skill_data.insert_for_test(mark.clone());
    effects::apply_skill_effects(&mut world, MOB, MOB, &mark);
    assert!(crate::game_loop::abnormal::has_buff(&world, MOB, 9971));
    effects::apply_skill_effects(&mut world, VICTIM, MOB, &retriever);
    assert!(
        !crate::game_loop::abnormal::has_buff(&world, MOB, 9971),
        "stripped"
    );
    assert!(hp(&world) < before, "and hit");
}

/// PA Points: the amount is credited, clamped, and announced in full.
#[test]
fn pa_points_add_up_to_the_cap() {
    let (mut world, mut rx) = world_with_victim();
    let pa = dist::skills().get(2841, 1).unwrap().clone();
    drain(&mut rx);
    effects::apply_skill_effects(&mut world, VICTIM, VICTIM, &pa);
    let points = |world: &World| crate::game_loop::character::pc_cafe::points_of(world, VICTIM);
    assert_eq!(points(&world), 700);
    assert!(sms(&mut rx).contains(&sm_ids::YOU_EARNED_S1_PA_POINT_S));
    world.cfg.premium.pc_cafe_max_points = 1000;
    effects::apply_skill_effects(&mut world, VICTIM, VICTIM, &pa);
    assert_eq!(points(&world), 1000);
}

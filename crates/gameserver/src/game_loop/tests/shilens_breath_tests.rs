//! Shilen's Breath and the one-carrier effects around it (`ProtectDeathPenalty`,
//! `Recovery`, `HpCpHealCritical`, `MagicalAbnormalDispelDamage`,
//! `AddPcCafePoints`), from Salvation's Java.

use super::*;
use crate::game_loop::combat::death::{self, shilens_breath};
use data::model::skill::effects::SkillEffect;
use network::server_packets::sm_ids;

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
    ids_after_opcode(&drain(rx), server_packets::opcodes::SYSTEM_MESSAGE)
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

/// Whom a death afflicts: with `DeathPenaltyChance` at 0 only an
/// `isDeathPenalty` killer does, a player only a victim with negative
/// reputation, and Eva's Breath (`PROTECT_DEATH_PENALTY`, 14577) spares its
/// bearer the roll.
#[test]
fn who_is_afflicted_by_a_death() {
    const KILLER: i32 = 3002;
    const EVAS_BREATH: i32 = 14577;
    // (what, killer, chance, isDeathPenalty, buff, reputation, level after)
    for (what, killer, chance, death_penalty, buff, reputation, want) in [
        ("a monster at 0 %", MOB, 0, false, None, 0, 0),
        ("an isDeathPenalty one at 0 %", MOB, 0, true, None, 0, 1),
        ("a monster at 100 %", MOB, 100, false, None, 0, 1),
        (
            "under Eva's Breath",
            MOB,
            100,
            false,
            Some(EVAS_BREATH),
            0,
            0,
        ),
        ("a player", KILLER, 100, false, None, 0, 0),
        (
            "a player, bad reputation",
            KILLER,
            100,
            false,
            None,
            -100,
            1,
        ),
    ] {
        let (mut world, _rx) = world_with_victim();
        world.cfg.character.death_penalty_chance = chance;
        add_test_npc(&mut world, MOB, 20001, "Monster", 1, 50, 0, 0);
        let mut template = world.data.npc_data.get(20001).unwrap().clone();
        template.death_penalty = death_penalty;
        world.data.npc_data.insert_for_test(template);
        let _k = ingame_caster(&mut world, 2, KILLER, 50, 0);
        if let Some(buff) = buff {
            land_skill_on_target(&mut world, buff, VICTIM);
        }
        world.player_mut(VICTIM).reputation = reputation;

        shilens_breath::on_death(&mut world, VICTIM, killer);
        assert_eq!(shilens_breath::level(&world, VICTIM), want, "{what}");
    }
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
    let (mut world, mut rx) = world_with_victim();
    add_test_npc(&mut world, MOB, 20001, "Monster", 80, 50, 0, 0);
    world.vitals_mut(MOB).cur_hp = 1_000_000.0;
    let retriever = dist::skills().get(11271, 1).unwrap().clone();
    drain(&mut rx);
    let before = hp(&world, MOB);
    effects::apply_skill_effects(&mut world, VICTIM, MOB, &retriever);
    assert_eq!(hp(&world, MOB), before, "no mark, no damage");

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
    assert!(crate::game_loop::skills::abnormal::has_buff(
        &world, MOB, 9971
    ));
    effects::apply_skill_effects(&mut world, VICTIM, MOB, &retriever);
    assert!(
        !crate::game_loop::skills::abnormal::has_buff(&world, MOB, 9971),
        "stripped"
    );
    assert!(hp(&world, MOB) < before, "and hit");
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

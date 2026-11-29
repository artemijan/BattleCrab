//! `Custom/ClassBalance.ini`: the per-class multipliers and where Java reads
//! them.

use super::*;
use crate::config::ClassBalanceConfig;
use crate::game_loop::combat::class_balance;
use crate::model::skill::Skill;

const ATTACKER: i32 = 7101;
const VICTIM: i32 = 7102;

fn two_players() -> World {
    let (mut world, _db, _l) = cast_test_world();
    let _a = ingame_caster(&mut world, 1, ATTACKER, 0, 0);
    let _v = ingame_player(&mut world, 2, VICTIM, 40, 0, 0);
    world
        .objects
        .get_component_mut::<Player>(&VICTIM)
        .unwrap()
        .class_id = 10;
    world
}

/// The dist file leaves every table at 1.
#[test]
fn the_dist_file_is_all_ones() {
    let cb = ClassBalanceConfig::load_from(crate::data::DIST_GAME);
    for class_id in [0, 10, 88, 263] {
        assert_eq!(cb.pvp_magical_skill_damage.get(class_id), 1.0);
        assert_eq!(cb.skill_reuse.get(class_id), 1.0);
        assert_eq!(cb.sp_amount.get(class_id), 1.0);
    }
}

/// PvP: both multipliers are read for the **attacker's** class (Java's
/// `targetPlayer = attacker.asPlayer()`), so the victim's own entry does
/// nothing.
#[test]
fn the_pvp_bonus_reads_the_attackers_class_twice() {
    let mut world = two_players();
    let bonus = |world: &World| effects::pvp_pve_bonus_for_test(world, ATTACKER, VICTIM, None);
    world
        .cfg
        .class_balance
        .pvp_physical_attack_damage
        .set(0, 2.0);
    assert_eq!(bonus(&world), 2.0);
    world
        .cfg
        .class_balance
        .pvp_physical_attack_defence
        .set(10, 1.5);
    assert_eq!(bonus(&world), 2.0, "the victim's class is never read");
    world
        .cfg
        .class_balance
        .pvp_physical_attack_defence
        .set(0, 1.5);
    assert_eq!(bonus(&world), 1.5);
    let magic = Skill {
        magic_type: 1,
        ..Default::default()
    };
    assert_eq!(
        effects::pvp_pve_bonus_for_test(&world, ATTACKER, VICTIM, Some(&magic)),
        1.0,
        "a magic skill reads its own pair"
    );
}

/// A summon reads its owner's class; an NPC has none.
#[test]
fn a_summon_reads_its_owners_class() {
    let mut world = two_players();
    assert_eq!(class_balance::class_of(&world, ATTACKER), Some(0));
    assert_eq!(class_balance::class_of(&world, VICTIM), Some(10));
    let servitor = 0x6100_0001;
    add_test_npc(&mut world, servitor, 12077, "Servitor", 5, 100, 0, 0);
    world.objects.add_components(
        &servitor,
        crate::model::components::summons::ServitorOf {
            owner_object_id: VICTIM,
            reference_skill: 0,
            expires_at_tick: u64::MAX,
            life_time_secs: 0,
            life_remaining_ms: 0,
            following: false,
            defending: false,
            consume_item_id: 0,
            consume_item_count: 0,
            next_consume_tick: u64::MAX,
        },
    );
    assert_eq!(class_balance::class_of(&world, servitor), Some(10));
    assert_eq!(class_balance::class_of(&world, 0x6100_0002), None);
    world.cfg.class_balance.pve_blow_skill_damage.set(10, 3.0);
    world.cfg.class_balance.pvp_blow_skill_damage.set(10, 4.0);
    let cb = world.cfg.class_balance.clone();
    let mul = |a, b| {
        class_balance::playable_mul(
            &world,
            a,
            b,
            &cb.pvp_blow_skill_damage,
            &cb.pve_blow_skill_damage,
        )
    };
    assert_eq!(mul(servitor, ATTACKER), 4.0);
    assert_eq!(mul(servitor, 0x6100_0002), 3.0);
    assert_eq!(mul(0x6100_0002, VICTIM), 1.0);
}

/// `SkillReuseMultipliers` scales a playable's cooldown, truncated.
#[test]
fn skill_reuse_scales_by_class() {
    let mut world = two_players();
    world.cfg.class_balance.skill_reuse.set(0, 0.25);
    let skill = Skill {
        id: 9600,
        reuse_delay: 10_001,
        ..Default::default()
    };
    assert_eq!(
        crate::game_loop::skills::cast::set_skill_reuse(&mut world, ATTACKER, &skill),
        2_500
    );
}

/// The three crit-rate formulas multiply the balance in before the clamp.
#[test]
fn crit_rates_take_the_balance_before_the_clamp() {
    use crate::model::formulas::{magic, physical};
    use crate::model::movement::Position;
    // 200 per mille ×1.5 = 300: roll 299 crits, 300 does not.
    let auto = |balance, roll| {
        physical::calc_auto_attack_crit(
            200.0,
            1.0,
            0.0,
            Position::Front,
            1.0,
            0,
            0,
            40,
            40,
            balance,
            500.0,
            roll,
        )
    };
    assert!(auto(1.5, 299));
    assert!(!auto(1.5, 300));
    assert!(!auto(10.0, 500), "still capped");
    let skill = |balance, roll| {
        physical::calc_physical_skill_crit(0.0, 100.0, 1.0, 1.0, 0.0, balance, 500.0, roll)
    };
    assert!(skill(2.0, 199));
    assert!(!skill(2.0, 200));
    let mcrit = |bad, balance, roll| {
        magic::calc_magic_crit(0.0, 100.0, bad, 1.0, 0.0, 40, 40, balance, 200.0, roll)
    };
    assert!(mcrit(true, 1.5, 149));
    assert!(!mcrit(true, 1.5, 150));
    assert!(
        !mcrit(false, 1.5, 100),
        "a skill with no negative effect skips it"
    );
}

/// `calculatePvpPveBonus`'s multi-hit term: a skill with two damage effects is
/// cut by `2 - MULTI_HIT_SKILL_DEFENCE` of the target (floored at 0); a
/// one-effect skill is not.
#[test]
fn a_multi_hit_skill_is_cut_by_the_targets_multi_hit_defence() {
    use crate::model::skill::effects::SkillEffect;
    let mut world = two_players();
    let hit = || SkillEffect::MagicalDamage {
        power: 10.0,
        debuff_modifier: 1.0,
        races: Vec::new(),
        race_modifier: 1.0,
        abnormals: Vec::new(),
        abnormal_modifier: 1.0,
        repeat_count: 1,
        chance_to_repeat: 0,
    };
    let two = Skill {
        magic_type: 1,
        effects: vec![hit(), hit()],
        ..Default::default()
    };
    let one = Skill {
        magic_type: 1,
        effects: vec![hit()],
        ..Default::default()
    };
    world
        .objects
        .get_component_mut::<crate::model::components::stats::StatModifiers>(&VICTIM)
        .unwrap()
        .mul
        .insert(crate::model::stats::Stat::MultiHitSkillDefence, 1.25);
    let bonus = |s: &Skill| effects::pvp_pve_bonus_for_test(&world, ATTACKER, VICTIM, Some(s));
    assert!(two.is_multi_hit() && !one.is_multi_hit());
    assert_eq!(bonus(&one), 1.0);
    assert_eq!(bonus(&two), 0.75);
}

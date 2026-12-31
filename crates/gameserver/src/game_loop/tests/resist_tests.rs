use super::*;
use crate::game_loop::helpers::stat_mul;
use crate::game_loop::skills::abnormal::has_buff;
use crate::game_loop::skills::effects::handle_buff_expire;
use data::model::formulas::land_rate::LandRateBounds;
use data::model::skill::Skill;
use data::model::skill::effects::SkillEffect;
use data::model::skill::target::{AffectObject, AffectScope, OperateType, TargetType};
use data::model::stats::{Stat, StatModifierType};

const ATTACKER_NO_TRAITS: i32 = 2999;
const CASTER: i32 = 2001;
const VICTIM: i32 = 2002;
const CID: u32 = 1;
const VICTIM_CID: u32 = 2;

fn base_skill(id: i32, effects: Vec<SkillEffect>) -> Skill {
    Skill {
        without_action: false,
        trait_type: model::skill::traits::TraitType::None,
        item_consume_id: 0,
        item_consume_count: 0,
        id,
        level: 1,
        name: format!("T{id}"),
        operate_type: OperateType::Active,
        is_continuous: false,
        target_type: TargetType::Enemy,
        magic_type: 1,
        magic_level: 40,
        effect_point: -100,
        cast_range: 900,
        effect_range: 1000,
        hit_time: 100,
        hit_cancel_time: 0.0,
        cool_time: 0,
        reuse_delay: 0,
        reuse_delay_group: -1,
        mp_consume: 0,
        mp_initial_consume: 0,
        hp_consume: 0,
        abnormal_time: 20,
        abnormal_level: 1,
        abnormal_type: "NONE".into(),
        activate_rate: -1,
        lvl_bonus_rate: 0,
        over_hit: false,
        soul_max_consume_count: 0,
        is_triggered_skill: false,
        charge_consume_count: 0,
        abnormal_visuals: Vec::new(),
        toggle_group_id: 0,
        affect_scope: AffectScope::Single,
        affect_object: AffectObject::All,
        affect_range: 0,
        affect_limit: (0, 0),
        can_be_dispelled: true,
        is_debuff: false,
        stay_after_death: false,
        delete_abnormal_on_leave: false,
        effects,
        ..Default::default()
    }
}

/// `ResistAbnormalByCategory` multiplies the incoming debuff chance: -50 means
/// x0.5 (resistant), not -50 percentage points; positive makes vulnerable.
#[test]
fn resist_buff_pumps_a_multiplier() {
    let (mut world, _db, _l) = cast_test_world();
    let resist = base_skill(
        9400,
        vec![SkillEffect::StatModifier(stat_modifier(
            Stat::ResistAbnormalDebuff,
            StatModifierType::Per,
            -50.0,
        ))],
    );
    world.data.skill_data.insert_for_test(resist);
    let _out = ingame_caster(&mut world, CID, CASTER, 0, 0);

    land_skill_on_target(&mut world, 9400, CASTER);
    let mul = stat_mul(&world, CASTER, Stat::ResistAbnormalDebuff);
    assert!((mul - 0.5).abs() < 1e-9, "-50 PER → x0.5, got {mul}");
}

#[test]
fn resist_multiplier_lowers_the_landing_rate() {
    use data::model::formulas::land_rate::calc_effect_land_rate;

    // magic_level 40 vs target level 40, activate_rate 50, lvl_bonus 0:
    // base_mod = 3*0 + 50 + 30 = 80.
    for (resistance, expected, why) in [
        (1.0, 80.0, "unresisted"),
        (0.5, 40.0, "Guts: 80 * 0.5"),
        (1.3, 90.0, "Touch of Death: 104, clamped after the multiply"),
        (0.01, 10.0, "the floor holds under a crushing resistance"),
    ] {
        let no_ranges = LandRateBounds::default();
        let got = calc_effect_land_rate(40, 50, 0, 40, resistance, 1.0, 1.0, 0.0, 1.0, no_ranges);
        assert!((got - expected).abs() < 1e-9, "{why}: got {got}");
    }

    assert_eq!(
        calc_effect_land_rate(
            40,
            -1,
            0,
            40,
            0.01,
            1.0,
            1.0,
            0.0,
            1.0,
            LandRateBounds::default()
        ),
        100.0
    );
}

fn p_atk_buff(id: i32, abnormal: &str, percent: f64) -> Skill {
    let raise = stat_modifier(Stat::PhysicalAttack, StatModifierType::Per, percent);
    let mut buff = base_skill(id, vec![SkillEffect::StatModifier(raise)]);
    buff.abnormal_type = abnormal.into();
    buff
}

#[test]
fn blocked_abnormal_types_cannot_land() {
    let (mut world, _db, _l) = cast_test_world();

    let mut blocker = base_skill(
        9410,
        vec![SkillEffect::BlockAbnormalSlot {
            slots: vec!["BUFF_SPECIAL_ATTACK".into()],
        }],
    );
    blocker.abnormal_type = "PROPHECY".into();
    world.data.skill_data.insert_for_test(blocker);

    for (id, abnormal) in [(9411, "BUFF_SPECIAL_ATTACK"), (9412, "SOMETHING_ELSE")] {
        let buff = p_atk_buff(id, abnormal, 10.0);
        world.data.skill_data.insert_for_test(buff);
    }

    let _out = ingame_caster(&mut world, CID, CASTER, 0, 0);

    let lands = |world: &mut World, skill_id| {
        land_skill_on_target(world, skill_id, CASTER);
        has_buff(world, CASTER, skill_id)
    };
    assert!(
        lands(&mut world, 9411),
        "lands freely when nothing blocks it"
    );
    handle_buff_expire(&mut world, CASTER, 9411);

    assert!(lands(&mut world, 9410), "the blocker itself lands");
    assert!(
        !lands(&mut world, 9411),
        "a blocked abnormal type is refused"
    );
    assert!(lands(&mut world, 9412), "an unblocked type is unaffected");

    handle_buff_expire(&mut world, CASTER, 9410);
    assert!(lands(&mut world, 9411), "blocking ends with the buff");
}

fn seed_dispel_world() -> (World, db::CmdRx, UnboundedReceiver<LoginLinkCommand>) {
    let (mut world, db, l) = cast_test_world();
    // The two buffs need distinct abnormal types: same-type buffs replace each
    // other, which would mask the dispel.
    for (id, abnormal) in [
        (9421, "SPEED_UP"),
        (9422, "IMPROVE_SPEED_AVOID_UP"),
        (9423, "UNRELATED"),
    ] {
        let buff = p_atk_buff(id, abnormal, 5.0);
        world.data.skill_data.insert_for_test(buff);
    }
    (world, db, l)
}

#[test]
fn a_dispel_strips_the_listed_buffs_at_its_rate() {
    for (rate, stripped) in [(100, true), (0, false)] {
        let (mut world, _db, _l) = seed_dispel_world();
        world.data.skill_data.insert_for_test(base_skill(
            9420,
            vec![SkillEffect::DispelBySlotProbability {
                dispel: vec!["SPEED_UP".into(), "IMPROVE_SPEED_AVOID_UP".into()],
                rate,
            }],
        ));
        let _out = ingame_caster(&mut world, CID, CASTER, 0, 0);
        let _v = ingame_caster(&mut world, VICTIM_CID, VICTIM, 50, 0);

        for id in [9421, 9422, 9423] {
            land_skill_on_target(&mut world, id, VICTIM);
            assert!(has_buff(&world, VICTIM, id));
        }

        land_skill_on_target(&mut world, 9420, VICTIM);
        for id in [9421, 9422] {
            assert_eq!(
                has_buff(&world, VICTIM, id),
                !stripped,
                "matching buff {id} at rate {rate}"
            );
        }
        assert!(
            has_buff(&world, VICTIM, 9423),
            "an unlisted abnormal type survives rate {rate}"
        );
    }
}

/// A dispel rolls for every replaceable effect before the type test, listed or
/// not.
#[test]
fn a_probability_dispel_rolls_for_unlisted_buffs_too() {
    let (mut world, _db, _l) = seed_dispel_world();
    world.data.skill_data.insert_for_test(base_skill(
        9420,
        vec![SkillEffect::DispelBySlotProbability {
            dispel: vec!["SPEED_UP".into(), "IMPROVE_SPEED_AVOID_UP".into()],
            rate: 50,
        }],
    ));
    let _out = ingame_caster(&mut world, CID, CASTER, 0, 0);
    let _v = ingame_caster(&mut world, VICTIM_CID, VICTIM, 50, 0);
    for id in [9421, 9422, 9423] {
        land_skill_on_target(&mut world, id, VICTIM);
    }
    assert_eq!(live_buffs(&world, VICTIM).len(), 3);

    world.force_rolls([99, 99, 99, 0]);
    land_skill_on_target(&mut world, 9420, VICTIM);
    assert_eq!(world.forced_rolls_len(), 1, "three buffs, three rolls");
    assert_eq!(live_buffs(&world, VICTIM).len(), 3, "every roll lost");
}

/// Defence traits add up, and 100 or more is outright invulnerability. A trait
/// is forgotten only when its sum is back to exactly 0, so a vulnerability
/// (negative) that outlasts a resistance stays.
#[test]
fn defence_traits_add_up_and_leave_one_by_one() {
    use crate::game_loop::skills::effects::{
        calc_general_trait_bonus, merge_defence_traits, remove_defence_traits,
    };
    use data::model::components::stats::DefenceTraits;
    use data::model::skill::traits::TraitType;

    let (mut world, ..) = cast_test_world();
    let _rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let chance = |world: &World, of: TraitType| {
        calc_general_trait_bonus(world, ATTACKER_NO_TRAITS, 3001, of, false)
    };
    let near = |got: f64, expected: f64| (got - expected).abs() < 1e-9;
    assert_eq!(
        chance(&world, TraitType::Shock),
        1.0,
        "an unprotected target resists nothing"
    );

    let level_3 = [(TraitType::Shock, 0.30)];
    merge_defence_traits(&mut world, 3001, &level_3);
    assert!(
        near(chance(&world, TraitType::Shock), 0.70),
        "a SHOCK debuff lands at 70% of its chance"
    );
    assert_eq!(
        chance(&world, TraitType::Sleep),
        1.0,
        "resisting stuns does nothing against sleep"
    );
    remove_defence_traits(&mut world, 3001, &level_3);
    assert_eq!(
        chance(&world, TraitType::Shock),
        1.0,
        "the resistance goes when the buff does"
    );

    let level_2 = [(TraitType::Shock, 0.20)];
    merge_defence_traits(&mut world, 3001, &level_3);
    merge_defence_traits(&mut world, 3001, &level_2);
    assert!(
        near(chance(&world, TraitType::Shock), 0.50),
        "30% + 20% = 50%"
    );
    remove_defence_traits(&mut world, 3001, &level_2);
    assert!(
        near(chance(&world, TraitType::Shock), 0.70),
        "removing one leaves the other"
    );

    merge_defence_traits(&mut world, 3001, &[(TraitType::Hold, 1.0)]);
    assert_eq!(
        chance(&world, TraitType::Hold),
        0.0,
        "invulnerable, not merely resistant"
    );

    let resistance = [(TraitType::Sleep, 0.05)];
    merge_defence_traits(&mut world, 3001, &[(TraitType::Sleep, -0.11)]);
    merge_defence_traits(&mut world, 3001, &resistance);
    remove_defence_traits(&mut world, 3001, &resistance);
    let left = world
        .comp::<DefenceTraits>(3001)
        .resist
        .get(&TraitType::Sleep)
        .copied();
    assert!(
        left.is_some_and(|v| near(v, -0.11)),
        "the vulnerability outlives the resistance on top of it: {left:?}"
    );
}

/// Only group 3 traits are resisted through the landing roll; weapon-type and
/// `*_WEAKNESS` traits act in the damage formulas instead.
#[test]
fn only_the_resistable_trait_group_is_scaled() {
    use crate::game_loop::skills::effects::{calc_general_trait_bonus, merge_defence_traits};
    use data::model::skill::traits::{TraitType, WeaknessTrait};

    let (mut world, ..) = cast_test_world();
    let _rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    merge_defence_traits(
        &mut world,
        3001,
        &[
            (TraitType::Weakness(WeaknessTrait::Beast), 0.50),
            (TraitType::Other, 0.50),
        ],
    );
    assert_eq!(
        calc_general_trait_bonus(
            &world,
            ATTACKER_NO_TRAITS,
            3001,
            TraitType::Weakness(WeaknessTrait::Beast),
            false
        ),
        1.0,
        "group 2 needs the attacker's AttackTrait, which nothing here grants"
    );
    assert_eq!(
        calc_general_trait_bonus(&world, ATTACKER_NO_TRAITS, 3001, TraitType::Other, false),
        1.0,
        "group 1 (weapon types) is never resisted through this path"
    );
    assert_eq!(
        calc_general_trait_bonus(&world, ATTACKER_NO_TRAITS, 3001, TraitType::None, false),
        1.0
    );

    // Invulnerability is tested before the group switch, so it does reach a
    // group 2 trait.
    merge_defence_traits(
        &mut world,
        3001,
        &[(TraitType::Weakness(WeaknessTrait::Beast), 1.0)],
    );
    assert_eq!(
        calc_general_trait_bonus(
            &world,
            ATTACKER_NO_TRAITS,
            3001,
            TraitType::Weakness(WeaknessTrait::Beast),
            false
        ),
        0.0,
        "invulnerability is checked ahead of the group gate"
    );
}

#[test]
fn a_defence_trait_buff_installs_and_removes_its_resistance() {
    use crate::game_loop::skills::effects::calc_general_trait_bonus;
    use data::model::skill::traits::TraitType;

    let (mut world, _db, _l) = cast_test_world();
    let mut buff = base_skill(
        9410,
        vec![SkillEffect::DefenceTrait {
            traits: vec![(TraitType::Shock, 0.30), (TraitType::Sleep, 1.0)],
        }],
    );
    buff.name = "Stun Resistance".into();
    buff.target_type = TargetType::Self_;
    buff.effect_point = 100;
    buff.is_continuous = true;
    world.data.skill_data.insert_for_test(buff);
    let _out = ingame_caster(&mut world, CID, CASTER, 0, 0);

    land_skill_on_target(&mut world, 9410, CASTER);
    assert!(
        has_buff(&world, CASTER, 9410),
        "an effect-less DefenceTrait buff still lands as a timed buff"
    );
    assert!(
        (calc_general_trait_bonus(&world, ATTACKER_NO_TRAITS, CASTER, TraitType::Shock, false)
            - 0.70)
            .abs()
            < 1e-9
    );
    assert_eq!(
        calc_general_trait_bonus(&world, ATTACKER_NO_TRAITS, CASTER, TraitType::Sleep, false),
        0.0
    );

    handle_buff_expire(&mut world, CASTER, 9410);
    assert!(!has_buff(&world, CASTER, 9410));
    assert_eq!(
        calc_general_trait_bonus(&world, ATTACKER_NO_TRAITS, CASTER, TraitType::Shock, false),
        1.0,
        "the resistance leaves with the buff"
    );
    assert_eq!(
        calc_general_trait_bonus(&world, ATTACKER_NO_TRAITS, CASTER, TraitType::Sleep, false),
        1.0
    );
}

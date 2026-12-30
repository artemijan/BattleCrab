//! `DefenceCriticalRate` — the defender's side of the autoattack crit roll
//! (G19).
//!
//! Salvation's `Formulas.calcCrit` reads it as a **reduction**: `(rate −
//! DEFENCE_CRITICAL_RATE_ADD) · (1 − min(0.8, DEFENCE_CRITICAL_RATE − 1))`.
//! Light Armor Mastery 233 (`+15% PER`) and Pa'agrio's Eye 1364 (`+30%`) carry
//! positive amounts on this dist, so they push the stat above 1 and strip that
//! share of the attacker's rate. The roll is `Rnd.get(1000)`.

use super::*;

use data::model::formulas::physical::calc_auto_attack_crit;
use data::model::movement::Position;
use data::model::stats::Stat;

/// `MaxPCritRate`'s default.
const CAP: f64 = 500.0;

fn crits(stat: f64, def_rate: f64, def_add: f64, lvl: i32, tlvl: i32, roll: i32) -> bool {
    calc_auto_attack_crit(
        stat,
        def_rate,
        def_add,
        Position::Front,
        1.0,
        0,
        0,
        lvl,
        tlvl,
        CAP,
        roll,
    )
}

/// With identity defences the rate is the attacker's stat: front position and
/// Java's integer height bonus are both 1, and the levels stay under 78.
#[test]
fn identity_defences_leave_the_attackers_rate() {
    assert!(crits(440.0, 1.0, 0.0, 40, 40, 439));
    assert!(!crits(440.0, 1.0, 0.0, 40, 40, 440));
}

/// The defender's stat strips `value − 1` of the attacker's rate.
#[test]
fn the_defenders_stat_reduces_the_attackers_rate() {
    // Light Armor Mastery's +15% → 1.15: 440 · 0.85 = 374.000…06 in doubles
    // (`1.15 − 1` is a hair under 0.15), so 374 still crits and 375 doesn't.
    assert!(crits(440.0, 1.15, 0.0, 40, 40, 374));
    assert!(!crits(440.0, 1.15, 0.0, 40, 40, 375));
    // Pa'agrio's Eye's +30% → 1.30: 440 · 0.70 = 308.
    assert!(crits(440.0, 1.30, 0.0, 40, 40, 307));
    assert!(!crits(440.0, 1.30, 0.0, 40, 40, 308));
    // A debuff below 1 raises it: 0.8 → 440 · 1.2 = 528, capped at 500.
    assert!(crits(400.0, 0.8, 0.0, 40, 40, 479));
    assert!(!crits(400.0, 0.8, 0.0, 40, 40, 480));
}

/// The reduction never exceeds 80 %.
#[test]
fn the_reduction_stops_at_eighty_percent() {
    // 3.0 would be −200 %; it stops at 440 · 0.2 = 88.
    assert!(crits(440.0, 3.0, 0.0, 40, 40, 87));
    assert!(!crits(440.0, 3.0, 0.0, 40, 40, 88));
}

/// `_ADD` is subtracted from the attacker's rate before the reduction.
#[test]
fn the_add_term_is_subtracted_first() {
    // (440 − 100) · 0.7 = 238.
    assert!(crits(440.0, 1.3, 100.0, 40, 40, 237));
    assert!(!crits(440.0, 1.3, 100.0, 40, 40, 238));
}

/// `MIN_CRIT_RATE` 30 still bounds the result, so no defence takes an attacker
/// below a 3 % chance.
#[test]
fn the_floor_still_bounds_a_heavily_defended_target() {
    assert!(
        crits(440.0, 1.0, 1000.0, 40, 40, 29),
        "floored at 30, so roll 29 crits"
    );
    assert!(
        !crits(440.0, 1.0, 1000.0, 40, 40, 30),
        "and roll 30 does not"
    );
}

/// Java adds `sqrt(attackerLevel) · (attackerLevel − targetLevel) · 0.125`
/// whenever **either** side is 78 or over.
#[test]
fn high_level_attackers_get_the_level_term() {
    // 80 vs 70: 440 + √80 · 10 · 0.125 = 451.18.
    assert!(crits(440.0, 1.0, 0.0, 80, 70, 451));
    assert!(!crits(440.0, 1.0, 0.0, 80, 70, 452));
    // The gate is an OR and the term cuts both ways: 70 vs 78 is
    // 440 + √70 · (−8) · 0.125 = 431.63.
    assert!(crits(440.0, 1.0, 0.0, 70, 78, 431));
    assert!(!crits(440.0, 1.0, 0.0, 70, 78, 432));
}

/// Both carriers parse to the `PER` stat with their real negative amounts.
#[test]
fn real_dist_carriers_parse() {
    assert_eq!(
        stat_value_of(233, 1, Stat::DefenceCriticalRate),
        Some(15.0),
        "Light Armor Mastery is +15%"
    );
    assert_eq!(
        stat_value_of(1364, 1, Stat::DefenceCriticalRate),
        Some(30.0),
        "Pa'agrio's Eye is +30%"
    );
}

/// Light Armor Mastery's shape: a passive whose defence-crit modifier Java
/// gates on `<armorType>LIGHT</armorType>`. It folds only while the matching
/// armour is worn, not on a naked character nor under heavy armour.
#[test]
fn an_armor_conditioned_passive_folds_only_with_that_armor() {
    use data::item_data::kinds::{ArmorType, ItemKind};
    use data::model::inventory::PaperdollSlot;
    use data::model::skill::effects::{SkillEffect, StatModifierEffect};
    const MASTERY: i32 = 90_233;
    const LIGHT_SUIT: i32 = 90_601;
    const HEAVY_SUIT: i32 = 90_602;

    let mut data = GameData::for_test();
    data.skill_data.insert_for_test(Skill {
        id: MASTERY,
        name: "Test Light Mastery".into(),
        operate_type: OperateType::Passive,
        effects: vec![SkillEffect::StatModifier(StatModifierEffect {
            stat: Stat::DefenceCriticalRate,
            amount: 15.0,
            armor_condition: ArmorType::Light.mask_bit(),
            ..test_stat_modifier_effect()
        })],
        ..Default::default()
    });
    for (item_id, armor_type) in [
        (LIGHT_SUIT, ArmorType::Light),
        (HEAVY_SUIT, ArmorType::Heavy),
    ] {
        data.item_data
            .insert_for_test(data::item_data::template::ItemTemplate {
                item_id,
                name: "Test Suit".into(),
                kind: ItemKind::Armor,
                body_part: data::item_data::SLOT_FULL_ARMOR,
                ..data::item_data::template::ItemTemplate::for_test()
            });
        data.item_data.set_armor_type_for_test(item_id, armor_type);
    }

    let folded = |suit: Option<i32>| {
        let mut chr = dummy_char(9702, "Light");
        chr.skills = vec![(MASTERY, 1, 0)];
        chr.items = suit
            .map(|id| item_row(9703, id, 1, PaperdollSlot::Chest))
            .into_iter()
            .collect();
        Player::from_char(&data, &chr)
            .stat_modifiers
            .mul
            .get(&Stat::DefenceCriticalRate)
            .copied()
    };
    assert_eq!(folded(None), None, "naked");
    assert_eq!(folded(Some(HEAVY_SUIT)), None, "heavy armour");
    let light = folded(Some(LIGHT_SUIT)).expect("light armour lets it fold");
    assert!((light - 1.15).abs() < 1e-9, "+15% (got {light})");
}

/// Pa'agrio's Eye 1364 is **not** armor-conditioned, so it folds
/// unconditionally — the contrast that shows the gate above is the skill's
/// own property and not a limitation of the plumbing.
#[test]
fn paagrios_eye_folds_unconditionally() {
    let skills = dist::skills_owned();
    let effect = skills
        .get(1364, 1)
        .expect("Pa'agrio's Eye loads")
        .stat_modifier_effects()
        .into_iter()
        .find(|m| m.stat == Stat::DefenceCriticalRate)
        .expect("it carries the defence-crit modifier");
    assert_eq!(effect.amount, 30.0);
    assert_eq!(effect.armor_condition, 0, "no armour gate");
}

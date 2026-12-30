//! `DefenceCriticalRate` — the defender's side of the autoattack crit roll
//! (G19).
//!
//! Salvation's `Formulas.calcCrit` reads it as a **reduction**: `(rate −
//! DEFENCE_CRITICAL_RATE_ADD) · (1 − min(0.8, DEFENCE_CRITICAL_RATE − 1))`.
//! A positive amount pushes the stat above 1 and strips that share of the
//! attacker's rate. The roll is `Rnd.get(1000)`.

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

/// What `auto_attack_crit_rate`, beside the formula, leaves out: each case is
/// the last roll that crits, front position.
#[test]
fn the_defence_terms_in_combination() {
    for (why, stat, def_rate, def_add, lvl, tlvl, last) in [
        (
            "a value below 1 raises it: 400 · 1.2",
            400.0,
            0.8,
            0.0,
            40,
            40,
            479,
        ),
        (
            "the add comes off first: (440 − 100) · 0.7",
            440.0,
            1.3,
            100.0,
            40,
            40,
            237,
        ),
        (
            "the floor holds under any add",
            440.0,
            1.0,
            1000.0,
            40,
            40,
            29,
        ),
        // √70 · (−8) · 0.125 = −8.37.
        (
            "a target of 78 alone brings the level term",
            440.0,
            1.0,
            0.0,
            70,
            78,
            431,
        ),
    ] {
        assert!(crits(stat, def_rate, def_add, lvl, tlvl, last), "{why}");
        assert!(
            !crits(stat, def_rate, def_add, lvl, tlvl, last + 1),
            "{why}"
        );
    }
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

//! `TwoHandedBluntBonus` / `TwoHandedSwordBonus` (G19).
//!
//! Rage 94, Frenzy 176 and Two-handed Weapon Mastery 293 grant extra pAtk and
//! accuracy — but **only** while a matching *two-handed* weapon is equipped.
//! Both conditions are separate axes: a one-handed mace fails the slot test
//! even though it passes the weapon-type one.

use super::*;

use data::item_data::kinds::{ItemKind, WeaponType};
use data::item_data::template::ItemTemplate;
use data::model::skill::effects::{SkillEffect, StatModifierEffect};
use data::model::stats::StatModifierType;

/// The `(stat, weapon_mask_set, two_handed)` triples a skill contributes.
fn conditioned(
    skills: &data::skill_data::SkillData,
    id: i32,
    level: i32,
) -> Vec<(Stat, bool, bool)> {
    skills
        .get(id, level)
        .unwrap_or_else(|| panic!("skill {id} level {level} loads"))
        .effects
        .iter()
        .filter_map(|e| match e {
            SkillEffect::StatModifier(m) if m.two_handed => {
                Some((m.stat, m.weapon_condition != 0, m.two_handed))
            }
            _ => None,
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Parsing
// ---------------------------------------------------------------------------

/// All three carriers produce two-handed-conditioned modifiers. Rage 94 grants
/// only pAtk; Frenzy 176 and Two-handed Weapon Mastery 293 grant pAtk and
/// accuracy.
#[test]
fn the_three_carriers_produce_two_handed_modifiers() {
    let skills = super::dist::skills_owned();
    // Level 2: Rage 94's `pAtkAmount` is **0** at level 1 (see
    // `rage_grants_nothing_at_level_one`), so level 1 would prove nothing.
    for id in [94, 176, 293] {
        let got = conditioned(&skills, id, 2);
        assert!(
            !got.is_empty(),
            "skill {id} contributes something two-handed"
        );
        assert!(
            got.iter().all(|(_, weapon_gated, _)| *weapon_gated),
            "skill {id}: every one is weapon-gated too"
        );
        assert!(
            got.iter().any(|(s, _, _)| *s == Stat::PhysicalAttack),
            "skill {id} grants pAtk: {got:?}"
        );
    }
    // Frenzy and the Mastery add accuracy on top; Rage does not.
    for id in [176, 293] {
        assert!(
            conditioned(&skills, id, 2)
                .iter()
                .any(|(s, _, _)| *s == Stat::AccuracyCombat),
            "skill {id} grants accuracy too"
        );
    }
}

/// Rage 94 declares `pAtkAmount = 0` at level 1 — the skill exists but grants
/// nothing until level 2. A zero-amount modifier is dropped rather than stored,
/// which is behaviourally identical to Java's `mergeAdd(stat, 0)` and keeps the
/// effect list honest.
#[test]
fn rage_grants_nothing_at_level_one() {
    let skills = super::dist::skills_owned();
    assert!(conditioned(&skills, 94, 1).is_empty(), "level 1 is a no-op");
    assert!(
        !conditioned(&skills, 94, 2).is_empty(),
        "level 2 starts granting"
    );
}

/// Rage 94 and Frenzy 176 carry **both** the Blunt and the Sword variant, so
/// they cover either two-hander. (This is what made the naive per-effect
/// cluster count read 5 when only 3 distinct skills are involved.)
#[test]
fn rage_and_frenzy_cover_both_weapon_families() {
    let skills = super::dist::skills_owned();
    for id in [94, 176] {
        let masks: Vec<u32> = skills
            .get(id, 2)
            .unwrap()
            .effects
            .iter()
            .filter_map(|e| match e {
                SkillEffect::StatModifier(m) if m.two_handed => Some(m.weapon_condition),
                _ => None,
            })
            .collect();
        let distinct: rustc_hash::FxHashSet<u32> = masks.iter().copied().collect();
        assert!(
            distinct.len() >= 2,
            "skill {id} carries both a blunt and a sword variant: {distinct:?}"
        );
    }
}

/// The two conditions are independent axes — the weapon-type mask is set *and*
/// the two-handed flag is set, rather than one standing in for the other.
#[test]
fn the_weapon_and_slot_conditions_are_separate_axes() {
    let skills = super::dist::skills_owned();
    let effects: Vec<_> = skills
        .get(293, 1)
        .unwrap()
        .effects
        .iter()
        .filter_map(|e| match e {
            SkillEffect::StatModifier(m) => Some((m.weapon_condition, m.two_handed)),
            _ => None,
        })
        .collect();
    assert!(
        effects.iter().all(|(mask, two)| *mask != 0 && *two),
        "both conditions are recorded, not conflated: {effects:?}"
    );
}

// ---------------------------------------------------------------------------
// The slot condition
// ---------------------------------------------------------------------------

const WEARER: i32 = 7821;
const MACE: i32 = 9001;
const GREAT_MACE: i32 = 9002;
const GREAT_SWORD: i32 = 9003;

/// A `TwoHandedBluntBonus` of +100 pAtk.
fn blunt_bonus(id: i32) -> Skill {
    Skill {
        id,
        effects: vec![SkillEffect::StatModifier(StatModifierEffect {
            stat: Stat::PhysicalAttack,
            mode: StatModifierType::Diff,
            amount: 100.0,
            weapon_condition: WeaponType::Blunt.mask_bit(),
            two_handed: true,
            ..Default::default()
        })],
        ..cast_test_base_skill()
    }
}

/// A player and the three made-up weapons.
fn armory() -> World {
    let (mut world, ..) = test_world();
    world.id_pool = 0x5000_0000..0x5000_0100;
    for (item_id, body_part, weapon_type) in [
        (MACE, data::item_data::SLOT_R_HAND, WeaponType::Blunt),
        (GREAT_MACE, data::item_data::SLOT_LR_HAND, WeaponType::Blunt),
        (
            GREAT_SWORD,
            data::item_data::SLOT_LR_HAND,
            WeaponType::Sword,
        ),
    ] {
        let items = &mut world.data.item_data;
        items.insert_for_test(ItemTemplate {
            item_id,
            kind: ItemKind::Weapon,
            body_part,
            ..ItemTemplate::for_test()
        });
        items.set_weapon_type_for_test(item_id, weapon_type);
    }
    let _rx = ingame_player(&mut world, 1, WEARER, 0, 0, 0);
    world
}

/// The pAtk bonus standing after `item_id` is put on.
fn bonus_with(world: &mut World, item_id: i32) -> f64 {
    let oid = grant_and_equip(world, WEARER, 1, item_id);
    let bag = world.objects.get_component::<Inventory>(&WEARER).unwrap();
    assert!(bag.paperdoll_slot_of(oid).is_some(), "{item_id} is worn");
    crate::game_loop::helpers::stat_add(world, WEARER, Stat::PhysicalAttack)
}

/// The slot is read off the weapon's `bodypart`, so a one-handed mace fails
/// even with an empty off-hand; a two-handed sword fails on the weapon type.
#[test]
fn a_passive_bonus_needs_a_two_handed_weapon_of_its_type() {
    let mut world = armory();
    let mastery = Skill {
        operate_type: OperateType::Passive,
        ..blunt_bonus(9800)
    };
    learn_skill(&mut world, WEARER, &mastery);
    assert_eq!(bonus_with(&mut world, MACE), 0.0, "one-handed");
    assert_eq!(bonus_with(&mut world, GREAT_MACE), 100.0);
    assert_eq!(bonus_with(&mut world, GREAT_SWORD), 0.0, "not a blunt");
}

/// Rage and Frenzy are buffs, and Java tests both conditions in the effect's
/// `pump`, which every stat recalculation runs again: the bonus comes and goes
/// with the weapon while the buff stays on.
#[test]
fn a_buffs_bonus_follows_the_weapon_too() {
    let mut world = armory();
    let rage = Skill {
        is_continuous: true,
        effect_point: 100,
        abnormal_time: 600,
        ..blunt_bonus(9801)
    };
    world.data.skill_data.insert_for_test(rage.clone());
    assert!(crate::game_loop::skills::effects::apply_continuous_effects(
        &mut world, WEARER, WEARER, &rage, None
    ));
    assert_eq!(bonus_with(&mut world, MACE), 0.0, "one-handed");
    assert_eq!(bonus_with(&mut world, GREAT_MACE), 100.0);
    assert_eq!(bonus_with(&mut world, GREAT_SWORD), 0.0, "not a blunt");
}

/// A bonus that is *not* two-handed-gated is unaffected by the new axis — the
/// vast majority of the datapack, and the case that must not regress.
#[test]
fn an_unconditioned_modifier_is_not_two_handed_gated() {
    let skills = super::dist::skills_owned();
    // Death Whisper 1242: a plain crit-damage buff, no conditions at all.
    let dw = skills.get(1242, 1).expect("Death Whisper loads");
    assert!(
        dw.effects
            .iter()
            .all(|e| !matches!(e, SkillEffect::StatModifier(m) if m.two_handed)),
        "no stray two-handed gating"
    );
}

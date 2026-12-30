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

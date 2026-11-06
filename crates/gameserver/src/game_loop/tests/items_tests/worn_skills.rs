//! A worn item's own skills (`Inventory.ItemSkillsListener`): the untyped
//! rows while worn, `ON_ENCHANT` rows from their enchant, `ON_EQUIP` and
//! `ON_UNEQUIP` casts, the equip reuse locks, and `ON_CRITICAL_SKILL`.

use super::*;
use crate::data::item_data::kinds::{
    ArmorType, ItemHandler, ItemKind, ItemSkill, ItemSkillType, WeaponType,
};
use crate::data::item_data::template::ItemTemplate;
use crate::data::item_data::{SLOT_AGATHION, SLOT_CHEST, SLOT_FEET, SLOT_LEGS, SLOT_LR_FINGER};
use crate::game_loop::items::item_skills;
use crate::model::components::skills::{DisabledSkills, OptionSkills, Reuses, SkillBook};
use crate::model::inventory::{Inventory, PaperdollSlot};
use crate::model::skill::condition::SkillCondition;
use crate::model::skill::effects::{SkillEffect, StatModifierEffect};
use crate::model::skill::target::{OperateType, TargetType};
use crate::model::stats::Stat;

const P: i32 = 8950;
const CID: u32 = 1;

const PASSIVE: i32 = 90001;
const ACTIVE: i32 = 90002;
const ON_EQUIP_BUFF: i32 = 90003;
const ON_UNEQUIP_BUFF: i32 = 90004;
const ENCHANT_PASSIVE: i32 = 90005;
const TOGGLE: i32 = 90006;
const CRIT_DEBUFF: i32 = 90007;
const RING_PASSIVE: i32 = 90008;
const SECOND_AGATHION_BUFF: i32 = 90009;
const WEAPON_ENCHANT_PASSIVE: i32 = 90010;

const CHEST: i32 = 91001;
const LEGS: i32 = 91002;
const RING: i32 = 91003;
const BOOTS: i32 = 91004;
const SWORD: i32 = 91005;
const AGATHION_A: i32 = 91006;
const AGATHION_B: i32 = 91007;

pub(super) fn row(skill_id: i32, kind: ItemSkillType, value: i32) -> ItemSkill {
    ItemSkill {
        skill_id,
        level: 1,
        kind,
        chance: 100,
        value,
    }
}

pub(super) fn gear(item_id: i32, kind: ItemKind, body_part: i64) -> ItemTemplate {
    ItemTemplate {
        item_id,
        name: format!("gear{item_id}"),
        kind,
        body_part,
        handler: ItemHandler::None,
        time: -1,
        duration: -1,
        is_sellable: true,
        attack_radius: 40,
        ..Default::default()
    }
}

pub(super) fn skill(id: i32, operate_type: OperateType) -> Skill {
    Skill {
        id,
        level: 1,
        name: format!("skill{id}"),
        operate_type,
        target_type: TargetType::Self_,
        ..Default::default()
    }
}

/// A self-buff that lands a visible buff: what an `ON_EQUIP` row casts.
fn buff(id: i32, target_type: TargetType) -> Skill {
    Skill {
        is_continuous: true,
        abnormal_time: 60,
        abnormal_type: "NONE".into(),
        target_type,
        effects: vec![SkillEffect::StatModifier(StatModifierEffect {
            stat: Stat::PhysicalDefence,
            amount: 10.0,
            ..Default::default()
        })],
        ..skill(id, OperateType::Active)
    }
}

fn world() -> World {
    let (mut world, ..) = test_world();
    world.id_pool = 0x4800_0000..0x4800_0200;
    for s in [
        skill(PASSIVE, OperateType::Passive),
        skill(ACTIVE, OperateType::Active),
        skill(ENCHANT_PASSIVE, OperateType::Passive),
        skill(RING_PASSIVE, OperateType::Passive),
        skill(WEAPON_ENCHANT_PASSIVE, OperateType::Passive),
        buff(ON_EQUIP_BUFF, TargetType::Self_),
        buff(ON_UNEQUIP_BUFF, TargetType::Self_),
        buff(SECOND_AGATHION_BUFF, TargetType::Self_),
        buff(CRIT_DEBUFF, TargetType::Target),
        Skill {
            conditions: vec![SkillCondition::EquipWeapon {
                mask: WeaponType::Sword.mask_bit(),
            }],
            ..skill(TOGGLE, OperateType::Toggle)
        },
    ] {
        world.data.skill_data.insert_for_test(s);
    }
    let items = &mut world.data.item_data;
    items.insert_for_test(ItemTemplate {
        item_skills: vec![(PASSIVE, 1), (ACTIVE, 1)],
        typed_skills: vec![
            row(ON_EQUIP_BUFF, ItemSkillType::OnEquip, 0),
            row(ON_UNEQUIP_BUFF, ItemSkillType::OnUnequip, 0),
        ],
        equip_reuse_delay_ms: 5000,
        ..gear(CHEST, ItemKind::Armor, SLOT_CHEST)
    });
    items.insert_for_test(ItemTemplate {
        item_skills: vec![(PASSIVE, 1)],
        ..gear(LEGS, ItemKind::Armor, SLOT_LEGS)
    });
    items.insert_for_test(ItemTemplate {
        item_skills: vec![(RING_PASSIVE, 1)],
        ..gear(RING, ItemKind::Armor, SLOT_LR_FINGER)
    });
    items.insert_for_test(ItemTemplate {
        typed_skills: vec![row(ENCHANT_PASSIVE, ItemSkillType::OnEnchant, 4)],
        ..gear(BOOTS, ItemKind::Armor, SLOT_FEET)
    });
    items.insert_for_test(ItemTemplate {
        typed_skills: vec![
            row(CRIT_DEBUFF, ItemSkillType::OnCriticalSkill, 0),
            row(WEAPON_ENCHANT_PASSIVE, ItemSkillType::OnEnchant, 1),
        ],
        ..gear(SWORD, ItemKind::Weapon, crate::data::item_data::SLOT_R_HAND)
    });
    items.set_weapon_type_for_test(SWORD, WeaponType::Sword);
    items.insert_for_test(ItemTemplate {
        typed_skills: vec![row(ON_EQUIP_BUFF, ItemSkillType::OnEquip, 0)],
        ..gear(AGATHION_A, ItemKind::Armor, SLOT_AGATHION)
    });
    items.insert_for_test(ItemTemplate {
        typed_skills: vec![
            row(SECOND_AGATHION_BUFF, ItemSkillType::OnEquip, 0),
            row(SECOND_AGATHION_BUFF, ItemSkillType::OnUnequip, 0),
        ],
        ..gear(AGATHION_B, ItemKind::Armor, SLOT_AGATHION)
    });
    items.set_armor_type_for_test(CHEST, ArmorType::Heavy);
    world
}

fn give(world: &mut World, item_id: i32) -> i32 {
    inventory::add_inventory_item(world, P, item_id, 1).unwrap()[0]
}

/// `UseItem` on the instance: equips it, or takes it off when worn.
fn toggle(world: &mut World, item_oid: i32) {
    items::use_equipable_item(world, CID, P, item_oid);
}

fn granted(world: &World, skill_id: i32) -> bool {
    world
        .objects
        .get_component::<OptionSkills>(&P)
        .is_some_and(|o| o.0.contains_key(&skill_id))
}

fn buffed(world: &World, oid: i32, skill_id: i32) -> bool {
    crate::game_loop::skills::abnormal::has_buff(world, oid, skill_id)
}

fn set_enchant(world: &mut World, item_oid: i32, level: i32) {
    world
        .objects
        .get_component_mut::<Inventory>(&P)
        .unwrap()
        .set_enchant_level(item_oid, level);
}

/// The untyped rows are granted while the item is worn and leave with it,
/// unstored.
#[test]
fn a_worn_items_skills_come_and_go_with_it() {
    let mut world = world();
    let _rx = ingame_player(&mut world, CID, P, 0, 0, 0);
    let chest = give(&mut world, CHEST);

    toggle(&mut world, chest);
    assert!(granted(&world, PASSIVE) && granted(&world, ACTIVE));
    assert!(
        !world
            .objects
            .get_component::<SkillBook>(&P)
            .unwrap()
            .0
            .contains_key(&PASSIVE),
        "never in the stored book"
    );

    toggle(&mut world, chest);
    assert!(!granted(&world, PASSIVE) && !granted(&world, ACTIVE));
}

/// An active row starts under the item's `equip_reuse_delay`; once the player
/// has entered the world, `ItemEquipActiveSkillReuse` overwrites the
/// timestamp for a skill with no reuse of its own.
#[test]
fn an_active_row_starts_under_the_equip_delay() {
    let mut world = world();
    let _rx = ingame_player(&mut world, CID, P, 0, 0, 0);
    let key = world.data.skill_data.get(ACTIVE, 1).unwrap().reuse_key();
    let chest = give(&mut world, CHEST);
    let stamp = |world: &World| {
        world
            .objects
            .get_component::<Reuses>(&P)
            .and_then(|r| r.0.get(&key))
            .map(|r| r.total_ms)
    };

    world
        .objects
        .get_component_mut::<crate::model::Player>(&P)
        .unwrap()
        .entered_world = false;
    toggle(&mut world, chest);
    assert_eq!(stamp(&world), Some(5000), "the equip delay");
    assert!(
        world
            .objects
            .get_component::<DisabledSkills>(&P)
            .is_some_and(|d| d.0.contains_key(&key)),
        "and the skill is disabled for it"
    );

    toggle(&mut world, chest);
    world
        .objects
        .get_component_mut::<Reuses>(&P)
        .unwrap()
        .0
        .clear();
    world
        .objects
        .get_component_mut::<crate::model::Player>(&P)
        .unwrap()
        .entered_world = true;
    world.cfg.character.item_equip_active_skill_reuse_ms = 3000;
    toggle(&mut world, chest);
    assert_eq!(stamp(&world), Some(3000), "the config reuse overwrites it");
}

/// `ON_EQUIP` and `ON_UNEQUIP` rows are cast on the wearer.
#[test]
fn equip_and_unequip_rows_cast_on_the_wearer() {
    let mut world = world();
    let _rx = ingame_player(&mut world, CID, P, 0, 0, 0);
    let chest = give(&mut world, CHEST);

    toggle(&mut world, chest);
    assert!(buffed(&world, P, ON_EQUIP_BUFF));
    assert!(!buffed(&world, P, ON_UNEQUIP_BUFF));

    toggle(&mut world, chest);
    assert!(buffed(&world, P, ON_UNEQUIP_BUFF));
}

/// An agathion in slots 2 to 5 casts none of its equip or unequip rows.
#[test]
fn a_second_agathion_casts_nothing() {
    use crate::model::components::stats::StatModifiers;
    let mut world = world();
    let _rx = ingame_player(&mut world, CID, P, 0, 0, 0);
    world
        .objects
        .get_component_mut::<crate::model::Player>(&P)
        .unwrap()
        .entered_world = true;
    world
        .objects
        .get_component_mut::<StatModifiers>(&P)
        .unwrap()
        .add
        .insert(Stat::AgathionSlots, 2.0);
    let a = give(&mut world, AGATHION_A);
    let b = give(&mut world, AGATHION_B);

    toggle(&mut world, a);
    // The buff `a` cast rebuilt the stat maps; open the second slot again.
    world
        .objects
        .get_component_mut::<StatModifiers>(&P)
        .unwrap()
        .add
        .insert(Stat::AgathionSlots, 2.0);
    toggle(&mut world, b);
    let inv = world.objects.get_component::<Inventory>(&P).unwrap();
    assert_eq!(inv.paperdoll_object_id(PaperdollSlot::Agathion1), a);
    assert_eq!(inv.paperdoll_object_id(PaperdollSlot::Agathion2), b);
    assert!(buffed(&world, P, ON_EQUIP_BUFF), "the first slot casts");
    assert!(!buffed(&world, P, SECOND_AGATHION_BUFF));

    toggle(&mut world, b);
    assert_eq!(
        world
            .objects
            .get_component::<Inventory>(&P)
            .unwrap()
            .paperdoll_object_id(PaperdollSlot::Agathion2),
        0
    );
    assert!(
        !buffed(&world, P, SECOND_AGATHION_BUFF),
        "nor does taking it off the second slot"
    );
}

/// Java quirk: taking off an armor piece removes its skills even when another
/// worn piece grants the same one — that skill is known at the moment the
/// other pieces are re-checked, so it is not given back.
#[test]
fn a_skill_two_pieces_grant_leaves_with_either() {
    let mut world = world();
    let _rx = ingame_player(&mut world, CID, P, 0, 0, 0);
    let chest = give(&mut world, CHEST);
    let legs = give(&mut world, LEGS);
    toggle(&mut world, chest);
    toggle(&mut world, legs);
    assert!(granted(&world, PASSIVE));

    toggle(&mut world, legs);
    assert!(
        !granted(&world, PASSIVE),
        "lost while the chest is still worn"
    );
}

/// A second worn copy of the same item keeps its skills.
#[test]
fn a_second_copy_keeps_the_skill() {
    let mut world = world();
    let _rx = ingame_player(&mut world, CID, P, 0, 0, 0);
    let first = give(&mut world, RING);
    let second = give(&mut world, RING);
    toggle(&mut world, first);
    toggle(&mut world, second);
    assert!(granted(&world, RING_PASSIVE));

    toggle(&mut world, first);
    assert!(granted(&world, RING_PASSIVE), "the other ring is still on");
    toggle(&mut world, second);
    assert!(!granted(&world, RING_PASSIVE));
}

/// `ON_ENCHANT` rows need the enchant on equip; an enchant success on worn
/// armor adds them in place, but a weapon gets nothing until it is re-worn.
#[test]
fn enchant_rows_follow_the_items_enchant() {
    let mut world = world();
    let _rx = ingame_player(&mut world, CID, P, 0, 0, 0);
    let boots = give(&mut world, BOOTS);

    set_enchant(&mut world, boots, 3);
    toggle(&mut world, boots);
    assert!(!granted(&world, ENCHANT_PASSIVE), "+3 is under the row's 4");
    set_enchant(&mut world, boots, 4);
    item_skills::on_enchant_success(&mut world, P, boots);
    assert!(granted(&world, ENCHANT_PASSIVE), "the +4 success grants it");

    toggle(&mut world, boots);
    assert!(!granted(&world, ENCHANT_PASSIVE));
    toggle(&mut world, boots);
    assert!(granted(&world, ENCHANT_PASSIVE), "re-worn at +4");

    let sword = give(&mut world, SWORD);
    toggle(&mut world, sword);
    set_enchant(&mut world, sword, 1);
    item_skills::on_enchant_success(&mut world, P, sword);
    assert!(!granted(&world, WEAPON_ENCHANT_PASSIVE), "armor only");
    toggle(&mut world, sword);
    toggle(&mut world, sword);
    assert!(granted(&world, WEAPON_ENCHANT_PASSIVE));
}

/// A removed passive takes its shortcuts with it; a removed active keeps them.
#[test]
fn a_removed_passive_takes_its_shortcuts() {
    use crate::model::components::player::Shortcuts;
    use crate::model::shortcut::{Shortcut, ShortcutType};
    let mut world = world();
    let _rx = ingame_player(&mut world, CID, P, 0, 0, 0);
    let chest = give(&mut world, CHEST);
    toggle(&mut world, chest);
    if !world.objects.has_component::<Shortcuts>(&P) {
        world.objects.add_components(&P, Shortcuts::default());
    }
    let shortcuts = world.objects.get_component_mut::<Shortcuts>(&P).unwrap();
    for (slot, id) in [(0, PASSIVE), (1, ACTIVE)] {
        shortcuts.0.insert(
            slot,
            Shortcut {
                slot,
                page: 0,
                kind: ShortcutType::Skill,
                id,
                level: 1,
                character_type: 1,
                shared_reuse_group: -1,
                auto_use: false,
            },
        );
    }

    toggle(&mut world, chest);
    let left: Vec<i32> = world
        .objects
        .get_component::<Shortcuts>(&P)
        .unwrap()
        .0
        .values()
        .map(|s| s.id)
        .collect();
    assert_eq!(left, vec![ACTIVE]);
}

/// Taking off any item stops a running toggle whose general conditions no
/// longer hold.
#[test]
fn unequipping_stops_a_toggle_that_lost_its_weapon() {
    let mut world = world();
    let _rx = ingame_player(&mut world, CID, P, 0, 0, 0);
    let sword = give(&mut world, SWORD);
    toggle(&mut world, sword);
    world
        .objects
        .get_component_mut::<SkillBook>(&P)
        .unwrap()
        .0
        .insert(TOGGLE, 1);
    give_flag_buff(&mut world, P, TOGGLE, 0);

    toggle(&mut world, sword);
    assert!(!buffed(&world, P, TOGGLE));
}

/// A critical hit casts the weapon's `ON_CRITICAL_SKILL` rows at the target.
#[test]
fn a_critical_hit_casts_the_weapons_crit_rows() {
    let mut world = world();
    let _rx = ingame_player(&mut world, CID, P, 0, 0, 0);
    let _rx2 = ingame_player(&mut world, 2, 8951, 0, 0, 0);
    let sword = give(&mut world, SWORD);
    toggle(&mut world, sword);

    item_skills::on_critical_hit(&mut world, P, 8951);
    assert!(buffed(&world, 8951, CRIT_DEBUFF));
    assert!(!buffed(&world, P, CRIT_DEBUFF));
}

/// At enter-world the worn items' skills are granted again, under the equip
/// delay but not the config reuse (the player has not entered yet).
#[test]
fn worn_items_grant_their_skills_at_login() {
    let mut world = world();
    let _rx = ingame_player(&mut world, CID, P, 0, 0, 0);
    world
        .objects
        .get_component_mut::<crate::model::Player>(&P)
        .unwrap()
        .entered_world = false;
    world.cfg.character.item_equip_active_skill_reuse_ms = 3000;
    let chest = give(&mut world, CHEST);
    world
        .objects
        .get_component_mut::<Inventory>(&P)
        .unwrap()
        .seat_for_test(PaperdollSlot::Chest, chest);

    item_skills::apply_equipped(&mut world, P);
    assert!(granted(&world, PASSIVE) && granted(&world, ACTIVE));
    let key = world.data.skill_data.get(ACTIVE, 1).unwrap().reuse_key();
    assert_eq!(
        world
            .objects
            .get_component::<Reuses>(&P)
            .and_then(|r| r.0.get(&key))
            .map(|r| r.total_ms),
        Some(5000)
    );
}

/// The datapack's typed rows load by type, and none of them is mistaken for
/// an untyped one.
#[test]
fn the_dist_item_skill_rows_load_by_type() {
    let items = dist::items_owned();
    let mut counts = std::collections::BTreeMap::new();
    let mut normal_on_equipables = 0;
    for t in items.all() {
        for s in &t.typed_skills {
            *counts.entry(format!("{:?}", s.kind)).or_insert(0) += 1;
        }
        if t.kind != ItemKind::Etc {
            normal_on_equipables += t.item_skills.len();
        }
    }
    assert_eq!(counts.get("OnEnchant"), Some(&3775));
    assert_eq!(counts.get("OnBlessing"), Some(&2464));
    assert_eq!(counts.get("OnEquip"), Some(&116));
    assert_eq!(counts.get("OnUnequip"), Some(&149));
    assert_eq!(counts.get("OnCriticalSkill"), Some(&6));
    assert_eq!(normal_on_equipables, 2883);
    let dolls = items
        .all()
        .filter(|t| {
            t.etc_item_type == crate::data::item_data::kinds::EtcItemType::EnchtAttrRune
                && !t.item_skills.is_empty()
        })
        .count();
    assert_eq!(dolls, 247, "the boss dolls, one passive row each");
}

const DOLL_SKILL: i32 = 90020;
const DOLL_LV2: i32 = 91020;
const DOLL_LV3: i32 = 91021;

/// Two boss dolls of one kind: rune items whose untyped row is a passive
/// with a stat effect, at levels 2 and 3.
fn doll_world() -> World {
    use crate::data::item_data::kinds::EtcItemType;
    let mut world = world();
    for level in [2, 3] {
        world.data.skill_data.insert_for_test(Skill {
            level,
            effects: vec![SkillEffect::StatModifier(StatModifierEffect {
                stat: Stat::PhysicalDefence,
                amount: 10.0 * level as f64,
                ..Default::default()
            })],
            ..skill(DOLL_SKILL, OperateType::Passive)
        });
    }
    for (item_id, level) in [(DOLL_LV2, 2), (DOLL_LV3, 3)] {
        world.data.item_data.insert_for_test(ItemTemplate {
            item_skills: vec![(DOLL_SKILL, level)],
            etc_item_type: EtcItemType::EnchtAttrRune,
            ..gear(item_id, ItemKind::Etc, 0)
        });
    }
    world
}

fn doll_level(world: &World) -> Option<i32> {
    world
        .objects
        .get_component::<OptionSkills>(&P)
        .and_then(|o| o.0.get(&DOLL_SKILL).copied())
}

/// The `InventoryUpdate` a bag change ends with.
fn report_bag(world: &mut World) {
    inventory::send_inventory_update(world, P, Vec::new());
}

fn drop_doll(world: &mut World, doll: i32) {
    items::destroy_item_by_object_id(world, P, doll, 1);
    report_bag(world);
}

/// A doll gives its passive from the bag, the higher level of two wins, and
/// taking the higher one away falls back to the lower.
#[test]
fn a_boss_doll_gives_its_passive_from_the_bag() {
    let mut world = doll_world();
    let _rx = ingame_player(&mut world, CID, P, 0, 0, 0);
    let lv2 = give(&mut world, DOLL_LV2);
    report_bag(&mut world);
    assert_eq!(doll_level(&world), Some(2));
    assert!(buffed(&world, P, DOLL_SKILL), "its stats apply");

    let lv3 = give(&mut world, DOLL_LV3);
    report_bag(&mut world);
    assert_eq!(doll_level(&world), Some(3));

    drop_doll(&mut world, lv3);
    assert_eq!(doll_level(&world), Some(2), "the Lv. 2 doll gives it back");
    drop_doll(&mut world, lv2);
    assert_eq!(doll_level(&world), None);
}

/// Taking away the lower doll leaves the higher one's level alone: the
/// known level is above the leaving doll's.
#[test]
fn dropping_the_lower_doll_keeps_the_higher() {
    let mut world = doll_world();
    let _rx = ingame_player(&mut world, CID, P, 0, 0, 0);
    let lv3 = give(&mut world, DOLL_LV3);
    report_bag(&mut world);
    let lv2 = give(&mut world, DOLL_LV2);
    report_bag(&mut world);
    assert_eq!(doll_level(&world), Some(3), "a lower doll changes nothing");

    drop_doll(&mut world, lv2);
    assert_eq!(doll_level(&world), Some(3));
    let _ = lv3;
}

/// A bag change no `InventoryUpdate` reported settles on the sweep.
#[test]
fn the_sweep_settles_an_unreported_doll() {
    let mut world = doll_world();
    let _rx = ingame_player(&mut world, CID, P, 0, 0, 0);
    give_item(&mut world, P, 0x4800_0100, DOLL_LV2, 1);
    item_skills::sweep_runes(&mut world);
    assert_eq!(doll_level(&world), Some(2));
}

/// A class change keeps a worn item's passives and loses its actives until
/// the item is worn again.
#[test]
fn a_class_change_keeps_only_the_worn_passives() {
    let mut world = world();
    let _rx = ingame_player(&mut world, CID, P, 0, 0, 0);
    let chest = give(&mut world, CHEST);
    toggle(&mut world, chest);
    assert!(granted(&world, PASSIVE) && granted(&world, ACTIVE));

    item_skills::on_class_change(&mut world, P);
    assert!(granted(&world, PASSIVE));
    assert!(!granted(&world, ACTIVE));
}

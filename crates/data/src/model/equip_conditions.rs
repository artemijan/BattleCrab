use crate::GameData;
use crate::skill_tree::KnownSkills;

use super::components::skills::SkillBook;
use super::inventory::{Inventory, PaperdollSlot};
use super::skill::Skill;
use super::skill::active_buff::ActiveBuff;
use super::skill::condition::SkillCondition;
use super::skill::effects::StatModifierEffect;

/// A chest counts only with matching legs, or as full armor; bare or mismatched
/// legs read as `NONE`. Legs with no chest fall through to the worn mask.
pub(crate) fn armor_condition_passes(
    mask: u8,
    inventory: &Inventory,
    items: &crate::item_data::ItemData,
) -> bool {
    use crate::item_data::SLOT_FULL_ARMOR;
    use crate::item_data::kinds::ArmorType;
    use crate::model::inventory::PaperdollSlot;
    const NONE_BIT: u8 = ArmorType::None.mask_bit();
    let chest = inventory.paperdoll_item(PaperdollSlot::Chest);
    let legs = inventory.paperdoll_item(PaperdollSlot::Legs);
    match (chest, legs) {
        (None, None) => mask & NONE_BIT != 0,
        (Some(chest), None) => {
            let full_armor = items
                .get(chest.item_id)
                .is_some_and(|t| t.body_part == SLOT_FULL_ARMOR);
            if full_armor {
                mask & items.armor_type(chest.item_id).mask_bit() != 0
            } else {
                mask & NONE_BIT != 0
            }
        }
        (Some(chest), Some(legs)) => {
            let chest_type = items.armor_type(chest.item_id);
            if chest_type == items.armor_type(legs.item_id) {
                mask & chest_type.mask_bit() != 0
            } else {
                mask & NONE_BIT != 0
            }
        }
        (None, Some(_)) => mask & worn_armor_mask(inventory, items) != 0,
    }
}

/// An untyped left-hand armor counts as a `SHIELD`.
fn worn_armor_mask(inventory: &Inventory, items: &crate::item_data::ItemData) -> u8 {
    use crate::item_data::SLOT_L_HAND;
    use crate::item_data::kinds::{ArmorType, ItemKind};
    inventory
        .equipped_items()
        .into_iter()
        .filter_map(|item| items.get(item.item_id).map(|t| (item.item_id, t)))
        .filter(|(_, t)| t.kind == ItemKind::Armor)
        .map(|(id, t)| match items.armor_type(id) {
            ArmorType::None if t.body_part == SLOT_L_HAND => ArmorType::Shield,
            other => other,
        })
        .fold(0, |m, ty| m | ty.mask_bit())
}

/// Two-handedness is read from the weapon's `bodypart`: an empty left hand
/// would also match a one-hander with no shield.
pub(crate) fn two_handed_weapon_equipped(
    inventory: &Inventory,
    items: &crate::item_data::ItemData,
) -> bool {
    use crate::model::inventory::PaperdollSlot;
    inventory
        .paperdoll_item(PaperdollSlot::RHand)
        .and_then(|w| items.get(w.item_id))
        .is_some_and(|t| t.body_part == crate::item_data::SLOT_LR_HAND)
}

#[must_use]
pub fn weapon_condition_passes(
    mask: u32,
    inventory: &Inventory,
    items: &crate::item_data::ItemData,
) -> bool {
    use crate::model::inventory::PaperdollSlot;
    let Some(weapon) = inventory.paperdoll_item(PaperdollSlot::RHand) else {
        return false;
    };
    mask & items.weapon_type(weapon.item_id).mask_bit() != 0
}

pub(crate) fn effect_counts(
    m: &StatModifierEffect,
    inventory: &Inventory,
    items: &crate::item_data::ItemData,
    hp_percent_now: i32,
) -> bool {
    (m.armor_condition == 0 || armor_condition_passes(m.armor_condition, inventory, items))
        && (m.weapon_condition == 0
            || weapon_condition_passes(m.weapon_condition, inventory, items))
        && (!m.two_handed || two_handed_weapon_equipped(inventory, items))
        && (m.hp_percent <= 0 || hp_percent_now <= m.hp_percent)
}

/// `grants` are the unsaved sets (item options, clan, residence and siege
/// skills). On a shared id the book's level wins, then the earlier set's.
/// `hp_percent_now` and `passive_gate` are parameters because this also runs
/// before the player is in the world.
pub fn conditioned_passive_buffs(
    data: &GameData,
    skills: &SkillBook,
    grants: &[(&KnownSkills, Option<&KnownSkills>)],
    inventory: &Inventory,
    hp_percent_now: i32,
    night: bool,
    passive_gate: impl Fn(&Skill) -> bool,
) -> Vec<ActiveBuff> {
    use crate::model::skill::target::OperateType;
    let mut out = Vec::new();
    let granted_only = grants.iter().enumerate().flat_map(|(i, (set, subs))| {
        set.iter()
            .filter(move |(id, _)| {
                !skills.0.contains_key(id) && !grants[..i].iter().any(|(g, _)| g.contains_key(id))
            })
            .map(move |(id, level)| {
                (
                    id,
                    level,
                    subs.and_then(|s| s.get(id)).copied().unwrap_or(0),
                )
            })
    });
    let book = skills.0.iter().map(|(id, level)| (id, level, 0));
    for (&skill_id, &level, sub) in book.chain(granted_only) {
        let Some(skill) = data.skill_data.get_enchanted(skill_id, level, sub) else {
            continue;
        };
        if skill.operate_type != OperateType::Passive {
            continue;
        }
        if !passive_gate(skill) {
            continue;
        }
        let night_grants = skill.night_stat_effects().filter(|_| night);
        let applicable: Vec<StatModifierEffect> = skill
            .stat_modifier_effects()
            .into_iter()
            .chain(night_grants)
            .filter(|m| effect_counts(m, inventory, &data.item_data, hp_percent_now))
            .collect();
        if applicable.is_empty() {
            continue;
        }
        out.push(ActiveBuff::passive_pump(skill_id, level, applicable));
    }
    out
}

/// Answers only the equipment conditions and passes the rest; enter-world's
/// `refresh_conditioned_passives` runs the full gate before the player acts.
pub(crate) fn passive_equipment_gate(
    skill: &Skill,
    inventory: &Inventory,
    items: &crate::item_data::ItemData,
) -> bool {
    skill.passive_conditions.iter().all(|c| match c {
        SkillCondition::EquipWeapon { mask } => {
            weapon_mask_of(inventory, items).is_some_and(|(equipped, _)| equipped & mask != 0)
        }
        SkillCondition::HandedWeapon { mask, two_handed } => weapon_mask_of(inventory, items)
            .is_some_and(|(equipped, lr)| equipped & mask != 0 && lr == *two_handed),
        SkillCondition::EquipShield => {
            inventory.paperdoll_item_id(PaperdollSlot::LHand) != 0
                && items.armor_type(inventory.paperdoll_item_id(PaperdollSlot::LHand))
                    == crate::item_data::kinds::ArmorType::Shield
        }
        SkillCondition::EquipArmor { mask } => wears_armor_of(inventory, items, *mask),
        SkillCondition::EquipSigil => holds_sigil(inventory, items),
        _ => true,
    })
}

fn weapon_mask_of(inv: &Inventory, items: &crate::item_data::ItemData) -> Option<(u32, bool)> {
    weapon_mask_of_id(inv.paperdoll_item_id(PaperdollSlot::RHand), items)
}

#[must_use]
pub fn weapon_mask_of_id(rhand: i32, items: &crate::item_data::ItemData) -> Option<(u32, bool)> {
    if rhand == 0 {
        return None;
    }
    Some((
        items.weapon_type(rhand).mask_bit(),
        items
            .get(rhand)
            .is_some_and(|t| t.body_part & crate::item_data::SLOT_LR_HAND != 0),
    ))
}

/// A full-body chest settles it; otherwise the legs must be of a listed type
/// too.
#[must_use]
pub fn wears_armor_of(inv: &Inventory, items: &crate::item_data::ItemData, mask: u8) -> bool {
    let chest = inv.paperdoll_item_id(PaperdollSlot::Chest);
    if chest == 0 || items.armor_type(chest).mask_bit() & mask == 0 {
        return false;
    }
    if items
        .get(chest)
        .is_some_and(|t| t.body_part == crate::item_data::SLOT_FULL_ARMOR)
    {
        return true;
    }
    let legs = inv.paperdoll_item_id(PaperdollSlot::Legs);
    legs != 0 && items.armor_type(legs).mask_bit() & mask != 0
}

#[must_use]
pub fn holds_sigil(inv: &Inventory, items: &crate::item_data::ItemData) -> bool {
    let lhand = inv.paperdoll_item_id(PaperdollSlot::LHand);
    lhand != 0 && items.armor_type(lhand) == crate::item_data::kinds::ArmorType::Sigil
}

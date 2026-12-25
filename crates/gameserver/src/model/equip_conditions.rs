//! The `<condition>` gates on a passive skill's stat modifiers — Java's
//! `ConditionUsingItemType` / `ConditionUsingSlotType` armour and weapon
//! checks, applied when composing a creature's modifier set.

use crate::data::GameData;

use super::components::skills::SkillBook;
use super::inventory::{Inventory, PaperdollSlot};
use super::skill::Skill;
use super::skill::active_buff::ActiveBuff;
use super::skill::condition::SkillCondition;
use super::skill::effects::StatModifierEffect;

/// Port of `ConditionUsingItemType.testImpl`'s armor branch, Salvation's form.
/// A worn chest counts only with matching legs (or as full armor); a chest
/// with bare or mismatched legs reads as `ArmorType::NONE`, as do two bare
/// slots. Legs with no chest fall through to the worn mask, every equipped
/// armor's type OR-ed together.
pub(crate) fn armor_condition_passes(
    mask: u8,
    inventory: &Inventory,
    items: &crate::data::item_data::ItemData,
) -> bool {
    use crate::data::item_data::SLOT_FULL_ARMOR;
    use crate::data::item_data::kinds::ArmorType;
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

/// Java `Inventory.getWearedMask` over the armor bits: the type of every
/// equipped armor, where an untyped left-hand armor is a `SHIELD`
/// (`Armor`'s constructor). Weapon bits never meet an armor mask.
fn worn_armor_mask(inventory: &Inventory, items: &crate::data::item_data::ItemData) -> u8 {
    use crate::data::item_data::SLOT_L_HAND;
    use crate::data::item_data::kinds::{ArmorType, ItemKind};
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

/// Whether a skill effect's `<weaponType>` condition (`mask`, an OR of
/// `WeaponType::mask_bit`s) is satisfied by the currently equipped weapon. No
/// weapon (or a type not in the mask) → `false`, so e.g. Weapon Mastery 249's
/// `-30% MagicalAttackSpeed` only bites a BOW/POLE user, not a staff caster.
/// Java `ConditionUsingSlotType(ItemTemplate.SLOT_LR_HAND)` — the equipped
/// weapon occupies **both** hands.
///
/// Read off the weapon template's `bodypart`, which is how the datapack marks
/// a two-hander, rather than by inferring it from the left hand being empty
/// (that would also match an unarmed or shield-less one-hander).
pub(crate) fn two_handed_weapon_equipped(
    inventory: &Inventory,
    items: &crate::data::item_data::ItemData,
) -> bool {
    use crate::model::inventory::PaperdollSlot;
    inventory
        .paperdoll_item(PaperdollSlot::RHand)
        .and_then(|w| items.get(w.item_id))
        .is_some_and(|t| t.body_part == crate::data::item_data::SLOT_LR_HAND)
}

pub(crate) fn weapon_condition_passes(
    mask: u32,
    inventory: &Inventory,
    items: &crate::data::item_data::ItemData,
) -> bool {
    use crate::model::inventory::PaperdollSlot;
    let Some(weapon) = inventory.paperdoll_item(PaperdollSlot::RHand) else {
        return false;
    };
    mask & items.weapon_type(weapon.item_id).mask_bit() != 0
}

/// The passive buffs a player's skill book contributes **right now**, with each
/// effect's own conditions evaluated against the state they name.
///
/// `grants` are the `store = false` sets, `skill_id → level`, each with the
/// sub-levels it grants at (only option grants have any: a talisman's
/// variant): the item /
/// augment / soul crystal grants ([`OptionSkills`]) and the clan, residence
/// and siege grants ([`ClanSkills`]). Java keeps them in the same `_skills`
/// map, so their passives are gated and pumped exactly like learned ones. On
/// a shared id the book's level wins, then the earlier set's.
///
/// [`OptionSkills`]: crate::model::components::skills::OptionSkills
/// [`ClanSkills`]: crate::model::components::skills::ClanSkills
///
/// `hp_percent_now` is Java's `effected.getCurrentHpPercent()` —
/// `(int) ((currentHp * 100) / maxHp)` — read by the
/// `AbstractConditionalHpEffect` family. It is a parameter rather than a
/// component read because this runs from `Player::from_char`, before the
/// entity exists.
///
/// `night` is `GameTimeTaskManager.isNight()`, read by `NightStatModify.pump`
/// (Shadow Sense 294): its grants join the effects only at night.
///
/// `passive_gate` is the skill's own `checkConditions(PASSIVE, …)`: the
/// world-aware [`passive_stat_gate`] from the live pump, the equipment-only
/// [`passive_equipment_gate`] from `Player::from_char`, which has no world.
///
/// [`passive_stat_gate`]: crate::game_loop::skills::conditions::passive_stat_gate
pub(crate) fn conditioned_passive_buffs(
    data: &GameData,
    skills: &SkillBook,
    grants: &[(
        &rustc_hash::FxHashMap<i32, i32>,
        Option<&rustc_hash::FxHashMap<i32, i32>>,
    )],
    inventory: &Inventory,
    hp_percent_now: i32,
    night: bool,
    passive_gate: impl Fn(&crate::model::skill::Skill) -> bool,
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
        // A grant at a sub-level (a talisman's variant) pumps that instance;
        // a book entry never has one here.
        let Some(skill) = data.skill_data.get_enchanted(skill_id, level, sub) else {
            continue;
        };
        if skill.operate_type != OperateType::Passive {
            continue;
        }
        // Java `checkConditions(PASSIVE, …)` — a passive whose own
        // `<passiveConditions>` don't hold contributes nothing (G34 S1).
        if !passive_gate(skill) {
            continue;
        }
        // Every `pump` the skill carries, including the handlers kept as their
        // own variants (`VampiricAttack`, `DamageShield`, `ReflectSkill`,
        // `ReduceDropPenalty`, `SphericBarrier`, `PolearmSingleTarget`): Java
        // pumps a passive's effects exactly as a buff's.
        let night_grants = skill.night_stat_effects().filter(|_| night);
        let applicable: Vec<StatModifierEffect> = skill
            .stat_modifier_effects()
            .into_iter()
            .chain(night_grants)
            .filter(|m| {
                (m.armor_condition == 0 || armor_condition_passes(m.armor_condition, inventory, &data.item_data))
                    && (m.weapon_condition == 0 || weapon_condition_passes(m.weapon_condition, inventory, &data.item_data))
                    // `ConditionUsingSlotType(SLOT_LR_HAND)` — a *separate*
                    // axis from the weapon type: the same blunt bonus is off
                    // while a one-handed mace is equipped.
                    && (!m.two_handed || two_handed_weapon_equipped(inventory, &data.item_data))
                    // `AbstractConditionalHpEffect.canPump`:
                    // `(_hpPercent <= 0) || (effected.getCurrentHpPercent() <= _hpPercent)`.
                    && (m.hp_percent <= 0 || hp_percent_now <= m.hp_percent)
            })
            .collect();
        if applicable.is_empty() {
            continue;
        }
        out.push(ActiveBuff::passive_pump(skill_id, level, applicable));
    }
    out
}

/// The world-less half of [`passive_stat_gate`], for the one caller that runs
/// before the creature is in the world: `Player::from_char`'s first stat fold
/// (`model::player_load`). It answers the equipment conditions, the only ones
/// an `Inventory` can, and passes the rest; enter-world's
/// `refresh_conditioned_passives` re-runs the full gate before the player
/// acts, so a passive this lets through is taken off there if its other
/// conditions fail.
///
/// [`passive_stat_gate`]: crate::game_loop::skills::conditions::passive_stat_gate
pub(crate) fn passive_equipment_gate(
    skill: &Skill,
    inventory: &Inventory,
    items: &crate::data::item_data::ItemData,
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
                    == crate::data::item_data::kinds::ArmorType::Shield
        }
        SkillCondition::EquipArmor { mask } => wears_armor_of(inventory, items, *mask),
        SkillCondition::EquipSigil => holds_sigil(inventory, items),
        _ => true,
    })
}

/// The inventory-only half, for [`passive_equipment_gate`].
fn weapon_mask_of(
    inv: &Inventory,
    items: &crate::data::item_data::ItemData,
) -> Option<(u32, bool)> {
    weapon_mask_of_id(inv.paperdoll_item_id(PaperdollSlot::RHand), items)
}

/// The weapon `rhand`'s type mask and two-handedness; `None` for no weapon.
pub(crate) fn weapon_mask_of_id(
    rhand: i32,
    items: &crate::data::item_data::ItemData,
) -> Option<(u32, bool)> {
    if rhand == 0 {
        return None;
    }
    Some((
        items.weapon_type(rhand).mask_bit(),
        items
            .get(rhand)
            .is_some_and(|t| t.body_part & crate::data::item_data::SLOT_LR_HAND != 0),
    ))
}

/// `EquipArmorSkillCondition`: the chest must be of a listed type; a full-body
/// chest settles it, otherwise the legs must match too.
pub(crate) fn wears_armor_of(
    inv: &Inventory,
    items: &crate::data::item_data::ItemData,
    mask: u8,
) -> bool {
    let chest = inv.paperdoll_item_id(PaperdollSlot::Chest);
    if chest == 0 || items.armor_type(chest).mask_bit() & mask == 0 {
        return false;
    }
    if items
        .get(chest)
        .is_some_and(|t| t.body_part == crate::data::item_data::SLOT_FULL_ARMOR)
    {
        return true;
    }
    let legs = inv.paperdoll_item_id(PaperdollSlot::Legs);
    legs != 0 && items.armor_type(legs).mask_bit() & mask != 0
}

/// `caster.getSecondaryWeaponItem().getItemType() == ArmorType.SIGIL`.
pub(crate) fn holds_sigil(inv: &Inventory, items: &crate::data::item_data::ItemData) -> bool {
    let lhand = inv.paperdoll_item_id(PaperdollSlot::LHand);
    lhand != 0 && items.armor_type(lhand) == crate::data::item_data::kinds::ArmorType::Sigil
}

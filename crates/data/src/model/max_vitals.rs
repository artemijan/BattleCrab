use crate::GameData;
use crate::player_template::PlayerTemplate;
use commons::number::ToNumber;

use super::components::stats::{BaseStats, StatModifiers};
use super::inventory::Inventory;
use super::stats::{BaseStat, Stat};

/// Truncated on purpose: at 30.9 % this is 30, so `<hpPercent>30</hpPercent>`
/// is already up. 0 when `max_hp` is 0.
#[must_use]
pub fn hp_percent_of(cur_hp: f64, max_hp: i32) -> i32 {
    if max_hp <= 0 {
        return 0;
    }
    ((cur_hp * 100.0) / f64::from(max_hp)).to_i32()
}

fn equipped_stat_sum(inventory: &Inventory, data: &GameData, stat: Stat) -> f64 {
    inventory
        .equipped_items()
        .iter()
        .filter_map(|item| data.item_data.item_stats(item.item_id))
        .flat_map(|s| s.bonuses.iter())
        .filter(|(st, _)| *st == stat)
        .map(|(_, v)| *v)
        .sum()
}

/// A stat of 0 counts as a bonus of 1.
fn vital_bonus(data: &GameData, base: &BaseStats, stat: BaseStat) -> f64 {
    let own = if base.get(stat) > 0 {
        data.stat_bonus.bonus(stat, base.get(stat))
    } else {
        1.0
    };
    own * data.stat_bonus.bonus(BaseStat::Cha, base.cha)
}

/// Item `maxHp` is added after the buff `mul`, so buffs do not scale it.
/// `inventory` is `None` for the character creation preview.
#[must_use]
pub fn calc_max_hp(
    data: &GameData,
    t: &PlayerTemplate,
    stats: &BaseStats,
    level: i32,
    inventory: Option<&Inventory>,
    mods: &StatModifiers,
) -> f64 {
    let base = t.base_hp_max(level) * vital_bonus(data, stats, BaseStat::Con);
    let mul = mods.mul.get(&Stat::MaxHp).copied().unwrap_or(1.0);
    let add = mods.add.get(&Stat::MaxHp).copied().unwrap_or(0.0);
    let item = inventory.map_or(0.0, |inv| equipped_stat_sum(inv, data, Stat::MaxHp));
    let enchant = inventory.map_or(0.0, |inv| enchanted_armour_hp(inv, data));
    let total = mul * base + add + item + enchant;
    // The HP limit is lifted for a cursed weapon wielder and for a dragon
    // weapon.
    let unlimited = inventory.is_some_and(|inv| {
        inv.equipped_items().iter().any(|it| {
            data.cursed_weapons
                .weapons
                .iter()
                .any(|cw| cw.item_id == it.item_id)
                || data
                    .item_data
                    .get(it.item_id)
                    .is_some_and(|t| t.is_dragon_weapon)
        })
    });
    let limited = if unlimited {
        total
    } else {
        total.min(data.combat_caps.max_hp)
    };
    limited.min(f64::from(i32::MAX))
}

/// Jewellery is `ItemKind::Armor` too: necklace, earrings and rings get no
/// enchant HP, hence the test by slot.
fn enchanted_armour_hp(inventory: &Inventory, data: &GameData) -> f64 {
    use crate::item_data::kinds::ItemKind;
    use crate::item_data::{SLOT_LR_EAR, SLOT_LR_FINGER, SLOT_NECK};
    inventory
        .equipped_items()
        .iter()
        .filter(|item| item.enchant_level > 0)
        .filter_map(|item| data.item_data.get(item.item_id).map(|t| (item, t)))
        .filter(|(_, t)| t.kind == ItemKind::Armor)
        .filter(|(_, t)| !matches!(t.body_part, SLOT_NECK | SLOT_LR_EAR | SLOT_LR_FINGER))
        .map(|(item, t)| {
            data.enchant_hp_bonus
                .bonus(t.crystal_type, item.enchant_level, t.body_part)
        })
        .sum()
}

#[must_use]
pub fn calc_max_mp(
    data: &GameData,
    t: &PlayerTemplate,
    stats: &BaseStats,
    level: i32,
    inventory: Option<&Inventory>,
    mods: &StatModifiers,
) -> f64 {
    let base = t.base_mp_max(level) * vital_bonus(data, stats, BaseStat::Men);
    let mul = mods.mul.get(&Stat::MaxMp).copied().unwrap_or(1.0);
    let add = mods.add.get(&Stat::MaxMp).copied().unwrap_or(0.0);
    let item = inventory.map_or(0.0, |inv| equipped_stat_sum(inv, data, Stat::MaxMp));
    mul * base + add + item
}

#[must_use]
pub fn calc_max_cp(
    data: &GameData,
    t: &PlayerTemplate,
    stats: &BaseStats,
    level: i32,
    mods: &StatModifiers,
) -> f64 {
    let base = t.base_cp_max(level) * vital_bonus(data, stats, BaseStat::Con);
    let mul = mods.mul.get(&Stat::MaxCp).copied().unwrap_or(1.0);
    let add = mods.add.get(&Stat::MaxCp).copied().unwrap_or(0.0);
    mul * base + add
}

use commons::number::ToNumber;
use data::model::Player;
use data::model::components;

use crate::game_loop::world::World;
use data::model::inventory::{Inventory, total_load};
use data::model::skill::active_buff::ActiveBuff;
use data::model::skill::effects::StatModifierEffect;

pub(crate) const WEIGHT_PENALTY_SKILL: i32 = 4270;

const BASE_LOAD_PER_CON_BONUS: f64 = 69_000.0;

/// `floor(CON bonus * 69000 * AltWeightLimit)`, for players and pets only.
pub(crate) fn max_load(world: &World, object_id: i32) -> i32 {
    let con = if let Some(base) = world
        .objects
        .get_component::<components::stats::BaseStats>(&object_id)
    {
        base.con
    } else if world
        .objects
        .has_component::<components::summons::PetOf>(&object_id)
    {
        let Some(t) = world
            .objects
            .get_component::<data::model::npc::Npc>(&object_id)
            .and_then(|n| n.template(&world.data))
        else {
            return 0;
        };
        t.base_con
    } else {
        return 0;
    };
    max_load_for(
        world,
        con,
        world
            .objects
            .get_component::<components::stats::StatModifiers>(&object_id),
    )
}

fn max_load_for(world: &World, con: i32, mods: Option<&components::stats::StatModifiers>) -> i32 {
    let bonus = world.data.stat_bonus.con_bonus(con);
    let base_load =
        (bonus * BASE_LOAD_PER_CON_BONUS * world.cfg.character.alt_weight_limit).floor();
    modified(mods, data::model::stats::Stat::WeightLimit, base_load).to_i32()
}

pub(crate) fn max_load_at_load(world: &World, bundle: &data::model::PlayerData) -> i32 {
    max_load_for(world, bundle.base_stats.con, Some(&bundle.stat_modifiers))
}

fn stat_value(world: &World, object_id: i32, stat: data::model::stats::Stat, base: f64) -> f64 {
    modified(
        world
            .objects
            .get_component::<components::stats::StatModifiers>(&object_id),
        stat,
        base,
    )
}

fn modified(
    mods: Option<&components::stats::StatModifiers>,
    stat: data::model::stats::Stat,
    base: f64,
) -> f64 {
    let Some(mods) = mods else {
        return base;
    };
    (base + mods.add.get(&stat).copied().unwrap_or(0.0))
        * mods.mul.get(&stat).copied().unwrap_or(1.0)
}

/// Despite the name, this is weight units subtracted from the carried load, not
/// a penalty band. The base is 1.
pub(crate) fn bonus_weight_penalty(world: &World, object_id: i32) -> i64 {
    stat_value(
        world,
        object_id,
        data::model::stats::Stat::WeightPenalty,
        1.0,
    )
    .to_i64()
}

pub(crate) fn penalty_level(load: i64, max_load: i32, diet: bool) -> i32 {
    if max_load <= 0 {
        return 0;
    }
    let permille = load.saturating_mul(1000) / i64::from(max_load);
    if diet || permille < 500 {
        0
    } else if permille < 666 {
        1
    } else if permille < 800 {
        2
    } else if permille < 1000 {
        3
    } else {
        4
    }
}

fn weight_band(load: i64, max: i32, bonus: i64, diet: bool) -> components::stats::WeightPenalty {
    let level = penalty_level((load - bonus).max(0), max, diet);
    // `overloaded` compares the whole load: the weight bonus moves the band,
    // not this, and `//diet` is never overloaded.
    let overloaded = level > 0 && !diet && load > i64::from(max);
    components::stats::WeightPenalty { level, overloaded }
}

pub(crate) fn apply_at_load(world: &World, bundle: &mut data::model::PlayerData) {
    let max = max_load_at_load(world, bundle);
    if max <= 0 {
        return;
    }
    let load = total_load(&bundle.inventory, &world.data);
    let bonus = modified(
        Some(&bundle.stat_modifiers),
        data::model::stats::Stat::WeightPenalty,
        1.0,
    )
    .to_i64();
    let band = weight_band(load, max, bonus, false);
    if band.level == 0 {
        return;
    }
    if let Some((level, effects)) = penalty_effects(world, band.level) {
        bundle.player.apply_buff(
            &world.data,
            &mut bundle.base_stats,
            &mut bundle.stat_modifiers,
            &bundle.inventory,
            &mut bundle.buffs,
            &mut bundle.speeds,
            &mut bundle.combat,
            passive_weight_buff(level, effects),
        );
    }
    bundle.weight_penalty = band;
}

pub(crate) fn refresh_weight_penalty(world: &mut World, object_id: i32) {
    let max = max_load(world, object_id);
    if max <= 0 {
        return;
    }
    let Some(inventory) = world.objects.get_component::<Inventory>(&object_id) else {
        return;
    };
    // The debug re-check fails tests if an inventory mutation forgets to
    // unsettle the cached load.
    let load = if let Some(cached) = inventory.cached_load() {
        #[cfg(debug_assertions)]
        assert_eq!(
            cached,
            total_load(inventory, &world.data),
            "stale cached inventory load for {object_id} — a count-mutating \
             Inventory method missed `load_settled = false`"
        );
        cached
    } else {
        let computed = total_load(inventory, &world.data);
        if let Some(inv) = world.objects.get_component_mut::<Inventory>(&object_id) {
            inv.settle_load(computed);
        }
        computed
    };
    let diet = world
        .objects
        .get_component::<data::model::components::player::AdminFlags>(&object_id)
        .is_some_and(|f| f.diet);
    let band = weight_band(load, max, bonus_weight_penalty(world, object_id), diet);
    let level = band.level;

    if penalty_band_unmoved(world, object_id, level) {
        return;
    }

    let effects = penalty_effects(world, level);
    let before = crate::game_loop::character::player_info::stat_snapshot(world, object_id);
    let edited = crate::game_loop::stats::context::with_stat_ctx(world, object_id, |ctx| {
        // Remove first, or going from level 2 to 3 stacks both penalties.
        ctx.remove(WEIGHT_PENALTY_SKILL);
        if let Some((lvl, effects)) = effects {
            ctx.apply(passive_weight_buff(lvl, effects));
        }
    });
    if edited.is_none() {
        return;
    }

    world.objects.add_components(&object_id, band);

    crate::game_loop::character::player_info::broadcast_modified_stats(world, object_id, before);
    if crate::game_loop::helpers::client_for_player(world, object_id).is_some() {
        crate::game_loop::helpers::send_etc_status_update(world, object_id);
        crate::game_loop::character::player_info::broadcast_user_info(world, object_id);
    }
}

fn penalty_band_unmoved(world: &World, object_id: i32, level: i32) -> bool {
    let current: components::stats::WeightPenalty = world.comp_or_default(object_id);
    current.level == level
}

pub(crate) fn refresh_pet_weight_penalty(world: &mut World, pet_oid: i32) {
    if !world
        .objects
        .has_component::<components::summons::PetOf>(&pet_oid)
    {
        return;
    }
    let Some(owner) = crate::game_loop::servitor::owner_of(world, pet_oid) else {
        return;
    };
    let max = max_load(world, pet_oid);
    if max <= 0 {
        return;
    }
    let load = world
        .objects
        .get_component::<data::model::inventory::PetInventory>(&owner)
        .map_or(0, |pi| total_load(&pi.0, &world.data));
    let diet = world
        .objects
        .get_component::<data::model::components::player::AdminFlags>(&owner)
        .is_some_and(|f| f.diet);
    let level = penalty_level(load - bonus_weight_penalty(world, pet_oid), max, diet);
    if penalty_band_unmoved(world, pet_oid, level) {
        return;
    }
    let effects = penalty_effects(world, level);
    if let Some(buffs) = world
        .objects
        .get_component_mut::<components::skills::Buffs>(&pet_oid)
    {
        buffs.0.retain(|b| b.skill_id != WEIGHT_PENALTY_SKILL);
        if let Some((lvl, effects)) = effects {
            buffs.0.push(passive_weight_buff(lvl, effects));
        }
    }
    world.objects.add_components(
        &pet_oid,
        components::stats::WeightPenalty {
            level,
            overloaded: level > 0 && load >= i64::from(max),
        },
    );
    crate::game_loop::servitor::recalculate_pet_stats(world, pet_oid);
}

pub(crate) fn is_overloaded(world: &World, object_id: i32) -> bool {
    let max = max_load(world, object_id);
    if max <= 0 {
        return false;
    }
    if world
        .objects
        .get_component::<data::model::components::player::AdminFlags>(&object_id)
        .is_some_and(|f| f.diet)
    {
        return false;
    }
    world
        .objects
        .get_component::<Inventory>(&object_id)
        .is_some_and(|inv| total_load(inv, &world.data) > i64::from(max))
}

/// Periodic because inventories have no single mutation funnel: the gates read
/// live, only the stat penalty and icon settle here.
pub(crate) fn sweep(world: &mut World) {
    let players: Vec<i32> = world.in_game_player_oids().collect();
    for oid in players {
        refresh_weight_penalty(world, oid);
    }
}

pub(crate) fn current_penalty(world: &World, object_id: i32) -> i32 {
    let max = max_load(world, object_id);
    let Some(inv) = world.objects.get_component::<Inventory>(&object_id) else {
        return 0;
    };
    let diet = world
        .objects
        .get_component::<data::model::components::player::AdminFlags>(&object_id)
        .is_some_and(|f| f.diet);
    let load = (total_load(inv, &world.data) - bonus_weight_penalty(world, object_id)).max(0);
    penalty_level(load, max, diet)
}

pub(crate) fn inventory_limit(world: &World, object_id: i32) -> i32 {
    let Some(player) = world.objects.get_component::<Player>(&object_id) else {
        return 0;
    };
    let cfg = &world.cfg.character;
    let base = cfg.inventory_limit_for(player.race, player.is_gm(&world.data));
    let Some(mods) = world
        .objects
        .get_component::<components::stats::StatModifiers>(&object_id)
    else {
        return base;
    };
    data::model::stat_finalize::finalize(
        mods,
        data::model::stats::Stat::InventoryNormal,
        f64::from(base),
    )
    .to_i32()
}

pub(crate) fn is_inventory_under_80(world: &World, object_id: i32) -> bool {
    let Some(inventory) = world.objects.get_component::<Inventory>(&object_id) else {
        return true;
    };
    let used = inventory.non_quest_size(&world.data.item_data).to_f64();
    used <= f64::from(inventory_limit(world, object_id)) * 0.8
}

fn penalty_effects(world: &World, level: i32) -> Option<(i32, Vec<StatModifierEffect>)> {
    if level <= 0 {
        return None;
    }
    let skill = world.data.skill_data.get(WEIGHT_PENALTY_SKILL, level)?;
    Some((level, skill.stat_modifier_effects()))
}

fn passive_weight_buff(level: i32, effects: Vec<StatModifierEffect>) -> ActiveBuff {
    ActiveBuff::passive_pump(WEIGHT_PENALTY_SKILL, level, effects)
}

/// The GM bypass needs all three: GM, diet mode on, and an access level that
/// allows transactions.
pub(crate) fn validate_weight(world: &World, object_id: i32, added: i64) -> bool {
    let Some(player) = world.objects.get_component::<Player>(&object_id) else {
        return false;
    };
    let diet = world
        .objects
        .get_component::<data::model::components::player::AdminFlags>(&object_id)
        .is_some_and(|f| f.diet);
    if player.is_gm(&world.data) && diet {
        return true;
    }
    let Some(inventory) = world.objects.get_component::<Inventory>(&object_id) else {
        return false;
    };
    total_load(inventory, &world.data).saturating_add(added)
        <= i64::from(max_load(world, object_id))
}

pub(crate) fn validate_capacity(world: &World, object_id: i32, slots: i64) -> bool {
    validate_capacity_of(world, object_id, slots, false)
}

/// Quest items are measured against the quest bag limit. With
/// `AutoLootSlotLimit` off, so is an add that needs no slot, so it fits a full
/// bag.
pub(crate) fn validate_capacity_of(
    world: &World,
    object_id: i32,
    slots: i64,
    quest_item: bool,
) -> bool {
    let Some(inventory) = world.objects.get_component::<Inventory>(&object_id) else {
        return false;
    };
    if quest_item || (slots == 0 && !world.cfg.character.auto_loot_slot_limit) {
        let used = inventory.quest_size(&world.data.item_data).to_i64();
        return used.saturating_add(slots)
            <= i64::from(world.cfg.character.inventory_max_quest_items);
    }
    let used = inventory.non_quest_size(&world.data.item_data).to_i64();
    used.saturating_add(slots) <= i64::from(inventory_limit(world, object_id))
}

/// A non-stackable item needs a slot per unit; a stackable one needs a slot
/// only if none is held yet.
pub(crate) fn slots_needed(world: &World, object_id: i32, item_id: i32, count: i64) -> i64 {
    let stackable = world
        .data
        .item_data
        .get(item_id)
        .is_some_and(|t| t.is_stackable);
    if !stackable {
        return count;
    }
    let held = world
        .objects
        .get_component::<Inventory>(&object_id)
        .map_or(0, |i| i.count_of(item_id));
    i64::from(held == 0)
}

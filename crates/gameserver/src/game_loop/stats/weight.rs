//! Carried weight — port of `Creature.getMaxLoad`, `Player.refreshOverloaded`
//! and `Player.getInventoryLimit`/`isInventoryUnder80`.
//!
//! Three separate deferrals across this port were waiting on "no weight calc
//! exists": `//diet`'s overload immunity, TvT's `isInventoryUnder80` +
//! `getWeightPenalty()` registration gates, and the inventory-full refusals.
//! They all read from here now.
//!
//! The penalty itself is not bespoke arithmetic: Java applies **skill 4270
//! "Weight Penalty"** at level 1-4, a passive carrying the actual speed and
//! HP/MP-regen maluses. That makes this a sibling of
//! [`expertise::refresh_expertise_penalty`], and it is built the same
//! way — swap a passive buff, then resend `EtcStatusUpdate` + `UserInfo`.

use crate::model::Player;
use crate::model::components;

use crate::model::inventory::Inventory;
use crate::model::skill::active_buff::ActiveBuff;
use crate::model::skill::effects::StatModifierEffect;
use crate::world::World;

/// Java `CommonSkill.WEIGHT_PENALTY`.
pub(crate) const WEIGHT_PENALTY_SKILL: i32 = 4270;

/// Java's `BaseStat.CON.calcBonus(this) * 69000` — the "weight limit" constant
/// from the 2007 formula its own comment cites.
const BASE_LOAD_PER_CON_BONUS: f64 = 69_000.0;

/// `Player.getCurrentLoad()` — the summed weight of everything carried.
///
/// Equipped items count: in L2 wearing armour does not make it weightless.
pub(crate) fn total_load(inventory: &Inventory, data: &crate::data::GameData) -> i64 {
    inventory
        .items()
        .iter()
        .map(|item| {
            data.item_data
                .get(item.item_id)
                .map_or(0, |t| t.weight as i64 * item.count)
        })
        .sum()
}

/// `Creature.getMaxLoad()` — `floor(CON bonus * 69000 * AltWeightLimit)`.
///
/// `AltWeightLimit` is **3** on this dist, so the shipped limit is three times
/// the retail formula. Reading it from config rather than inlining matters:
/// the whole penalty ladder is a ratio against this number, so a hard-coded
/// 1.0 would put every character permanently overloaded on an operator's
/// server that raised it.
///
/// Players and pets only, as Java's `isPlayer() || isPet()`: a pet has no
/// `BaseStats` and takes its CON from its template.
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
            .get_component::<crate::model::npc::Npc>(&object_id)
            .and_then(|n| n.template(world))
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

/// The body of `getMaxLoad()` for a CON and the creature's modifier maps.
fn max_load_for(world: &World, con: i32, mods: Option<&components::stats::StatModifiers>) -> i32 {
    let bonus = world.data.stat_bonus.con_bonus(con);
    // Java: `getValue(Stat.WEIGHT_LIMIT, floor(CON bonus × 69000 × config))` —
    // the CON formula is the *base* the stat's add/mul apply to, and Java
    // floors it before the stat pass (G34 S4: Weight Limit 150, Quiver of
    // Holding 418, Super Haste 7029 all pump it as `PER`).
    let base_load =
        (bonus * BASE_LOAD_PER_CON_BONUS * world.cfg.character.alt_weight_limit).floor();
    modified(mods, crate::model::stats::Stat::WeightLimit, base_load) as i32
}

/// [`max_load`] for a character still being loaded (the `EnterWorld` burst
/// goes out before the entity exists): its CON and the modifier maps of its
/// load-time passives.
pub(crate) fn max_load_at_load(world: &World, bundle: &crate::model::PlayerData) -> i32 {
    max_load_for(world, bundle.base_stats.con, Some(&bundle.stat_modifiers))
}

/// Java `CreatureStat.getValue(stat, base)` for the two stats this module
/// reads: `(base + add) × mul`, identity when the creature carries neither.
fn stat_value(world: &World, object_id: i32, stat: crate::model::stats::Stat, base: f64) -> f64 {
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
    stat: crate::model::stats::Stat,
    base: f64,
) -> f64 {
    let Some(mods) = mods else {
        return base;
    };
    (base + mods.add.get(&stat).copied().unwrap_or(0.0))
        * mods.mul.get(&stat).copied().unwrap_or(1.0)
}

/// Java `Creature.getBonusWeightPenalty()` — `getValue(WEIGHT_PENALTY, 1)`.
///
/// **The name lies.** It reads like a penalty *band*, but every caller
/// subtracts it from the **carried weight**:
/// `weightproc = (getCurrentLoad() - getBonusWeightPenalty()) * 1000 / getMaxLoad()`
/// (`Player.refreshOverloaded`, `Pet`, and the two weight conditions). The
/// datapack settles it — Decrease Weight (1257) grants 3000/6000/9000, which
/// are weight units, not bands. Ported as the code behaves, not as the name
/// reads ([[l2r-port-behaviour-not-intent]]).
///
/// Base 1, so a character with no such skill still has 1 subtracted — Java's,
/// kept.
pub(crate) fn bonus_weight_penalty(world: &World, object_id: i32) -> i64 {
    stat_value(
        world,
        object_id,
        crate::model::stats::Stat::WeightPenalty,
        1.0,
    ) as i64
}

/// Java's band table in `refreshOverloaded`, extracted so it can be tested
/// without a world: permille of the limit → penalty level.
///
/// `diet` short-circuits to 0 — that is `//diet`, the GM immunity that had no
/// reader in this port until now.
pub(crate) fn penalty_level(load: i64, max_load: i32, diet: bool) -> i32 {
    if max_load <= 0 {
        return 0;
    }
    let permille = load.saturating_mul(1000) / max_load as i64;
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

/// `refreshOverloaded`'s band and overloaded mark for a carried `load`, a
/// limit `max` (above 0) and the weight bonus.
fn weight_band(load: i64, max: i32, bonus: i64, diet: bool) -> components::stats::WeightPenalty {
    // `refreshOverloaded` weighs `getCurrentLoad() - getBonusWeightPenalty()`,
    // so the bonus comes off the load *before* the band lookup.
    let level = penalty_level((load - bonus).max(0), max, diet);
    // Java sets `overloaded` only on the penalised branch, and clears it
    // otherwise — so a diet-mode GM is never overloaded however much they
    // carry, which is the point of the flag. It weighs `getCurrentLoad() >
    // maxLoad`, the whole load: the weight bonus moves the band, not this.
    let overloaded = level > 0 && !diet && load > max as i64;
    components::stats::WeightPenalty { level, overloaded }
}

/// `Player.restore`'s `refreshOverloaded(false)`, at character load: the
/// player has no client yet and is not online, so it sends nothing (not even
/// `broadcastModifiedStats`, which returns while `!isOnline()`). The band and
/// its 4270 passive go into the load-time stat maps, so the `EnterWorld`
/// burst (`UserInfo`, `EtcStatusUpdate`) already carries them. `_dietMode` is
/// off at load: a GM's startup diet comes with `EnterWorld`'s own
/// `refreshOverloaded(true)`.
pub(crate) fn apply_at_load(world: &World, bundle: &mut crate::model::PlayerData) {
    let max = max_load_at_load(world, bundle);
    if max <= 0 {
        return;
    }
    let load = total_load(&bundle.inventory, &world.data);
    let bonus = modified(
        Some(&bundle.stat_modifiers),
        crate::model::stats::Stat::WeightPenalty,
        1.0,
    ) as i64;
    let band = weight_band(load, max, bonus, false);
    // `_curWeightPenalty` starts at 0: an unpenalised band changes nothing.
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

/// Port of `Player.refreshOverloaded(true)`. Recomputes the carried load, swaps
/// the 4270 passive to the new level (or removes it), records the overloaded
/// flag, and resends the status packets when the level changed.
///
/// Call after anything that changes what a character carries.
pub(crate) fn refresh_weight_penalty(world: &mut World, object_id: i32) {
    let max = max_load(world, object_id);
    if max <= 0 {
        return; // Java: `if (maxLoad > 0)` — no limit, no penalty.
    }
    let Some(inventory) = world.objects.get_component::<Inventory>(&object_id) else {
        return;
    };
    // The memoized load makes the periodic sweep skip the per-stack walk for
    // every player whose inventory didn't change since last time. The debug
    // re-derivation is the rot guard the sweep's doc-comment worries about: a
    // new count-mutating `Inventory` method that forgets to unsettle the
    // cache fails the whole test suite, not production.
    let load = match inventory.cached_load() {
        Some(cached) => {
            #[cfg(debug_assertions)]
            assert_eq!(
                cached,
                total_load(inventory, &world.data),
                "stale cached inventory load for {object_id} — a count-mutating \
                 Inventory method missed `load_settled = false`"
            );
            cached
        }
        None => {
            let computed = total_load(inventory, &world.data);
            if let Some(inv) = world.objects.get_component_mut::<Inventory>(&object_id) {
                inv.settle_load(computed);
            }
            computed
        }
    };
    let diet = world
        .objects
        .get_component::<crate::model::components::player::AdminFlags>(&object_id)
        .is_some_and(|f| f.diet);
    let band = weight_band(load, max, bonus_weight_penalty(world, object_id), diet);
    let level = band.level;

    let current = world
        .objects
        .get_component::<components::stats::WeightPenalty>(&object_id)
        .copied()
        .unwrap_or_default();
    // `if (_curWeightPenalty != newWeightPenalty)`: both are set only when
    // the band moves.
    if current.level == level {
        return;
    }

    let effects = penalty_effects(world, level);
    // `recalculateStats(true)`'s copy of the old maps, for the diff below.
    let before = crate::game_loop::character::player_info::stat_snapshot(world, object_id);
    let edited = crate::game_loop::stats::context::with_stat_ctx(world, object_id, |ctx| {
        // Remove first so the modifier maps rebuild from the remaining buffs —
        // otherwise stepping 2 → 3 would stack both levels' speed maluses.
        ctx.remove(WEIGHT_PENALTY_SKILL);
        if let Some((lvl, effects)) = effects {
            ctx.apply(passive_weight_buff(lvl, effects));
        }
    });
    if edited.is_none() {
        return;
    }

    world.objects.add_components(&object_id, band);

    // `addSkill` / `removeSkill` → `recalculateStats(true)` →
    // `broadcastModifiedStats`: the masked `UserInfo` for the 4270 swap. Its
    // own `refreshOverloaded`, if the swap moved a weight stat, finds the band
    // just stored and does nothing.
    crate::game_loop::character::player_info::broadcast_modified_stats(world, object_id, before);
    // Then Java's `if (broadcast) { sendPacket(new EtcStatusUpdate(this));
    // broadcastUserInfo(); }`: the full `UserInfo` to the player and
    // `CharInfo` to onlookers.
    if let Some(client_id) = crate::game_loop::helpers::client_for_player(world, object_id) {
        crate::game_loop::helpers::send_etc_status_update(world, client_id, object_id);
        crate::game_loop::character::player_info::broadcast_user_info(world, object_id);
    }
    // The weight bar itself rides in `ExUserInfoInvenWeight`, which the
    // inventory-update helper already sends on every item change.
}

/// Port of `Pet.refreshOverloaded`, which every pet status update runs: the
/// same band table over the pet's own bag (held on the owner), with the
/// owner's `//diet` as the immunity. A changed band swaps the pet's 4270
/// passive (`addSkill` / `removeSkill`) and re-derives its stats; the
/// overloaded mark is `load >= max` on a penalised band, false otherwise.
///
/// Call after anything that changes what a pet carries.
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
        .get_component::<crate::model::inventory::PetInventory>(&owner)
        .map_or(0, |pi| total_load(&pi.0, &world.data));
    let diet = world
        .objects
        .get_component::<crate::model::components::player::AdminFlags>(&owner)
        .is_some_and(|f| f.diet);
    // `(getCurrentLoad() - getBonusWeightPenalty()) * 1000 / maxLoad`.
    let level = penalty_level(load - bonus_weight_penalty(world, pet_oid), max, diet);
    let current = world
        .objects
        .get_component::<components::stats::WeightPenalty>(&pet_oid)
        .copied()
        .unwrap_or_default();
    // `if (_curWeightPenalty != newWeightPenalty)` — the mark only moves with
    // the band.
    if current.level == level {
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
            overloaded: level > 0 && load >= max as i64,
        },
    );
    crate::game_loop::servitor::recalculate_pet_stats(world, pet_oid);
}

/// `Player.isOverloaded()` — carrying more than `getMaxLoad()`.
///
/// Computed from the inventory rather than read off the cached component, so
/// the *gate* is exact the instant an item lands. Only the 4270 passive and the
/// client icon settle on the sweep below; a caller asking "may this player pick
/// this up" never sees a stale answer.
pub(crate) fn is_overloaded(world: &World, object_id: i32) -> bool {
    let max = max_load(world, object_id);
    if max <= 0 {
        return false;
    }
    if world
        .objects
        .get_component::<crate::model::components::player::AdminFlags>(&object_id)
        .is_some_and(|f| f.diet)
    {
        return false; // `//diet` — the GM immunity
    }
    world
        .objects
        .get_component::<Inventory>(&object_id)
        .is_some_and(|inv| total_load(inv, &world.data) > max as i64)
}

/// Re-apply the weight penalty for every in-game player.
///
/// **A deliberate deviation, and the reason is structural.** Java hangs
/// `refreshOverloaded` off `ItemContainer.refreshWeight`, which every add and
/// remove funnels through. This port has no such funnel — inventories are
/// mutated directly through the component — so an event-driven port would mean
/// finding and annotating every mutation site, and would silently rot the first
/// time someone added another.
///
/// Instead the *gates* (`is_overloaded`, `is_inventory_under_80`) read live and
/// are always exact; only the passive's stat malus and the client's icon settle
/// on this sweep, within one regen tick. Equip, enter-world and offline-shop
/// restore additionally refresh immediately, so the common cases are instant.
pub(crate) fn sweep(world: &mut World) {
    let players: Vec<i32> = world.in_game_player_oids().collect();
    for oid in players {
        refresh_weight_penalty(world, oid);
    }
}

/// `Player.getWeightPenalty()` — the live band, computed rather than read off
/// the component so callers gating on it (TvT registration) are never told a
/// stale answer.
pub(crate) fn current_penalty(world: &World, object_id: i32) -> i32 {
    let max = max_load(world, object_id);
    let Some(inv) = world.objects.get_component::<Inventory>(&object_id) else {
        return 0;
    };
    let diet = world
        .objects
        .get_component::<crate::model::components::player::AdminFlags>(&object_id)
        .is_some_and(|f| f.diet);
    // `refreshOverloaded`'s `getCurrentLoad() - getBonusWeightPenalty()`.
    let load = (total_load(inv, &world.data) - bonus_weight_penalty(world, object_id)).max(0);
    penalty_level(load, max, diet)
}

/// `Player.getInventoryLimit()` — the config slot cap for the race (GMs get
/// their own), plus any `EnlargeSlot` passive bonus.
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
    crate::model::stat_finalize::finalize(
        mods,
        crate::model::stats::Stat::InventoryNormal,
        base as f64,
    ) as i32
}

/// `Player.isInventoryUnder80(false)` — the **slot** check, not the weight one.
///
/// Java's argument selects whether quest items count; every caller in this
/// datapack passes `false`, so this is `getNonQuestSize()`.
pub(crate) fn is_inventory_under_80(world: &World, object_id: i32) -> bool {
    let Some(inventory) = world.objects.get_component::<Inventory>(&object_id) else {
        return true;
    };
    let used = inventory.non_quest_size(&world.data.item_data) as f64;
    used <= inventory_limit(world, object_id) as f64 * 0.8
}

fn penalty_effects(world: &World, level: i32) -> Option<(i32, Vec<StatModifierEffect>)> {
    if level <= 0 {
        return None;
    }
    let skill = world.data.skill_data.get(WEIGHT_PENALTY_SKILL, level)?;
    Some((level, skill.stat_modifier_effects()))
}

/// The 4270 passive, shaped like the grade-penalty buffs: hidden from
/// `AbnormalStatusUpdate` and never scheduled to expire.
fn passive_weight_buff(level: i32, effects: Vec<StatModifierEffect>) -> ActiveBuff {
    ActiveBuff::passive_pump(WEIGHT_PENALTY_SKILL, level, effects)
}

/// Java `PlayerInventory.validateWeight(long)` — would the player still be
/// within `getMaxLoad()` after taking on `added` more weight?
///
/// The GM bypass is Java's and is deliberately all three conditions
/// (`isGM() && getDietMode() && getAccessLevel().allowTransaction()`), not just
/// `isGM()`: a GM with diet mode off is weighed like anyone else.
pub(crate) fn validate_weight(world: &World, object_id: i32, added: i64) -> bool {
    let Some(player) = world.objects.get_component::<Player>(&object_id) else {
        return false;
    };
    let diet = world
        .objects
        .get_component::<crate::model::components::player::AdminFlags>(&object_id)
        .is_some_and(|f| f.diet);
    if player.is_gm(&world.data) && diet {
        return true;
    }
    let Some(inventory) = world.objects.get_component::<Inventory>(&object_id) else {
        return false;
    };
    total_load(inventory, &world.data) + added <= i64::from(max_load(world, object_id))
}

/// Java `PlayerInventory.validateCapacity(long slots)` — is there room for
/// `slots` more slots? See [`validate_capacity_of`].
pub(crate) fn validate_capacity(world: &World, object_id: i32, slots: i64) -> bool {
    validate_capacity_of(world, object_id, slots, false)
}

/// Java `PlayerInventory.validateCapacity(slots, questItem)`: a quest item is
/// measured against the quest bag's limit, anything else against the ordinary
/// one. With `AutoLootSlotLimit` off, an add that needs no slot is measured
/// against the quest bag too (Java's `(slots == 0 && !AUTO_LOOT_SLOT_LIMIT) ||
/// questItem`), so a stack already held fits a full or over-full bag.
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
        let used = inventory.quest_size(&world.data.item_data) as i64;
        return used + slots <= i64::from(world.cfg.character.inventory_max_quest_items);
    }
    let used = inventory.non_quest_size(&world.data.item_data) as i64;
    used + slots <= i64::from(inventory_limit(world, object_id))
}

/// The slot cost of adding `count` of `item_id`, as Java counts it when
/// validating a bulk purchase: a non-stackable item needs one slot per unit, a
/// stackable one needs a slot only if the player holds none yet.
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

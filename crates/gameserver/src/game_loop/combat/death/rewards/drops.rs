//! NPC drop rolls: the drop context and rates, grouped and ungrouped drop
//! lists, champion and event drops, premium rates, auto-loot and spoil.

use crate::game_loop::world::World;
use data::item_data::ADENA_ID;
use data::model::Player;
use data::model::formulas;
use data::npc_data::DropHolder;
use data::npc_data::NpcTemplate;

/// `NpcTemplate.calculateDrops(DROP)` — grouped + ungrouped lists with the
/// level-gap gates, per-item rate multipliers, and the max-occurrence cap.
/// The temporary "replace highest-chance random drop" reshuffling Java does
/// when the cap is hit mid-list is simplified to a hard stop at the cap.
#[cfg(test)]
pub(crate) fn roll_spoil_drops_for_test(
    world: &mut World,
    t: &NpcTemplate,
    killer_oid: i32,
) -> Vec<(i32, i64)> {
    roll_spoil_drops(world, t, killer_oid)
}

#[cfg(test)]
pub(crate) fn roll_drops_for_test(
    world: &mut World,
    t: &NpcTemplate,
    killer_oid: i32,
) -> Vec<(i32, i64)> {
    roll_drops(world, t, killer_oid, false)
}

#[cfg(test)]
pub(crate) fn roll_champion_drops_for_test(
    world: &mut World,
    t: &NpcTemplate,
    killer_oid: i32,
) -> Vec<(i32, i64)> {
    roll_drops(world, t, killer_oid, true)
}

/// `Chest.doItemDrop`'s template swap. Returns `Some(other_template)` when
/// this corpse is a chest that was killed *without* being unlocked — every
/// other NPC (and every unlocked chest) drops from its own list.
/// Test hook for [`chest_drop_template`], which is private to this module.
#[cfg(test)]
pub(crate) fn chest_drop_template_for_test(
    world: &World,
    npc_oid: i32,
    t: &NpcTemplate,
) -> Option<NpcTemplate> {
    chest_drop_template(world, npc_oid, t)
}

pub(super) fn chest_drop_template(
    world: &World,
    npc_oid: i32,
    t: &NpcTemplate,
) -> Option<NpcTemplate> {
    if t.type_name != "Chest" {
        return None;
    }
    if world
        .objects
        .get_component::<data::model::npc::Npc>(&npc_oid)
        .is_some_and(|n| n.special_drop)
    {
        return None;
    }
    let id = match t.id {
        18265..=18286 => t.id + 3536,
        18287 | 18288 => 21671,
        18289 | 18290 => 21694,
        18291 | 18292 => 21717,
        18293 | 18294 => 21740,
        18295 | 18296 => 21763,
        18297 | 18298 => 21786,
        _ => return None,
    };
    world.data.npc_data.get(id).cloned()
}

/// Everything `calculateGroupDrops`/`calculateUngroupedDrops` read off the
/// world once, so the two loops below can take `&mut World` for their rolls
/// without re-borrowing config out of it per item.
struct DropCtx {
    /// The killing player, whose `tryLuck` a LUCKY line asks.
    killer_oid: i32,
    /// `killer.asPlayer() != null`: false for a fake player (`FakePlayerCanDropItems`),
    /// which rolls no LUCKY line, no premium rate and no bonus-drop stat.
    killer_is_player: bool,
    killer_level: i32,
    victim_level: i32,
    adena_gap_chance: f64,
    item_gap_chance: f64,
    /// `victim.isRaid() ? DROP_MAX_OCCURRENCES_RAIDBOSS : DROP_MAX_OCCURRENCES_NORMAL`
    /// — **per list**: Java gives the grouped and ungrouped passes a counter
    /// each, so a template carrying both can pay out two random drops.
    occurrences: i32,
    is_raid: bool,
    champion: bool,
    premium: bool,
    chance_mult: f64,
    amount_mult: f64,
    herb_chance_mult: f64,
    herb_amount_mult: f64,
    raid_chance_mult: f64,
    raid_amount_mult: f64,
    by_id_chance: rustc_hash::FxHashMap<i32, f64>,
    by_id_amount: rustc_hash::FxHashMap<i32, f64>,
    champion_cfg: data::config::ChampionConfig,
    /// The killer's `BONUS_DROP_RATE`, `BONUS_DROP_AMOUNT`, `BONUS_DROP_ADENA`
    /// and `BONUS_SPOIL_RATE` multipliers.
    bonus_rate: f64,
    bonus_amount: f64,
    bonus_adena: f64,
    bonus_spoil: f64,
}

impl DropCtx {
    fn gap_chance(&self, item_id: i32) -> f64 {
        if item_id == ADENA_ID {
            self.adena_gap_chance
        } else {
            self.item_gap_chance
        }
    }
}

/// `calculateGroupDrop`/`calculateUngroupedDrop`'s chance chain, in Java's
/// order: the per-item override first (with its champion-adena rider), then
/// herb, then raid, then the flat death rate times the champion rider.
///
/// **The champion multiplier lives in two different arms.**
/// `CHAMPION_ADENAS_REWARDS_CHANCE` only fires inside the per-item
/// `RATE_DROP_CHANCE_BY_ID` branch (so a server with no per-id adena rate never
/// sees it), while `CHAMPION_REWARDS_CHANCE` rides the flat death-drop rate in
/// the `else`. Collapsing them to one multiplier would silently change the
/// payout on this dist, where adena *does* carry a per-id rate.
fn death_rate_chance(world: &World, ctx: &DropCtx, item_id: i32) -> f64 {
    let mut rate = match ctx.by_id_chance.get(&item_id) {
        Some(&by_id) => {
            let rate = if ctx.champion && item_id == ADENA_ID {
                by_id * ctx.champion_cfg.adenas_rewards_chance
            } else {
                by_id
            };
            // `if ((itemId == ADENA_ID) && (rateChance > 100)) rateChance = 100;`
            if item_id == ADENA_ID {
                rate.min(100.0)
            } else {
                rate
            }
        }
        None if is_herb(world, item_id) => ctx.herb_chance_mult,
        None if ctx.is_raid => ctx.raid_chance_mult,
        None => {
            ctx.chance_mult
                * if ctx.champion {
                    ctx.champion_cfg.rewards_chance
                } else {
                    1.0
                }
        }
    };
    if ctx.premium {
        rate *= premium_drop_mult(world, item_id, ctx.is_raid, PremiumDropRate::Chance);
    }
    // "bonus drop rate effect".
    rate * ctx.bonus_rate
}

/// The amount half of the same chain.
fn death_rate_amount(world: &World, ctx: &DropCtx, item_id: i32) -> f64 {
    let mut rate = match ctx.by_id_amount.get(&item_id) {
        Some(&by_id) => {
            if ctx.champion && item_id == ADENA_ID {
                by_id * ctx.champion_cfg.adenas_rewards_amount
            } else {
                by_id
            }
        }
        None if is_herb(world, item_id) => ctx.herb_amount_mult,
        None if ctx.is_raid => ctx.raid_amount_mult,
        None => {
            ctx.amount_mult
                * if ctx.champion {
                    ctx.champion_cfg.rewards_amount
                } else {
                    1.0
                }
        }
    };
    if ctx.premium {
        rate *= premium_drop_mult(world, item_id, ctx.is_raid, PremiumDropRate::Amount);
    }
    // "bonus drop amount effect", and the adena one on adena.
    rate *= ctx.bonus_amount;
    if item_id == ADENA_ID {
        rate *= ctx.bonus_adena;
    }
    rate
}

pub(super) fn is_herb(world: &World, item_id: i32) -> bool {
    world
        .data
        .item_data
        .get(item_id)
        .is_some_and(|i| i.ex_immediate_effect)
}

/// The occurrence budget's bookkeeping, which is the part of Java's drop
/// algorithm that reads like a bug and is load-bearing anyway.
///
/// `DropMaxOccurrences*` is 1 on this dist, so at most one *random* line pays
/// out per list. Java does not simply stop at the cap: when the budget is spent
/// and another random line comes up, it **takes the earliest random drop back
/// out** of the results (`randomDrops.remove(0)`, and the same holder out of
/// `calculatedDrops`), parks it in `cachedItem` and gives the counter one more
/// unit — so the *last* eligible line wins, not the first. If nothing replaces
/// the parked drop, it is added back at the end.
///
/// The port used to `continue` at the cap instead, which kept the first line
/// and dropped the rest.
#[derive(Default)]
struct OccurrenceBudget {
    counter: i32,
    calculated: Vec<(i32, i64)>,
    random: Vec<(i32, i64)>,
    cached: Option<(i32, i64)>,
}

impl OccurrenceBudget {
    fn new(counter: i32) -> Self {
        Self {
            counter,
            ..Default::default()
        }
    }

    /// Java's `if ((dropOccurrenceCounter == 0) && (chance < 100) && …)` block.
    /// `evict` is Java's `rateChance == 1` guard on the grouped path; the
    /// ungrouped path evicts unconditionally.
    fn make_room(&mut self, chance: f64, evict: bool) {
        if self.counter != 0
            || chance >= 100.0
            || self.random.is_empty()
            || self.calculated.is_empty()
        {
            return;
        }
        if evict {
            let cached = self.random.remove(0);
            if let Some(pos) = self.calculated.iter().position(|&item| item == cached) {
                self.calculated.remove(pos);
            }
            self.cached = Some(cached);
        }
        self.counter = 1;
    }

    /// The post-drop bookkeeping: a line whose chance is under 100 % spends a
    /// unit of the budget and becomes evictable. On the by-id arm Java tests
    /// `chance * RATE_DROP_CHANCE_BY_ID`. For an ungrouped line `chance` is
    /// the raw line chance, so that applies the per-item rate once. For a
    /// grouped line Java passes `groupItemChance`, which already carries the
    /// rate, and so applies it twice. J, fixed: the grouped path passes
    /// `rated = true` and is tested as computed.
    fn record(
        &mut self,
        ctx: &DropCtx,
        item_id: i32,
        (chance, rated): (f64, bool),
        item: (i32, i64),
        evictable: bool,
    ) {
        let under_100 = match ctx.by_id_chance.get(&item_id) {
            Some(&by_id) if !rated => chance * by_id < 100.0,
            _ => chance < 100.0,
        };
        if under_100 {
            self.counter -= 1;
            if evictable {
                self.random.push(item);
            }
        }
        self.calculated.push(item);
    }

    /// `if ((dropOccurrenceCounter > 0) && (cachedItem != null)) calculatedDrops.add(cachedItem);`
    fn finish(mut self) -> Vec<(i32, i64)> {
        if self.counter > 0
            && let Some(cached) = self.cached
        {
            self.calculated.push(cached);
        }
        self.calculated
    }
}

/// `calculateGroupDrops`. Each `<group>` is a roulette, not a set of
/// independent lines: at x1 rates the group's own chances **accumulate**
/// (`totalChance += dropItem.getChance()`) so each successive line is tested
/// against the running total, and the group `break`s after its first payout.
/// All 17 templates with groups on this dist are the Spiked Stakato Nest mobs
/// (22105–22121), 46 groups between them.
///
/// J, fixed: Java draws a fresh number for every line against the running
/// total, so a later line's real odds are far above its own share (the third
/// of three 10 % lines pays at 30 % of what the first two left). The
/// cumulative test only means a roulette with **one** draw per group: here
/// the x1 chance roll is drawn once, at the group's first line that reaches
/// it, and reused down the group. Custom rates (`rateChance != 1`) reset the
/// total per line and keep one draw per line, as Java's comment intends.
fn calculate_group_drops(world: &mut World, t: &NpcTemplate, ctx: &DropCtx) -> Vec<(i32, i64)> {
    let mut budget = OccurrenceBudget::new(ctx.occurrences);
    if ctx.occurrences > 0 {
        for group in &t.drop_groups {
            let mut total_chance = 0.0;
            let mut group_roll: Option<f64> = None;
            for drop in &group.items {
                let rate_chance = death_rate_chance(world, ctx, drop.item_id);
                // "only use total chance on x1, custom rates break this logic
                // because total chance is more than 100%"
                if rate_chance == 1.0 {
                    total_chance += drop.chance;
                } else {
                    total_chance = drop.chance;
                }
                let group_item_chance = total_chance * (group.chance / 100.0) * rate_chance;
                budget.make_room(group_item_chance, rate_chance == 1.0);
                if world.roll_f64() * 100.0 > ctx.gap_chance(drop.item_id) {
                    continue;
                }
                let roll = if rate_chance == 1.0 {
                    *group_roll.get_or_insert_with(|| world.roll_f64() * 100.0)
                } else {
                    world.roll_f64() * 100.0
                };
                if roll >= group_item_chance {
                    continue;
                }
                let rate_amount = death_rate_amount(world, ctx, drop.item_id);
                let item = (drop.item_id, rolled_count(world, drop, rate_amount));
                budget.record(
                    ctx,
                    drop.item_id,
                    (group_item_chance, true),
                    item,
                    rate_chance == 1.0,
                );
                if rate_chance == 1.0 {
                    break;
                }
            }
        }
    }
    let mut out = budget.finish();
    champion_reward_items(world, ctx, &mut out);
    out
}

/// `calculateUngroupedDrops`, for both `<drop>` (death) and `<spoil>`: one
/// independent roll per line, with the same occurrence bookkeeping.
///
/// The `SPOIL` arm of `calculateUngroupedDrop` seeds its rates from the spoil
/// multipliers and reads **no** per-item `RATE_DROP_*_BY_ID` override — but
/// note the occurrence test in the enclosing loop consults that map either way,
/// because Java's lookup there is not drop-type aware.
fn calculate_ungrouped_drops(
    world: &mut World,
    list: &[DropHolder],
    spoil: bool,
    ctx: &DropCtx,
) -> Vec<(i32, i64)> {
    let mut budget = OccurrenceBudget::new(ctx.occurrences);
    let (spoil_chance_mult, spoil_amount_mult) = if spoil {
        let r = &world.cfg.rates;
        let (mut chance, mut amount) = (
            r.spoil_drop_chance_multiplier,
            r.spoil_drop_amount_multiplier,
        );
        if ctx.premium {
            chance *= world.cfg.premium.rate_spoil_chance;
            amount *= world.cfg.premium.rate_spoil_amount;
        }
        // "bonus spoil rate effect".
        (chance * ctx.bonus_spoil, amount)
    } else {
        (1.0, 1.0)
    };
    if ctx.occurrences > 0 {
        for drop in list {
            budget.make_room(drop.chance, true);
            if world.roll_f64() * 100.0 > ctx.gap_chance(drop.item_id) {
                continue;
            }
            // `case LUCKY`: its own chance, then Lady Luck; no rates.
            if drop.lucky {
                if world.roll_f64() * 100.0 >= drop.chance
                    || !(ctx.killer_is_player
                        && crate::game_loop::character::luck::try_luck(world, ctx.killer_oid))
                {
                    continue;
                }
                let item = (drop.item_id, rolled_count(world, drop, 1.0));
                budget.record(ctx, drop.item_id, (drop.chance, false), item, true);
                continue;
            }
            let rate_chance = if spoil {
                spoil_chance_mult
            } else {
                death_rate_chance(world, ctx, drop.item_id)
            };
            if world.roll_f64() * 100.0 >= drop.chance * rate_chance {
                continue;
            }
            let rate_amount = if spoil {
                spoil_amount_mult
            } else {
                death_rate_amount(world, ctx, drop.item_id)
            };
            let item = (drop.item_id, rolled_count(world, drop, rate_amount));
            budget.record(ctx, drop.item_id, (drop.chance, false), item, true);
        }
    }
    let mut out = budget.finish();
    if !spoil {
        champion_reward_items(world, ctx, &mut out);
    }
    out
}

/// `calculateDrops`' champion tail, which lives at the end of **each** of the
/// two functions above — so a template carrying both a group list and an
/// ungrouped one runs it twice, and the level-suppression roll with it.
///
/// The guard is Java's verbatim `if (!calculatedDrops.containsAll(ITEMS))
/// calculatedDrops.addAll(ITEMS)` — an **all-or-nothing** test on the whole
/// configured list, not a per-item one, and `ItemHolder` compares id *and*
/// count. So a champion that happened to roll `(6393, 1)` from its own drop
/// list adds nothing, while one that rolled only *some* of a multi-item reward
/// list gets the entire list appended, duplicating the one it already had.
/// Faithful to the quirk rather than to the intent.
///
/// The suppression roll only happens when the levels actually differ: Java's
/// two `if`s are `victim < killer` and `victim > killer`, so an equal-level
/// champion consumes no roll at all.
fn champion_reward_items(world: &mut World, ctx: &DropCtx, out: &mut Vec<(i32, i64)>) {
    if !ctx.champion {
        return;
    }
    if ctx.victim_level != ctx.killer_level {
        let roll = world.roll(100);
        if ctx
            .champion_cfg
            .suppresses_reward_items(ctx.victim_level, ctx.killer_level, roll)
        {
            return;
        }
    }
    let contains_all = ctx
        .champion_cfg
        .reward_items
        .iter()
        .all(|reward| out.contains(reward));
    if !contains_all {
        out.extend_from_slice(&ctx.champion_cfg.reward_items);
    }
}

/// `NpcTemplate.calculateDrops(DropType.DROP)` — the grouped pass, then the
/// ungrouped one, each with its own occurrence budget, exactly as Java
/// concatenates `groupDrops` and `ungroupedDrops`.
pub(super) fn roll_drops(
    world: &mut World,
    t: &NpcTemplate,
    killer_oid: i32,
    champion: bool,
) -> Vec<(i32, i64)> {
    let Some(ctx) = drop_ctx(world, t, killer_oid, champion) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    if !t.drop_groups.is_empty() {
        out.extend(calculate_group_drops(world, t, &ctx));
    }
    if !t.drop_list_death.is_empty() {
        let list = t.drop_list_death.clone();
        out.extend(calculate_ungrouped_drops(world, &list, false, &ctx));
    }
    out
}

/// `EventDropManager.doEventDrop`: what the events add to a monster not too
/// far below the player's level, each entry on a roll of its own.
pub(super) fn event_drops(world: &mut World, t: &NpcTemplate, killer: i32) -> Vec<(i32, i64)> {
    let gap = world.cfg.rates.event_item_max_level_difference;
    // `attackable.isFakePlayer()`: a fake player drops no event items.
    if t.fake_player.is_some()
        || world
            .objects
            .get_component::<Player>(&killer)
            .is_none_or(|p| p.level - t.level > gap)
    {
        return Vec::new();
    }
    let now = world.now_millis();
    let mut out = Vec::new();
    for drop in crate::game_loop::events::long_time_event::live_drops(world, now) {
        if (drop.monster_ids.is_empty() || drop.monster_ids.contains(&t.id))
            && (drop.min_level..=drop.max_level).contains(&t.level)
            && world.roll_f64() * 100.0 < drop.chance
        {
            let count = drop.min + i64::from(world.roll((drop.max - drop.min + 1) as i32));
            out.push((drop.item_id, count));
        }
    }
    out
}

fn drop_ctx(
    world: &mut World,
    t: &NpcTemplate,
    killer_oid: i32,
    champion: bool,
) -> Option<DropCtx> {
    // `killer.getLevel()`: a player, or the fake player whose kill drops loot
    // (`Attackable.doItemDrop`'s `FakePlayerCanDropItems` arm).
    let player_level = world
        .objects
        .get_component::<Player>(&killer_oid)
        .map(|p| p.level);
    let killer_is_player = player_level.is_some();
    let killer_level = match player_level {
        Some(level) => level,
        None if crate::game_loop::npc::fake_player::is_fake(world, killer_oid) => {
            crate::game_loop::npc::npc_template(world, killer_oid)?.level
        }
        None => return None,
    };
    let level_diff = (t.level - killer_level) as f64;
    let r = &world.cfg.rates;
    let adena_gap_chance = formulas::progression::map_range(
        level_diff,
        -(r.drop_adena_max_level_difference as f64),
        -(r.drop_adena_min_level_difference as f64),
        r.drop_adena_min_level_gap_chance,
        100.0,
    );
    let item_gap_chance = formulas::progression::map_range(
        level_diff,
        -(r.drop_item_max_level_difference as f64),
        -(r.drop_item_min_level_difference as f64),
        r.drop_item_min_level_gap_chance,
        100.0,
    );
    let is_raid = t.is_raid();
    // `player.getStat().getMul(...)`, asked of a player only.
    let bonus = |stat| {
        if killer_is_player {
            crate::game_loop::helpers::stat_mul(world, killer_oid, stat)
        } else {
            1.0
        }
    };
    let ctx = DropCtx {
        killer_oid,
        killer_is_player,
        killer_level,
        victim_level: t.level,
        adena_gap_chance,
        item_gap_chance,
        occurrences: if is_raid {
            r.drop_max_occurrences_raidboss
        } else {
            r.drop_max_occurrences_normal
        },
        is_raid,
        champion,
        premium: world.cfg.premium.enabled
            && killer_is_player
            && crate::game_loop::admin::premium::has_premium_status(world, killer_oid),
        chance_mult: r.death_drop_chance_multiplier,
        amount_mult: r.death_drop_amount_multiplier,
        herb_chance_mult: r.herb_drop_chance_multiplier,
        herb_amount_mult: r.herb_drop_amount_multiplier,
        raid_chance_mult: r.raid_drop_chance_multiplier,
        raid_amount_mult: r.raid_drop_amount_multiplier,
        by_id_chance: r.drop_chance_by_id.clone(),
        by_id_amount: r.drop_amount_by_id.clone(),
        champion_cfg: world.cfg.champion.clone(),
        bonus_rate: bonus(data::model::stats::Stat::BonusDropRate),
        bonus_amount: bonus(data::model::stats::Stat::BonusDropAmount),
        bonus_adena: bonus(data::model::stats::Stat::BonusDropAdena),
        bonus_spoil: bonus(data::model::stats::Stat::BonusSpoilRate),
    };
    Some(ctx)
}

/// The amount half of `calculateGroupDrop`/`calculateUngroupedDrop`: a uniform
/// pick across the line's `[min, max]` (a one-sided line skips the roll), scaled
/// by whichever amount rate the caller assembled. Rounded, then floored at 1, so
/// a rate small enough to round the count away still drops a single item.
fn rolled_count(world: &mut World, drop: &DropHolder, rate_amount: f64) -> i64 {
    let base = if drop.max > drop.min {
        drop.min + world.roll((drop.max - drop.min + 1) as i32) as i64
    } else {
        drop.min
    };
    ((base as f64) * rate_amount).round().max(1.0) as i64
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum PremiumDropRate {
    Chance,
    Amount,
}

/// The premium half of `calculateGroupDrop`/`calculateUngroupedDrop`'s rate
/// chain, for a killer already known to hold premium status.
///
/// **The per-item map replaces the flat rate, it does not stack with it** —
/// Java's chain is `if (byId != null) … else if (herb) {} else if (raid) {}
/// else flat`. That matters on this dist: the flat amount rate is ×2 but the
/// listed jewels (6656-6662, 8191, 10170, 10314) are pinned to ×1, so premium
/// buys nothing on them.
///
/// **The herb and raid arms are empty in Java** — a premium killer gets no
/// bonus at all on a herb or a raid drop unless the item is in the map. The
/// two `Premium herb chance? :)` musings upstream are Java's own,
/// and returning 1.0 here is what the shipped code does.
pub(crate) fn premium_drop_mult(
    world: &World,
    item_id: i32,
    is_raid: bool,
    which: PremiumDropRate,
) -> f64 {
    let cfg = &world.cfg.premium;
    let by_id = match which {
        PremiumDropRate::Chance => &cfg.rate_drop_chance_by_id,
        PremiumDropRate::Amount => &cfg.rate_drop_amount_by_id,
    };
    if let Some(mult) = by_id.get(&item_id) {
        return *mult;
    }
    let is_herb = world
        .data
        .item_data
        .get(item_id)
        .is_some_and(|i| i.ex_immediate_effect);
    if is_herb || is_raid {
        return 1.0;
    }
    match which {
        PremiumDropRate::Chance => cfg.rate_drop_chance,
        PremiumDropRate::Amount => cfg.rate_drop_amount,
    }
}

/// Test hook for [`auto_loots`] — the drop path needs a full kill to reach it,
/// which is a lot of fixture for a rule about one predicate.
#[cfg(test)]
pub(crate) fn auto_loots_for_test(world: &World, item_id: i32, is_raid: bool) -> bool {
    auto_loots(world, item_id, is_raid)
}

/// `Attackable.doItemDrop`'s auto-loot test, in Java's own order:
///
/// ```text
/// AUTO_LOOT_ITEM_IDS.contains(id) || isFlying()
///   || (!hasExImmediateEffect() && ((!isRaid && AUTO_LOOT) || (isRaid && AUTO_LOOT_RAIDS)))
///   || (hasExImmediateEffect() && AUTO_LOOT_HERBS)
/// ```
///
/// The load-bearing clause is `!hasExImmediateEffect()` on the ordinary arm:
/// **herbs are excluded from plain `AutoLoot`** and can only be auto-looted by
/// `AutoLootHerbs`. The port used to apply `AutoLoot` to everything, so with
/// `AutoLoot = True` and `AutoLootHerbs = False` — this dist — herbs were
/// vacuumed straight into the inventory instead of falling to the ground for
/// the walk-over pickup that is the entire point of a herb.
///
/// `isFlying()` is the dead NPC's own `<status flying>` flag, not the
/// killer's; the caller tests it, since it does not depend on the item.
pub(super) fn auto_loots(world: &World, item_id: i32, is_raid: bool) -> bool {
    let cfg = &world.cfg.character;
    if cfg.auto_loot_item_ids.contains(&item_id) {
        return true;
    }
    let is_herb = world
        .data
        .item_data
        .get(item_id)
        .is_some_and(|t| t.ex_immediate_effect);
    if is_herb {
        return cfg.auto_loot_herbs;
    }
    if is_raid {
        cfg.auto_loot_raids
    } else {
        cfg.auto_loot
    }
}

/// `NpcTemplate.calculateDrops(DropType.SPOIL)` — the `<spoil>` list through
/// the shared ungrouped pass, which is exactly what Java does: same loop, same
/// occurrence budget and level-gap gate, with the `SPOIL` arm of
/// `calculateUngroupedDrop` supplying the rates.
pub(crate) fn roll_spoil_drops(
    world: &mut World,
    t: &NpcTemplate,
    killer_oid: i32,
) -> Vec<(i32, i64)> {
    if t.drop_list_spoil.is_empty() {
        return Vec::new();
    }
    let Some(ctx) = drop_ctx(world, t, killer_oid, false) else {
        return Vec::new();
    };
    let list = t.drop_list_spoil.clone();
    calculate_ungrouped_drops(world, &list, true, &ctx)
}

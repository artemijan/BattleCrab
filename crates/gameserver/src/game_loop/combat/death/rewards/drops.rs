use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::item_data::ADENA_ID;
use data::model::Player;
use data::model::formulas;
use data::npc_data::DropHolder;
use data::npc_data::NpcTemplate;

pub(crate) fn chest_drop_template(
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

#[expect(
    clippy::struct_excessive_bools,
    reason = "independent facts about one kill: who killed, and what died"
)]
struct DropCtx {
    killer_oid: i32,
    killer_is_player: bool,
    killer_level: i32,
    victim_level: i32,
    adena_gap_chance: f64,
    item_gap_chance: f64,
    /// The cap is per list: grouped and ungrouped passes each have their own
    /// counter.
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

/// The champion multiplier sits in two places: the adena rider inside the
/// per-item rate branch, the general one on the flat rate. Do not merge them.
fn death_rate_chance(world: &World, ctx: &DropCtx, item_id: i32) -> f64 {
    let mut rate = match ctx.by_id_chance.get(&item_id) {
        Some(&by_id) => {
            let rate = if ctx.champion && item_id == ADENA_ID {
                by_id * ctx.champion_cfg.adenas_rewards_chance
            } else {
                by_id
            };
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
    rate * ctx.bonus_rate
}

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
    rate *= ctx.bonus_amount;
    if item_id == ADENA_ID {
        rate *= ctx.bonus_adena;
    }
    rate
}

pub(super) fn is_herb(world: &World, item_id: i32) -> bool {
    world.item_is(item_id, |t| t.ex_immediate_effect)
}

/// When the budget is spent, a new random line evicts the earliest random drop,
/// so the last eligible line wins; the parked drop returns if nothing replaces
/// it.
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

    fn finish(mut self) -> Vec<(i32, i64)> {
        if self.counter > 0
            && let Some(cached) = self.cached
        {
            self.calculated.push(cached);
        }
        self.calculated
    }
}

/// Each group is one roulette at x1 rates: chances accumulate against a single
/// roll and the group stops at its first payout. Custom rates reset the total
/// and roll per line.
fn calculate_group_drops(world: &mut World, t: &NpcTemplate, ctx: &DropCtx) -> Vec<(i32, i64)> {
    let mut budget = OccurrenceBudget::new(ctx.occurrences);
    if ctx.occurrences > 0 {
        for group in &t.drop_groups {
            let mut total_chance = 0.0;
            let mut group_roll: Option<f64> = None;
            for drop in &group.items {
                let rate_chance = death_rate_chance(world, ctx, drop.item_id);
                #[expect(
                    clippy::float_cmp,
                    reason = "Java's `rateChance == 1`: x1 rates multiply to exactly 1"
                )]
                let at_x1 = rate_chance == 1.0;
                if at_x1 {
                    total_chance += drop.chance;
                } else {
                    total_chance = drop.chance;
                }
                let group_item_chance = total_chance * (group.chance / 100.0) * rate_chance;
                budget.make_room(group_item_chance, at_x1);
                if world.roll_f64() * 100.0 > ctx.gap_chance(drop.item_id) {
                    continue;
                }
                let roll = if at_x1 {
                    *group_roll.get_or_insert_with(|| world.roll_f64() * 100.0)
                } else {
                    world.roll_f64() * 100.0
                };
                if roll >= group_item_chance {
                    continue;
                }
                let rate_amount = death_rate_amount(world, ctx, drop.item_id);
                let item = (drop.item_id, rolled_count(world, drop, rate_amount));
                budget.record(ctx, drop.item_id, (group_item_chance, true), item, at_x1);
                if at_x1 {
                    break;
                }
            }
        }
    }
    let mut out = budget.finish();
    champion_reward_items(world, ctx, &mut out);
    out
}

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

/// Runs at the end of both drop passes. The reward list is added all or
/// nothing: nothing if the whole list is already there, otherwise all of it.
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

pub(crate) fn roll_drops(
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

pub(super) fn event_drops(world: &mut World, t: &NpcTemplate, killer: i32) -> Vec<(i32, i64)> {
    let gap = world.cfg.rates.event_item_max_level_difference;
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
            let count = drop.min + i64::from(world.roll((drop.max - drop.min + 1).to_i32()));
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
    let level_diff = f64::from(t.level - killer_level);
    let r = &world.cfg.rates;
    let adena_gap_chance = formulas::progression::map_range(
        level_diff,
        -f64::from(r.drop_adena_max_level_difference),
        -f64::from(r.drop_adena_min_level_difference),
        r.drop_adena_min_level_gap_chance,
        100.0,
    );
    let item_gap_chance = formulas::progression::map_range(
        level_diff,
        -f64::from(r.drop_item_max_level_difference),
        -f64::from(r.drop_item_min_level_difference),
        r.drop_item_min_level_gap_chance,
        100.0,
    );
    let is_raid = t.is_raid();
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

/// Rounded, then floored at 1, so a small rate still drops one item.
fn rolled_count(world: &mut World, drop: &DropHolder, rate_amount: f64) -> i64 {
    let base = if drop.max > drop.min {
        drop.min + i64::from(world.roll((drop.max - drop.min + 1).to_i32()))
    } else {
        drop.min
    };
    (base.to_f64() * rate_amount).round().max(1.0).to_i64()
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum PremiumDropRate {
    Chance,
    Amount,
}

/// The per-item rate replaces the flat rate; herbs and raids get no premium
/// bonus unless listed.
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

#[cfg(test)]
pub(crate) fn auto_loots_for_test(world: &World, item_id: i32, is_raid: bool) -> bool {
    auto_loots(world, item_id, is_raid)
}

/// Herbs are excluded from plain `AutoLoot`; only `AutoLootHerbs` picks them
/// up.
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

//! Resurrection by payment (Java `PlayerConfig.RESURRECT_BY_PAYMENT_*`): the
//! death window's "resurrect here" button, `Die`'s payment block and
//! `RequestRestartPoint` type 9. The first `MaxFreeResurrectionsByDay`
//! resurrections of a day are free; the rest cost L2 coins or adena by
//! level and by how many came before, and give back a share of the lost exp.
//! The daily reset clears the count.
//!
//! Ported as written, quirks included:
//! - The price bracket is the first level the character is still below, or
//!   the last: a level-65 character pays the level-75 prices.
//! - A count with no price row (none for the day's first paid one when the
//!   free ones are fewer than the list starts at) throws in Java; the
//!   request does nothing.
//! - Both kinds revive on the spot and teleport to town, then
//!   `RequestRestartPoint`'s tail marks a pending revive and teleports there
//!   again. The paid one falls through into type 25 first, so in a timed
//!   hunting zone the second teleport goes to the zone's exit.

use crate::config::resurrect_by_payment::{ResurrectPrice, ResurrectPrices};
use crate::game_loop::character::inventory;
use crate::game_loop::helpers::{
    level_of, player_var_int, send_sm_bare_to_client, set_player_var_int, stat_value,
    unset_player_var,
};
use crate::model::inventory::Inventory;
use crate::model::stats::Stat;
use crate::network::server_packets::{DiePayment, sm_ids};
use crate::world::World;

/// `PlayerVariables.RESURRECT_BY_PAYMENT_COUNT`: the day's resurrections.
pub(crate) const RESURRECT_BY_PAYMENT_COUNT: &str = "RESURRECT_BY_PAYMENT_COUNT";

/// The level loop: skip each level the character has reached, unless it is
/// the last. `None` for an empty list, where the loop never runs.
fn bracket(
    prices: &ResurrectPrices,
    level: i32,
) -> Option<&std::collections::BTreeMap<i32, ResurrectPrice>> {
    let last = prices.len().checked_sub(1)?;
    prices
        .iter()
        .enumerate()
        .find(|&(i, (&l, _))| level < l || i == last)
        .map(|(_, (_, m))| m)
}

/// The bracket's row for the next resurrection: the count after `original`,
/// held to the highest listed. `Err` for a bracket with no rows, which
/// Java's `max().get()` throws on.
fn price(
    bracket: &std::collections::BTreeMap<i32, ResurrectPrice>,
    original: i32,
) -> Result<Option<ResurrectPrice>, ()> {
    let max = *bracket.keys().max().ok_or(())?;
    let times = if max <= original { max } else { original + 1 };
    Ok(bracket.get(&times).copied())
}

/// `(int) (amount * RESURRECTION_FEE_MODIFIER)`.
fn fee(world: &World, player: i32, p: ResurrectPrice) -> i32 {
    (f64::from(p.amount) * stat_value(world, player, Stat::ResurrectionFeeModifier, 1.0)) as i32
}

/// `Die`'s payment block for a dead player: the free resurrections left,
/// then the adena price and percent, then the L2 coin ones.
pub(crate) fn die_payment(world: &World, player: i32) -> DiePayment {
    let cfg = &world.cfg.resurrect_by_payment;
    if !cfg.enabled {
        return DiePayment::default();
    }
    let original = player_var_int(world, player, RESURRECT_BY_PAYMENT_COUNT, 0);
    if original < cfg.max_free_times {
        return DiePayment {
            values: [cfg.max_free_times - original, 0, 0, 0, 0],
            len: 5,
        };
    }
    let level = level_of(world, player).unwrap_or(1);
    let mut out = DiePayment {
        values: [0; 5],
        len: 1,
    };
    for prices in [&cfg.second_values, &cfg.first_values] {
        let Some(bracket) = bracket(prices, level) else {
            continue;
        };
        let (amount, percent) = match price(bracket, original) {
            // Java writes the pair and returns from the whole block.
            Err(()) => {
                out.values[out.len] = 0;
                out.values[out.len + 1] = -1;
                out.len += 2;
                return out;
            }
            Ok(Some(p)) => (fee(world, player, p), (p.percent + 0.5).floor() as i32),
            Ok(None) => (0, -1),
        };
        out.values[out.len] = amount;
        out.values[out.len + 1] = percent;
        out.len += 2;
    }
    out
}

/// Where `RequestRestartPoint` type 9 goes on from.
pub(crate) enum PaidRestart {
    /// A `break` with no location, or a `return`: nothing more happens.
    Stop,
    /// The free resurrection's `break`: the tail teleports here again.
    Town((i32, i32, i32)),
    /// No `break`: on into type 25 with this location.
    FallThrough(Option<(i32, i32, i32)>),
}

/// `doRevive(percent)` and `teleToLocation(town, true)`.
fn revive_and_teleport(world: &mut World, player: i32, percent: f64, town: (i32, i32, i32)) {
    super::resurrect::do_revive(world, player);
    super::restart::restore_lost_exp(world, player, percent);
    super::restart::teleport_player_scattered(world, player, town.0, town.1, town.2);
}

/// `RequestRestartPoint` type 9 with the payment on. `res_item_id` is the
/// item the client chose to pay with; `town` the town respawn.
pub(crate) fn restart_by_payment(
    world: &mut World,
    client_id: u32,
    player: i32,
    res_item_id: i32,
    town: Option<(i32, i32, i32)>,
) -> PaidRestart {
    let cfg = world.cfg.resurrect_by_payment.clone();
    let original = player_var_int(world, player, RESURRECT_BY_PAYMENT_COUNT, 0);
    if original < cfg.max_free_times {
        set_player_var_int(world, player, RESURRECT_BY_PAYMENT_COUNT, original + 1);
        let Some(town) = town else {
            return PaidRestart::Stop;
        };
        revive_and_teleport(world, player, 100.0, town);
        return PaidRestart::Town(town);
    }
    let (prices, item_id) = if res_item_id == cfg.first_item {
        (&cfg.first_values, cfg.first_item)
    } else if res_item_id == cfg.second_item {
        (&cfg.second_values, cfg.second_item)
    } else {
        return PaidRestart::Stop;
    };
    let Some(item) = world
        .objects
        .get_component::<Inventory>(&player)
        .and_then(|inv| inv.first_of_item(item_id).copied())
    else {
        return PaidRestart::Stop;
    };
    let level = level_of(world, player).unwrap_or(1);
    let Some(bracket) = bracket(prices, level) else {
        return PaidRestart::FallThrough(None);
    };
    let p = match price(bracket, original) {
        Err(()) => {
            send_sm_bare_to_client(world, client_id, sm_ids::NOT_ENOUGH_ITEMS);
            return PaidRestart::Stop;
        }
        Ok(None) => return PaidRestart::Stop,
        Ok(Some(p)) => p,
    };
    let fee = i64::from(fee(world, player, p));
    if item.count < fee {
        return PaidRestart::Stop;
    }
    set_player_var_int(world, player, RESURRECT_BY_PAYMENT_COUNT, original + 1);
    inventory::destroy_item_with_message(world, client_id, player, item.object_id, fee);
    let Some(town) = town else {
        return PaidRestart::Stop;
    };
    revive_and_teleport(world, player, p.percent, town);
    PaidRestart::FallThrough(Some(town))
}

/// `DailyResetManager.resetResurrectionByPayment`.
pub(crate) fn reset(world: &mut World) {
    let _ = world.db.send(crate::db::DbCommand::DeleteCharVarForAll {
        var: RESURRECT_BY_PAYMENT_COUNT.to_string(),
    });
    let online: Vec<i32> = world.in_game_player_oids().collect();
    for oid in online {
        unset_player_var(world, oid, RESURRECT_BY_PAYMENT_COUNT);
    }
    tracing::info!("Daily payment resurrection count for player have been reset.");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn prices(levels: &[i32]) -> ResurrectPrices {
        levels
            .iter()
            .map(|&l| {
                let rows = (3..=5)
                    .map(|t| {
                        (
                            t,
                            ResurrectPrice {
                                amount: l * 10 + t,
                                percent: 90.0,
                            },
                        )
                    })
                    .collect();
                (l, rows)
            })
            .collect()
    }

    #[test]
    fn the_bracket_is_the_next_level_up_or_the_last() {
        let p = prices(&[60, 75, 90]);
        let amount = |level, original| {
            price(bracket(&p, level).unwrap(), original)
                .unwrap()
                .map(|r| r.amount)
        };
        assert_eq!(amount(40, 2), Some(603));
        assert_eq!(amount(60, 2), Some(753), "60 is reached, so 75");
        assert_eq!(amount(75, 3), Some(904));
        assert_eq!(amount(99, 9), Some(905), "held to the highest count");
        assert_eq!(amount(40, 0), None, "count 1 has no row");
        assert!(bracket(&ResurrectPrices::new(), 40).is_none());
    }
}

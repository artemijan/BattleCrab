//! The L-Coin store (shop 3), special craft (shop 4) and clan shop (shop
//! 100): Java `RequestPurchaseLimitShopItemList` and the account purchase
//! counters `DailyResetManager` clears.
//!
//! The counters are account variables: `LCSDailyCount`, `LCSWeeklyCount`,
//! `LCSMonthlyCount` and `LCSCount`, suffixed with the production item id
//! (the store and clan shop) or the product id (craft's list).
//!
//! Java quirks kept:
//! - Craft's list reads its counters by product id, where the store and the
//!   clan shop read theirs by production item id.
//! - Craft's countdown puts the daily reset at midnight and the monthly one
//!   on the 1st at midnight, though both are cleared at 06:30. Weeks start
//!   on Sunday, and all of it is UTC here.

use commons::network::PacketReader;

use crate::data::item_data::ADENA_ID;
use crate::data::limit_shop_data::LimitShopProduct;
use crate::game_loop::character::inventory;
use crate::game_loop::helpers;
use crate::game_loop::time::MILLIS_PER_DAY;
use crate::model::components::commerce::{EnchantRequest, PrimeShopRequest};
use crate::network::server_packets as sp;
use crate::network::server_packets::sm_ids;
use crate::world::World;

pub(crate) const LCOIN_SHOP_PRODUCT_COUNT: &str = "LCSCount";
pub(crate) const LCOIN_SHOP_PRODUCT_DAILY_COUNT: &str = "LCSDailyCount";
pub(crate) const LCOIN_SHOP_PRODUCT_WEEKLY_COUNT: &str = "LCSWeeklyCount";
pub(crate) const LCOIN_SHOP_PRODUCT_MONTHLY_COUNT: &str = "LCSMonthlyCount";

pub(crate) const SHOP_LCOIN: i32 = 3;
pub(crate) const SHOP_CRAFT: i32 = 4;
pub(crate) const SHOP_CLAN: i32 = 100;

const MAX_PAGE_SIZE: usize = 350;

/// `SpecialItemType.PC_CAFE_POINTS`.
const PC_CAFE_POINTS: i32 = -100;
/// `SpecialItemType.HONOR_COINS`.
const HONOR_COINS: i32 = -700;

/// The purchases `product`'s account has left under its first limit, its
/// counter keyed by `key_id`; 1 for a product with none.
pub(crate) fn remaining(world: &World, oid: i32, product: &LimitShopProduct, key_id: i32) -> i32 {
    let left = |prefix: &str, limit: i32| {
        let bought = helpers::account_var_int(world, oid, &format!("{prefix}{key_id}"), 0);
        if bought >= limit { 0 } else { limit - bought }
    };
    if product.account_daily_limit > 0 {
        left(LCOIN_SHOP_PRODUCT_DAILY_COUNT, product.account_daily_limit)
    } else if product.account_weekly_limit > 0 {
        left(
            LCOIN_SHOP_PRODUCT_WEEKLY_COUNT,
            product.account_weekly_limit,
        )
    } else if product.account_monthly_limit > 0 {
        left(
            LCOIN_SHOP_PRODUCT_MONTHLY_COUNT,
            product.account_monthly_limit,
        )
    } else if product.account_buy_limit > 0 {
        left(LCOIN_SHOP_PRODUCT_COUNT, product.account_buy_limit)
    } else {
        1
    }
}

/// The products of `shop_type`, `None` for an unknown shop.
pub(crate) fn products(world: &World, shop_type: i32) -> Option<&[LimitShopProduct]> {
    let data = &world.data.limit_shop;
    match shop_type {
        SHOP_LCOIN => Some(&data.shop),
        SHOP_CRAFT => Some(&data.craft),
        SHOP_CLAN => Some(&data.clan),
        _ => None,
    }
}

/// `RequestPurchaseLimitShopItemList`: every page of the shop, 350 a page.
pub(crate) fn handle_list(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(shop_type) = PacketReader::new(body).read_u8() else {
        return;
    };
    let shop_type = i32::from(shop_type);
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    let Some(products) = products(world, shop_type) else {
        return;
    };
    let total_pages = products.len().div_ceil(MAX_PAGE_SIZE) as i32;
    let now = commons::util::now_millis();
    let packets: Vec<Vec<u8>> = products
        .chunks(MAX_PAGE_SIZE)
        .enumerate()
        .map(|(page, list)| {
            let page = page as i32 + 1;
            if shop_type == SHOP_CRAFT {
                let rows: Vec<sp::LimitCraftRow> = list
                    .iter()
                    .map(|product| sp::LimitCraftRow {
                        product,
                        remaining: remaining(world, oid, product, product.id),
                        remain_sec: remaining_seconds(product, now),
                        start_time: start_time(product, now),
                    })
                    .collect();
                sp::ex_purchase_limit_craft_item_list(page, total_pages, &rows)
            } else {
                let rows: Vec<(&LimitShopProduct, i32)> = list
                    .iter()
                    .map(|product| {
                        (
                            product,
                            remaining(world, oid, product, product.productions[0].id),
                        )
                    })
                    .collect();
                sp::ex_purchase_limit_shop_item_list_new(shop_type, page, total_pages, &rows)
            }
        })
        .collect();
    for packet in packets {
        helpers::send_to_client(world, client_id, packet);
    }
}

/// `player.hasItemRequest() || player.hasRequest(PrimeShopRequest.class)`:
/// an enchant window is open, or a purchase is under way.
pub(crate) fn has_shop_request(world: &World, oid: i32) -> bool {
    world.objects.has_component::<EnchantRequest>(&oid)
        || world
            .objects
            .get_component::<PrimeShopRequest>(&oid)
            .is_some_and(|r| world.tick < r.until_tick)
}

/// `getInventoryItemCount(id, enchant, true)`: a stack's count, or the
/// number of instances; `enchant < 0` matches any level.
pub(crate) fn inventory_item_count(world: &World, oid: i32, item_id: i32, enchant: i32) -> i64 {
    let Some(inv) = world
        .objects
        .get_component::<crate::model::inventory::Inventory>(&oid)
    else {
        return 0;
    };
    let stackable = world
        .data
        .item_data
        .get(item_id)
        .is_some_and(|t| t.is_stackable);
    let mut count = 0;
    for item in inv.items() {
        if item.item_id == item_id && (enchant < 0 || item.enchant_level == enchant) {
            if stackable {
                return item.count;
            }
            count += 1;
        }
    }
    count
}

/// `RequestPurchaseLimitShopItemBuy`: shop 3 or 100 (craft has its own
/// request); `amount` of a product, checked against its account limit and
/// its ingredients, paid, then given.
///
/// Java quirks kept:
/// - The result's remaining count is the largest of the buy, daily and
///   monthly limits, the weekly one left out.
/// - An enchanted ingredient is taken by instances, its count once, however
///   many are bought.
/// - The store and clan shop never load a second production, so the
///   per-unit roll over five productions is never reached; the one production
///   comes at its chance (always 100) for the whole amount.
/// - VIP points are not added: the VIP system is not ported (it ships off).
pub(crate) fn handle_buy(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = PacketReader::new(body);
    let (Some(shop), Some(product_id), Some(amount)) = (r.read_u8(), r.read_i32(), r.read_i32())
    else {
        return;
    };
    let shop = i32::from(shop);
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    let product = match shop {
        SHOP_LCOIN => world.data.limit_shop.shop_product(product_id),
        SHOP_CLAN => world.data.limit_shop.clan_product(product_id),
        _ => None,
    };
    let Some(product) = product.cloned() else {
        return;
    };
    let fail = |world: &World, remaining: i32| {
        helpers::send_to_client(
            world,
            client_id,
            sp::ex_purchase_limit_shop_item_result(false, shop, product_id, remaining, &[]),
        );
    };
    if !(1..=10_000).contains(&amount)
        || !crate::game_loop::stats::weight::is_inventory_under_80(world, oid)
    {
        helpers::send_to_client(
            world,
            client_id,
            sp::ex_br_buy_product(sp::BR_REPLY_INVENTORY_OVERFLOW),
        );
        fail(world, 0);
        return;
    }
    let level = helpers::level_of(world, oid).unwrap_or(0);
    if level < product.min_level || level > product.max_level {
        helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::YOUR_LEVEL_CANNOT_PURCHASE_THIS_ITEM,
        );
        fail(world, 0);
        return;
    }
    if has_shop_request(world, oid) {
        helpers::send_to_client(
            world,
            client_id,
            sp::ex_br_buy_product(sp::BR_REPLY_INVALID_USER_STATE),
        );
        fail(world, 0);
        return;
    }
    world.objects.add_components(
        &oid,
        PrimeShopRequest {
            until_tick: u64::MAX,
        },
    );
    let refuse = |world: &mut World, remaining: i32| {
        world.objects.remove_component::<PrimeShopRequest>(&oid);
        fail(world, remaining);
    };

    // The account limit: the first one the product has.
    let production_id = product.productions[0].id;
    let limits = [
        (
            product.account_daily_limit,
            LCOIN_SHOP_PRODUCT_DAILY_COUNT,
            "You have reached your daily limit.",
        ),
        (
            product.account_weekly_limit,
            LCOIN_SHOP_PRODUCT_WEEKLY_COUNT,
            "You have reached your weekly limit.",
        ),
        (
            product.account_monthly_limit,
            LCOIN_SHOP_PRODUCT_MONTHLY_COUNT,
            "You have reached your monthly limit.",
        ),
        (
            product.account_buy_limit,
            LCOIN_SHOP_PRODUCT_COUNT,
            "You cannot buy any more of this item.",
        ),
    ];
    if let Some(&(limit, prefix, message)) = limits.iter().find(|(limit, ..)| *limit > 0) {
        if limit.wrapping_mul(amount) < 1 {
            helpers::send_sm_bare_to_client(world, client_id, sm_ids::INCORRECT_ITEM_COUNT_2);
            refuse(world, 0);
            return;
        }
        let bought = helpers::account_var_int(world, oid, &format!("{prefix}{production_id}"), 0);
        if bought + amount > limit {
            helpers::send_message(world, client_id, message);
            refuse(world, 0);
            return;
        }
    }

    // The ingredients, all of them before any is taken.
    let remaining_info = product
        .account_buy_limit
        .max(
            product
                .account_daily_limit
                .max(product.account_monthly_limit),
        )
        .max(0);
    for (i, &id) in product.ingredient_ids.iter().enumerate() {
        if id == 0 {
            continue;
        }
        let needed = product.ingredient_quantities[i] * i64::from(amount);
        let have = match id {
            ADENA_ID => inventory::adena(world, oid),
            HONOR_COINS => crate::game_loop::clans::pledge_donation::honor_coins(world, oid),
            PC_CAFE_POINTS => {
                i64::from(crate::game_loop::character::pc_cafe::points_of(world, oid))
            }
            _ => {
                let enchant = product.ingredient_enchants[i];
                inventory_item_count(world, oid, id, if enchant == 0 { -1 } else { enchant })
            }
        };
        if needed < 1 || have < needed {
            helpers::send_sm_bare_to_client(world, client_id, sm_ids::INCORRECT_ITEM_COUNT_2);
            refuse(world, remaining_info);
            return;
        }
    }
    for (i, &id) in product.ingredient_ids.iter().enumerate() {
        if id == 0 {
            continue;
        }
        let quantity = product.ingredient_quantities[i];
        let total = quantity * i64::from(amount);
        match id {
            ADENA_ID => {
                inventory::destroy_item_by_item_id(world, client_id, oid, ADENA_ID, total, true);
            }
            HONOR_COINS => {
                let coins = crate::game_loop::clans::pledge_donation::honor_coins(world, oid);
                crate::game_loop::clans::pledge_donation::set_honor_coins(
                    world,
                    oid,
                    coins - total,
                );
            }
            PC_CAFE_POINTS => {
                let points = crate::game_loop::character::pc_cafe::points_of(world, oid);
                crate::game_loop::character::pc_cafe::set_points(
                    world,
                    oid,
                    (i64::from(points) - total) as i32,
                );
                let points = crate::game_loop::character::pc_cafe::points_of(world, oid);
                helpers::send_to_client(
                    world,
                    client_id,
                    sp::ex_pccafe_point_info(points, -(total as i32), 1),
                );
            }
            _ if product.ingredient_enchants[i] > 0 => {
                let enchant = product.ingredient_enchants[i];
                let instances: Vec<(i32, i64)> = world
                    .objects
                    .get_component::<crate::model::inventory::Inventory>(&oid)
                    .map(|inv| {
                        inv.items()
                            .iter()
                            .filter(|it| it.item_id == id && it.enchant_level == enchant)
                            .map(|it| (it.object_id, it.count))
                            .collect()
                    })
                    .unwrap_or_default();
                for (item_oid, count) in instances.into_iter().take(quantity.max(0) as usize) {
                    inventory::destroy_item_with_message(world, client_id, oid, item_oid, count);
                }
            }
            _ => {
                inventory::destroy_item_by_item_id(world, client_id, oid, id, total, true);
            }
        }
    }

    // The reward.
    let production = product.productions[0];
    let mut rewards = Vec::new();
    if ((world.roll_f64() * 100.0) as f32) < production.chance {
        let count = production.count * i64::from(amount);
        rewards.push((0, production.id, count as i32));
        inventory::give_item_with_earned_message_enchanted(
            world,
            client_id,
            oid,
            production.id,
            count,
            production.enchant,
        );
    }

    // Every limit the product has counts the purchase.
    for (limit, prefix, _) in limits {
        if limit > 0 {
            let key = format!("{prefix}{production_id}");
            let bought = helpers::account_var_int(world, oid, &key, 0);
            helpers::set_account_var_int(world, oid, &key, bought + amount);
        }
    }

    helpers::send_to_client(
        world,
        client_id,
        sp::ex_purchase_limit_shop_item_result(
            true,
            shop,
            product_id,
            (remaining_info - amount).max(0),
            &rewards,
        ),
    );
    // `ThreadPool.schedule(removeRequest, 1000)`.
    world.objects.add_components(
        &oid,
        PrimeShopRequest {
            until_tick: world.tick + crate::scheduler::ms_to_ticks(1000u64),
        },
    );
}

/// The start of this UTC week's Wednesday 06:30, weeks starting on Sunday
/// (`Calendar.set(DAY_OF_WEEK, WEDNESDAY)`).
fn this_weeks_wednesday(now: i64) -> i64 {
    let day = now.div_euclid(MILLIS_PER_DAY);
    let sunday = day - (day + 4).rem_euclid(7);
    (sunday + 3) * MILLIS_PER_DAY + (6 * 3600 + 30 * 60) * 1000
}

/// The first of `now`'s month, `months` months on, at midnight.
fn first_of_month(now: i64, months: i64) -> i64 {
    let (y, m, _) = commons::util::civil_from_days(now.div_euclid(MILLIS_PER_DAY));
    let index = y * 12 + (m - 1) + months;
    commons::util::days_from_civil(index.div_euclid(12), index.rem_euclid(12) + 1, 1)
        * MILLIS_PER_DAY
}

/// `getRemainingSeconds`: to the counter's next reset.
fn remaining_seconds(product: &LimitShopProduct, now: i64) -> i32 {
    if product.account_buy_limit > 0 {
        return 0;
    }
    let next = if product.account_daily_limit > 0 {
        (now.div_euclid(MILLIS_PER_DAY) + 1) * MILLIS_PER_DAY
    } else if product.account_weekly_limit > 0 {
        let wednesday = this_weeks_wednesday(now);
        if wednesday <= now {
            wednesday + 7 * MILLIS_PER_DAY
        } else {
            wednesday
        }
    } else if product.account_monthly_limit > 0 {
        first_of_month(now, 1)
    } else {
        return 0;
    };
    ((next - now) / 1000) as i32
}

/// `getStartTime`: 1 for a daily counter, else the period's start in
/// seconds.
fn start_time(product: &LimitShopProduct, now: i64) -> i32 {
    if product.account_buy_limit > 0 {
        return 0;
    }
    if product.account_daily_limit > 0 {
        return 1;
    }
    let start = if product.account_weekly_limit > 0 {
        let wednesday = this_weeks_wednesday(now);
        if wednesday > now {
            wednesday - 7 * MILLIS_PER_DAY
        } else {
            wednesday
        }
    } else if product.account_monthly_limit > 0 {
        first_of_month(now, 0)
    } else {
        // `Calendar.getInstance()` untouched.
        now
    };
    (start / 1000) as i32
}

/// `DailyResetManager.resetDaily/Weekly/MonthlyLimitShopData`: drop the
/// counter for every account, then each online account's counters of the
/// three shops' productions.
pub(crate) fn reset(world: &mut World, prefix: &str) {
    let _ = world
        .db
        .send(crate::db::DbCommand::DeleteAccountVarsWithPrefix {
            prefix: prefix.to_string(),
        });
    let data = &world.data.limit_shop;
    let mut keys: Vec<String> = data
        .shop
        .iter()
        .chain(&data.craft)
        .chain(&data.clan)
        .map(|p| format!("{prefix}{}", p.productions[0].id))
        .collect();
    keys.sort();
    keys.dedup();
    let online: Vec<i32> = world.in_game_player_oids().collect();
    for oid in online {
        for key in &keys {
            helpers::unset_account_var(world, oid, key);
        }
    }
    let period = match prefix {
        LCOIN_SHOP_PRODUCT_DAILY_COUNT => "Daily",
        LCOIN_SHOP_PRODUCT_WEEKLY_COUNT => "Weekly",
        _ => "Monthly",
    };
    tracing::info!("{period} LimitShopData have been reset.");
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 2026-11-03, a Tuesday, 12:00 UTC.
    const TUESDAY_NOON: i64 = 1_793_707_200_000;

    #[test]
    fn the_weekly_reset_is_wednesday_0630() {
        let wednesday = this_weeks_wednesday(TUESDAY_NOON);
        assert_eq!(wednesday - TUESDAY_NOON, (18 * 3600 + 30 * 60) * 1000);
        // Past it, the week is the next one's.
        assert_eq!(this_weeks_wednesday(wednesday + 1), wednesday);
    }

    #[test]
    fn the_month_rolls_over_the_year() {
        let december = commons::util::days_from_civil(2026, 12, 15) * MILLIS_PER_DAY;
        assert_eq!(
            first_of_month(december, 1),
            commons::util::days_from_civil(2027, 1, 1) * MILLIS_PER_DAY
        );
        assert_eq!(
            first_of_month(december, 0),
            commons::util::days_from_civil(2026, 12, 1) * MILLIS_PER_DAY
        );
    }
}

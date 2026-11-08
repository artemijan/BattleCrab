//! The prime shop (`clientpackets/primeshop`): `RequestBRGamePoint`
//! (0xD0:0x89), `RequestBRProductList` (0x8A), `RequestBRProductInfo`
//! (0x8B), `RequestBRBuyProduct` (0x8C), `RequestBRRecentProductList`
//! (0x8D) and `RequestBRPresentBuyProduct` (0xB6), over
//! `data::prime_shop_data`. The products' daily counters reset with the
//! daily reset ([`reset_daily`]).
//!
//! The dist's `PrimeShop.xml` is disabled, so the list is empty, info
//! answers nothing, and a purchase is an invalid product.
//!
//! As Java writes them:
//! - A purchase holds the `PrimeShopRequest` the limit shop also checks.
//!   A refusal from the checks frees it a second later. The price and
//!   payment refusals free it at once, and a success a second later.
//! - A gift to a character that exists, of a product that does not, throws
//!   after taking the request, and so does a gift of a VIP gift, after its
//!   message. Either way the request is never freed: every later prime or
//!   limit shop purchase answers "invalid user state".
//! - A gift checks the sender's level, birthdays, weight and room, not the
//!   receiver's, and skips the account limits and the VIP checks. It needs
//!   room for the summed item count; a purchase needs that only when the
//!   count is 1, and room for `count` otherwise.
//! - A purchase checks an account limit as `count + bought`, then counts
//!   the product's item count times `count`.
//! - `getBirthdays` divides seconds by the milliseconds of a year, so it is
//!   0 for every character.
//! - The day check is `DAY_OF_WEEK & daysOfWeek` (Sunday is 1), not a bit
//!   per day. The day is the UTC one, as elsewhere in this port.

use commons::network::PacketReader;

use crate::data::item_data::ADENA_ID;
use crate::data::prime_shop_data::PrimeShopGroup;
use crate::game_loop::character::{inventory, vip};
use crate::game_loop::commerce::limit_shop;
use crate::game_loop::helpers;
use crate::game_loop::stats::weight;
use crate::model::Player;
use crate::model::components::commerce::PrimeShopRequest;
use crate::network::server_packets as sp;
use crate::world::World;

/// `RequestBRBuyProduct.HERO_COINS`.
const HERO_COINS: i32 = 23805;
/// `AccountVariables.PRIME_SHOP_PRODUCT_COUNT`.
pub(crate) const PRIME_SHOP_PRODUCT_COUNT: &str = "PSPCount";
/// `AccountVariables.PRIME_SHOP_PRODUCT_DAILY_COUNT`.
pub(crate) const PRIME_SHOP_PRODUCT_DAILY_COUNT: &str = "PSPDailyCount";

/// `Player.getPrimePoints`: the account's points, mirrored on the player.
pub(crate) fn prime_points(world: &World, oid: i32) -> i32 {
    world
        .objects
        .get_component::<Player>(&oid)
        .map_or(0, |p| p.prime_points)
}

/// `Player.setPrimePoints`: store `max(value, 0)` on the account variable,
/// written through at once (`storeMe`).
pub(crate) fn set_prime_points(world: &mut World, oid: i32, value: i32) {
    let value = value.max(0);
    let Some(account) = world.objects.get_component_mut::<Player>(&oid).map(|p| {
        p.prime_points = value;
        p.account.clone()
    }) else {
        return;
    };
    let _ = world.db.send(crate::db::DbCommand::StoreAccountVar {
        account_name: account,
        var: "PRIME_POINTS".to_string(),
        value: value.to_string(),
    });
}

fn game_point(world: &World, oid: i32) -> Vec<u8> {
    sp::ex_br_game_point(oid, prime_points(world, oid))
}

/// `RequestBRGamePoint`.
pub(crate) fn handle_game_point(world: &mut World, client_id: u32) {
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    helpers::send_to_client(world, client_id, game_point(world, oid));
}

/// `RequestBRProductList`: type 0 is the home page; history and favourites
/// answer nothing.
pub(crate) fn handle_product_list(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = PacketReader::new(body);
    let Some(list_type) = r.read_i32() else {
        return;
    };
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    match list_type {
        0 => {
            let bought = |prefix: &str, g: &PrimeShopGroup| {
                helpers::account_var_int(world, oid, &format!("{prefix}{}", g.br_id), 0)
            };
            let rows: Vec<sp::ProductRow> = world
                .data
                .prime_shop
                .items
                .iter()
                .map(|g| {
                    let stock = if g.account_daily_limit > 0
                        && bought(PRIME_SHOP_PRODUCT_DAILY_COUNT, g) >= g.account_daily_limit
                    {
                        (g.account_daily_limit, g.account_daily_limit)
                    } else if g.account_buy_limit > 0
                        && bought(PRIME_SHOP_PRODUCT_COUNT, g) >= g.account_buy_limit
                    {
                        (g.account_buy_limit, g.account_buy_limit)
                    } else {
                        (g.stock, g.max_stock)
                    };
                    sp::ProductRow { group: g, stock }
                })
                .collect();
            let pkt = sp::ex_br_product_list(inventory::adena(world, oid), 0, &rows);
            helpers::send_to_client(world, client_id, pkt);
        }
        1 | 2 => {}
        other => {
            let name = helpers::player_name_or_empty(world, oid);
            tracing::warn!("Player:{name}[{oid}] send unhandled product list type: {other}");
        }
    }
}

/// `RequestBRProductInfo` → `PrimeShopData.showProductInfo`.
pub(crate) fn handle_product_info(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = PacketReader::new(body);
    let Some(br_id) = r.read_i32() else {
        return;
    };
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    let Some(g) = world.data.prime_shop.get(br_id) else {
        return;
    };
    let pkt = sp::ex_br_product_info(
        g,
        inventory::adena(world, oid),
        prime_points(world, oid),
        limit_shop::inventory_item_count(world, oid, HERO_COINS, -1, true),
    );
    helpers::send_to_client(world, client_id, pkt);
}

/// `RequestBRRecentProductList`: nothing.
pub(crate) fn handle_recent_product_list(world: &mut World, client_id: u32) {
    let _ = world.player_oid(client_id);
}

fn reply(world: &World, client_id: u32, code: i32) {
    helpers::send_to_client(world, client_id, sp::ex_br_buy_product(code));
}

fn take_request(world: &mut World, oid: i32) {
    world.objects.add_components(
        &oid,
        PrimeShopRequest {
            until_tick: u64::MAX,
        },
    );
}

fn free_request(world: &mut World, oid: i32) {
    world.objects.remove_component::<PrimeShopRequest>(&oid);
}

/// `ThreadPool.schedule(() -> removeRequest(PrimeShopRequest), 1000)`.
fn free_request_later(world: &mut World, oid: i32) {
    world.objects.add_components(
        &oid,
        PrimeShopRequest {
            until_tick: world.tick + crate::scheduler::ms_to_ticks(1000u64),
        },
    );
}

/// `Player.getBirthdays`, as written: seconds over a year's milliseconds.
fn birthdays(world: &World, oid: i32) -> i32 {
    let Some(created) = world
        .objects
        .get_component::<Player>(&oid)
        .and_then(|p| created_ms(&p.create_date))
    else {
        return 0;
    };
    let seconds = (world.now_millis() - created) / 1000;
    (seconds / (365 * crate::game_loop::time::MILLIS_PER_DAY)) as i32
}

fn created_ms(date: &str) -> Option<i64> {
    let mut it = date.split('-').map(|p| p.trim().parse::<i64>().ok());
    let (y, m, d) = (it.next()??, it.next()??, it.next()??);
    Some(commons::util::days_from_civil(y, m, d) * crate::game_loop::time::MILLIS_PER_DAY)
}

/// `canReceiveGift`.
fn can_receive_gift(world: &World, client_id: u32, oid: i32, g: &PrimeShopGroup) -> bool {
    if !world.cfg.vip.enabled {
        return false;
    }
    let tier = vip::tier_of(world, oid);
    if tier <= 0 {
        false
    } else if g.vip_tier != tier {
        helpers::send_message(world, client_id, "This item is not for your vip tier!");
        false
    } else {
        helpers::account_var_int::<i64>(world, oid, vip::VIP_ITEM_BOUGHT, 0) <= 0
    }
}

/// `validatePlayer`, the purchase's (`gift` false) or the gift's.
fn validate(
    world: &mut World,
    client_id: u32,
    oid: i32,
    g: Option<&PrimeShopGroup>,
    count: i32,
    gift: bool,
) -> bool {
    let name = helpers::player_name_or_empty(world, oid);
    let Some(g) = g else {
        reply(world, client_id, sp::BR_REPLY_INVALID_PRODUCT);
        crate::game_loop::moderation::punishment::illegal_action(
            world,
            oid,
            &format!("Player:{name}[{oid}] tried to buy invalid brId from Prime"),
        );
        return false;
    };
    if !(1..=99).contains(&count) {
        crate::game_loop::moderation::punishment::illegal_action(
            world,
            oid,
            &format!("Player:{name}[{oid}] tried to buy invalid itemcount [{count}] from Prime"),
        );
        reply(world, client_id, sp::BR_REPLY_INVALID_USER_STATE);
        return false;
    }
    let level = world
        .objects
        .get_component::<Player>(&oid)
        .map_or(0, |p| p.level);
    let birthdays = birthdays(world, oid);
    let now = world.now_millis();
    let seconds = now / 1000;
    let day = crate::game_loop::upkeep::restart::calendar_day_of_week(now);
    let refusal =
        if (g.min_level > 0 && g.min_level > level) || (g.max_level > 0 && g.max_level < level) {
            Some(sp::BR_REPLY_INVALID_USER)
        } else if (g.min_birthday > 0 && g.min_birthday > birthdays)
            || (g.max_birthday > 0 && g.max_birthday < birthdays)
        {
            Some(sp::BR_REPLY_INVALID_USER_STATE)
        } else if day & g.days_of_week == 0 {
            Some(sp::BR_REPLY_NOT_DAY_OF_WEEK)
        } else if g.start_sale > 1 && i64::from(g.start_sale) > seconds {
            Some(sp::BR_REPLY_BEFORE_SALE_DATE)
        } else if g.end_sale > 1 && i64::from(g.end_sale) < seconds {
            Some(sp::BR_REPLY_AFTER_SALE_DATE)
        } else if !gift
            && ((g.account_daily_limit > 0
                && count
                    + helpers::account_var_int(
                        world,
                        oid,
                        &format!("{PRIME_SHOP_PRODUCT_DAILY_COUNT}{}", g.br_id),
                        0,
                    )
                    > g.account_daily_limit)
                || (g.account_buy_limit > 0
                    && count
                        + helpers::account_var_int(
                            world,
                            oid,
                            &format!("{PRIME_SHOP_PRODUCT_COUNT}{}", g.br_id),
                            0,
                        )
                        > g.account_buy_limit))
        {
            Some(sp::BR_REPLY_SOLD_OUT)
        } else {
            None
        };
    if let Some(code) = refusal {
        reply(world, client_id, code);
        return false;
    }
    if !gift
        && (g.vip_tier > vip::tier_of(world, oid)
            || (g.is_vip_gift && !can_receive_gift(world, client_id, oid, g)))
    {
        reply(world, client_id, sp::BR_REPLY_SOLD_OUT);
        return false;
    }
    let weight_needed = i64::from(g.weight().wrapping_mul(count));
    let slots = g.count() * i64::from(count);
    let room = if gift || g.count() == 1 {
        slots
    } else {
        i64::from(count)
    };
    if !weight::validate_weight(world, oid, weight_needed)
        || !weight::validate_capacity(world, oid, room)
    {
        reply(world, client_id, sp::BR_REPLY_INVENTORY_OVERFLOW);
        return false;
    }
    true
}

/// The price and the payment, shared by the purchase and the gift: `false`
/// (the request freed at once) when the price is under 1, the payment
/// type is unknown, or the player cannot pay.
fn pay(world: &mut World, client_id: u32, oid: i32, g: &PrimeShopGroup, count: i32) -> bool {
    let price = g.price.wrapping_mul(count);
    let payment = match g.payment_type {
        0 => Some(0),
        1 => Some(ADENA_ID),
        2 => Some(HERO_COINS),
        _ => None,
    };
    let paid = price >= 1
        && match payment {
            None => false,
            Some(0) => {
                let points = prime_points(world, oid);
                points >= price && {
                    set_prime_points(world, oid, points - price);
                    if world.cfg.vip.prime_affect {
                        vip::update_points(world, oid, i64::from(price));
                    }
                    true
                }
            }
            Some(id) => inventory::destroy_item_by_item_id(
                world,
                client_id,
                oid,
                id,
                i64::from(price),
                true,
            ),
        };
    if !paid {
        reply(world, client_id, sp::BR_REPLY_LACK_OF_POINT);
        free_request(world, oid);
    }
    paid
}

/// `RequestBRBuyProduct`: the product and how many.
pub(crate) fn handle_buy_product(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = PacketReader::new(body);
    let (Some(br_id), Some(count)) = (r.read_i32(), r.read_i32()) else {
        return;
    };
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    if limit_shop::has_shop_request(world, oid) {
        reply(world, client_id, sp::BR_REPLY_INVALID_USER_STATE);
        return;
    }
    take_request(world, oid);
    let g = world.data.prime_shop.get(br_id).cloned();
    if validate(world, client_id, oid, g.as_ref(), count, false)
        && let Some(g) = g
    {
        if !pay(world, client_id, oid, &g, count) {
            return;
        }
        for item in &g.items {
            inventory::give_item_with_earned_message(
                world,
                client_id,
                oid,
                item.id,
                i64::from(item.count) * i64::from(count),
            );
        }
        if g.is_vip_gift {
            let now = world.now_millis();
            helpers::set_account_var_int(world, oid, vip::VIP_ITEM_BOUGHT, now);
        }
        let counted = g.count() * i64::from(count);
        for (limit, prefix) in [
            (g.account_daily_limit, PRIME_SHOP_PRODUCT_DAILY_COUNT),
            (g.account_buy_limit, PRIME_SHOP_PRODUCT_COUNT),
        ] {
            if limit > 0 {
                let key = format!("{prefix}{}", g.br_id);
                let bought: i64 = helpers::account_var_int(world, oid, &key, 0);
                helpers::set_account_var_int(world, oid, &key, bought + counted);
                break;
            }
        }
        reply(world, client_id, sp::BR_REPLY_SUCCESS);
        helpers::send_to_client(world, client_id, game_point(world, oid));
    }
    free_request_later(world, oid);
}

/// `RequestBRPresentBuyProduct`: the product, how many, the receiver's name,
/// and the mail's title and body.
pub(crate) fn handle_present_buy_product(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = PacketReader::new(body);
    let (Some(br_id), Some(count), Some(char_name), Some(title), Some(text)) = (
        r.read_i32(),
        r.read_i32(),
        r.read_string(),
        r.read_string(),
        r.read_string(),
    ) else {
        return;
    };
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    let Some(receiver) =
        crate::game_loop::mail::char_id_by_name(world, &char_name).filter(|&id| id > 0)
    else {
        reply(world, client_id, sp::BR_REPLY_INVALID_USER);
        return;
    };
    if limit_shop::has_shop_request(world, oid) {
        reply(world, client_id, sp::BR_REPLY_INVALID_USER_STATE);
        return;
    }
    take_request(world, oid);
    // `item.isVipGift()` on a missing product throws: the request stays.
    let Some(g) = world.data.prime_shop.get(br_id).cloned() else {
        return;
    };
    if g.is_vip_gift {
        helpers::send_message(world, client_id, "You cannot gift a Vip Gift!");
        return;
    }
    if validate(world, client_id, oid, Some(&g), count, true) {
        if !pay(world, client_id, oid, &g, count) {
            return;
        }
        reply(world, client_id, sp::BR_REPLY_SUCCESS);
        helpers::send_to_client(world, client_id, game_point(world, oid));
        let items: Vec<(i32, i64)> = g
            .items
            .iter()
            .map(|i| (i.id, i64::from(i.count) * i64::from(count)))
            .collect();
        crate::game_loop::mail::send_system_mail_with_items(
            world,
            receiver,
            title,
            text,
            crate::model::mail::MailType::PrimeShopGift,
            &items,
        );
    }
    free_request_later(world, oid);
}

/// `DailyResetManager.resetDailyPrimeShopData`: every product's daily
/// counter, for every account and each online one.
pub(crate) fn reset_daily(world: &mut World) {
    let keys: Vec<String> = world
        .data
        .prime_shop
        .items
        .iter()
        .map(|g| format!("{PRIME_SHOP_PRODUCT_DAILY_COUNT}{}", g.br_id))
        .collect();
    let online: Vec<i32> = world.in_game_player_oids().collect();
    for key in keys {
        let _ = world
            .db
            .send(crate::db::DbCommand::DeleteAccountVarForAll { var: key.clone() });
        for &oid in &online {
            helpers::unset_account_var(world, oid, &key);
        }
    }
    tracing::info!("PrimeShopData have been reset.");
}

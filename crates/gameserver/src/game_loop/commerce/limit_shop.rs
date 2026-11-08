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

/// `getInventoryItemCount(id, enchant, include_equipped)`: a stack's count,
/// or the number of instances; `enchant < 0` matches any level.
pub(crate) fn inventory_item_count(
    world: &World,
    oid: i32,
    item_id: i32,
    enchant: i32,
    include_equipped: bool,
) -> i64 {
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
    let equipped = inv.equipped_object_ids();
    let mut count = 0;
    for item in inv.items() {
        if item.item_id == item_id
            && (enchant < 0 || item.enchant_level == enchant)
            && (include_equipped || !equipped.contains(&item.object_id))
        {
            if stackable {
                return item.count;
            }
            count += 1;
        }
    }
    count
}

/// `getAllItemsByItemId(id, enchant)`: every instance at that level,
/// equipped ones too, as `(object id, count)`.
fn instances_of(world: &World, oid: i32, item_id: i32, enchant: i32) -> Vec<(i32, i64)> {
    world
        .objects
        .get_component::<crate::model::inventory::Inventory>(&oid)
        .map(|inv| {
            inv.items()
                .iter()
                .filter(|it| it.item_id == item_id && it.enchant_level == enchant)
                .map(|it| (it.object_id, it.count))
                .collect()
        })
        .unwrap_or_default()
}

/// What the player holds of a currency ingredient: adena, honor coins or PC
/// café points. `None` for an item.
fn currency_held(world: &World, oid: i32, id: i32) -> Option<i64> {
    match id {
        ADENA_ID => Some(inventory::adena(world, oid)),
        HONOR_COINS => Some(crate::game_loop::clans::pledge_donation::honor_coins(
            world, oid,
        )),
        PC_CAFE_POINTS => Some(i64::from(crate::game_loop::character::pc_cafe::points_of(
            world, oid,
        ))),
        _ => None,
    }
}

/// Take `total` of a currency ingredient (`reduceAdena`, `setHonorCoins`,
/// `setPcCafePoints` with its `ExPCCafePointInfo`); `false` for an item.
fn take_currency(world: &mut World, client_id: u32, oid: i32, id: i32, total: i64) -> bool {
    match id {
        ADENA_ID => {
            inventory::destroy_item_by_item_id(world, client_id, oid, ADENA_ID, total, true);
        }
        HONOR_COINS => {
            let coins = crate::game_loop::clans::pledge_donation::honor_coins(world, oid);
            crate::game_loop::clans::pledge_donation::set_honor_coins(world, oid, coins - total);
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
        _ => return false,
    }
    true
}

/// The gates both purchases open with — the amount, the inventory, the
/// level and a purchase under way — then `addRequest(PrimeShopRequest)`.
/// `false` when refused (the result already sent).
fn open_purchase(
    world: &mut World,
    client_id: u32,
    oid: i32,
    shop: i32,
    product: &LimitShopProduct,
    product_id: i32,
    amount: i32,
) -> bool {
    let fail = |world: &World| {
        helpers::send_to_client(
            world,
            client_id,
            sp::ex_purchase_limit_shop_item_result(false, shop, product_id, 0, &[]),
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
        fail(world);
        return false;
    }
    let level = helpers::level_of(world, oid).unwrap_or(0);
    if level < product.min_level || level > product.max_level {
        helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::YOUR_LEVEL_CANNOT_PURCHASE_THIS_ITEM,
        );
        fail(world);
        return false;
    }
    if has_shop_request(world, oid) {
        helpers::send_to_client(
            world,
            client_id,
            sp::ex_br_buy_product(sp::BR_REPLY_INVALID_USER_STATE),
        );
        fail(world);
        return false;
    }
    world.objects.add_components(
        &oid,
        PrimeShopRequest {
            until_tick: u64::MAX,
        },
    );
    true
}

/// The account limits, first to last, with the counter prefix and the
/// refusal line of each.
fn limits_of(product: &LimitShopProduct) -> [(i32, &'static str, &'static str); 4] {
    [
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
    ]
}

/// Every limit the product has counts the purchase, keyed by the production
/// item id.
fn count_purchase(world: &mut World, oid: i32, product: &LimitShopProduct, amount: i32) {
    for (limit, prefix, _) in limits_of(product) {
        if limit > 0 {
            let key = format!("{prefix}{}", product.productions[0].id);
            let bought = helpers::account_var_int(world, oid, &key, 0);
            helpers::set_account_var_int(world, oid, &key, bought + amount);
        }
    }
}

/// `ThreadPool.schedule(() -> removeRequest(PrimeShopRequest), 1000)`.
fn close_purchase(world: &mut World, oid: i32) {
    world.objects.add_components(
        &oid,
        PrimeShopRequest {
            until_tick: world.tick + crate::scheduler::ms_to_ticks(1000u64),
        },
    );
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
/// - With `LShopAffectPoints`, VIP points are added per ingredient taken,
///   currencies too, the amount bought each time; not once per purchase.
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
    if !open_purchase(world, client_id, oid, shop, &product, product_id, amount) {
        return;
    }
    let refuse = |world: &mut World, remaining: i32| {
        world.objects.remove_component::<PrimeShopRequest>(&oid);
        helpers::send_to_client(
            world,
            client_id,
            sp::ex_purchase_limit_shop_item_result(false, shop, product_id, remaining, &[]),
        );
    };

    // The account limit: the first one the product has.
    let production_id = product.productions[0].id;
    let limits = limits_of(&product);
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
        let have = currency_held(world, oid, id).unwrap_or_else(|| {
            let enchant = product.ingredient_enchants[i];
            inventory_item_count(
                world,
                oid,
                id,
                if enchant == 0 { -1 } else { enchant },
                true,
            )
        });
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
        if !take_currency(world, client_id, oid, id, total) {
            let enchant = product.ingredient_enchants[i];
            if enchant > 0 {
                for (item_oid, count) in instances_of(world, oid, id, enchant)
                    .into_iter()
                    .take(quantity.max(0) as usize)
                {
                    inventory::destroy_item_with_message(world, client_id, oid, item_oid, count);
                }
            } else {
                inventory::destroy_item_by_item_id(world, client_id, oid, id, total, true);
            }
        }
        if world.cfg.vip.l_shop_affect {
            crate::game_loop::character::vip::update_points(world, oid, i64::from(amount));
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

    count_purchase(world, oid, &product, amount);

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
    close_purchase(world, oid);
}

/// `RequestPurchaseLimitCraftItem`: special craft (shop 4). The choice
/// slots (`costN`) are paid with the items the client names, a keep-option
/// product carries its succession item's enchant and augmentation over, and
/// each unit rolls its own production.
///
/// Java quirks kept:
/// - The limit is checked by product id but counted by production id, so a
///   product whose ids differ never reaches it; the result's remaining count
///   reads the product id's.
/// - A choice slot with no item named is paid like plain ingredients: every
///   alternative in it is wanted and taken.
/// - A named item is valid if it is any of the product's ingredients.
/// - Choice alternatives count toward the five ingredients a product keeps,
///   so the dragon weapons' four alternatives and essence leave their adena
///   fee unloaded and unpaid.
/// - The succession and material items are destroyed only when a succession
///   item was named; a material named alone stays.
/// - With `LShopAffectPoints`, VIP points are added per ingredient taken,
///   currencies too, the amount crafted each time; a slot already destroyed
///   adds none.
pub(crate) fn handle_craft(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = PacketReader::new(body);
    let Some(
        [
            product_id,
            amount,
            succession_sid,
            material_sid,
            c1,
            c2,
            c3,
            c4,
            c5,
        ],
    ) = r.read_i32_array::<9>()
    else {
        return;
    };
    let cost_sids = [c1, c2, c3, c4, c5];
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    let Some(product) = world.data.limit_shop.craft_product(product_id).cloned() else {
        tracing::warn!("LimitShopCraft: product not found id={product_id}");
        return;
    };
    if !open_purchase(
        world, client_id, oid, SHOP_CRAFT, &product, product_id, amount,
    ) {
        return;
    }
    let refuse = |world: &mut World, remaining: i32| {
        world.objects.remove_component::<PrimeShopRequest>(&oid);
        helpers::send_to_client(
            world,
            client_id,
            sp::ex_purchase_limit_shop_item_result(false, SHOP_CRAFT, product_id, remaining, &[]),
        );
    };

    // The account limit, by product id.
    let limits = limits_of(&product);
    if let Some(&(limit, prefix, message)) = limits.iter().find(|(limit, ..)| *limit > 0) {
        let bought = helpers::account_var_int(world, oid, &format!("{prefix}{product_id}"), 0);
        if bought + amount > limit {
            let sm = if prefix == LCOIN_SHOP_PRODUCT_COUNT {
                sm_ids::FAILED_TO_BUY_PLEASE_REFRESH_AND_TRY_AGAIN
            } else {
                sm_ids::YOU_HAVE_NO_LIMITED_CRAFT_ATTEMPTS_LEFT
            };
            helpers::send_sm_bare_to_client(world, client_id, sm);
            helpers::send_message(world, client_id, message);
            refuse(world, (limit - bought).max(0));
            return;
        }
    }

    let item_of = |world: &World, item_oid: i32| {
        world
            .objects
            .get_component::<crate::model::inventory::Inventory>(&oid)
            .and_then(|inv| inv.by_object_id(item_oid).copied())
    };
    let sid_of = |slot: i32| usize::try_from(slot).map_or(0, |s| cost_sids[s]);

    // The ingredients, a choice slot once.
    let mut validated = [false; 5];
    for (i, &id) in product.ingredient_ids.iter().enumerate() {
        if id == 0 {
            continue;
        }
        let slot = product.ingredient_slot(i);
        if slot >= 0 && validated[slot as usize] {
            continue;
        }
        let required = product.ingredient_quantities[i] * i64::from(amount);
        let required_enchant = product.ingredient_enchants[i];
        let sid = sid_of(slot);
        if let Some(have) = currency_held(world, oid, id) {
            if have < required {
                helpers::send_sm_bare_to_client(world, client_id, sm_ids::INCORRECT_ITEM_COUNT_2);
                refuse(world, 0);
                return;
            }
        } else if slot >= 0 && sid > 0 {
            let Some(item) = item_of(world, sid) else {
                helpers::send_message(
                    world,
                    client_id,
                    "Selected item not found in your inventory!",
                );
                refuse(world, 0);
                return;
            };
            let refusal = if !product
                .ingredient_ids
                .iter()
                .any(|&valid| valid > 0 && item.item_id == valid)
            {
                Some(sm_ids::THIS_IS_NOT_A_VALID_COMBINATION)
            } else if required_enchant > 0 && item.enchant_level < required_enchant {
                Some(sm_ids::THE_ITEM_ENCHANTMENT_ERROR_PLEASE_TRY_AGAIN)
            } else if item.count < required {
                Some(sm_ids::INCORRECT_ITEM_COUNT_2)
            } else {
                None
            };
            if let Some(sm) = refusal {
                helpers::send_sm_bare_to_client(world, client_id, sm);
                refuse(world, 0);
                return;
            }
            validated[slot as usize] = true;
        } else {
            let enchant = if required_enchant == 0 {
                -1
            } else {
                required_enchant
            };
            if inventory_item_count(world, oid, id, enchant, false) < required {
                helpers::send_sm_bare_to_client(world, client_id, sm_ids::INCORRECT_ITEM_COUNT_2);
                refuse(world, 0);
                return;
            }
        }
    }

    // The keep option: the succession item's enchant, and the augmentation
    // of whichever of the two carries one, for a fee.
    let mut augmentation: Option<(i32, [i32; 3])> = None;
    let mut succession_enchant = product.productions[0].enchant;
    let keep_source = if product.keep_option && succession_sid > 0 {
        item_of(world, succession_sid).inspect(|item| succession_enchant = item.enchant_level)
    } else if product.keep_option && material_sid > 0 {
        item_of(world, material_sid)
    } else {
        None
    };
    if let Some(item) = keep_source.filter(|item| item.is_augmented()) {
        augmentation = Some((item.augment_mineral, item.augment_options()));
        if product.keep_option_fee > 0
            && !inventory::destroy_item_by_item_id(
                world,
                client_id,
                oid,
                ADENA_ID,
                product.keep_option_fee,
                true,
            )
        {
            helpers::send_sm_bare_to_client(
                world,
                client_id,
                sm_ids::AUGMENTATION_FAILED_DUE_TO_INAPPROPRIATE_CONDITIONS,
            );
            helpers::send_message(
                world,
                client_id,
                "Not enough Adena to pay augmentation transfer fee!",
            );
            refuse(world, 0);
            return;
        }
    }

    // Take the ingredients, a choice slot once.
    let mut destroyed = [false; 5];
    for (i, &id) in product.ingredient_ids.iter().enumerate() {
        if id == 0 {
            continue;
        }
        let slot = product.ingredient_slot(i);
        if slot >= 0 && destroyed[slot as usize] {
            continue;
        }
        let total = product.ingredient_quantities[i] * i64::from(amount);
        let sid = sid_of(slot);
        if take_currency(world, client_id, oid, id, total) {
            // A currency: taken.
        } else if slot >= 0 && sid > 0 {
            inventory::destroy_item_with_message(world, client_id, oid, sid, total);
            destroyed[slot as usize] = true;
        } else if product.ingredient_enchants[i] > 0 {
            let mut remaining = total;
            for (item_oid, count) in instances_of(world, oid, id, product.ingredient_enchants[i]) {
                if remaining <= 0 {
                    break;
                }
                let take = count.min(remaining);
                inventory::destroy_item_with_message(world, client_id, oid, item_oid, take);
                remaining -= take;
            }
        } else {
            inventory::destroy_item_by_item_id(world, client_id, oid, id, total, true);
        }
        if world.cfg.vip.l_shop_affect {
            crate::game_loop::character::vip::update_points(world, oid, i64::from(amount));
        }
    }
    if product.keep_option && succession_sid > 0 {
        for sid in [succession_sid, material_sid] {
            if item_of(world, sid).is_some() {
                inventory::destroy_item_with_message(world, client_id, oid, sid, 1);
            }
        }
    }

    // Each unit rolls its production over the accumulated chances.
    let p = &product.productions;
    let mut accumulated = [0f32; 5];
    let mut sum = 0f32;
    for k in 0..5 {
        if k == 0 || p[k].id > 0 {
            sum += p[k].chance;
        }
        accumulated[k] = sum;
    }
    let name = crate::game_loop::character::client_settings::announce_name(world, oid);
    let mut rewards = Vec::new();
    for _ in 0..amount {
        let chance = (world.roll_f64() * 100.0) as f32;
        let k = if chance < accumulated[0] {
            0
        } else if chance < accumulated[1] {
            1
        } else if chance < accumulated[2] {
            2
        } else if p[3].id > 0 && chance < accumulated[3] {
            3
        } else if p[4].id > 0 && chance < accumulated[4] {
            4
        } else {
            tracing::warn!("LimitShopCraft: product {product_id} fell through all reward chances.");
            continue;
        };
        let production = p[k];
        let enchant = if k == 0 {
            succession_enchant
        } else {
            production.enchant
        };
        rewards.push((k as i32, production.id, production.count as i32));
        let added = inventory::give_item_with_earned_message_enchanted(
            world,
            client_id,
            oid,
            production.id,
            production.count,
            enchant,
        );
        if k == 0
            && let Some((mineral, options)) = augmentation
            && let Some(inv) = world
                .objects
                .get_component_mut::<crate::model::inventory::Inventory>(&oid)
        {
            for &item_oid in &added {
                inv.set_augmentation(item_oid, mineral, options);
            }
        }
        if production.announce
            && let Some(&item_oid) = added.first()
        {
            let enchant = item_of(world, item_oid).map_or(0, |item| item.enchant_level);
            world.broadcast_to_all_online(&sp::ex_item_announce(
                sp::ITEM_ANNOUNCE_SPECIAL_CREATION,
                &name,
                production.id,
                enchant,
            ));
        }
    }
    inventory::send_inventory_item_list(world, oid);

    count_purchase(world, oid, &product, amount);
    // The remaining count, by the last limit, read by product id.
    let remaining =
        limits
            .iter()
            .rfind(|(limit, ..)| *limit > 0)
            .map_or(0, |&(limit, prefix, _)| {
                limit - helpers::account_var_int(world, oid, &format!("{prefix}{product_id}"), 0)
            });
    helpers::send_to_client(
        world,
        client_id,
        sp::ex_purchase_limit_shop_item_result(
            true,
            SHOP_CRAFT,
            product_id,
            remaining.max(0),
            &rewards,
        ),
    );
    close_purchase(world, oid);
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

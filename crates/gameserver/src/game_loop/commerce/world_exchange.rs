//! The world exchange (Java `WorldExchangeManager` and
//! `clientpackets/worldexchange`): players list items for L2 coins, others
//! buy them, and the seller collects the coins or takes back what did not
//! sell. A listed item leaves the inventory as an `EXCHANGE` item row owned
//! by the seller; a sold one leaves a copy in its place for the seller's
//! settle list.
//!
//! Ported as written, quirks included:
//! - The ten-listing limit never fires: Java compares the size of the
//!   status map, always 3.
//! - Ids restart at the highest stored one, which `getNextId` hands out again
//!   (`_lastWorldExchangeId++`), so the first listing after a restart replaces
//!   that row and, if it is still listed, the listing with it. Its item stays
//!   behind as an `EXCHANGE` row nothing points to.
//! - The category check comes after the item has left the inventory: an item
//!   whose category the client has not sent yet (through the item list) is
//!   kept as an `EXCHANGE` row nothing points to, and the inventory update is
//!   never sent.
//! - The price is the client's per-piece price, but a buyer pays it once for
//!   the whole stack, and the listing fee is `price × AdenaFee` adena.
//! - The fee comes off the adena with only the adena count, no inventory
//!   update; the buyer's coins likewise, with only the coin count.
//! - The buyer gets an inventory update removing the seller's copy, an item
//!   the buyer never had, and the obtained line counts the whole stack the
//!   item merged into.
//! - An expired listing loaded at boot gets a fresh return period, held in
//!   memory only, so the period restarts on every boot until the owner takes
//!   the item back.
//!
//! The port's items carry no elemental attributes or appearance, so the lists
//! write those as zeros. The name sort reads the English name, with
//! `"Blessed "` before a blessed item's, unless the player's language (or,
//! with `MultiLangEnable` off, `WorldExchangeDefaultLanguage`) is not `en`
//! and has item names (`data::localisation`, which never loads them on this
//! datapack). Then it reads those: `""` for an item without one, and a blessed
//! item's name after the "blessed" word, `null` when the file has none.

use crate::data::item_data::{ADENA_ID, LCOIN_ID};
use crate::db::{DbCommand, ItemRow, WorldExchangeRow};
use crate::game_loop::character::inventory::{self, adena};
use crate::game_loop::helpers::{
    client_for_player, player_of, send_sm_bare_to_client, send_sm_to_client, send_to_client as send,
};
use crate::model::inventory::{Inventory, ItemChange, ItemInstance};
use crate::model::world_exchange::{
    self as we, Listing, NONE, OUT_TIME, REGISTERED, SOLD, is_category, is_sort_type,
};
use crate::network::server_packets::{self as sp, SmParam, sm_ids};
use crate::scheduler::{ScheduledTask, ms_to_ticks};
use crate::world::World;
use commons::network::PacketReader;

const MILLIS_PER_DAY: i64 = 86_400_000;

/// `calculateDate(days)`: `Calendar.add(DATE, days)`, counted in UTC days.
fn calculate_date(world: &World, days: i32) -> i64 {
    world.now_millis() + i64::from(days) * MILLIS_PER_DAY
}

fn row_of(l: &Listing) -> WorldExchangeRow {
    WorldExchangeRow {
        world_exchange_id: l.id,
        item_object_id: l.item.object_id,
        item_status: l.status,
        category_id: l.category,
        price: l.price,
        old_owner_id: l.old_owner_id,
        start_time: l.start_time,
        end_time: l.end_time,
    }
}

/// `Item.updateDatabase` for an item in the exchange or leaving it.
fn store_item(world: &World, owner_id: i32, item: &ItemInstance, loc: &str) {
    let _ = world.db.send(DbCommand::StoreExchangeItem {
        owner_id,
        item: item.to_row(loc.to_string(), 0),
    });
}

/// `Item.removeFromDb`: what `setItemLocation(VOID)` + `updateDatabase` does.
fn delete_item(world: &World, object_id: i32) {
    let _ = world.db.send(DbCommand::DeleteItemRow { object_id });
}

/// `insert(id, remove)`: write the listing's row unless `DBLazy`, and drop
/// the listing when `remove`. Lazy, it does neither.
fn insert(world: &mut World, id: i64, remove: bool) {
    if world.cfg.world_exchange.lazy_update {
        return;
    }
    let Some(l) = world.world_exchange.listings.get(&id) else {
        return;
    };
    let _ = world.db.send(DbCommand::StoreWorldExchange {
        rows: vec![row_of(l)],
    });
    if remove {
        world.world_exchange.listings.remove(&id);
    }
}

/// `storeMe`, at shutdown and in the 30-minute `DailyResetManager.onSave`:
/// under `DBLazy`, every listing with changes.
pub(crate) fn store_me(world: &World) {
    let cfg = &world.cfg.world_exchange;
    if !cfg.enabled || !cfg.lazy_update {
        return;
    }
    let rows: Vec<WorldExchangeRow> = world
        .world_exchange
        .listings
        .values()
        .filter(|l| l.has_changes)
        .map(row_of)
        .collect();
    let _ = world.db.send(DbCommand::StoreWorldExchange { rows });
}

/// `firstLoad`, from `DbEvent::WorldExchangeLoaded`: the listings, with the
/// expired ones settled, then the status check at its fixed rate.
pub(crate) fn on_loaded(world: &mut World, rows: Vec<WorldExchangeRow>, items: Vec<ItemRow>) {
    if !world.cfg.world_exchange.enabled {
        return;
    }
    let items: std::collections::HashMap<i32, ItemInstance> = items
        .iter()
        .map(|r| (r.object_id, ItemInstance::from_row(r)))
        .collect();
    let now = world.now_millis();
    for r in rows {
        let id = r.world_exchange_id;
        world.world_exchange.last_id = world.world_exchange.last_id.max(id);
        // A status the enum lacks is skipped; Java keeps it as a null that
        // later throws.
        if r.item_status == NONE || !(REGISTERED..=NONE).contains(&r.item_status) {
            continue;
        }
        let Some(item) = items.get(&r.item_object_id).copied() else {
            tracing::warn!(
                "WorldExchangeManager: Failed loading commission item with world exchange id {id} because item instance does not exist or failed to load."
            );
            continue;
        };
        let (mut status, mut end_time, mut has_changes) = (r.item_status, r.end_time, false);
        if end_time < now {
            if matches!(status, OUT_TIME | SOLD) {
                delete_item(world, item.object_id);
                continue;
            }
            end_time = calculate_date(world, world.cfg.world_exchange.item_back_period);
            status = OUT_TIME;
            has_changes = true;
        }
        world.world_exchange.listings.insert(
            id,
            Listing {
                id,
                item,
                price: r.price,
                old_owner_id: r.old_owner_id,
                status,
                category: r.category_id,
                start_time: r.start_time,
                end_time,
                has_changes,
            },
        );
    }
    let period = ms_to_ticks(world.cfg.world_exchange.save_interval);
    world
        .scheduler
        .schedule(world.tick + period, ScheduledTask::WorldExchangeCheck);
}

/// `checkBidStatus`: a listing past its end time moves on. A registered one
/// expires into the return period; a sold or expired one is closed and its
/// item destroyed; a closed one leaves the map.
pub(crate) fn check_bid_status(world: &mut World) {
    if !world.cfg.world_exchange.enabled {
        return;
    }
    let ids: Vec<i64> = world.world_exchange.listings.keys().copied().collect();
    for id in ids {
        let now = world.now_millis();
        let back = calculate_date(world, world.cfg.world_exchange.item_back_period);
        let Some(l) = world.world_exchange.listings.get_mut(&id) else {
            continue;
        };
        if l.end_time > now {
            continue;
        }
        match l.status {
            NONE => {
                world.world_exchange.listings.remove(&id);
            }
            REGISTERED => {
                l.end_time = back;
                l.status = OUT_TIME;
                insert(world, id, false);
            }
            SOLD | OUT_TIME => {
                l.status = NONE;
                let object_id = l.item.object_id;
                insert(world, id, true);
                delete_item(world, object_id);
            }
            _ => {}
        }
    }
    let period = ms_to_ticks(world.cfg.world_exchange.save_interval);
    world
        .scheduler
        .schedule(world.tick + period, ScheduledTask::WorldExchangeCheck);
}

/// `checkPlayerSellAlarm`, at enter world: the first of the player's sold
/// or expired listings.
pub(crate) fn check_player_sell_alarm(world: &World, client_id: u32, player: i32) {
    if !world.cfg.world_exchange.enabled {
        return;
    }
    if let Some(l) = world
        .world_exchange
        .listings
        .values()
        .find(|l| l.old_owner_id == player && matches!(l.status, SOLD | OUT_TIME))
    {
        send(
            world,
            client_id,
            sp::world_exchange_sell_complete_alarm(l.item.item_id, l.item.count),
        );
    }
}

/// `RequestBRVersion` → `ExBRVersion`, only with the exchange on; its flag
/// is `EnableAttendanceRewards`.
pub(crate) fn handle_br_version(world: &World, client_id: u32) {
    if !world.cfg.world_exchange.enabled {
        return;
    }
    let server_id = world.login.server_id.unwrap_or_default();
    send(
        world,
        client_id,
        sp::ex_br_version(world.cfg.attendance.enabled, server_id),
    );
}

/// The listings `getPlayerBids` hands the settle list.
fn send_settle_list(world: &World, client_id: u32, player: i32) {
    send(
        world,
        client_id,
        sp::world_exchange_settle_list(
            &world.world_exchange.player_bids(player),
            &world.data.item_data,
        ),
    );
}

/// `PlayerInventory.addItem(process, item, …)`: the item goes into the bag,
/// merged into a stack it fits (the item itself destroyed) or as itself, with
/// its inventory update. Returns the instance it ended up as.
fn add_item(world: &mut World, player: i32, item: ItemInstance) -> Option<ItemInstance> {
    let inv = world.objects.get_component_mut::<Inventory>(&player)?;
    let received = inv.restore_instance(&world.data.item_data, item);
    let change = if received.object_id == item.object_id {
        store_item(world, player, &item, "INVENTORY");
        ItemChange::Added(received)
    } else {
        delete_item(world, item.object_id);
        ItemChange::Modified(received)
    };
    inventory::send_inventory_update(world, player, vec![change]);
    Some(received)
}

// --- handlers ---------------------------------------------------------------

/// `ExWorldExchangeItemList` (`h category, c sort, d page, d count, d…
/// item ids`): with no ids, what others have listed in the category; with
/// ids, every listing of them, and the ids join the category.
pub(crate) fn handle_item_list(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = PacketReader::new(body);
    let (Some(category), Some(sort), Some(page), Some(size)) =
        (r.read_i16(), r.read_u8(), r.read_i32(), r.read_i32())
    else {
        return;
    };
    let (category, sort) = (i32::from(category), i32::from(sort));
    let ids: Vec<i32> = (0..size).map_while(|_| r.read_i32()).collect();
    if !world.cfg.world_exchange.enabled {
        return;
    }
    let Some(player) = player_of(world, client_id) else {
        return;
    };
    if !ids.is_empty() {
        add_category_type(world, &ids, category);
    }
    // An unknown sort is a null `sortList` throws on; nothing is sent.
    if !is_sort_type(sort) {
        return;
    }
    let listings: Vec<&Listing> = world
        .world_exchange
        .listings
        .values()
        .filter(|l| l.status == REGISTERED)
        .filter(|l| {
            if ids.is_empty() {
                l.old_owner_id != player && l.category == category
            } else {
                ids.contains(&l.item.item_id)
            }
        })
        .collect();
    // `ExWorldExchangeItemList`'s language and `sortList`'s choice of names.
    let default_lang = world.cfg.world_exchange.default_lang.as_str();
    let lang = if world.cfg.multilingual.enable {
        world
            .objects
            .get_component::<crate::model::Player>(&player)
            .and_then(|p| p.lang.as_deref())
            .unwrap_or(default_lang)
    } else {
        default_lang
    };
    let local_names = world
        .localisations
        .item_names(lang)
        .filter(|_| lang != "en");
    let name = |l: &Listing| match local_names {
        // `getItemName(lang, id, isBlessed)`.
        Some(names) => {
            let name = names.get(&l.item.item_id).cloned().unwrap_or_default();
            if l.item.blessed && names.contains_key(&l.item.item_id) {
                let blessed = names.get(&-1).map_or("null", String::as_str);
                format!("{blessed} {name}")
            } else {
                name
            }
        }
        None => world
            .data
            .item_data
            .get(l.item.item_id)
            .map_or_else(String::new, |t| {
                if l.item.blessed {
                    format!("Blessed {}", t.name)
                } else {
                    t.name.clone()
                }
            }),
    };
    let sorted = we::sort_list(listings, sort, name);
    // A negative page past an empty list, or an unknown category with items
    // to write, throws in Java's writer; nothing is sent.
    let page_items = we::page(&sorted, page);
    if page_items.is_some() && (page < 0 || !is_category(category)) {
        return;
    }
    send(
        world,
        client_id,
        sp::world_exchange_item_list(category, page, page_items, &world.data.item_data),
    );
}

/// `addCategoryType`: each id keeps the first category it was listed under.
fn add_category_type(world: &mut World, ids: &[i32], category: i32) {
    for &id in ids {
        if !is_category(category) {
            tracing::warn!(
                "WorldExchangeManager: Non existent category type [{category}] for item id {id}!"
            );
            continue;
        }
        world
            .world_exchange
            .categories
            .entry(id)
            .or_insert(category);
    }
}

fn register_fail(world: &World, client_id: u32, message: i16) {
    send_sm_bare_to_client(world, client_id, message);
    send(
        world,
        client_id,
        sp::world_exchange_register_item(-1, -1, false),
    );
}

/// `ExWorldExchangeRegisterItem` (`q price, d item object id, q amount`) →
/// `registerItemBid`.
pub(crate) fn handle_register_item(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = PacketReader::new(body);
    let (Some(price), Some(item_oid), Some(amount)) = (r.read_i64(), r.read_i32(), r.read_i64())
    else {
        return;
    };
    if !world.cfg.world_exchange.enabled {
        return;
    }
    let Some(player) = player_of(world, client_id) else {
        return;
    };
    let Some(item) = world
        .objects
        .get_component::<Inventory>(&player)
        .and_then(|inv| inv.by_object_id(item_oid).copied())
    else {
        register_fail(world, client_id, sm_ids::NO_ITEM_FOUND);
        return;
    };
    if amount < 1 || price < 1 || amount.wrapping_mul(price) < 1 {
        register_fail(world, client_id, sm_ids::INCORRECT_ITEM_COUNT_2);
        return;
    }
    let cfg = &world.cfg.world_exchange;
    let fee = we::register_fee(price, cfg.adena_fee, cfg.max_adena_fee);
    if fee > adena(world, player) {
        register_fail(world, client_id, sm_ids::YOU_DO_NOT_HAVE_ENOUGH_ADENA);
        return;
    }
    if fee < 1 {
        register_fail(world, client_id, sm_ids::INCORRECT_ITEM_COUNT_2);
        return;
    }
    let id = world.world_exchange.next_id();
    let stackable = world
        .data
        .item_data
        .get(item.item_id)
        .is_some_and(|t| t.is_stackable);
    let modified = stackable && inventory::count_of(world, player, item.item_id) > amount;

    // `detachItem`: the whole stack moves as itself, part of one as a new
    // plain item.
    if amount > item.count {
        register_fail(world, client_id, sm_ids::NO_ITEM_FOUND);
        return;
    }
    let listed = if amount == item.count {
        item
    } else {
        let Some(new_oid) = world.alloc_object_id() else {
            return;
        };
        ItemInstance::detached(new_oid, item.item_id, amount, 0)
    };
    let Some((change, equipped_before)) = world
        .objects
        .get_component_mut::<Inventory>(&player)
        .and_then(|inv| {
            let before = inv.equipped_object_ids();
            inv.remove_by_object_id(item_oid, amount)
                .map(|c| (c, before))
        })
    else {
        return;
    };
    store_item(world, player, &listed, "EXCHANGE");
    let unequipped = crate::game_loop::items::unequipped_by_removal(&equipped_before, &[change]);
    if !unequipped.is_empty() {
        crate::game_loop::items::finish_equipped_item_destroyed(
            world,
            client_id,
            player,
            &unequipped,
        );
    }

    let Some(&category) = world.world_exchange.categories.get(&listed.item_id) else {
        register_fail(
            world,
            client_id,
            sm_ids::THE_ITEM_YOU_REGISTERED_HAS_BEEN_SOLD,
        );
        return;
    };
    let iu = if modified {
        let after = world
            .objects
            .get_component::<Inventory>(&player)
            .and_then(|inv| inv.by_object_id(item_oid).copied());
        ItemChange::Modified(after.unwrap_or(*change.instance()))
    } else {
        ItemChange::Removed(*change.instance())
    };
    inventory::send_inventory_update(world, player, vec![iu]);
    // `reduceAdena`: the adena count, no inventory update.
    if let Some(inv) = world.objects.get_component_mut::<Inventory>(&player) {
        inv.remove_item(ADENA_ID, fee);
        let count = crate::network::enter_world::ex_adena_inven_count(inv);
        send(world, client_id, count);
    }
    let end_time = calculate_date(world, world.cfg.world_exchange.item_sell_period);
    let start_time = world.now_millis();
    world.world_exchange.listings.insert(
        id,
        Listing {
            id,
            item: listed,
            price,
            old_owner_id: player,
            status: REGISTERED,
            category,
            start_time,
            end_time,
            has_changes: true,
        },
    );
    send(
        world,
        client_id,
        sp::world_exchange_register_item(item_oid, amount, true),
    );
    insert(world, id, false);
}

fn buy_fail(world: &World, client_id: u32, message: i16) {
    send_sm_bare_to_client(world, client_id, message);
    send(world, client_id, sp::world_exchange_buy_item(-1, -1, false));
}

/// `ExWorldExchangeBuyItem` (`q world exchange id`) → `buyItem`: the coins
/// go, the item comes, and a copy stays listed as sold for the seller.
pub(crate) fn handle_buy_item(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(id) = PacketReader::new(body).read_i64() else {
        return;
    };
    if !world.cfg.world_exchange.enabled {
        return;
    }
    let Some(player) = player_of(world, client_id) else {
        return;
    };
    let Some(l) = world.world_exchange.listings.get(&id).cloned() else {
        buy_fail(world, client_id, sm_ids::NO_ITEM_FOUND);
        return;
    };
    if l.status == NONE {
        buy_fail(world, client_id, sm_ids::NO_ITEM_FOUND);
        return;
    }
    if l.status != REGISTERED {
        buy_fail(world, client_id, sm_ids::ITEM_OUT_OF_STOCK);
        return;
    }
    let lcoin = world
        .objects
        .get_component::<Inventory>(&player)
        .and_then(|inv| inv.first_of_item(LCOIN_ID).copied());
    let Some(lcoin) = lcoin.filter(|c| c.count >= l.price) else {
        buy_fail(
            world,
            client_id,
            sm_ids::YOU_DO_NOT_HAVE_ENOUGH_L2_COINS_ADD_MORE_L2_COINS_AND_TRY_AGAIN,
        );
        return;
    };
    // `destroyItem`: the coin count, no inventory update.
    if let Some(inv) = world.objects.get_component_mut::<Inventory>(&player) {
        inv.remove_by_object_id(lcoin.object_id, l.price);
    }
    let coins = inventory::count_of(world, player, LCOIN_ID);
    send(
        world,
        client_id,
        crate::network::enter_world::ex_bloody_coin_count(coins),
    );

    // `createItem`: the seller's copy, without the soul crystals.
    // `setVisualId(old, false)` copies the look, not the stone.
    let Some(copy_oid) = world.alloc_object_id() else {
        return;
    };
    let copy = ItemInstance {
        blessed: l.item.blessed,
        visual_id: l.item.visual_id,
        augment_mineral: l.item.augment_mineral,
        augment_option1: l.item.augment_option1,
        augment_option2: l.item.augment_option2,
        augment_option3: l.item.augment_option3,
        ..ItemInstance::detached(
            copy_oid,
            l.item.item_id,
            l.item.count,
            l.item.enchant_level.max(0),
        )
    };
    store_item(world, l.old_owner_id, &copy, "EXCHANGE");
    inventory::send_inventory_update(world, player, vec![ItemChange::Removed(copy)]);
    let end_time = calculate_date(world, world.cfg.world_exchange.payment_take_period);
    world.world_exchange.listings.insert(
        id,
        Listing {
            item: copy,
            status: SOLD,
            end_time,
            has_changes: true,
            ..l.clone()
        },
    );
    insert(world, id, false);

    let Some(received) = add_item(world, player, l.item) else {
        return;
    };
    send(
        world,
        client_id,
        sp::world_exchange_buy_item(received.object_id, received.count, true),
    );
    let (message, params) = if received.enchant_level > 0 {
        if received.count < 2 {
            (
                sm_ids::YOU_HAVE_OBTAINED_S1_X_S2_6,
                vec![
                    SmParam::Byte(received.enchant_level),
                    SmParam::ItemName(received.item_id),
                ],
            )
        } else {
            (
                sm_ids::YOU_HAVE_OBTAINED_S1_S2_X_S3,
                vec![
                    SmParam::ItemName(received.item_id),
                    SmParam::Long(received.count),
                    SmParam::Byte(received.enchant_level),
                ],
            )
        }
    } else {
        (
            sm_ids::YOU_HAVE_OBTAINED_S1_X_S2,
            vec![
                SmParam::ItemName(received.item_id),
                SmParam::Long(received.count),
            ],
        )
    };
    send_sm_to_client(world, client_id, message, &params);
    if let Some(seller_client) = client_for_player(world, l.old_owner_id) {
        send(
            world,
            seller_client,
            sp::world_exchange_sell_complete_alarm(copy.item_id, copy.count),
        );
    }
}

/// `ExWorldExchangeSettleList` (`c`, ignored): an empty item list, then the
/// player's listings.
pub(crate) fn handle_settle_list(world: &mut World, client_id: u32) {
    if !world.cfg.world_exchange.enabled {
        return;
    }
    let Some(player) = player_of(world, client_id) else {
        return;
    };
    send(
        world,
        client_id,
        sp::world_exchange_item_list(0, 0, None, &world.data.item_data),
    );
    send_settle_list(world, client_id, player);
}

fn settle_fail(world: &World, client_id: u32, player: i32, list: bool, message: i16) {
    if list {
        send_settle_list(world, client_id, player);
    }
    send_sm_bare_to_client(world, client_id, message);
    send(
        world,
        client_id,
        sp::world_exchange_settle_recv_result(-1, -1, false),
    );
}

/// `ExWorldExchangeSettleRecvResult` (`q world exchange id`) →
/// `getItemStatusAndMakeAction`: cancel a listing, take a sale's coins or
/// take back an expired item.
///
/// Each action first re-checks that the listing is still there and not
/// closed; fetched just now, it always is.
pub(crate) fn handle_settle_recv_result(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(id) = PacketReader::new(body).read_i64() else {
        return;
    };
    if !world.cfg.world_exchange.enabled {
        return;
    }
    let Some(player) = player_of(world, client_id) else {
        return;
    };
    let Some(l) = world.world_exchange.listings.get(&id).cloned() else {
        settle_fail(world, client_id, player, false, sm_ids::NO_ITEM_FOUND);
        return;
    };
    match l.status {
        REGISTERED => {
            // `cancelBid`.
            if player != l.old_owner_id {
                settle_fail(world, client_id, player, false, sm_ids::ITEM_OUT_OF_STOCK);
                return;
            }
            take_back(world, client_id, player, &l);
        }
        SOLD => {
            // `takeBidMoney`.
            if player != l.old_owner_id {
                settle_fail(world, client_id, player, false, sm_ids::NO_ITEM_FOUND);
                return;
            }
            if l.end_time < world.now_millis() {
                settle_fail(
                    world,
                    client_id,
                    player,
                    true,
                    sm_ids::THE_REGISTRATION_PERIOD_FOR_THE_ITEM_YOU_REGISTERED_HAS_EXPIRED,
                );
                return;
            }
            send(
                world,
                client_id,
                sp::world_exchange_settle_recv_result(l.item.object_id, l.item.count, true),
            );
            let cfg = &world.cfg.world_exchange;
            let payout = we::payout(l.price, cfg.lcoin_tax, cfg.max_lcoin_tax);
            // At a price of 1 the payout is 0, which Java adds as a
            // zero-count coin item; nothing is added here.
            if payout > 0
                && let Some(changes) =
                    inventory::add_inventory_item_changes(world, player, LCOIN_ID, payout)
            {
                inventory::send_inventory_update(world, player, changes);
            }
            delete_item(world, l.item.object_id);
            close(world, id);
        }
        OUT_TIME => {
            // `returnItem`.
            if player != l.old_owner_id {
                settle_fail(
                    world,
                    client_id,
                    player,
                    false,
                    sm_ids::ITEM_TO_BE_TRADED_DOES_NOT_EXIST,
                );
                return;
            }
            if l.end_time < world.now_millis() {
                settle_fail(
                    world,
                    client_id,
                    player,
                    true,
                    sm_ids::THE_REGISTRATION_PERIOD_FOR_THE_ITEM_YOU_REGISTERED_HAS_EXPIRED,
                );
                return;
            }
            take_back(world, client_id, player, &l);
        }
        _ => {}
    }
}

/// `cancelBid`'s and `returnItem`'s end: the item back into the bag and the
/// listing closed.
fn take_back(world: &mut World, client_id: u32, player: i32, l: &Listing) {
    send(
        world,
        client_id,
        sp::world_exchange_settle_recv_result(l.item.object_id, l.item.count, true),
    );
    add_item(world, player, l.item);
    close(world, l.id);
}

/// The listing set to `NONE` with changes, and `insert(id, true)`.
fn close(world: &mut World, id: i64) {
    if let Some(l) = world.world_exchange.listings.get_mut(&id) {
        l.status = NONE;
        l.has_changes = true;
    }
    insert(world, id, true);
}

/// `ExWorldExchangeAveragePrice` (`d item id`), answered with the exchange
/// off too.
pub(crate) fn handle_average_price(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(item_id) = PacketReader::new(body).read_i32() else {
        return;
    };
    if player_of(world, client_id).is_none() {
        return;
    }
    let average = world.world_exchange.average_price(item_id);
    send(
        world,
        client_id,
        sp::world_exchange_average_price(item_id, average),
    );
}

/// `ExWorldExchangeTotalList` (`d count, d… item ids`), answered with the
/// exchange off too: each id with no price.
pub(crate) fn handle_total_list(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = PacketReader::new(body);
    let Some(size) = r.read_i32() else {
        return;
    };
    let ids: Vec<i32> = (0..size).map_while(|_| r.read_i32()).collect();
    if player_of(world, client_id).is_none() {
        return;
    }
    send(world, client_id, sp::world_exchange_total_list(&ids));
}

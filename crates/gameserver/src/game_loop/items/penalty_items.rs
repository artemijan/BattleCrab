//! The penalty items (`Player.addPenaltyItem`, `ExRequestPenaltyItemList`
//! 0x1EA and `ExRequestPenaltyItemRestore` 0x1EB): what a death takes goes
//! into the victim's penalty bag, not onto the ground, and can be bought
//! back for adena or L-Coin. A player killer gets the price by mail.
//!
//! Java quirks kept:
//! - The list holds 30. The 31st pushes out the oldest: its item is left in
//!   the `items` table with owner 0, while its `item_restore` row stays.
//!   After a relog that row has no item, and the list window is never sent
//!   (Java's writer throws on the missing item).
//! - `transferItem` merges a stackable item into a stack already in the bag,
//!   and the new entry names that stack. Restoring one of the two entries
//!   takes the whole stack.
//! - `dateLost` is written with `setDate`: the table keeps the day only, so
//!   a restored list shows midnight. The live list keeps the full time.
//! - The window lists newest first.
//! - The restore pays before it looks at the item, and an L-Coin shortfall
//!   sends `NOT_ENOUGH`.
//! - The killer's mail is a `PRIME_SHOP_GIFT` from the restorer, holding the
//!   price.
//!
//! Differences:
//! - The day is cut in UTC; Java uses the JVM's time zone.

use crate::data::item_data::{ADENA_ID, LCOIN_ID};
use crate::db::DbCommand;
use crate::game_loop::character::inventory;
use crate::game_loop::helpers;
use crate::model::inventory::{Inventory, ItemPenaltyHolder, PenaltyItems};
use crate::network::server_packets::{self as sp, sm_ids};
use crate::world::World;

/// `_itemPenaltyList.size() < 30`.
const LIST_LIMIT: usize = 30;

/// `Date.getTime()` of a stored `dateLost`: the day at midnight (UTC).
pub(crate) fn parse_date_lost(text: &str) -> i64 {
    let mut parts = text
        .get(..10)
        .unwrap_or_default()
        .split('-')
        .map(|p| p.parse::<i64>().unwrap_or(0));
    let (y, m, d) = (
        parts.next().unwrap_or(1970),
        parts.next().unwrap_or(1),
        parts.next().unwrap_or(1),
    );
    commons::util::days_from_civil(y, m, d) * 86_400_000
}

/// `statement.setDate(3, date)`: the day, at midnight.
fn date_lost_text(now_ms: i64) -> String {
    format!("{} 00:00:00", commons::util::format_date(now_ms))
}

/// `Player.addPenaltyItem`: the whole stack moves from the inventory to the
/// penalty bag, gets an entry, and the entry a row.
pub(crate) fn add_penalty_item(
    world: &mut World,
    owner: i32,
    object_id: i32,
    killer_object_id: i32,
) {
    let now = world.now_millis();
    let Some(removed) = world
        .objects
        .get_component_mut::<Inventory>(&owner)
        .and_then(|inv| inv.remove_by_object_id(object_id, i64::MAX))
    else {
        return;
    };
    let inst = *removed.instance();
    let World {
        data, objects, db, ..
    } = world;
    let Some(bag) = objects.get_component_mut::<PenaltyItems>(&owner) else {
        return;
    };
    let landed = bag.items.restore_instance(&data.item_data, inst).object_id;
    let holder = ItemPenaltyHolder {
        item_object_id: landed,
        killer_object_id,
        date_lost_ms: now,
    };
    if bag.list.len() < LIST_LIMIT {
        bag.list.push(holder);
    } else {
        let oldest = bag.list[0].item_object_id;
        // `getItemByObjectId(...).setOwnerId(0)` throws on a missing item:
        // the new entry and its row never land.
        if bag.items.remove_by_object_id(oldest, i64::MAX).is_none() {
            return;
        }
        let _ = db.send(DbCommand::OrphanItem { object_id: oldest });
        bag.list.remove(0);
        bag.list.push(holder);
    }
    let _ = db.send(DbCommand::InsertItemRestore {
        owner_id: owner,
        object_id: landed,
        date_lost: date_lost_text(now),
        killer_obj: killer_object_id,
    });
}

/// `ExPenaltyItemList`'s rows, newest first; `None` when an entry's item is
/// missing (Java's writer throws).
fn list_rows(world: &World, oid: i32) -> Option<Vec<sp::PenaltyItemRow>> {
    let bag = world.objects.get_component::<PenaltyItems>(&oid)?;
    let cfg = &world.cfg.feature;
    bag.list
        .iter()
        .rev()
        .map(|h| {
            let item = bag.items.by_object_id(h.item_object_id)?;
            Some(sp::PenaltyItemRow {
                object_id: item.object_id,
                date_lost_secs: (h.date_lost_ms / 1000) as i32,
                adena_price: i64::from(cfg.item_penalty_restore_adena),
                lcoin_price: cfg.item_penalty_restore_lcoin,
                item_id: item.item_id,
                count: item.count,
                enchant_level: item.enchant_level,
            })
        })
        .collect()
}

fn list_size(world: &World, oid: i32) -> i32 {
    world
        .objects
        .get_component::<PenaltyItems>(&oid)
        .map_or(0, |b| b.list.len() as i32)
}

fn send_list(world: &mut World, client_id: u32, oid: i32) {
    if let Some(rows) = list_rows(world, oid) {
        helpers::send_to_client(world, client_id, sp::ex_penalty_item_list(&rows));
    }
}

/// `new ExPenaltyItemInfo(player)`.
pub(crate) fn send_info(world: &mut World, client_id: u32, oid: i32) {
    let size = list_size(world, oid);
    helpers::send_to_client(world, client_id, sp::ex_penalty_item_info(size));
}

/// `ExRequestPenaltyItemList`.
pub(crate) fn handle_list(world: &mut World, client_id: u32) {
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    send_list(world, client_id, oid);
}

/// `ExRequestPenaltyItemRestore`: int object id, bool adena.
pub(crate) fn handle_restore(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = commons::network::PacketReader::new(body);
    let (Some(object_id), Some(is_adena)) = (r.read_i32(), r.read_u8()) else {
        return;
    };
    let is_adena = is_adena != 0;
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    let Some(holder) = world
        .objects
        .get_component::<PenaltyItems>(&oid)
        .and_then(|b| {
            b.list
                .iter()
                .find(|h| h.item_object_id == object_id)
                .copied()
        })
    else {
        return;
    };
    let price = if is_adena {
        world.cfg.feature.item_penalty_restore_adena
    } else {
        world.cfg.feature.item_penalty_restore_lcoin
    };
    if is_adena {
        if !inventory::destroy_item_by_item_id(world, client_id, oid, ADENA_ID, price.into(), true)
        {
            helpers::send_sm_bare_to_client(world, client_id, sm_ids::YOU_DO_NOT_HAVE_ENOUGH_ADENA);
            return;
        }
    } else if !inventory::destroy_item_by_item_id(
        world,
        client_id,
        oid,
        LCOIN_ID,
        price.into(),
        true,
    ) {
        helpers::send_sm_bare_to_client(world, client_id, sm_ids::NOT_ENOUGH);
        return;
    }

    // `getItemPenalty().transferItem(…, player.getInventory(), …)`.
    let taken = world
        .objects
        .get_component_mut::<PenaltyItems>(&oid)
        .and_then(|b| b.items.remove_by_object_id(holder.item_object_id, i64::MAX));
    if let Some(taken) = taken {
        let inst = *taken.instance();
        let World { data, objects, .. } = world;
        if let Some(inv) = objects.get_component_mut::<Inventory>(&oid) {
            inv.restore_instance(&data.item_data, inst);
        }
    }
    inventory::send_inventory_item_list(world, oid);

    if holder.killer_object_id > 0 {
        let reward = if is_adena { ADENA_ID } else { LCOIN_ID };
        crate::game_loop::mail::send_mail_with_items_from(
            world,
            oid,
            holder.killer_object_id,
            "Penalty Item Reward!".to_string(),
            "You are reward from Item penalty!".to_string(),
            crate::model::mail::MailType::PrimeShopGift,
            &[(reward, price.into())],
        );
    }

    // `removePenaltyItem`.
    if let Some(bag) = world.objects.get_component_mut::<PenaltyItems>(&oid)
        && let Some(i) = bag.list.iter().position(|h| *h == holder)
    {
        bag.list.remove(i);
    }
    let _ = world.db.send(DbCommand::DeleteItemRestore {
        object_id: holder.item_object_id,
    });
    helpers::send_to_client(world, client_id, sp::ex_penalty_item_restore());
    send_list(world, client_id, oid);
    send_info(world, client_id, oid);
}

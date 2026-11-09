//! The collection window: Java `clientpackets/collection` and the player's
//! account-scoped collections (`Player.restoreCollections` and friends).
//!
//! An item registered into a collection slot is destroyed; once a collection
//! holds `completeCount` items, its option applies for as long as the account
//! exists. The entries and the favourites are written through on every
//! change, where Java stores them with the character.
//!
//! Java quirks kept:
//! - The duplicate-slot check looks at the first entry of the collection
//!   only, so a slot other than the first one can be filled again, and each
//!   time it counts toward completion. The table's key is the slot, so after
//!   a relog the slot holds one entry again.
//! - The option applies at registration only when the count lands exactly on
//!   `completeCount`; the login restore applies it at or above.
//! - The info packet's enchant level is the collection's item at the entry's
//!   index in the flat list of every slot's alternatives, not the one of the
//!   slot.

use commons::network::PacketReader;

use crate::game_loop::character::inventory;
use crate::game_loop::helpers;
use crate::model::components::player::{CollectionEntry, CollectionRequest, PlayerCollections};
use crate::model::inventory::Inventory;
use crate::network::server_packets as sp;
use crate::network::server_packets::sm_ids;
use crate::world::World;

/// The categories `EnterWorld` sends `ExCollectionInfo` for.
pub(crate) const INFO_CATEGORIES: std::ops::RangeInclusive<i32> = 1..=7;

/// `ExCollectionInfo` for one category, from the player's collections.
pub(crate) fn info_packet(
    world: &World,
    collections: &PlayerCollections,
    category: i32,
) -> Vec<u8> {
    let data = &world.data.collections;
    let mut ids: Vec<i32> = collections
        .entries
        .iter()
        .map(|e| e.collection_id)
        .filter(|&id| data.get(id).is_some_and(|c| c.category == category))
        .collect();
    ids.sort_unstable();
    ids.dedup();
    let rows: Vec<sp::CollectionInfoRow> = ids
        .into_iter()
        .map(|collection_id| {
            let items = data.get(collection_id).map_or(&[][..], |c| &c.items);
            sp::CollectionInfoRow {
                collection_id,
                slots: collections
                    .entries
                    .iter()
                    .filter(|e| e.collection_id == collection_id)
                    .map(|e| {
                        // Java throws on an index past the list; 0 here.
                        let enchant = usize::try_from(e.index)
                            .ok()
                            .and_then(|i| items.get(i))
                            .map_or(0, |item| item.enchant_level);
                        (e.index, e.item_id, enchant)
                    })
                    .collect(),
            }
        })
        .collect();
    sp::ex_collection_info(category, &rows, &collections.favorites)
}

/// `restoreCollectionBonuses`: the option of every collection the account
/// has completed.
pub(crate) fn apply_bonuses(world: &mut World, player_oid: i32) {
    let Some(collections) = world
        .objects
        .get_component::<PlayerCollections>(&player_oid)
    else {
        return;
    };
    let mut ids: Vec<i32> = collections
        .entries
        .iter()
        .map(|e| e.collection_id)
        .collect();
    ids.sort_unstable();
    ids.dedup();
    let options: Vec<i32> = ids
        .into_iter()
        .filter_map(|id| {
            let collection = world.data.collections.get(id)?;
            let count = collections
                .entries
                .iter()
                .filter(|e| e.collection_id == id)
                .count() as i32;
            (count >= collection.complete_count).then_some(collection.option_id)
        })
        .collect();
    for option_id in options {
        crate::game_loop::stats::options::apply_option(world, player_oid, option_id);
    }
}

/// `RequestExCollectionOpenUI`: the window clears the target.
pub(crate) fn handle_open_ui(world: &mut World, client_id: u32) {
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    if crate::game_loop::items::auto_peel::is_peeling(world, oid) {
        return;
    }
    crate::game_loop::combat::target::set_target(world, client_id, oid, None);
    helpers::send_to_client(world, client_id, sp::ex_collection_open_ui());
}

/// `RequestCollectionCloseUI`.
pub(crate) fn handle_close_ui(world: &mut World, client_id: u32) {
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    helpers::send_to_client(world, client_id, sp::ex_collection_close_ui());
    world.objects.remove_component::<CollectionRequest>(&oid);
}

/// `RequestExCollectionList`: answered once until the window closes.
pub(crate) fn handle_list(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(category) = PacketReader::new(body).read_u8() else {
        return;
    };
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    if world.objects.has_component::<CollectionRequest>(&oid) {
        return;
    }
    world.objects.add_components(&oid, CollectionRequest);
    helpers::send_to_client(
        world,
        client_id,
        sp::ex_collection_list(i32::from(category)),
    );
}

/// `RequestCollectionUpdateFavorite`: 1 adds, anything else removes the
/// first match.
pub(crate) fn handle_update_favorite(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = PacketReader::new(body);
    let (Some(is_add), Some(collection_id)) = (r.read_u8(), r.read_i16()) else {
        return;
    };
    let (is_add, collection_id) = (i32::from(is_add), i32::from(collection_id));
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    let Some(account) = world
        .objects
        .get_component::<crate::model::Player>(&oid)
        .map(|p| p.account.clone())
    else {
        return;
    };
    let Some(collections) = world.objects.get_component_mut::<PlayerCollections>(&oid) else {
        return;
    };
    if is_add == 1 {
        collections.favorites.push(collection_id);
    } else if let Some(pos) = collections
        .favorites
        .iter()
        .position(|&id| id == collection_id)
    {
        collections.favorites.remove(pos);
    }
    let collection_ids = collections.favorites.clone();
    let _ = world
        .db
        .send(crate::db::DbCommand::StoreCollectionFavorites {
            account_name: account,
            collection_ids,
        });
    helpers::send_to_client(
        world,
        client_id,
        sp::ex_collection_update_favorite(is_add, collection_id),
    );
}

/// `RequestCollectionFavoriteList`.
pub(crate) fn handle_favorite_list(world: &mut World, client_id: u32) {
    helpers::send_to_client(world, client_id, sp::ex_collection_favorite_list());
}

/// `RequestExCollectionSummary`.
pub(crate) fn handle_summary(world: &mut World, client_id: u32) {
    let ids: Vec<i32> = world.data.collections.all().map(|c| c.id).collect();
    helpers::send_to_client(world, client_id, sp::ex_collection_summary(&ids));
}

/// `RequestCollectionReceiveReward`: collections have no rewards to give.
pub(crate) fn handle_receive_reward(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(collection_id) = PacketReader::new(body).read_i16() else {
        return;
    };
    helpers::send_to_client(
        world,
        client_id,
        sp::ex_collection_receive_reward(i32::from(collection_id), true),
    );
}

/// `RequestCollectionRegister`: put an inventory item into a collection slot.
pub(crate) fn handle_register(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = PacketReader::new(body);
    let (Some(collection_id), Some(index), Some(item_oid)) =
        (r.read_i16(), r.read_i32(), r.read_i32())
    else {
        return;
    };
    let collection_id = i32::from(collection_id);
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    let Some((item_id, item_count, item_enchant, equipped)) = world
        .objects
        .get_component::<Inventory>(&oid)
        .and_then(|inv| {
            let item = inv.by_object_id(item_oid)?;
            Some((
                item.item_id,
                item.count,
                item.enchant_level,
                inv.paperdoll_slot_of(item_oid).is_some(),
            ))
        })
    else {
        helpers::send_message(world, client_id, "Item not found.");
        return;
    };
    let Some(collection) = world.data.collections.get(collection_id) else {
        helpers::send_message(world, client_id, "Could not find collection.");
        return;
    };
    let (name, option_id, complete_count) = (
        collection.name.clone(),
        collection.option_id,
        collection.complete_count,
    );
    let count = collection
        .items
        .iter()
        .find(|i| i.id == item_id && (i.enchant_level == 0 || i.enchant_level == item_enchant))
        .map_or(0, |i| i.count);
    if count == 0 || item_count < count || equipped {
        helpers::send_message(world, client_id, "Incorrect item count.");
        return;
    }
    let Some(account) = world
        .objects
        .get_component::<crate::model::Player>(&oid)
        .map(|p| p.account.clone())
    else {
        return;
    };
    let first = world
        .objects
        .get_component::<PlayerCollections>(&oid)
        .and_then(|c| {
            c.entries
                .iter()
                .find(|e| e.collection_id == collection_id)
                .copied()
        });
    if first.is_some_and(|e| e.index == index) {
        helpers::send_to_client(
            world,
            client_id,
            sp::ex_collection_register(false, collection_id, index, item_id, item_enchant, count),
        );
        helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::THIS_ITEM_CANNOT_BE_ADDED_TO_YOUR_COLLECTION,
        );
        helpers::send_to_client(
            world,
            client_id,
            sp::confirm_dlg_text("Collection already registered;"),
        );
        return;
    }

    inventory::destroy_item_with_message(world, client_id, oid, item_oid, count);
    let Some(collections) = world.objects.get_component_mut::<PlayerCollections>(&oid) else {
        return;
    };
    collections.entries.push(CollectionEntry {
        collection_id,
        item_id,
        index,
    });
    let registered = collections
        .entries
        .iter()
        .filter(|e| e.collection_id == collection_id)
        .count() as i32;
    let _ = world.db.send(crate::db::DbCommand::StoreCollection {
        account_name: account,
        item_id,
        collection_id,
        index,
    });
    helpers::send_to_client(
        world,
        client_id,
        sp::ex_collection_register(true, collection_id, index, item_id, item_enchant, count),
    );
    if registered == complete_count {
        helpers::send_to_client(world, client_id, sp::ex_collection_complete(collection_id));
        helpers::send_sm_to_client(
            world,
            client_id,
            sm_ids::S1_COLLECTION_IS_COMPLETE,
            &[sp::SmParam::Text(name)],
        );
        crate::game_loop::stats::options::apply_option(world, oid, option_id);
    }
}

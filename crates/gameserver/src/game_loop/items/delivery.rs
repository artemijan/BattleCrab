//! Items for a character who may not be in the world. A save replaces all of a
//! character's rows, so writing rows alone loses items while the character is
//! selected, loading, or an offline shop not yet opened; a client-less
//! character in the world is not absent.

use crate::game_loop::session::ClientSession;
use crate::game_loop::world::World;
use data::item_data::ItemData;
use data::model::PlayerData;
use data::model::inventory::{Freight, Inventory, Warehouse};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Container {
    Bag,
    Warehouse,
    Freight,
}

impl Container {
    fn of(self, character: &mut PlayerData) -> &mut Inventory {
        match self {
            Container::Bag => &mut character.inventory,
            Container::Warehouse => &mut character.warehouse.0,
            Container::Freight => &mut character.freight.0,
        }
    }
}

/// The side that loses the items must be written before this is called.
pub(crate) fn hand_over(world: &mut World, owner: i32, to: Container, parcel: &Inventory) {
    if put_live(world, owner, to, parcel) {
        crate::game_loop::net::store_player_now(world, owner);
    } else {
        store_absent(world, owner, to, parcel);
    }
}

pub(crate) fn put_live(world: &mut World, owner: i32, to: Container, parcel: &Inventory) -> bool {
    let World { objects, data, .. } = world;
    let container = match to {
        Container::Bag => objects.get_component_mut::<Inventory>(&owner),
        Container::Warehouse => objects
            .get_component_mut::<Warehouse>(&owner)
            .map(|w| &mut w.0),
        Container::Freight => objects
            .get_component_mut::<Freight>(&owner)
            .map(|f| &mut f.0),
    };
    let Some(container) = container else {
        return false;
    };
    put(container, &data.item_data, parcel);
    true
}

pub(crate) fn store_absent(world: &mut World, owner: i32, to: Container, parcel: &Inventory) {
    if parcel.items().is_empty() {
        return;
    }
    let loc = match to {
        Container::Bag => "INVENTORY",
        Container::Warehouse => "WAREHOUSE",
        Container::Freight => "FREIGHT",
    };
    let _ = world.db.send(db::DbCommand::StoreOfflineItems {
        owner_id: owner,
        loc,
        items: parcel.to_rows(),
    });
    outdate_select(world, owner);
    // `ready` stays set until the offline shops, the last of the boot data, are
    // in.
    if world.login.ready.is_some() {
        world.boot_deliveries.push((owner, to, parcel.clone()));
    }
    let World { clients, data, .. } = world;
    for client in clients.values_mut() {
        if let ClientSession::Entering(s) = client
            && s.state.player.player.object_id == owner
        {
            put(to.of(&mut s.state.player), &data.item_data, parcel);
        }
    }
}

/// Rows were written behind a waiting `CharacterSelect`, whose answer may be
/// stale: it must read again.
pub(crate) fn outdate_select(world: &mut World, owner: i32) {
    for client in world.clients.values_mut() {
        if let ClientSession::InLobby(s) = client
            && let Some(pending) = s.state.pending_select.as_mut()
            && pending.char_id == owner
        {
            pending.outdated = true;
        }
    }
}

pub(crate) fn catch_up(world: &World, character: &mut PlayerData) {
    let owner = character.player.object_id;
    for (to_whom, to, parcel) in &world.boot_deliveries {
        if *to_whom == owner {
            put(to.of(character), &world.data.item_data, parcel);
        }
    }
}

pub(crate) fn entering(world: &World, owner: i32) -> Option<&PlayerData> {
    world.clients.values().find_map(|client| match client {
        ClientSession::Entering(s) if s.player().player.object_id == owner => Some(s.player()),
        _ => None,
    })
}

fn put(container: &mut Inventory, catalog: &ItemData, parcel: &Inventory) {
    for item in parcel.items() {
        container.insert_moved(catalog, item.object_id, item, item.count);
    }
}

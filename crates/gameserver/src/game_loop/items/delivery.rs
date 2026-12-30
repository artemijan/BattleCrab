//! Items handed to a character who may not be in the world: an auction prize or
//! a refunded bid, the parcel of an expired letter, the price of a paid one, a
//! package.
//!
//! Java looks the character up in `World` and otherwise writes the `items` rows
//! itself (`ItemAuction.onAuctionFinished`, `Mail.returnToWh`,
//! `RequestPostAttachment`, `PlayerFreight`). Rows alone are not enough here: a
//! character's save replaces every row it has, and there are three moments when
//! the character is read but not yet in the world. Each of them lost what
//! arrived in it:
//!
//! - `CharacterSelect` has asked for the character and waits for the answer. It
//!   is asked for again ([`outdate_select`]).
//! - The character is built and its client loads, up to `EnterWorld`. The items
//!   go into the waiting character as well as into the rows.
//! - The server starts: the offline shops were read with the rest of the boot
//!   data and open when all of it is in ([`catch_up`]).
//!
//! A character without a client is not absent: an unattended shop and a
//! disconnect waiting out its combat time are in the world, and are saved from
//! there.

use crate::game_loop::session::ClientSession;
use crate::game_loop::world::World;
use data::item_data::ItemData;
use data::model::PlayerData;
use data::model::inventory::{Freight, Inventory, Warehouse};

/// Where the items go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Container {
    Bag,
    Warehouse,
    Freight,
}

impl Container {
    /// `items.loc`.
    fn loc(self) -> &'static str {
        match self {
            Container::Bag => "INVENTORY",
            Container::Warehouse => "WAREHOUSE",
            Container::Freight => "FREIGHT",
        }
    }

    fn of(self, character: &mut PlayerData) -> &mut Inventory {
        match self {
            Container::Bag => &mut character.inventory,
            Container::Warehouse => &mut character.warehouse.0,
            Container::Freight => &mut character.freight.0,
        }
    }
}

/// Hand `parcel` over and store it at once: into the character in the world, who
/// is saved with it, or [`store_absent`]. The side that loses the items is
/// written before this is called.
pub(crate) fn hand_over(world: &mut World, owner: i32, to: Container, parcel: &Inventory) {
    if put_live(world, owner, to, parcel) {
        crate::game_loop::net::store_player_now(world, owner);
    } else {
        store_absent(world, owner, to, parcel);
    }
}

/// Put `parcel` into the container of a character in the world, to be stored
/// with their next save. `false`, and nothing moved, when they are not there.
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

/// Store `parcel` for a character who is not in the world, whatever they are
/// doing instead (see the module's description).
pub(crate) fn store_absent(world: &mut World, owner: i32, to: Container, parcel: &Inventory) {
    if parcel.items().is_empty() {
        return;
    }
    let _ = world.db.send(db::DbCommand::StoreOfflineItems {
        owner_id: owner,
        loc: to.loc(),
        items: parcel.to_rows(),
    });
    outdate_select(world, owner);
    // Set until the last of the boot data, the offline shops, is in.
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

/// Rows of `owner` have been written past them: a `CharacterSelect` still
/// waiting for the character may be answered with a copy from before, so it
/// reads again.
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

/// Give an offline shop's owner, read at the start of the boot, what was stored
/// for them since.
pub(crate) fn catch_up(world: &World, character: &mut PlayerData) {
    let owner = character.player.object_id;
    for (to_whom, to, parcel) in &world.boot_deliveries {
        if *to_whom == owner {
            put(to.of(character), &world.data.item_data, parcel);
        }
    }
}

/// The character waiting for its `EnterWorld`, if `owner` is.
pub(crate) fn entering(world: &World, owner: i32) -> Option<&PlayerData> {
    world.clients.values().find_map(|client| match client {
        ClientSession::Entering(s) if s.player().player.object_id == owner => Some(s.player()),
        _ => None,
    })
}

/// Each item moves whole, under its own object id; a stackable joins the stack
/// already there.
fn put(container: &mut Inventory, catalog: &ItemData, parcel: &Inventory) {
    for item in parcel.items() {
        container.insert_moved(catalog, item.object_id, item, item.count);
    }
}

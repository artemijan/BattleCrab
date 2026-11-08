//! The commission (auction house) requests, 0xD0:0x9B–0xA3:
//! `RequestCommissionRegistrableItemList`, `RequestCommissionInfo`,
//! `RequestCommissionRegister`, `RequestCommissionCancel`,
//! `RequestCommissionDelete`, `RequestCommissionList`,
//! `RequestCommissionBuyInfo`, `RequestCommissionBuyItem` and
//! `RequestCommissionRegisteredItem`.
//!
//! Every request but the cancel first asks
//! `ItemCommissionManager.isPlayerAllowedToInteract`. That needs the
//! player's last folk NPC to be a `CommissionManager`, and no NPC in the
//! Essence dist has that type. So each request answers `ExCloseCommission`,
//! and the register request runs its own checks first. Those log and return
//! for a bad discount or duration type, or for a missing fee voucher or
//! extension item.
//!
//! SKIP(census): the rest of `ItemCommissionManager` is not ported. That is
//! the listing, registering, buying, deleting and expiry, and its boot load
//! of `commission_items`. None of it can run without a commission manager,
//! and so no row can ever be written.

use commons::network::PacketReader;

use crate::game_loop::helpers;
use crate::model::inventory::Inventory;
use crate::network::server_packets as sp;
use crate::world::World;

/// The vouchers and extensions `RequestCommissionRegister` checks for.
const FEE_30_VOUCHER: i32 = 22351;
const FEE_100_VOUCHER: i32 = 22352;
const EXTENSION_15_DAYS: i32 = 22353;
const EXTENSION_30_DAYS: i32 = 22354;

/// `isPlayerAllowedToInteract` failed: `ExCloseCommission`.
fn close(world: &World, client_id: u32) {
    helpers::send_to_client(world, client_id, sp::ex_close_commission());
}

/// The requests that read their fields (if any), then only meet the
/// interaction check. `fields` is the body's byte length, read as Java
/// reads it, below which the packet is dropped.
pub(crate) fn handle_closed_request(world: &mut World, client_id: u32, body: &[u8], fields: usize) {
    if body.len() < fields || world.player_oid(client_id).is_none() {
        return;
    }
    close(world, client_id);
}

/// `RequestCommissionList` (0xA0): depth, item type, type and grade, then
/// the search text.
pub(crate) fn handle_list(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = PacketReader::new(body);
    if r.read_i32_array::<4>().is_none() || r.read_string().is_none() {
        return;
    }
    if world.player_oid(client_id).is_none() {
        return;
    }
    close(world, client_id);
}

/// `RequestCommissionCancel` (0x9E): nothing.
pub(crate) fn handle_cancel(world: &mut World, client_id: u32) {
    let _ = world.player_oid(client_id);
}

/// `RequestCommissionRegister` (0x9D): the item, its name, the unit price,
/// the count, the duration type and the fee discount type.
pub(crate) fn handle_register(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = PacketReader::new(body);
    let (Some(_object_id), Some(_name), Some(_price), Some(_count), Some(duration), Some(discount)) = (
        r.read_i32(),
        r.read_string(),
        r.read_i64(),
        r.read_i64(),
        r.read_i32(),
        r.read_i16(),
    ) else {
        return;
    };
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    let has = |item_id: i32| {
        world
            .objects
            .get_component::<Inventory>(&oid)
            .is_some_and(|inv| inv.items().iter().any(|i| i.item_id == item_id))
    };
    let who = format!(
        "Player:{}[{oid}]",
        helpers::player_name_or_empty(world, oid)
    );
    let warning = if !(0..=2).contains(&discount) {
        Some(format!(
            "{who} sent incorrect commission discount type: {discount}."
        ))
    } else if discount == 1 && !has(FEE_30_VOUCHER) {
        Some(format!(
            "{who}: Auction House Fee 30% Voucher not found in inventory."
        ))
    } else if discount == 2 && !has(FEE_100_VOUCHER) {
        Some(format!(
            "{who}: Auction House Fee 100% Voucher not found in inventory."
        ))
    } else if !(0..=5).contains(&duration) {
        Some(format!(
            "{who} sent incorrect commission duration type: {duration}."
        ))
    } else if duration == 4 && !has(EXTENSION_15_DAYS) {
        Some(format!(
            "{who}: Auction House (15-day) Extension not found in inventory."
        ))
    } else if duration == 5 && !has(EXTENSION_30_DAYS) {
        Some(format!(
            "{who}: Auction House (30-day) Extension not found in inventory."
        ))
    } else {
        None
    };
    if let Some(warning) = warning {
        tracing::warn!("{warning}");
        return;
    }
    close(world, client_id);
}

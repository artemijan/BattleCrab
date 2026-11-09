//! The auto peel window (`clientpackets/autopeel`, Java's `AutoPeelRequest`):
//! the client opens a box over and over, and each `ExtractableItems` run
//! answers with what came out.
//!
//! Java quirks kept:
//! - Ready adds the request through `addRequest`, which refuses beside
//!   another item request, yet answers ready either way.
//! - A peel with no request builds one; when `addRequest` refuses it, the
//!   peel still runs on the unstored request, so the extract answers with
//!   the closed-window result (`true, 0, 0`).
//! - A request already processing ignores the next peel, and only a
//!   processing request gets the result; one that is not (the handler
//!   refused and was answered false already) gets `ExStopItemAutoPeel(false)`
//!   from the next extract.
//! - The item's conditions refuse with a false result and drop the request,
//!   but a handler refusal leaves it and only clears processing.
//! - The request keeps its box after the last one is opened (Java's `Item`
//!   keeps its owner), so the next peel reaches the handler, which fails
//!   the destroy with `INCORRECT_ITEM_COUNT_2` and answers false.
//!
//! Difference: Java also drops the request when its item changed owner; the
//! port keeps no instance outside a bag, so it only compares the object ids.

use crate::game_loop::helpers;
use crate::model::components::commerce::AutoPeelRequest;
use crate::model::inventory::Inventory;
use crate::network::server_packets as sp;
use crate::world::World;
use commons::network::PacketReader;

/// The held item's id when it is an etc item with extractable products.
fn extractable_id(world: &World, player: i32, item_oid: i32) -> Option<i32> {
    let item_id = world
        .objects
        .get_component::<Inventory>(&player)?
        .by_object_id(item_oid)?
        .item_id;
    has_products(world, item_id).then_some(item_id)
}

/// `isEtcItem()` with `getExtractableItems()` set and not empty.
fn has_products(world: &World, item_id: i32) -> bool {
    world.data.item_data.get(item_id).is_some_and(|t| {
        t.kind == crate::data::item_data::kinds::ItemKind::Etc && !t.capsuled_items.is_empty()
    })
}

/// `Player.addRequest(new AutoPeelRequest(...))`: refused beside any item
/// request (`canWorkWith`), or when one is already there (`putIfAbsent`).
fn add_request(world: &mut World, player: i32, item_oid: i32, item_id: i32) {
    if helpers::has_item_request(world, player) {
        return;
    }
    world.objects.add_components(
        &player,
        AutoPeelRequest {
            item_oid,
            item_id,
            ..Default::default()
        },
    );
}

/// `ExRequestReadyItemAutoPeel`.
pub(crate) fn handle_ready(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(item_oid) = PacketReader::new(body).read_i32() else {
        return;
    };
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let Some(item_id) = extractable_id(world, player, item_oid) else {
        helpers::send_to_client(
            world,
            client_id,
            sp::ex_ready_item_auto_peel(false, item_oid),
        );
        return;
    };
    add_request(world, player, item_oid, item_id);
    helpers::send_to_client(
        world,
        client_id,
        sp::ex_ready_item_auto_peel(true, item_oid),
    );
}

/// `ExRequestItemAutoPeel`.
pub(crate) fn handle_peel(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = PacketReader::new(body);
    let (Some(item_oid), Some(total), Some(remaining)) = (r.read_i32(), r.read_i64(), r.read_i64())
    else {
        return;
    };
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    if total < 1 || remaining < 0 {
        return;
    }
    // The request's item. An unstored request (Java's refused `addRequest`)
    // still runs; only its flags go nowhere.
    let (request_oid, request_id) = match world.objects.get_component::<AutoPeelRequest>(&player) {
        None => {
            let Some(item_id) = extractable_id(world, player, item_oid) else {
                return;
            };
            add_request(world, player, item_oid, item_id);
            (item_oid, item_id)
        }
        Some(r) if r.processing => return,
        Some(r) => (r.item_oid, r.item_id),
    };
    if let Some(r) = world.objects.get_component_mut::<AutoPeelRequest>(&player) {
        r.processing = true;
    }
    if request_oid != item_oid {
        world.objects.remove_component::<AutoPeelRequest>(&player);
        return;
    }
    let allowed = world
        .data
        .item_data
        .get(request_id)
        .is_some_and(|t| super::check_condition(world, player, t, true));
    if !allowed {
        helpers::send_to_client(
            world,
            client_id,
            sp::ex_result_item_auto_peel(false, total, remaining, &[]),
        );
        world.objects.remove_component::<AutoPeelRequest>(&player);
        return;
    }
    if let Some(r) = world.objects.get_component_mut::<AutoPeelRequest>(&player) {
        r.total_peel_count = total;
        r.remaining_peel_count = remaining;
    }
    if has_products(world, request_id)
        && super::etc_item::run_item_handler(world, client_id, player, item_oid, request_id)
            == Some(false)
    {
        if let Some(r) = world.objects.get_component_mut::<AutoPeelRequest>(&player) {
            r.processing = false;
        }
        helpers::send_to_client(
            world,
            client_id,
            sp::ex_result_item_auto_peel(false, total, remaining, &[]),
        );
    }
}

/// `ExRequestStopItemAutoPeel`.
pub(crate) fn handle_stop(world: &mut World, client_id: u32) {
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    world.objects.remove_component::<AutoPeelRequest>(&player);
    helpers::send_to_client(world, client_id, sp::ex_stop_item_auto_peel(true));
    helpers::send_to_client(world, client_id, sp::ex_ready_item_auto_peel(false, 0));
}

/// `Player.doDie` and `Player.onTeleported`: "Stop auto peel."
pub(crate) fn stop(world: &mut World, player: i32) {
    if world
        .objects
        .remove_component::<AutoPeelRequest>(&player)
        .is_some()
    {
        helpers::send_to_player(world, player, sp::ex_stop_item_auto_peel(true));
        helpers::send_to_player(world, player, sp::ex_ready_item_auto_peel(false, 0));
    }
}

/// `player.hasRequest(AutoPeelRequest.class)`.
pub(crate) fn is_peeling(world: &World, player: i32) -> bool {
    world.objects.has_component::<AutoPeelRequest>(&player)
}

/// `ExtractableItems.onItemUse`'s tail: the processing request gets the
/// result with one peel less, an idle one the stop, and with no request the
/// result goes out with zero counts ("Fixes last auto peel not shown").
pub(super) fn after_extract(
    world: &mut World,
    client_id: u32,
    player: i32,
    rewards: &[(i32, i64)],
) {
    let packet = match world.objects.get_component_mut::<AutoPeelRequest>(&player) {
        Some(r) if r.processing => {
            r.processing = false;
            sp::ex_result_item_auto_peel(
                true,
                r.total_peel_count,
                r.remaining_peel_count - 1,
                rewards,
            )
        }
        Some(_) => sp::ex_stop_item_auto_peel(false),
        None => sp::ex_result_item_auto_peel(true, 0, 0, rewards),
    };
    helpers::send_to_client(world, client_id, packet);
}

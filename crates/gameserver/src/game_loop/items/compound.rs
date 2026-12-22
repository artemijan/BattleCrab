//! Compound: the window that merges two items into one by chance, as
//! `data/CombinationItems.xml` lists. Java's `clientpackets/compound`
//! (`RequestNewEnchant*`, ex 0xF4–0xFA) over a `CompoundRequest`.
//!
//! Each step checks the store and trade state first. Java answers those two
//! checks with `ExEnchantOneFail` in every packet, which is the reply for the
//! first slot only; the port sends each packet's own failure (F112).

use crate::game_loop::helpers;
use crate::model::components::commerce::CompoundRequest;
use crate::model::inventory::Inventory;
use crate::network::server_packets::{self as sp, opcodes, sm_ids};
use crate::world::World;

fn send_bare(world: &World, client_id: u32, opcode: i16) {
    helpers::send_to_client(world, client_id, sp::ex_compound_bare(opcode));
}

fn read_oid(body: &[u8]) -> Option<i32> {
    commons::network::PacketReader::new(body).read_i32()
}

/// The store and trade checks every compound packet opens with: the message,
/// then `fail` (F112). False when the step may go on.
fn refused(world: &mut World, client_id: u32, player: i32, fail: Vec<u8>) -> bool {
    let message = if helpers::player(world, player).is_some_and(|p| p.store_type != 0) {
        sm_ids::YOU_CANNOT_DO_THAT_WHILE_IN_A_PRIVATE_STORE_OR_PRIVATE_WORKSHOP
    } else if crate::game_loop::character::requests::is_processing_transaction(world, player)
        || crate::game_loop::character::requests::is_processing_request(world, player)
    {
        sm_ids::YOU_CANNOT_USE_THIS_SYSTEM_DURING_TRADING_PRIVATE_STORE_AND_WORKSHOP_SETUP
    } else {
        return false;
    };
    helpers::send_sm_bare_to_client(world, client_id, message);
    helpers::send_to_client(world, client_id, fail);
    true
}

/// `CompoundRequest.getItemOne/Two()`: the item id behind a slot, if the
/// player still holds it.
fn item_id(world: &World, player: i32, object_id: i32) -> Option<i32> {
    world
        .objects
        .get_component::<Inventory>(&player)?
        .by_object_id(object_id)
        .map(|it| it.item_id)
}

fn is_stackable(world: &World, item_id: i32) -> bool {
    world
        .data
        .item_data
        .get(item_id)
        .is_some_and(|t| t.is_stackable)
}

/// The same item in both slots is allowed only for a stack of two or more.
fn same_item_twice(world: &World, player: i32, one: i32, two: i32, item_id: i32) -> bool {
    one == two
        && (!is_stackable(world, item_id)
            || world
                .objects
                .get_component::<Inventory>(&player)
                .map_or(0, |inv| inv.count_of(item_id))
                < 2)
}

/// `player.addRequest(new CompoundRequest(player))`: refused while any item
/// window, this one included, is open.
fn add_request(world: &mut World, player: i32, request: CompoundRequest) -> bool {
    if helpers::has_item_request(world, player) {
        return false;
    }
    world.objects.add_components(&player, request);
    true
}

fn remove_request(world: &mut World, player: i32) {
    world.objects.remove_component::<CompoundRequest>(&player);
}

fn request(world: &World, player: i32) -> Option<CompoundRequest> {
    world
        .objects
        .get_component::<CompoundRequest>(&player)
        .copied()
}

/// `RequestNewEnchantPushOne` (ex 0xF4): the first slot, which opens the
/// request.
pub(crate) fn handle_push_one(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(oid) = read_oid(body) else {
        return;
    };
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let fail = sp::ex_compound_bare(opcodes::EX_ENCHANT_ONE_FAIL);
    if refused(world, client_id, player, fail) {
        return;
    }
    if !add_request(
        world,
        player,
        CompoundRequest {
            item_one: oid,
            ..Default::default()
        },
    ) {
        send_bare(world, client_id, opcodes::EX_ENCHANT_ONE_FAIL);
        return;
    }
    let ok = item_id(world, player, oid)
        .is_some_and(|id| world.data.combination_items.has_first_slot(id));
    if !ok {
        send_bare(world, client_id, opcodes::EX_ENCHANT_ONE_FAIL);
        remove_request(world, player);
        return;
    }
    send_bare(world, client_id, opcodes::EX_ENCHANT_ONE_OK);
}

/// `RequestNewEnchantPushTwo` (ex 0xF6): the second slot.
pub(crate) fn handle_push_two(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(oid) = read_oid(body) else {
        return;
    };
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let fail = sp::ex_compound_bare(opcodes::EX_ENCHANT_TWO_FAIL);
    if refused(world, client_id, player, fail) {
        return;
    }
    let Some(req) = request(world, player).filter(|r| !r.processing) else {
        send_bare(world, client_id, opcodes::EX_ENCHANT_TWO_FAIL);
        return;
    };
    if let Some(r) = world.objects.get_component_mut::<CompoundRequest>(&player) {
        r.item_two = oid;
    }
    let (Some(one), Some(two)) = (
        item_id(world, player, req.item_one),
        item_id(world, player, oid),
    ) else {
        send_bare(world, client_id, opcodes::EX_ENCHANT_TWO_FAIL);
        return;
    };
    if same_item_twice(world, player, req.item_one, oid, one)
        || world.data.combination_items.by_slots(one, two).is_none()
    {
        send_bare(world, client_id, opcodes::EX_ENCHANT_TWO_FAIL);
        return;
    }
    send_bare(world, client_id, opcodes::EX_ENCHANT_TWO_OK);
}

/// `RequestNewEnchantRemoveOne` / `RemoveTwo` (ex 0xF5 / 0xF7): empty a slot
/// that holds this item.
fn remove(world: &mut World, client_id: u32, body: &[u8], first: bool) {
    let Some(oid) = read_oid(body) else {
        return;
    };
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let (fail_op, ok_op) = if first {
        (
            opcodes::EX_ENCHANT_ONE_REMOVE_FAIL,
            opcodes::EX_ENCHANT_ONE_REMOVE_OK,
        )
    } else {
        (
            opcodes::EX_ENCHANT_TWO_REMOVE_FAIL,
            opcodes::EX_ENCHANT_TWO_REMOVE_OK,
        )
    };
    if refused(world, client_id, player, sp::ex_compound_bare(fail_op)) {
        return;
    }
    let Some(req) = request(world, player).filter(|r| !r.processing) else {
        send_bare(world, client_id, fail_op);
        return;
    };
    let slot = if first { req.item_one } else { req.item_two };
    if slot != oid || item_id(world, player, slot).is_none() {
        send_bare(world, client_id, fail_op);
        return;
    }
    if let Some(r) = world.objects.get_component_mut::<CompoundRequest>(&player) {
        if first {
            r.item_one = 0;
        } else {
            r.item_two = 0;
        }
    }
    send_bare(world, client_id, ok_op);
}

pub(crate) fn handle_remove_one(world: &mut World, client_id: u32, body: &[u8]) {
    remove(world, client_id, body, true);
}

pub(crate) fn handle_remove_two(world: &mut World, client_id: u32, body: &[u8]) {
    remove(world, client_id, body, false);
}

/// `RequestNewEnchantClose` (ex 0xF8).
pub(crate) fn handle_close(world: &mut World, client_id: u32, _body: &[u8]) {
    if let Some(player) = world.player_oid(client_id) {
        remove_request(world, player);
    }
}

/// `RequestNewEnchantRetryToPutItems` (ex 0xFA): both slots at once, after a
/// result, to go again.
pub(crate) fn handle_retry_to_put_items(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = commons::network::PacketReader::new(body);
    let (Some(first), Some(second)) = (r.read_i32(), r.read_i32()) else {
        return;
    };
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let fail = sp::ex_compound_bare(opcodes::EX_ENCHANT_RETRY_TO_PUT_ITEM_FAIL);
    if refused(world, client_id, player, fail) {
        return;
    }
    if !add_request(
        world,
        player,
        CompoundRequest {
            item_one: first,
            item_two: second,
            processing: false,
        },
    ) {
        send_bare(world, client_id, opcodes::EX_ENCHANT_RETRY_TO_PUT_ITEM_FAIL);
        return;
    }
    let ok = match (
        item_id(world, player, first),
        item_id(world, player, second),
    ) {
        (Some(one), Some(two)) => world.data.combination_items.by_slots(one, two).is_some(),
        _ => false,
    };
    if !ok {
        send_bare(world, client_id, opcodes::EX_ENCHANT_RETRY_TO_PUT_ITEM_FAIL);
        remove_request(world, player);
        return;
    }
    send_bare(world, client_id, opcodes::EX_ENCHANT_RETRY_TO_PUT_ITEM_OK);
}

/// `RequestNewEnchantTry` (ex 0xF9): one of each slot goes, and the roll
/// decides which reward comes.
pub(crate) fn handle_try(world: &mut World, client_id: u32, _body: &[u8]) {
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    if refused(world, client_id, player, sp::ex_enchant_fail(0, 0)) {
        return;
    }
    let Some(req) = request(world, player).filter(|r| !r.processing) else {
        helpers::send_to_client(world, client_id, sp::ex_enchant_fail(0, 0));
        return;
    };
    if let Some(r) = world.objects.get_component_mut::<CompoundRequest>(&player) {
        r.processing = true;
    }
    let (Some(one), Some(two)) = (
        item_id(world, player, req.item_one),
        item_id(world, player, req.item_two),
    ) else {
        helpers::send_to_client(world, client_id, sp::ex_enchant_fail(0, 0));
        remove_request(world, player);
        return;
    };
    let combination = world.data.combination_items.by_slots(one, two).cloned();
    let Some(combination) =
        combination.filter(|_| !same_item_twice(world, player, req.item_one, req.item_two, one))
    else {
        helpers::send_to_client(world, client_id, sp::ex_enchant_fail(one, two));
        remove_request(world, player);
        return;
    };

    let mut changes = Vec::new();
    if let Some(c1) =
        crate::game_loop::items::destroy_with_message(world, client_id, player, req.item_one, 1)
    {
        changes.push(c1);
        if let Some(c2) =
            crate::game_loop::items::destroy_with_message(world, client_id, player, req.item_two, 1)
        {
            changes.push(c2);
            // `Rnd.nextDouble() * 100 <= chance`.
            let success = world.roll_f64() * 100.0 <= f64::from(combination.chance);
            let reward = if success {
                combination.on_success
            } else {
                combination.on_failure
            };
            // `addItem(REWARD, id, count, null, true)`: "You have obtained",
            // then the item with its inventory update.
            if let Some(reward) = reward {
                if reward.count > 1 {
                    helpers::send_sm_to_client(
                        world,
                        client_id,
                        sm_ids::YOU_HAVE_OBTAINED_S2_S1,
                        &[
                            sp::SmParam::ItemName(reward.item_id),
                            sp::SmParam::Long(reward.count),
                        ],
                    );
                } else {
                    helpers::send_sm_to_client(
                        world,
                        client_id,
                        sm_ids::YOU_HAVE_OBTAINED_S1,
                        &[sp::SmParam::ItemName(reward.item_id)],
                    );
                }
                if let Some(added) =
                    crate::game_loop::character::inventory::add_inventory_item_changes(
                        world,
                        player,
                        reward.item_id,
                        reward.count,
                    )
                {
                    crate::game_loop::character::inventory::send_inventory_update(
                        world, player, added,
                    );
                }
            }
            let pkt = match (success, reward) {
                (true, Some(reward)) => sp::ex_enchant_sucess(reward.item_id),
                _ => sp::ex_enchant_fail(one, two),
            };
            helpers::send_to_client(world, client_id, pkt);
        }
    }
    // Java ends with one `InventoryUpdate` for both slots, after the ones the
    // destroys sent.
    if !changes.is_empty() {
        crate::game_loop::character::inventory::send_inventory_update(world, player, changes);
    }
    remove_request(world, player);
}

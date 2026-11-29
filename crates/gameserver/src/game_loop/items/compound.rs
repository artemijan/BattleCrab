//! The compound window: Java's `CompoundRequest` and the seven requests
//! 0xD0:0xF6–0xFC (`RequestNewEnchantPushOne`, `RemoveOne`, `PushTwo`,
//! `RemoveTwo`, `Close`, `Try`, `RetryToPutItems`). The pairs are
//! `data::combination_items_data`.
//!
//! The client opens the window itself. Putting the first item in opens the
//! request when a pair starts with it; the second item must complete a
//! pair. The try rolls the pair's chance, gives the success or failure
//! reward, then takes both items and the commission. The retry puts both
//! items back in at once, for another try.
//!
//! Java quirks kept:
//! - The removes, the second push and the try answer their store and
//!   busy checks with `ExEnchantOneFail`, whatever was asked.
//! - Putting the first item in while any item request is open, this one
//!   included, is refused and leaves the open one as it was.
//! - The second push keeps the item it was given even when it refuses it,
//!   and keeps the request open. A remove of the first item then leaves
//!   the request open on that second item.
//! - The retry does not check the same item twice, the second push and the
//!   try do.
//! - The try gives the reward before it takes anything, and answers
//!   `ExEnchantSucess` with the reward on a failure too. When the first
//!   item cannot be taken, the reward stays and nothing else is taken.
//! - The reward's enchant is set even on a stack it joins.
//! - After the takes, one more `InventoryUpdate` lists the reward and both
//!   items again, in `HashMap` order.
//! - The commission is checked with "Not enough adena" against the adena
//!   in the bag, then taken with "You have spent $s1 adena.".
//! - A pair with no reward of the rolled type throws in Java after the
//!   request is marked processing: the window then refuses everything but
//!   the close. None in the dist lacks one.
//!
//! Differences:
//! - The over-capacity drop of `Player.addItem` is not ported, as for
//!   every other item grant.
//!
//! SKIP(census):
//! - The announce leg (`ExItemAnnounce` type 8): no dist pair has
//!   `announce`. It is ported, but unreachable.
//! - `isUsing` (`Player.isProcessingItem`), as for every request.

use commons::network::PacketReader;
use commons::system_messages::SmParam;

use crate::data::combination_items_data::CombinationItem;
use crate::data::item_data::ADENA_ID;
use crate::game_loop::character::inventory;
use crate::game_loop::helpers::{
    self, player_of, send_sm_bare_to_client, send_sm_to_client, send_to_client,
};
use crate::model::components::commerce::CompoundRequest;
use crate::model::inventory::{Inventory, ItemChange, ItemInstance};
use crate::network::server_packets::{self as sp, opcodes, sm_ids};
use crate::world::World;

/// `request.getItemOne()` / `getItemTwo()`: the item in the bag, `None` for
/// object id 0 or an item that left.
fn item(world: &World, player: i32, object_id: i32) -> Option<ItemInstance> {
    world
        .objects
        .get_component::<Inventory>(&player)
        .and_then(|inv| inv.by_object_id(object_id))
        .copied()
}

fn is_stackable(world: &World, item_id: i32) -> bool {
    world
        .data
        .item_data
        .get(item_id)
        .is_some_and(|t| t.is_stackable)
}

fn request(world: &World, player: i32) -> Option<CompoundRequest> {
    world
        .objects
        .get_component::<CompoundRequest>(&player)
        .copied()
}

fn remove_request(world: &mut World, player: i32) {
    world.objects.remove_component::<CompoundRequest>(&player);
}

fn set_request(world: &mut World, player: i32, request: CompoundRequest) {
    world.objects.add_components(&player, request);
}

fn answer(world: &World, client_id: u32, opcode: i16) {
    send_to_client(world, client_id, sp::ex_compound_answer(opcode));
}

/// The store and busy checks every request but the close starts with,
/// answered with `fail`. `true` when refused.
fn refused(world: &World, client_id: u32, player: i32, fail: i16) -> bool {
    let sm = if helpers::is_in_store_mode(world, player) {
        sm_ids::YOU_CANNOT_DO_THAT_WHILE_IN_A_PRIVATE_STORE_OR_PRIVATE_WORKSHOP
    } else if helpers::is_processing_transaction(world, player)
        || crate::game_loop::npc::fake_player::is_processing_request(world, player)
    {
        sm_ids::YOU_CANNOT_USE_THIS_SYSTEM_DURING_TRADING_PRIVATE_STORE_AND_WORKSHOP_SETUP
    } else {
        return false;
    };
    send_sm_bare_to_client(world, client_id, sm);
    answer(world, client_id, fail);
    true
}

/// The same object put in twice, unless it is a stack of two or more.
fn same_item_twice(world: &World, player: i32, one: &ItemInstance, two: &ItemInstance) -> bool {
    one.object_id == two.object_id
        && (!is_stackable(world, one.item_id)
            || inventory::count_of(world, player, one.item_id) < 2)
}

fn pair_of(world: &World, one: &ItemInstance, two: &ItemInstance) -> Option<CombinationItem> {
    world
        .data
        .combination_items
        .by_slots(
            one.item_id,
            one.enchant_level,
            two.item_id,
            two.enchant_level,
        )
        .cloned()
}

fn read_oid(body: &[u8]) -> Option<i32> {
    PacketReader::new(body).read_i32()
}

/// `RequestNewEnchantPushOne` (0xF6): `d objectId`.
pub(crate) fn handle_push_one(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(player) = player_of(world, client_id) else {
        return;
    };
    let Some(object_id) = read_oid(body) else {
        return;
    };
    if refused(world, client_id, player, opcodes::EX_ENCHANT_ONE_FAIL) {
        return;
    }
    // `addRequest`: `canWorkWith` refuses next to any item request.
    if helpers::has_item_request(world, player) {
        return answer(world, client_id, opcodes::EX_ENCHANT_ONE_FAIL);
    }
    set_request(
        world,
        player,
        CompoundRequest {
            item_one: object_id,
            ..Default::default()
        },
    );
    let starts_pair = item(world, player, object_id).is_some_and(|one| {
        world
            .data
            .combination_items
            .has_first_slot(one.item_id, one.enchant_level)
    });
    if !starts_pair {
        answer(world, client_id, opcodes::EX_ENCHANT_ONE_FAIL);
        return remove_request(world, player);
    }
    answer(world, client_id, opcodes::EX_ENCHANT_ONE_OK);
}

/// `RequestNewEnchantPushTwo` (0xF8): `d objectId`.
pub(crate) fn handle_push_two(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(player) = player_of(world, client_id) else {
        return;
    };
    let Some(object_id) = read_oid(body) else {
        return;
    };
    if refused(world, client_id, player, opcodes::EX_ENCHANT_ONE_FAIL) {
        return;
    }
    let Some(mut req) = request(world, player).filter(|r| !r.processing) else {
        return answer(world, client_id, opcodes::EX_ENCHANT_TWO_FAIL);
    };
    req.item_two = object_id;
    set_request(world, player, req);
    let (Some(one), Some(two)) = (
        item(world, player, req.item_one),
        item(world, player, req.item_two),
    ) else {
        return answer(world, client_id, opcodes::EX_ENCHANT_TWO_FAIL);
    };
    if same_item_twice(world, player, &one, &two) || pair_of(world, &one, &two).is_none() {
        return answer(world, client_id, opcodes::EX_ENCHANT_TWO_FAIL);
    }
    send_to_client(world, client_id, sp::ex_enchant_two_ok());
}

/// `RequestNewEnchantRemoveOne` (0xF7) and `RemoveTwo` (0xF9): `d
/// objectId`.
fn remove(world: &mut World, client_id: u32, body: &[u8], first: bool) {
    let Some(player) = player_of(world, client_id) else {
        return;
    };
    let Some(object_id) = read_oid(body) else {
        return;
    };
    let (fail, ok) = if first {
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
    if refused(world, client_id, player, opcodes::EX_ENCHANT_ONE_FAIL) {
        return;
    }
    let Some(mut req) = request(world, player).filter(|r| !r.processing) else {
        return answer(world, client_id, fail);
    };
    let (slot, other) = if first {
        (req.item_one, req.item_two)
    } else {
        (req.item_two, req.item_one)
    };
    if item(world, player, slot).is_none_or(|it| it.object_id != object_id) {
        return answer(world, client_id, fail);
    }
    if first {
        req.item_one = 0;
    } else {
        req.item_two = 0;
    }
    if item(world, player, other).is_none() {
        remove_request(world, player);
    } else {
        set_request(world, player, req);
    }
    answer(world, client_id, ok);
}

pub(crate) fn handle_remove_one(world: &mut World, client_id: u32, body: &[u8]) {
    remove(world, client_id, body, true);
}

pub(crate) fn handle_remove_two(world: &mut World, client_id: u32, body: &[u8]) {
    remove(world, client_id, body, false);
}

/// `RequestNewEnchantClose` (0xFA).
pub(crate) fn handle_close(world: &mut World, client_id: u32) {
    if let Some(player) = player_of(world, client_id) {
        remove_request(world, player);
    }
}

/// `RequestNewEnchantRetryToPutItems` (0xFC): `d first, d second`.
pub(crate) fn handle_retry(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(player) = player_of(world, client_id) else {
        return;
    };
    let mut r = PacketReader::new(body);
    let (Some(first), Some(second)) = (r.read_i32(), r.read_i32()) else {
        return;
    };
    let fail = opcodes::EX_ENCHANT_RETRY_TO_PUT_ITEMS_FAIL;
    if refused(world, client_id, player, fail) {
        return;
    }
    if helpers::has_item_request(world, player) {
        return answer(world, client_id, fail);
    }
    set_request(
        world,
        player,
        CompoundRequest {
            item_one: first,
            item_two: second,
            processing: false,
        },
    );
    let pair = match (item(world, player, first), item(world, player, second)) {
        (Some(one), Some(two)) => pair_of(world, &one, &two),
        _ => None,
    };
    if pair.is_none() {
        answer(world, client_id, fail);
        return remove_request(world, player);
    }
    answer(world, client_id, opcodes::EX_ENCHANT_RETRY_TO_PUT_ITEMS_OK);
}

/// `Player.addItem(REWARD, id, count, enchant, null, true)`: the "You have
/// obtained" line, the item with its enchant and its `InventoryUpdate`.
/// Returns the object ids it touched.
fn add_reward(
    world: &mut World,
    client_id: u32,
    player: i32,
    item_id: i32,
    count: i64,
    enchant: i32,
) -> Vec<i32> {
    if count <= 0 || world.data.item_data.get(item_id).is_none() {
        return Vec::new();
    }
    let (sm, params) = if count > 1 {
        if enchant > 0 {
            (
                sm_ids::YOU_HAVE_OBTAINED_S1_S2_X_S3,
                vec![
                    SmParam::Int(enchant),
                    SmParam::ItemName(item_id),
                    SmParam::Long(count),
                ],
            )
        } else {
            (
                sm_ids::YOU_HAVE_OBTAINED_S1_X_S2,
                vec![SmParam::ItemName(item_id), SmParam::Long(count)],
            )
        }
    } else {
        (
            sm_ids::YOU_HAVE_OBTAINED_S1,
            vec![SmParam::ItemName(item_id)],
        )
    };
    send_sm_to_client(world, client_id, sm, &params);
    let Some(added) = inventory::add_inventory_item_tracked(world, player, item_id, count) else {
        tracing::warn!("compound: object-id pool exhausted, dropping {item_id}x{count}");
        return Vec::new();
    };
    if let Some(inv) = world.objects.get_component_mut::<Inventory>(&player) {
        for &(oid, _) in &added {
            inv.set_enchant_level(oid, enchant);
        }
    }
    let changes = inventory::added_changes(world, player, &added);
    inventory::send_inventory_update(world, player, changes);
    added.iter().map(|&(oid, _)| oid).collect()
}

/// `RequestNewEnchantTry` (0xFB).
pub(crate) fn handle_try(world: &mut World, client_id: u32) {
    let Some(player) = player_of(world, client_id) else {
        return;
    };
    if refused(world, client_id, player, opcodes::EX_ENCHANT_ONE_FAIL) {
        return;
    }
    let Some(mut req) = request(world, player).filter(|r| !r.processing) else {
        return send_to_client(world, client_id, sp::ex_enchant_fail(0, 0));
    };
    req.processing = true;
    set_request(world, player, req);
    let fail = |world: &mut World, packet: Vec<u8>| {
        send_to_client(world, client_id, packet);
        remove_request(world, player);
    };
    let (Some(one), Some(two)) = (
        item(world, player, req.item_one),
        item(world, player, req.item_two),
    ) else {
        return fail(world, sp::ex_enchant_fail(0, 0));
    };
    let ids_fail = sp::ex_enchant_fail(one.item_id, two.item_id);
    if same_item_twice(world, player, &one, &two) {
        return fail(world, ids_fail);
    }
    let Some(pair) = pair_of(world, &one, &two) else {
        return fail(world, ids_fail);
    };
    if pair.commission > inventory::adena(world, player) {
        fail(world, ids_fail);
        return send_sm_bare_to_client(world, client_id, sm_ids::YOU_DO_NOT_HAVE_ENOUGH_ADENA);
    }
    let success = world.roll_f64() * 100.0 <= f64::from(pair.chance);
    // Java throws here on a missing reward, the request left processing.
    let Some(reward) = pair.reward(success) else {
        return;
    };
    let added = if reward.id == 0 {
        Vec::new()
    } else {
        add_reward(
            world,
            client_id,
            player,
            reward.id,
            i64::from(reward.count),
            reward.enchant,
        )
    };
    send_to_client(
        world,
        client_id,
        sp::ex_enchant_success(reward.id, reward.enchant),
    );
    if success
        && pair.announce
        && let Some(created) = added.first().and_then(|&oid| item(world, player, oid))
    {
        let name = crate::game_loop::character::client_settings::announce_name(world, player);
        world.broadcast_to_all_online(&sp::ex_item_announce(
            sp::ITEM_ANNOUNCE_COMPOUND,
            &name,
            created.item_id,
            created.enchant_level,
        ));
    }
    let took = inventory::destroy_item_with_message(world, client_id, player, one.object_id, 1)
        .is_some()
        && inventory::destroy_item_with_message(world, client_id, player, two.object_id, 1)
            .is_some()
        && (pair.commission <= 0
            || inventory::destroy_item_by_item_id(
                world,
                client_id,
                player,
                ADENA_ID,
                pair.commission,
                true,
            ));
    if took {
        let mut entries: Vec<(i32, ItemChange)> = Vec::new();
        let mut put = |oid: i32, change: ItemChange| match entries.iter_mut().find(|e| e.0 == oid) {
            Some(slot) => slot.1 = change,
            None => entries.push((oid, change)),
        };
        for &oid in &added {
            if let Some(it) = item(world, player, oid) {
                put(oid, ItemChange::Modified(it));
            }
        }
        for taken in [one, two] {
            match item(world, player, taken.object_id) {
                Some(now) if is_stackable(world, now.item_id) && now.count > 0 => {
                    put(taken.object_id, ItemChange::Modified(now))
                }
                _ => put(taken.object_id, ItemChange::Removed(taken)),
            }
        }
        let order =
            crate::data::pet_data::java_hash_insertion_order(entries.iter().map(|e| e.0).collect());
        let changes = order
            .into_iter()
            .filter_map(|oid| entries.iter().find(|e| e.0 == oid).map(|e| e.1))
            .collect();
        inventory::send_inventory_update(world, player, changes);
    }
    remove_request(world, player);
}

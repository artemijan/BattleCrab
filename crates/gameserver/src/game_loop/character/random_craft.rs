//! Random craft: Java `PlayerRandomCraft`, `clientpackets/randomcraft` and
//! `RequestCreateSlotProbList`. Extracting items earns craft points;
//! 20,000,000 make a full point, and a full point pays for a refresh, which
//! draws five rewards. A make pays the fee and gives one of the five at
//! random.
//!
//! The state is per character, in `character_random_craft`, restored at load
//! and stored with every save, whatever `RandomCraftEnabled` says.
//!
//! The rewards are drawn from the server-wide [`RandomCraftDeck`]: one roll
//! per draw, then the shuffled rewards in turn until one's chance beats it,
//! the deck reshuffled at its end.
//!
//! Java quirks kept:
//! - A character with no row starts with an empty list; once stored, the
//!   list is five slots, the unset ones item 0.
//! - A refresh sends `ExCraftInfo` before and after spending its point, and
//!   never draws an item the list shows, even one in a slot being replaced.
//! - A make on a list shorter than five (none yet, or just made) takes the
//!   fee, then throws: the request stays held, so the refresh, the make and
//!   the extraction do nothing until the next login. A make on an item 0
//!   slot takes the fee and gives nothing.
//! - Locking a slot is not refused while a request is held, and locking a
//!   locked slot charges again without resetting its count.
//! - The extraction sums its points and fee in `int`, wrapping. An item
//!   with no extraction row is destroyed for nothing beside others that
//!   have one. `ExCraftInfo` goes out twice on success, and on a failed fee
//!   too.
//! - `CreateSlotProbList` answers whatever `RandomCraftEnabled` says, and
//!   truncates the chance to a whole percent before scaling it.
//! - `ModifyCraftPoints` adds points with the system off.
//!
//! Not kept:
//! - Java loops forever when no reward's chance beats the roll, or when
//!   every reward is already listed; the port then leaves the slot as it
//!   was, or unfilled.
//! - The extraction destroys in object id order, where Java's hash map has
//!   its own.

use std::collections::BTreeMap;

use commons::network::PacketReader;

use crate::data::item_data::{ADENA_ID, LCOIN_ID};
use crate::data::random_craft_data::RandomCraftDeck;
use crate::db::RandomCraftRow;
use crate::game_loop::character::inventory;
use crate::game_loop::helpers::{send_sm_to_player, send_to_client, send_to_player};
use crate::model::components::commerce::EnchantRequest;
use crate::model::components::player::{RandomCraft, RandomCraftSlot};
use crate::network::server_packets::{self as sp, SmParam, sm_ids};
use crate::world::World;

/// `MAX_FULL_CRAFT_POINTS`.
const MAX_FULL_CRAFT_POINTS: i32 = 99;
/// `MAX_CRAFT_POINTS`: the points to a full point.
const MAX_CRAFT_POINTS: i32 = 20_000_000;
/// The refreshes a drawn reward stays locked.
const LOCK_LEFT: i32 = 20;
/// `ExRequestRandomCraftLockSlot.LOCK_PRICE`, in L-Coins, by locked count.
const LOCK_PRICE: [i64; 3] = [100, 500, 1000];
/// Sayha's Blessing, two of them the refresh after a full point is earned.
const SAYHA_BLESSING: i32 = 91641;

/// `PlayerRandomCraft.store`'s row: a missing slot stores as item 0 with 20
/// refreshes left.
pub(crate) fn row(rc: &RandomCraft) -> RandomCraftRow {
    let mut slots = [(0, 0, false, LOCK_LEFT); 5];
    for (slot, s) in slots.iter_mut().zip(&rc.rewards) {
        *slot = (s.item_id, s.count, s.locked, s.lock_left);
    }
    RandomCraftRow {
        full_points: rc.full_points,
        points: rc.points,
        sayha_roll: rc.sayha_roll,
        slots,
    }
}

fn craft(world: &World, oid: i32) -> Option<&RandomCraft> {
    world.objects.get_component::<RandomCraft>(&oid)
}

fn craft_mut(world: &mut World, oid: i32) -> Option<&mut RandomCraft> {
    world.objects.get_component_mut::<RandomCraft>(&oid)
}

fn info_packet(rc: &RandomCraft) -> Vec<u8> {
    sp::ex_craft_info(rc.full_points, rc.points, rc.sayha_roll)
}

fn random_info_packet(rc: &RandomCraft) -> Vec<u8> {
    let slots: Vec<_> = rc
        .rewards
        .iter()
        .map(|s| (s.item_id, s.count, s.locked, s.lock_left))
        .collect();
    sp::ex_craft_random_info(&slots)
}

fn send_info(world: &World, client_id: u32, oid: i32) {
    if let Some(rc) = craft(world, oid) {
        send_to_client(world, client_id, info_packet(rc));
    }
}

fn send_random_info(world: &World, client_id: u32, oid: i32) {
    if let Some(rc) = craft(world, oid) {
        send_to_client(world, client_id, random_info_packet(rc));
    }
}

/// `hasItemRequest() || hasRequest(RandomCraftRequest.class)`.
fn busy(world: &World, oid: i32) -> bool {
    world.objects.has_component::<EnchantRequest>(&oid)
        || craft(world, oid).is_none_or(|rc| rc.request_held)
}

/// The gate every request but the slot chances opens with.
fn gate(world: &World, client_id: u32) -> Option<i32> {
    if !world.cfg.random_craft.enabled {
        return None;
    }
    world.player_oid(client_id)
}

/// `addFullCraftPoints`, unbroadcast.
fn add_full_points(rc: &mut RandomCraft, value: i32) {
    rc.full_points = rc
        .full_points
        .wrapping_add(value)
        .min(MAX_FULL_CRAFT_POINTS);
    if rc.points >= MAX_CRAFT_POINTS {
        rc.points = 0;
    }
    if value > 0 {
        rc.sayha_roll = true;
    }
}

/// `addCraftPoints`: the points, any full points they make, the message and
/// `ExCraftInfo`.
pub(crate) fn add_craft_points(world: &mut World, oid: i32, value: i32) {
    let Some(rc) = craft_mut(world, oid) else {
        return;
    };
    if rc.points.wrapping_sub(1) < MAX_CRAFT_POINTS {
        rc.points = rc.points.wrapping_add(value);
    }
    let full = rc.points / MAX_CRAFT_POINTS;
    rc.points = rc.points.wrapping_sub(MAX_CRAFT_POINTS.wrapping_mul(full));
    add_full_points(rc, full);
    if rc.full_points >= MAX_FULL_CRAFT_POINTS {
        rc.points = MAX_CRAFT_POINTS;
    }
    let info = info_packet(rc);
    send_sm_to_player(
        world,
        oid,
        sm_ids::CRAFT_POINTS_S1,
        &[SmParam::Long(i64::from(value))],
    );
    send_to_player(world, oid, info);
}

/// `Collections.shuffle`.
fn shuffle(world: &World, order: &mut [i32]) {
    for i in (1..order.len()).rev() {
        let j = world.roll(i as i32 + 1) as usize;
        order.swap(i, j);
    }
}

/// `RandomCraftData.getNewReward`: one roll, then the deck in turn until a
/// reward's chance beats it. `None` with no reward, or none able to.
fn draw(world: &mut World) -> Option<RandomCraftSlot> {
    let data = &world.data.random_craft;
    if data.is_empty() {
        return None;
    }
    if world.random_craft_deck.order.is_empty() {
        let mut order = data.reward_ids();
        shuffle(world, &mut order);
        world.random_craft_deck = RandomCraftDeck { order, index: -1 };
    }
    let random = world.roll_f64() * 100.0;
    let data = &world.data.random_craft;
    if data
        .reward_ids()
        .iter()
        .all(|&id| data.reward_chance(id) <= random)
    {
        return None;
    }
    loop {
        let size = world.random_craft_deck.order.len() as i32;
        if world.random_craft_deck.index == size - 1 {
            let mut order = world.data.random_craft.reward_ids();
            shuffle(world, &mut order);
            world.random_craft_deck = RandomCraftDeck { order, index: -1 };
        }
        let deck = &mut world.random_craft_deck;
        deck.index += 1;
        let id = deck.order[deck.index as usize];
        let Some(reward) = world.data.random_craft.reward(id) else {
            continue;
        };
        if random < reward.chance {
            return Some(RandomCraftSlot {
                item_id: reward.item_id,
                count: reward.count,
                locked: false,
                lock_left: LOCK_LEFT,
            });
        }
    }
}

/// `PlayerRandomCraft.getNewReward`: a draw the list does not show.
fn new_reward(world: &mut World, oid: i32) -> Option<RandomCraftSlot> {
    let listed: Vec<i32> = craft(world, oid)?
        .rewards
        .iter()
        .map(|s| s.item_id)
        .collect();
    if world
        .data
        .random_craft
        .reward_ids()
        .iter()
        .all(|id| listed.contains(id))
    {
        return None;
    }
    loop {
        let reward = draw(world)?;
        if !listed.contains(&reward.item_id) {
            return Some(reward);
        }
    }
}

/// `ExRequestRandomCraftInfo`.
pub(crate) fn handle_info(world: &mut World, client_id: u32, _body: &[u8]) {
    let Some(oid) = gate(world, client_id) else {
        return;
    };
    send_random_info(world, client_id, oid);
}

/// `ExRequestRandomCraftRefresh` (`PlayerRandomCraft.refresh`): a full
/// point and the fee for five new rewards, the locked ones kept a refresh
/// less.
pub(crate) fn handle_refresh(world: &mut World, client_id: u32, _body: &[u8]) {
    let Some(oid) = gate(world, client_id) else {
        return;
    };
    if busy(world, oid) || craft(world, oid).is_none_or(|rc| rc.full_points <= 0) {
        return;
    }
    let fee = i64::from(world.cfg.random_craft.refresh_fee);
    if !inventory::destroy_item_by_item_id(world, client_id, oid, ADENA_ID, fee, true) {
        return;
    }
    send_info(world, client_id, oid);
    send_to_client(world, client_id, sp::ex_craft_random_refresh());
    let sayha = {
        let Some(rc) = craft_mut(world, oid) else {
            return;
        };
        rc.full_points -= 1;
        std::mem::take(&mut rc.sayha_roll)
    };
    if sayha {
        inventory::give_reward(world, client_id, oid, SAYHA_BLESSING, 2);
    }
    send_info(world, client_id, oid);
    for i in 0..5 {
        let Some(slot) = craft(world, oid).map(|rc| rc.rewards.get(i).copied()) else {
            return;
        };
        match slot {
            Some(s) if s.locked => {
                if let Some(s) = craft_mut(world, oid).and_then(|rc| rc.rewards.get_mut(i)) {
                    s.lock_left -= 1;
                    if s.lock_left <= 0 {
                        s.locked = false;
                    }
                }
            }
            Some(_) => {
                if let Some(reward) = new_reward(world, oid)
                    && let Some(s) = craft_mut(world, oid).and_then(|rc| rc.rewards.get_mut(i))
                {
                    *s = reward;
                }
            }
            None => {
                if let Some(reward) = new_reward(world, oid)
                    && let Some(rc) = craft_mut(world, oid)
                {
                    rc.rewards.push(reward);
                }
            }
        }
    }
    send_random_info(world, client_id, oid);
}

/// `ExRequestRandomCraftMake` (`PlayerRandomCraft.make`): the fee for one
/// of the five rewards at random; the list empties.
pub(crate) fn handle_make(world: &mut World, client_id: u32, _body: &[u8]) {
    let Some(oid) = gate(world, client_id) else {
        return;
    };
    if busy(world, oid) {
        return;
    }
    let fee = i64::from(world.cfg.random_craft.create_fee);
    if !inventory::destroy_item_by_item_id(world, client_id, oid, ADENA_ID, fee, true) {
        return;
    }
    let made = world.roll(5) as usize;
    let Some(rc) = craft_mut(world, oid) else {
        return;
    };
    let Some(made) = rc.rewards.get(made).copied() else {
        rc.request_held = true;
        return;
    };
    rc.rewards.clear();
    if made.count > 0 {
        inventory::give_reward(world, client_id, oid, made.item_id, made.count);
        if world.data.random_craft.is_announce(made.item_id) {
            let name = crate::game_loop::character::client_settings::announce_name(world, oid);
            world.broadcast_to_all_online(&sp::ex_item_announce(
                sp::ITEM_ANNOUNCE_RANDOM_CRAFT,
                &name,
                made.item_id,
                0,
            ));
        }
    }
    send_to_client(
        world,
        client_id,
        sp::ex_craft_random_make(made.item_id, made.count),
    );
    send_random_info(world, client_id, oid);
}

/// `ExRequestRandomCraftLockSlot`: up to three slots, for 100, 500 and
/// 1,000 L-Coins.
pub(crate) fn handle_lock_slot(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(id) = PacketReader::new(body).read_i32() else {
        return;
    };
    let Some(oid) = gate(world, client_id) else {
        return;
    };
    let Some(rc) = craft(world, oid) else {
        return;
    };
    if !(0..5).contains(&id) || id as usize >= rc.rewards.len() {
        return;
    }
    let locked = rc.rewards.iter().filter(|s| s.locked).count();
    if locked >= 3 {
        return;
    }
    let price = LOCK_PRICE[locked.min(2)];
    let Some(lcoin) = inventory::carried_item(world, oid, LCOIN_ID) else {
        return;
    };
    if inventory::count_of(world, oid, LCOIN_ID) < price
        || inventory::destroy_item_with_message(world, client_id, oid, lcoin, price).is_none()
    {
        return;
    }
    if let Some(s) = craft_mut(world, oid).and_then(|rc| rc.rewards.get_mut(id as usize)) {
        s.locked = true;
    }
    send_to_client(world, client_id, sp::ex_craft_random_lock_slot());
    send_random_info(world, client_id, oid);
}

/// `ExRequestRandomCraftExtract`: items for craft points, at their fee.
pub(crate) fn handle_extract(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = PacketReader::new(body);
    let Some(size) = r.read_i32() else {
        return;
    };
    let mut items: BTreeMap<i32, i64> = BTreeMap::new();
    for _ in 0..size {
        let (Some(item_oid), Some(count)) = (r.read_i32(), r.read_i64()) else {
            return;
        };
        if count > 0 {
            items.insert(item_oid, count);
        }
    }
    let Some(oid) = gate(world, client_id) else {
        return;
    };
    if busy(world, oid) {
        return;
    }
    let mut points: i32 = 0;
    let mut fee: i32 = 0;
    let mut to_destroy = Vec::new();
    for (&item_oid, &count) in &items {
        let held = world
            .objects
            .get_component::<crate::model::inventory::Inventory>(&oid)
            .and_then(|inv| inv.by_object_id(item_oid))
            .map(|item| (item.item_id, item.count));
        let Some((item_id, held_count)) = held else {
            send_to_client(world, client_id, sp::ex_craft_extract());
            continue;
        };
        if count > held_count {
            continue;
        }
        to_destroy.push((item_oid, count));
        let data = &world.data.random_craft;
        points = (i64::from(points)).wrapping_add(data.points(item_id).wrapping_mul(count)) as i32;
        fee = (i64::from(fee)).wrapping_add(data.fee(item_id).wrapping_mul(count)) as i32;
    }
    if points < 1 || fee < 0 {
        return;
    }
    if inventory::destroy_item_by_item_id(world, client_id, oid, ADENA_ID, i64::from(fee), true) {
        for (item_oid, count) in to_destroy {
            inventory::destroy_item_with_message(world, client_id, oid, item_oid, count);
        }
        add_craft_points(world, oid, points);
    }
    send_info(world, client_id, oid);
    send_to_client(world, client_id, sp::ex_craft_extract());
}

/// `RequestCreateSlotProbList`: a slot's reward and its chance; nothing
/// for a slot past the list.
pub(crate) fn handle_slot_prob_list(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(slot) = PacketReader::new(body).read_i32() else {
        return;
    };
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    let Some(reward) = usize::try_from(slot)
        .ok()
        .and_then(|i| craft(world, oid)?.rewards.get(i).copied())
    else {
        return;
    };
    let chance = world.data.random_craft.reward_chance(reward.item_id) as i32 * 1_000_000;
    send_to_client(
        world,
        client_id,
        sp::create_slot_prob_list(slot, reward.item_id, reward.count, chance),
    );
}

//! The Salvation clan shop: `RequestExPledgeItemList` (ex 0x149) and
//! `RequestExPledgeItemBuy` (ex 0x14F) over `ClanShopData`. Prices are in
//! adena and fame. A product is locked until the clan reaches its level.
//!
//! Java quirk kept: the weight and slot checks multiply by the product's
//! `TradeItem` count, which is always 0. Weight therefore checks 0 (refused
//! only when the buyer is already overweight); a stackable product needs one
//! free slot, and a non-stackable product needs none.

use crate::game_loop::character::inventory;
use crate::game_loop::character::player_info::broadcast_user_info;
use crate::game_loop::helpers::{send_sm_to_client, send_to_client};
use crate::game_loop::stats::weight::{validate_capacity, validate_weight};
use crate::model::Player;
use crate::network::server_packets::{self, SmParam, sm_ids};
use crate::world::World;
use commons::network::PacketReader;

const ADENA_ID: i32 = 57;

/// `ExPledgeItemBuy` results.
pub(crate) const BUY_SUCCESS: i32 = 0;
pub(crate) const BUY_INVALID: i32 = 1;
pub(crate) const BUY_LOCKED: i32 = 2;
pub(crate) const BUY_REQUIREMENTS_NOT_MET: i32 = 3;

/// `RequestExPledgeItemList` (ex 0x149): the product list, for any member.
pub(crate) fn handle_item_list(world: &mut World, client_id: u32) {
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    let Some(clan_id) = world
        .objects
        .get_component::<Player>(&oid)
        .map(|p| p.clan_id)
    else {
        return;
    };
    let Some(clan) = world.clans.get(&clan_id) else {
        return;
    };
    let pkt = server_packets::ex_pledge_item_list(clan.level, &world.data.clan_shop, &world.data);
    send_to_client(world, client_id, pkt);
}

/// `RequestExPledgeItemBuy` (ex 0x14F): `count` lots of one product.
pub(crate) fn handle_item_buy(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = PacketReader::new(body);
    let (Some(item_id), Some(count)) = (r.read_i32(), r.read_i32()) else {
        return;
    };
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    let result = buy(world, client_id, oid, item_id, count);
    send_to_client(world, client_id, server_packets::ex_pledge_item_buy(result));
}

fn buy(world: &mut World, client_id: u32, oid: i32, item_id: i32, count: i32) -> i32 {
    let Some(p) = world.objects.get_component::<Player>(&oid) else {
        return BUY_INVALID;
    };
    let fame = p.fame;
    let Some(clan) = world.clans.get(&p.clan_id) else {
        return BUY_INVALID;
    };
    if !(1..=10_000).contains(&count) {
        return BUY_INVALID;
    }
    let Some(product) = world.data.clan_shop.product(item_id).cloned() else {
        return BUY_INVALID;
    };
    if clan.level < product.clan_level {
        return BUY_LOCKED;
    }
    let Some(template) = world.data.item_data.get(item_id) else {
        return BUY_INVALID;
    };
    // The `TradeItem` count is 0 (see the module doc).
    let trade_count = 0i64;
    let slots = if template.is_stackable {
        1
    } else {
        trade_count * i64::from(count)
    };
    let weight = i64::from(template.weight) * trade_count * i64::from(count);
    if !validate_weight(world, oid, weight) || !validate_capacity(world, oid, slots) {
        return BUY_REQUIREMENTS_NOT_MET;
    }
    let adena_cost = product.adena * i64::from(count);
    let fame_cost = product.fame * count;
    if inventory::adena(world, oid) < adena_cost || fame < fame_cost {
        return BUY_REQUIREMENTS_NOT_MET;
    }
    // `reduceAdena(FEE, …, true)`: the adena update, then "S1 adena
    // disappeared".
    if product.adena > 0 {
        inventory::take_items(world, client_id, oid, ADENA_ID, adena_cost);
        send_sm_to_client(
            world,
            client_id,
            sm_ids::S1_ADENA_DISAPPEARED,
            &[SmParam::Long(adena_cost)],
        );
    }
    if product.fame > 0 {
        if let Some(p) = world.objects.get_component_mut::<Player>(&oid) {
            p.fame -= fame_cost;
        }
        broadcast_user_info(world, oid);
    }
    // `addItem(BUY, …, true)`: "You have obtained", then the inventory update.
    let total = i64::from(product.count * count);
    if total > 1 {
        send_sm_to_client(
            world,
            client_id,
            sm_ids::YOU_HAVE_OBTAINED_S2_S1,
            &[SmParam::ItemName(item_id), SmParam::Long(total)],
        );
    } else {
        send_sm_to_client(
            world,
            client_id,
            sm_ids::YOU_HAVE_OBTAINED_S1,
            &[SmParam::ItemName(item_id)],
        );
    }
    if let Some(changes) = inventory::add_inventory_item_changes(world, oid, item_id, total) {
        inventory::send_inventory_update(world, oid, changes);
    }
    BUY_SUCCESS
}

use crate::game_loop::character::inventory;
use crate::game_loop::character::player_info::broadcast_user_info;
use crate::game_loop::helpers::{player_and_ints, send_sm_to_client, send_to_client};
use crate::game_loop::stats::weight::{slots_needed, validate_capacity, validate_weight};
use crate::game_loop::world::World;
use data::model::Player;
use network::server_packets::{self, SmParam, sm_ids};

const ADENA_ID: i32 = 57;

pub(crate) const BUY_SUCCESS: i32 = 0;
pub(crate) const BUY_INVALID: i32 = 1;
pub(crate) const BUY_LOCKED: i32 = 2;
pub(crate) const BUY_REQUIREMENTS_NOT_MET: i32 = 3;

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

pub(crate) fn handle_item_buy(world: &mut World, client_id: u32, body: &[u8]) {
    let Some((oid, [item_id, count])) = player_and_ints(world, client_id, body) else {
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
    let total = i64::from(product.count) * i64::from(count);
    let slots = slots_needed(world, oid, item_id, total);
    let weight = i64::from(template.weight) * total;
    if !validate_weight(world, oid, weight) || !validate_capacity(world, oid, slots) {
        return BUY_REQUIREMENTS_NOT_MET;
    }
    let adena_cost = product.adena.saturating_mul(i64::from(count));
    let fame_cost = product.fame.saturating_mul(count);
    if inventory::adena(world, oid) < adena_cost || fame < fame_cost {
        return BUY_REQUIREMENTS_NOT_MET;
    }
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
        crate::game_loop::siege::set_fame_clamped(world, oid, |f| f - fame_cost);
        broadcast_user_info(world, oid);
    }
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
        inventory::send_inventory_update(world, oid, &changes);
    }
    BUY_SUCCESS
}

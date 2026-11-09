//! The probability windows (`RequestCreateItemProbList`,
//! `RequestVariationProbList`, `RequestUpgradeSystemProbList`,
//! `RequestCombinationProbList`, `RequestUpgradeProb`).
//!
//! Java quirks kept: the box list shows each product's `min` count and
//! `minEnchant`, with a zero chance; an unknown or non-etc item answers with
//! empty lists. The variation list takes the first bag item of the target's
//! id, and Java's `getVariation` null (no mineral) throws, so the port
//! answers nothing there.

use commons::network::PacketReader;

use crate::data::item_data::kinds::ItemKind;
use crate::game_loop::helpers;
use crate::model::inventory::Inventory;
use crate::network::server_packets as sp;
use crate::world::World;

/// `RequestCreateItemProbList`.
pub(crate) fn handle_create_item(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(item_id) = PacketReader::new(body).read_i32() else {
        return;
    };
    if world.player_oid(client_id).is_none() {
        return;
    }
    let mut guaranteed = Vec::new();
    let mut random = Vec::new();
    if let Some(t) = world.data.item_data.get(item_id)
        && t.kind == ItemKind::Etc
    {
        for p in &t.capsuled_items {
            let row = (p.item_id, p.min_enchant, p.min);
            if p.chance == 100_000 {
                guaranteed.push(row);
            } else {
                random.push(row);
            }
        }
    }
    helpers::send_to_client(
        world,
        client_id,
        sp::create_item_prob_list(item_id, &guaranteed, &random),
    );
}

/// `RequestVariationProbList`.
pub(crate) fn handle_variation(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = PacketReader::new(body);
    let (Some(refinery_id), Some(target_item_id)) = (r.read_i32(), r.read_i32()) else {
        return;
    };
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let held = world
        .objects
        .get_component::<Inventory>(&player)
        .is_some_and(|inv| inv.items().iter().any(|i| i.item_id == target_item_id));
    if !held {
        return;
    }
    let Some(variation) = world.data.variations.variation(refinery_id, target_item_id) else {
        return;
    };
    let groups = [0, 1, 2].map(|order| variation.option_chances(order));
    helpers::send_to_client(
        world,
        client_id,
        sp::variation_prob_list(refinery_id, target_item_id, &groups),
    );
}

/// `RequestUpgradeSystemProbList`.
pub(crate) fn handle_upgrade_system(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = PacketReader::new(body);
    let (Some(kind), Some(upgrade_id)) = (r.read_i32(), r.read_i32()) else {
        return;
    };
    if world.player_oid(client_id).is_none() {
        return;
    }
    let Some(holder) = world
        .data
        .equipment_upgrade_normal
        .upgrades
        .get(&upgrade_id)
    else {
        return;
    };
    let packet =
        sp::ex_upgrade_system_prob_list(kind, upgrade_id, holder.chance, holder.bonus_chance);
    helpers::send_to_client(world, client_id, packet);
}

/// `RequestCombinationProbList`.
pub(crate) fn handle_combination(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = PacketReader::new(body);
    let (Some(one), Some(two)) = (r.read_i32(), r.read_i32()) else {
        return;
    };
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let Some(inv) = world.objects.get_component::<Inventory>(&player) else {
        return;
    };
    let (Some(a), Some(b)) = (inv.by_object_id(one), inv.by_object_id(two)) else {
        return;
    };
    let Some(item) = world.data.combination_items.by_slots(
        a.item_id,
        a.enchant_level,
        b.item_id,
        b.enchant_level,
    ) else {
        return;
    };
    let packet = sp::combination_prob_list(one, two, item.chance);
    helpers::send_to_client(world, client_id, packet);
}

/// `RequestUpgradeProb`: a known upgrade answers Java's fixed 100.
pub(crate) fn handle_upgrade_prob(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(upgrade_id) = PacketReader::new(body).read_i32() else {
        return;
    };
    if world.player_oid(client_id).is_none()
        || world.data.equipment_upgrade.get(upgrade_id).is_none()
    {
        return;
    }
    helpers::send_to_client(world, client_id, sp::ex_upgrade_prob(upgrade_id, 100.0));
}

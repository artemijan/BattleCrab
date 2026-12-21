//! Crystallization: `RequestCrystallizeEstimate` opens the estimate (and the
//! `InCrystallize` state), `RequestCrystallizeItem` melts the item into its
//! crystals and the rolled extras, `RequestCrystallizeItemCancel` closes the
//! estimate. Rewards come from `ItemCrystallizationData`.

use crate::data::item_crystallization::ChanceItem;
use crate::game_loop::character::inventory;
use crate::game_loop::helpers::{send_action_failed, send_sm_bare_to_client, send_sm_to_client};
use crate::model::Player;
use crate::model::components::player::InCrystallize;
use crate::model::components::skills::SkillBook;
use crate::model::inventory::{Inventory, ItemChange};
use crate::network::server_packets::{self, SmParam, sm_ids};
use crate::world::World;

/// The `Crystallize` common skill (`CommonSkill.CRYSTALLIZE`).
const CRYSTALLIZE_SKILL_ID: i32 = 248;

fn read(body: &[u8]) -> Option<(i32, i64)> {
    let mut r = commons::network::PacketReader::new(body);
    Some((r.read_i32()?, r.read_i64()?))
}

fn skill_level(world: &World, player: i32) -> i32 {
    world
        .objects
        .get_component::<SkillBook>(&player)
        .and_then(|b| b.0.get(&CRYSTALLIZE_SKILL_ID).copied())
        .unwrap_or(0)
}

fn in_crystallize(world: &World, player: i32) -> bool {
    world.objects.has_component::<InCrystallize>(&player)
}

fn in_store_mode(world: &World, player: i32) -> bool {
    world
        .objects
        .get_component::<Player>(&player)
        .is_some_and(|p| p.store_type != 0)
}

fn punish_count(world: &mut World, player: i32, object_id: i32) {
    crate::game_loop::moderation::punishment::illegal_action(
        world,
        player,
        &format!("[RequestCrystallizeItem] count <= 0! ban! oid: {object_id} owner: {player}"),
    );
}

/// The item facts both requests read.
struct Facts {
    item_id: i32,
    count: i64,
    enchant: i32,
    shadow_or_timed: bool,
    hero: bool,
    augmented: bool,
}

fn facts(world: &World, player: i32, object_id: i32) -> Option<Facts> {
    let item = world
        .objects
        .get_component::<Inventory>(&player)?
        .by_object_id(object_id)?;
    let t = world.data.item_data.get(item.item_id)?;
    Some(Facts {
        item_id: item.item_id,
        count: item.count,
        enchant: item.enchant_level,
        shadow_or_timed: crate::game_loop::items::item_mana::is_shadow_item(item.mana_left)
            || item.time > 0,
        hero: t.is_hero_item(),
        augmented: item.is_augmented(),
    })
}

/// `!item.getTemplate().isCrystallizable() || crystalCount <= 0 || NONE`.
fn crystallizable(world: &World, item_id: i32) -> bool {
    world
        .data
        .item_data
        .get(item_id)
        .is_some_and(|t| t.is_crystallizable())
}

/// The per-grade skill gate (D 1 … S 5, R 6).
fn skill_enough(world: &World, item_id: i32, level: i32) -> bool {
    world
        .data
        .item_data
        .get(item_id)
        .is_some_and(|t| level >= t.crystal_type.required_crystallize_level())
}

/// Java `getCrystallizationRewards(item)`.
fn rewards(world: &World, item_id: i32, enchant: i32) -> Vec<ChanceItem> {
    let Some(t) = world.data.item_data.get(item_id) else {
        return Vec::new();
    };
    world.data.item_crystallization.rewards(
        item_id,
        t.crystal_type.crystal_item_id().unwrap_or(0),
        i64::from(t.crystal_count_at(enchant)),
    )
}

fn skill_too_low(world: &World, client_id: u32) {
    send_sm_bare_to_client(
        world,
        client_id,
        sm_ids::YOU_MAY_NOT_CRYSTALLIZE_THIS_ITEM_YOUR_CRYSTALLIZATION_SKILL_LEVEL_IS_TOO_LOW,
    );
    send_action_failed(world, client_id);
}

/// `RequestCrystallizeEstimate`.
pub(crate) fn handle_request_crystallize_estimate(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let Some((object_id, count)) = read(body) else {
        return;
    };
    if in_crystallize(world, player) {
        return;
    }
    if count < 1 {
        punish_count(world, player, object_id);
        return;
    }
    if in_store_mode(world, player) {
        send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::WHILE_OPERATING_A_PRIVATE_STORE_OR_WORKSHOP_YOU_CANNOT_DISCARD_DESTROY_OR_TRADE_AN_ITEM,
        );
        return;
    }
    let level = skill_level(world, player);
    if level <= 0 {
        skill_too_low(world, client_id);
        return;
    }
    let allow_augmented = world.cfg.character.alt_allow_augment_destroy;
    let Some(f) = facts(world, player, object_id)
        .filter(|f| !f.shadow_or_timed && !f.hero && (allow_augmented || !f.augmented))
    else {
        send_action_failed(world, client_id);
        return;
    };
    if !crystallizable(world, f.item_id) {
        send_action_failed(world, client_id);
        return;
    }
    if !super::item_lock::can_manipulate(world, player, f.item_id) {
        crate::game_loop::helpers::send_message(world, client_id, "You cannot use this item.");
        return;
    }
    if !skill_enough(world, f.item_id, level) {
        skill_too_low(world, client_id);
        return;
    }
    let rewards = rewards(world, f.item_id, f.enchant);
    if rewards.is_empty() {
        send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::CRYSTALLIZATION_CANNOT_BE_PROCEEDED_BECAUSE_THERE_ARE_NO_ITEMS_REGISTERED,
        );
        return;
    }
    world.objects.add_components(&player, InCrystallize);
    crate::game_loop::helpers::send_to_client(
        world,
        client_id,
        server_packets::ex_get_crystalizing_estimation(&rewards),
    );
}

/// `RequestCrystallizeItemCancel`.
pub(crate) fn handle_request_crystallize_item_cancel(world: &mut World, client_id: u32) {
    if let Some(player) = world.player_oid(client_id) {
        world.objects.remove_component::<InCrystallize>(&player);
    }
}

/// `RequestCrystallizeItem`: needs the estimate open; melts `count` of the
/// item and rolls every reward.
pub(crate) fn handle_request_crystallize_item(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let Some((object_id, count)) = read(body) else {
        return;
    };
    if count < 1 {
        punish_count(world, player, object_id);
        return;
    }
    if in_store_mode(world, player) || !in_crystallize(world, player) {
        send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::WHILE_OPERATING_A_PRIVATE_STORE_OR_WORKSHOP_YOU_CANNOT_DISCARD_DESTROY_OR_TRADE_AN_ITEM,
        );
        return;
    }
    let level = skill_level(world, player);
    if level <= 0 {
        skill_too_low(world, client_id);
        return;
    }
    let allow_augmented = world.cfg.character.alt_allow_augment_destroy;
    let Some(f) =
        facts(world, player, object_id).filter(|f| !f.hero && (allow_augmented || !f.augmented))
    else {
        send_action_failed(world, client_id);
        return;
    };
    let count = count.min(f.count);
    if f.shadow_or_timed {
        send_action_failed(world, client_id);
        return;
    }
    if !crystallizable(world, f.item_id) {
        send_sm_bare_to_client(world, client_id, sm_ids::THIS_ITEM_CANNOT_BE_CRYSTALLIZED);
        return;
    }
    if !super::item_lock::can_manipulate(world, player, f.item_id) {
        send_sm_bare_to_client(world, client_id, sm_ids::THIS_ITEM_CANNOT_BE_CRYSTALLIZED);
        return;
    }
    if !skill_enough(world, f.item_id, level) {
        skill_too_low(world, client_id);
        return;
    }
    let rewards = rewards(world, f.item_id, f.enchant);
    if rewards.is_empty() {
        send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::CRYSTALLIZATION_CANNOT_BE_PROCEEDED_BECAUSE_THERE_ARE_NO_ITEMS_REGISTERED,
        );
        return;
    }
    let equipped = world
        .objects
        .get_component::<Inventory>(&player)
        .is_some_and(|inv| inv.paperdoll_slot_of(object_id).is_some());
    if equipped {
        super::equip::unequip_if_worn(world, client_id, player, object_id);
        super::equip::send_equip_line(world, client_id, f.item_id, f.enchant, false);
    }
    let Some(removed) = inventory::remove_inventory_item_change(world, player, object_id, count)
    else {
        return;
    };
    inventory::send_inventory_update(world, player, vec![removed]);
    for reward in rewards {
        if world.roll_f64() * 100.0 >= reward.chance {
            continue;
        }
        let Some(added) =
            inventory::add_inventory_item_tracked(world, player, reward.id, reward.count)
        else {
            continue;
        };
        let changes: Vec<ItemChange> = inventory::added_changes(world, player, &added);
        inventory::send_inventory_update(world, player, changes);
        send_sm_to_client(
            world,
            client_id,
            sm_ids::YOU_HAVE_EARNED_S2_S1_S,
            &[SmParam::ItemName(reward.id), SmParam::Long(reward.count)],
        );
    }
    send_sm_to_client(
        world,
        client_id,
        sm_ids::S1_HAS_BEEN_CRYSTALLIZED,
        &[SmParam::ItemName(f.item_id)],
    );
    crate::game_loop::character::player_info::broadcast_user_info(world, player);
    world.objects.remove_component::<InCrystallize>(&player);
}

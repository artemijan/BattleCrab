//! Crystallization: `RequestCrystallizeEstimate` (0xD0:0x91),
//! `RequestCrystallizeItemCancel` (0xD0:0x92) and `RequestCrystallizeItem`
//! (0x2F), with `Player._inCrystallize` as the [`InCrystallize`] marker.
//!
//! The client asks for the estimate first; it opens the window and sets the
//! flag, and only a flagged player may crystallize. The crystallize clears
//! it, and so does the cancel.
//!
//! `ItemCrystallizationData.getCrystallizationRewards`: this dist's
//! `CrystallizableItems.xml` carries no templates and no items, so every item
//! yields the basic reward, its grade's crystal at 100% times the
//! enchant-aware `Item.getCrystalCount()`.
//!
//! As Java writes it:
//! - the two requests check in different orders, with different answers: an
//!   uncrystallizable item is a bare `ActionFailed` on the estimate and 2171
//!   on the crystallize, an unmanipulable one "You cannot use this item." and
//!   2171;
//! - the estimate returns silently while the flag is set, and its store/flag
//!   test (1065) can then never fire on the flag;
//! - a grade with no `getCrystalTypePlus` case (EVENT) passes the skill
//!   gate;
//! - the crystals go in through `Inventory.addItem`, which sends no
//!   `InventoryUpdate`; the destroyed item's update and the closing
//!   `broadcastUserInfo` are all the client gets;
//! - an EVENT-grade item's crystal id is 0, where Java's `addItem` returns
//!   null and the message throws; nothing is given here.

use commons::network::PacketReader;
use commons::system_messages::SmParam;

use crate::data::item_data::kinds::CrystalType;
use crate::game_loop::character::inventory;
use crate::game_loop::helpers::{self, send_action_failed, send_sm_bare_to_client, send_to_client};
use crate::model::components::player::InCrystallize;
use crate::model::components::skills::SkillBook;
use crate::model::inventory::Inventory;
use crate::network::server_packets::{self, sm_ids};
use crate::world::World;

/// The `Crystallize` common skill (`CommonSkill.CRYSTALLIZE`).
const CRYSTALLIZE_SKILL_ID: i32 = 248;

/// `ItemChanceHolder`: item id, chance (percent), count.
type Reward = (i32, f64, i64);

fn read_request(body: &[u8]) -> Option<(i32, i64)> {
    let mut r = PacketReader::new(body);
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

fn set_in_crystallize(world: &mut World, player: i32, value: bool) {
    if value {
        world.objects.add_components(&player, InCrystallize);
    } else {
        world.objects.remove_component::<InCrystallize>(&player);
    }
}

/// The item's facts the checks read.
struct Held {
    item_id: i32,
    count: i64,
    enchant: i32,
    shadow: bool,
    time_limited: bool,
    hero: bool,
    augmented: bool,
}

fn held(world: &World, player: i32, item_oid: i32) -> Option<Held> {
    let inv = world.objects.get_component::<Inventory>(&player)?;
    let it = inv.by_object_id(item_oid)?;
    let t = world.data.item_data.get(it.item_id);
    Some(Held {
        item_id: it.item_id,
        count: it.count,
        enchant: it.enchant_level,
        shadow: crate::game_loop::items::item_mana::is_shadow_item(it.mana_left),
        time_limited: t.is_some_and(|t| t.is_time_limited()),
        hero: t.is_some_and(|t| t.is_hero_item()),
        augmented: inv.is_augmented(item_oid),
    })
}

/// `isCrystallizable() && getCrystalCount() > 0 && getCrystalType() != NONE`
/// on the template.
fn crystallizable(world: &World, item_id: i32) -> bool {
    world
        .data
        .item_data
        .get(item_id)
        .is_some_and(|t| t.crystal_type != CrystalType::None && t.crystal_count > 0)
}

fn grade_allows(world: &World, item_id: i32, level: i32) -> bool {
    world
        .data
        .item_data
        .get(item_id)
        .is_none_or(|t| level >= t.crystal_type.required_crystallize_level())
}

/// `getCrystallizationRewards(item)` with no crystallization data: the
/// grade's crystal, 100%, `getCrystalCount()` at the item's enchant.
fn rewards(world: &World, item_id: i32, enchant: i32) -> Vec<Reward> {
    let Some(t) = world.data.item_data.get(item_id) else {
        return Vec::new();
    };
    vec![(
        t.crystal_type.crystal_item_id().unwrap_or(0),
        100.0,
        i64::from(t.crystal_count_at(enchant)),
    )]
}

fn punish_count(world: &mut World, player: i32, item_oid: i32) {
    let name = helpers::player_name_or_empty(world, player);
    crate::game_loop::moderation::punishment::illegal_action(
        world,
        player,
        &format!("[RequestCrystallizeItem] count <= 0! ban! oid: {item_oid} owner: {name}"),
    );
}

fn refuse_skill(world: &mut World, client_id: u32) {
    send_sm_bare_to_client(
        world,
        client_id,
        sm_ids::YOU_MAY_NOT_CRYSTALLIZE_THIS_ITEM_YOUR_CRYSTALLIZATION_SKILL_LEVEL_IS_TOO_LOW,
    );
    send_action_failed(world, client_id);
}

fn store_mode(world: &World, player: i32) -> bool {
    helpers::is_in_store_mode(world, player)
}

/// `RequestCrystallizeEstimate`: object id, count.
pub(crate) fn handle_crystallize_estimate(world: &mut World, client_id: u32, body: &[u8]) {
    let Some((item_oid, count)) = read_request(body) else {
        return;
    };
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    if in_crystallize(world, player) {
        return;
    }
    if count < 1 {
        punish_count(world, player, item_oid);
        return;
    }
    if store_mode(world, player) || in_crystallize(world, player) {
        send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::WHILE_OPERATING_A_PRIVATE_STORE_OR_WORKSHOP_YOU_CANNOT_DISCARD_DESTROY_OR_TRADE_AN_ITEM,
        );
        return;
    }
    let level = skill_level(world, player);
    if level <= 0 {
        refuse_skill(world, client_id);
        return;
    }
    let allow_augmented = world.cfg.character.alt_allow_augment_destroy;
    let Some(item) = held(world, player, item_oid)
        .filter(|h| !(h.shadow || h.time_limited || h.hero || (!allow_augmented && h.augmented)))
    else {
        send_action_failed(world, client_id);
        return;
    };
    if !crystallizable(world, item.item_id) {
        send_action_failed(world, client_id);
        tracing::warn!(
            "player {player}: tried to crystallize item {}",
            item.item_id
        );
        return;
    }
    if !inventory::can_manipulate(world, player, item.item_id) {
        helpers::send_message(world, client_id, "You cannot use this item.");
        return;
    }
    if !grade_allows(world, item.item_id, level) {
        refuse_skill(world, client_id);
        return;
    }
    let rewards = rewards(world, item.item_id, item.enchant);
    if rewards.is_empty() {
        send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::ANGEL_NEVIT_S_DESCENT_BONUS_TIME_S1,
        );
        return;
    }
    set_in_crystallize(world, player, true);
    send_to_client(
        world,
        client_id,
        server_packets::ex_get_crystalizing_estimation(&rewards),
    );
}

/// `RequestCrystallizeItemCancel`.
pub(crate) fn handle_crystallize_cancel(world: &mut World, client_id: u32) {
    if let Some(player) = world.player_oid(client_id) {
        set_in_crystallize(world, player, false);
    }
}

/// `RequestCrystallizeItem`: object id, count.
pub(crate) fn handle_request_crystallize_item(world: &mut World, client_id: u32, body: &[u8]) {
    let Some((item_oid, mut count)) = read_request(body) else {
        return;
    };
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    if count < 1 {
        punish_count(world, player, item_oid);
        return;
    }
    if store_mode(world, player) || !in_crystallize(world, player) {
        send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::WHILE_OPERATING_A_PRIVATE_STORE_OR_WORKSHOP_YOU_CANNOT_DISCARD_DESTROY_OR_TRADE_AN_ITEM,
        );
        return;
    }
    let level = skill_level(world, player);
    if level <= 0 {
        refuse_skill(world, client_id);
        return;
    }
    let allow_augmented = world.cfg.character.alt_allow_augment_destroy;
    let Some(item) =
        held(world, player, item_oid).filter(|h| !(h.hero || (!allow_augmented && h.augmented)))
    else {
        send_action_failed(world, client_id);
        return;
    };
    count = count.min(item.count);
    if item.shadow || item.time_limited {
        send_action_failed(world, client_id);
        return;
    }
    if !crystallizable(world, item.item_id)
        || !inventory::can_manipulate(world, player, item.item_id)
    {
        send_sm_bare_to_client(world, client_id, sm_ids::THIS_ITEM_CANNOT_BE_CRYSTALLIZED);
        return;
    }
    if !grade_allows(world, item.item_id, level) {
        refuse_skill(world, client_id);
        return;
    }
    let rewards = rewards(world, item.item_id, item.enchant);
    if rewards.is_empty() {
        send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::ANGEL_NEVIT_S_DESCENT_BONUS_TIME_S1,
        );
        return;
    }

    let equipped = world
        .objects
        .get_component::<Inventory>(&player)
        .is_some_and(|inv| inv.paperdoll_slot_of(item_oid).is_some());
    if equipped {
        crate::game_loop::items::equip::unequip_if_worn(world, client_id, player, item_oid);
        crate::game_loop::items::equip::send_equip_line(
            world,
            client_id,
            item.item_id,
            item.enchant,
            false,
        );
    }
    let Some(removed) = inventory::remove_inventory_item_change(world, player, item_oid, count)
    else {
        return;
    };
    inventory::send_inventory_update(world, player, vec![removed]);

    for (reward_id, chance, reward_count) in rewards {
        if world.roll_f64() * 100.0 < chance && reward_id != 0 {
            let _ = inventory::add_inventory_item(world, player, reward_id, reward_count);
            helpers::send_sm_to_client(
                world,
                client_id,
                sm_ids::YOU_HAVE_OBTAINED_S1_X_S2,
                &[SmParam::ItemName(reward_id), SmParam::Long(reward_count)],
            );
        }
    }
    helpers::send_sm_to_client(
        world,
        client_id,
        sm_ids::S1_HAS_BEEN_CRYSTALLIZED,
        &[SmParam::ItemName(item.item_id)],
    );
    crate::game_loop::character::player_info::broadcast_user_info(world, player);
    set_in_crystallize(world, player, false);
}

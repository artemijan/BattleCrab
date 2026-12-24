//! The Dimensional Merchant's item mailbox (`character_premium_items`):
//! `ExGetPremiumItemList` shows it, `RequestWithDrawPremiumItem` takes from it.

use crate::game_loop::helpers::{send_sm_bare_to_client, send_to_client};
use crate::model::components::social::PremiumItems;
use crate::model::inventory::Inventory;
use crate::network::server_packets::{self, sm_ids};
use crate::world::World;

/// The merchant's `getDimensonalItem` event: the list, or "no more items".
pub(crate) fn show_list(world: &World, client_id: u32, player: i32) {
    match world.objects.get_component::<PremiumItems>(&player) {
        Some(items) if !items.0.is_empty() => send_to_client(
            world,
            client_id,
            server_packets::ex_get_premium_item_list(&items.0),
        ),
        _ => send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::THERE_ARE_NO_MORE_DIMENSIONAL_ITEMS_TO_BE_FOUND,
        ),
    }
}

/// `EnterWorld`: `ExNotifyPremiumItem` when the mailbox holds anything.
pub(crate) fn on_enter_world(world: &World, client_id: u32, player: i32) {
    if world
        .objects
        .get_component::<PremiumItems>(&player)
        .is_some_and(|items| !items.0.is_empty())
    {
        send_to_client(world, client_id, server_packets::ex_notify_premium_item());
    }
}

/// `isInventoryUnder90(false)`: non-quest items at most 90 % of the limit.
pub(crate) fn inventory_under_90(world: &World, player: i32) -> bool {
    let size = world
        .objects
        .get_component::<Inventory>(&player)
        .map_or(0, |inv| inv.non_quest_size(&world.data.item_data));
    let limit = crate::game_loop::stats::weight::inventory_limit(world, player);
    size as f64 <= f64::from(limit) * 0.9
}

/// `RequestWithDrawPremiumItem`.
pub(crate) fn handle_request_withdraw_premium_item(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = commons::network::PacketReader::new(body);
    let (Some(item_num), Some(char_id), Some(count)) = (r.read_i32(), r.read_i32(), r.read_i64())
    else {
        return;
    };
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    if count < 1 {
        return;
    }
    let name = world
        .objects
        .get_component::<crate::model::Player>(&player)
        .map(|p| p.name.clone())
        .unwrap_or_default();
    if player != char_id {
        crate::game_loop::moderation::punishment::illegal_action(
            world,
            player,
            &format!("[RequestWithDrawPremiumItem] Incorrect owner, Player: {name}"),
        );
        return;
    }
    if world
        .objects
        .get_component::<PremiumItems>(&player)
        .is_none_or(|i| i.0.is_empty())
    {
        crate::game_loop::moderation::punishment::illegal_action(
            world,
            player,
            &format!(
                "[RequestWithDrawPremiumItem] Player: {name} try to get item with empty list!"
            ),
        );
        return;
    }
    let weight_penalty = world
        .objects
        .get_component::<crate::model::components::stats::WeightPenalty>(&player)
        .map_or(0, |w| w.level);
    if weight_penalty >= 3 || !inventory_under_90(world, player) {
        send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::YOU_CANNOT_RECEIVE_THE_DIMENSIONAL_ITEM_BECAUSE_YOU_HAVE_EXCEED_YOUR_INVENTORY_WEIGHT_QUANTITY_LIMIT,
        );
        return;
    }
    if crate::game_loop::character::requests::is_processing_transaction(world, player) {
        send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::YOU_CANNOT_RECEIVE_A_DIMENSIONAL_ITEM_DURING_AN_EXCHANGE,
        );
        return;
    }
    let Some(item) = world
        .objects
        .get_component::<PremiumItems>(&player)
        .and_then(|i| i.0.get(&item_num).cloned())
    else {
        return;
    };
    if item.count < count {
        return;
    }
    let left = item.count - count;
    give(world, client_id, player, item.item_id, count);
    if let Some(items) = world.objects.get_component_mut::<PremiumItems>(&player) {
        if left > 0 {
            if let Some(i) = items.0.get_mut(&item_num) {
                i.count = left;
            }
        } else {
            items.0.remove(&item_num);
        }
    }
    let _ = world.db.send(if left > 0 {
        crate::db::DbCommand::UpdatePremiumItem {
            char_id: player,
            item_num,
            count: left,
        }
    } else {
        crate::db::DbCommand::DeletePremiumItem {
            char_id: player,
            item_num,
        }
    });
    show_list(world, client_id, player);
}

/// `player.addItem(TRANSFER, itemId, count, target, true)`: the "You have
/// obtained" message, then the item, dropped at the player's feet when the
/// bag is now over its slot limit. Left: the herb arm (an `exImmediateEffect`
/// etc item is cast, not kept); no Dimensional Merchant item is a herb.
fn give(world: &mut World, client_id: u32, player: i32, item_id: i32, count: i64) {
    let Some(template) = world.data.item_data.get(item_id) else {
        return;
    };
    let casting = world
        .objects
        .has_component::<crate::model::components::combat::Casting>(&player);
    if !template.ex_immediate_effect || !casting {
        send_to_client(
            world,
            client_id,
            server_packets::obtained_item_sm(item_id, count),
        );
    }
    crate::game_loop::character::inventory::add_item_dropping_overflow(
        world, player, item_id, count,
    );
}

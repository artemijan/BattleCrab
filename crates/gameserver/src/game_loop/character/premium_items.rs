//! The premium (dimensional) item list, Java `Player._premiumItems`:
//! `character_premium_items` rows loaded at login, announced on enter-world
//! with `ExNotifyPremiumItem`, and spent by `RequestWithDrawPremiumItem`
//! (0xD0:0x4F). Rows reach the table from outside the server; it only
//! updates and deletes them.
//!
//! As Java writes it:
//! - a count below 1 is ignored, another owner's id or an empty list is a
//!   punished illegal action;
//! - an unknown item number or a count above the row's does nothing;
//! - the last withdrawal answers 2335 instead of the list.

use commons::network::PacketReader;

use crate::db::DbCommand;
use crate::game_loop::character::inventory;
use crate::game_loop::helpers::{self, send_sm_bare_to_client, send_to_client};
use crate::model::components::player::PremiumItems;
use crate::model::components::stats::WeightPenalty;
use crate::network::server_packets::{self, sm_ids};
use crate::world::World;

/// `new ExGetPremiumItemList(player)`.
fn list_packet(items: &PremiumItems) -> Vec<u8> {
    let rows: Vec<_> = items
        .0
        .iter()
        .map(|(&num, it)| (num, it.item_id, it.count, it.sender.as_str()))
        .collect();
    server_packets::ex_get_premium_item_list(&rows)
}

/// `RequestWithDrawPremiumItem`: item number, char id, count.
pub(crate) fn handle_withdraw_premium_item(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = PacketReader::new(body);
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
    let name = helpers::player_name_or_empty(world, player);
    let punish = |world: &mut World, message: String| {
        crate::game_loop::moderation::punishment::illegal_action(world, player, &message);
    };
    if player != char_id {
        punish(
            world,
            format!("[RequestWithDrawPremiumItem] Incorrect owner, Player: {name}"),
        );
        return;
    }
    let empty = world
        .objects
        .get_component::<PremiumItems>(&player)
        .is_none_or(|p| p.0.is_empty());
    if empty {
        punish(
            world,
            format!("[RequestWithDrawPremiumItem] Player: {name} try to get item with empty list!"),
        );
        return;
    }
    let penalty = world
        .objects
        .get_component::<WeightPenalty>(&player)
        .map_or(0, |w| w.level);
    if penalty >= 3 || !crate::game_loop::stats::weight::is_inventory_under_90(world, player, false)
    {
        send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::YOU_CANNOT_GET_THE_SPECIAL_ITEM_AS_YOUR_INVENTORY_IS_FILLED_FOR_MORE_THAN_95,
        );
        return;
    }
    if helpers::is_processing_transaction(world, player) {
        send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::ITEMS_FROM_GAME_ASSISTANTS_CANNOT_BE_EXCHANGED,
        );
        return;
    }
    let Some(item) = world
        .objects
        .get_component::<PremiumItems>(&player)
        .and_then(|p| p.0.get(&item_num).cloned())
    else {
        return;
    };
    if item.count < count {
        return;
    }
    let left = item.count - count;
    inventory::give_reward(world, client_id, player, item.item_id, count);
    if let Some(p) = world.objects.get_component_mut::<PremiumItems>(&player) {
        if left > 0 {
            if let Some(it) = p.0.get_mut(&item_num) {
                it.count = left;
            }
        } else {
            p.0.remove(&item_num);
        }
    }
    let _ = world.db.send(if left > 0 {
        DbCommand::UpdatePremiumItem {
            char_id: player,
            item_num,
            count: left,
        }
    } else {
        DbCommand::DeletePremiumItem {
            char_id: player,
            item_num,
        }
    });
    let Some(items) = world.objects.get_component::<PremiumItems>(&player) else {
        return;
    };
    if items.0.is_empty() {
        send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::THERE_ARE_NO_MORE_DIMENSIONAL_ITEMS_TO_BE_FOUND,
        );
    } else {
        let pkt = list_packet(items);
        send_to_client(world, client_id, pkt);
    }
}

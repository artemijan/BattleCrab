//! Blessing scrolls — Java `BlessingScrolls` (the item handler),
//! `BlessingItemRequest` and the four `RequestBlessOption*` packets.
//!
//! Using a scroll opens the blessing window (`ExOpenBlessOptionScroll`, with
//! `BlessingChance`). The client puts an item in (`RequestBlessOptionPutItem`),
//! then asks for the blessing (`RequestBlessOptionEnchant`). One scroll is
//! spent, and under `Rnd.get(100) < BlessingChance` the item becomes blessed
//! for good: the item-list `BLESSED` mask, its combat power counted as
//! `_blessCP`, and its `ON_BLESSING` skills (see
//! [`super::item_skills`]).
//!
//! Java quirks kept:
//! - Nothing checks that the item can be blessed: any item in the bag is
//!   taken, an etc item included.
//! - The handler's `addRequest` keeps an open request, so a second scroll
//!   used while the window is up opens it with the new scroll's id but still
//!   spends the first scroll's kind.
//! - The packets read their scroll by item id, the first stack of it in the
//!   bag. `RequestBlessOptionEnchant` needs the scroll id the client sent in
//!   the bag, then spends the request's scroll.
//! - An already blessed item spends nothing; 3 s later the client gets a
//!   success with scroll 0 and the window opened again.
//! - A failure answers with the scroll id and result `0`, the success code.
//! - A blessing within the `Player.ini` enchant announce range is broadcast
//!   with the enchant line and the firework (no `ExItemAnnounce`); outside it
//!   the player alone reads "<item> has been blessed.". The range is the
//!   armor one for an armor or jewel, the weapon one for anything else.
//! - A worn item blessed gets every `ON_BLESSING` row added with no level,
//!   enchant or condition check.
//! - The request lives until the window is cancelled; the enchant does not
//!   end it.
//!
//! The non-player branch of the handler (`THIS_ITEM_CANNOT_BE_TRANSFERRED_TO_A_GUARDIAN`)
//! is not reachable here: the pet window refuses every non-food item before
//! a handler runs.

use commons::network::PacketReader;
use commons::system_messages::SmParam;

use crate::data::item_data::kinds::ItemKind;
use crate::game_loop::character::inventory;
use crate::game_loop::character::player_info::broadcast_user_info;
use crate::game_loop::helpers::{
    player_name_or_empty, player_of, send_message, send_sm_bare_to_client, send_to_client as send,
    send_to_player,
};
use crate::game_loop::moderation::punishment;
use crate::model::components::commerce::{BlessingRequest, EnchantRequest};
use crate::model::inventory::Inventory;
use crate::network::server_packets::{self as sp, enchant_result, sm_ids};
use crate::scheduler::{ScheduledTask, ms_to_ticks};
use crate::world::World;

/// `BlessingScrolls.onItemUse` for a player: refused while casting or while
/// an item request (an enchant window) is open; otherwise the request is
/// added (an open one is kept) and the window opened for `scroll_item_id`.
pub(crate) fn open(world: &mut World, client_id: u32, player: i32, scroll_item_id: i32) {
    if world
        .objects
        .has_component::<crate::model::components::combat::Casting>(&player)
    {
        return;
    }
    if world.objects.has_component::<EnchantRequest>(&player) {
        send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::ANOTHER_ENCHANTMENT_IS_IN_PROGRESS_PLEASE_COMPLETE_THE_PREVIOUS_TASK_THEN_TRY_AGAIN,
        );
        return;
    }
    if !world.objects.has_component::<BlessingRequest>(&player) {
        world.objects.add_components(
            &player,
            BlessingRequest {
                scroll_item_id,
                processing: false,
            },
        );
    }
    let chance = world.cfg.rates.blessing_chance;
    send(
        world,
        client_id,
        sp::ex_open_bless_option_scroll(scroll_item_id, chance),
    );
}

/// `isProcessingTransaction() || isInStoreMode()`.
fn trading_or_in_store(world: &World, player: i32) -> bool {
    in_store_mode(world, player)
        || world
            .objects
            .has_component::<crate::model::components::social::PendingRequest>(&player)
        || world
            .objects
            .has_component::<crate::model::components::commerce::Trade>(&player)
}

/// `isInStoreMode()`.
fn in_store_mode(world: &World, player: i32) -> bool {
    world
        .objects
        .get_component::<crate::model::Player>(&player)
        .is_some_and(|p| p.store_type != 0)
}

/// The item's blessed state, `None` when the bag does not hold it.
fn blessed_of(world: &World, player: i32, object_id: i32) -> Option<bool> {
    world
        .objects
        .get_component::<Inventory>(&player)
        .and_then(|inv| inv.by_object_id(object_id))
        .map(|it| it.blessed)
}

/// `getInventory().getItemByItemId(id)`: the first stack's object id.
fn first_of_item(world: &World, player: i32, item_id: i32) -> Option<i32> {
    world
        .objects
        .get_component::<Inventory>(&player)
        .and_then(|inv| inv.first_of_item(item_id))
        .map(|it| it.object_id)
}

/// `RequestBlessOptionPutItem` (`d objectId`): an item missing from the bag
/// is ignored; trading or a store refuses with a line; an item already
/// blessed is refused, anything else taken.
pub(crate) fn handle_put_item(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(player) = player_of(world, client_id) else {
        return;
    };
    let Some(object_id) = PacketReader::new(body).read_i32() else {
        return;
    };
    let Some(blessed) = blessed_of(world, player, object_id) else {
        return;
    };
    if trading_or_in_store(world, player) {
        send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::YOU_CANNOT_ENCHANT_WHILE_OPERATING_A_PRIVATE_STORE_OR_PRIVATE_WORKSHOP,
        );
        return;
    }
    if blessed {
        send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::AUGMENTATION_REQUIREMENTS_ARE_NOT_FULFILLED,
        );
        send(world, client_id, sp::ex_bless_option_put_item(0));
        return;
    }
    send(world, client_id, sp::ex_bless_option_put_item(1));
}

/// `RequestBlessOptionCancel`: the request dropped, `ExBlessOptionCancel(1)`.
pub(crate) fn handle_cancel(world: &mut World, client_id: u32) {
    let Some(player) = player_of(world, client_id) else {
        return;
    };
    world.objects.remove_component::<BlessingRequest>(&player);
    send(world, client_id, sp::ex_bless_option_cancel(1));
}

/// `RequestBlessOptionProbList` (`d scrollId, d itemId`): both echoed back.
pub(crate) fn handle_prob_list(world: &mut World, client_id: u32, body: &[u8]) {
    if player_of(world, client_id).is_none() {
        return;
    }
    let mut r = PacketReader::new(body);
    let (Some(scroll_id), Some(item_id)) = (r.read_i32(), r.read_i32()) else {
        return;
    };
    send(
        world,
        client_id,
        sp::ex_bless_option_prob_list(scroll_id, item_id),
    );
}

fn set_processing(world: &mut World, player: i32, processing: bool) {
    if let Some(q) = world.objects.get_component_mut::<BlessingRequest>(&player) {
        q.processing = processing;
    }
}

/// The tail most exits share: `setProcessing(false)`, `sendItemList`,
/// `broadcastUserInfo`.
fn finish(world: &mut World, player: i32) {
    set_processing(world, player, false);
    inventory::send_inventory_item_list(world, player);
    broadcast_user_info(world, player);
}

/// `RequestBlessOptionEnchant` (`d scrollItemId, d itemObjectId`).
pub(crate) fn handle_enchant(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(player) = player_of(world, client_id) else {
        return;
    };
    let mut r = PacketReader::new(body);
    let (Some(scroll_id), Some(item_oid)) = (r.read_i32(), r.read_i32()) else {
        return;
    };
    let error = |world: &mut World| {
        send(
            world,
            client_id,
            sp::ex_bless_option_enchant(0, enchant_result::ERROR),
        );
    };
    if first_of_item(world, player, scroll_id).is_none() {
        error(world);
        return;
    }
    let Some(blessed) = blessed_of(world, player, item_oid) else {
        error(world);
        return;
    };
    let Some(request) = world
        .objects
        .get_component::<BlessingRequest>(&player)
        .copied()
        .filter(|q| !q.processing)
    else {
        error(world);
        return;
    };
    set_processing(world, player, true);

    if in_store_mode(world, player) {
        send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::YOU_CANNOT_ENCHANT_WHILE_OPERATING_A_PRIVATE_STORE_OR_PRIVATE_WORKSHOP,
        );
        error(world);
        finish(world, player);
        return;
    }

    // "First validation check - also over enchant check."
    if blessed {
        world.scheduler.schedule(
            world.tick + ms_to_ticks(3000),
            ScheduledTask::BlessOptionReopen {
                object_id: player,
                scroll_item_id: scroll_id,
            },
        );
        finish(world, player);
        return;
    }

    let target_scroll_id = request.scroll_item_id;
    let Some(target_scroll_oid) = first_of_item(world, player, target_scroll_id) else {
        error(world);
        finish(world, player);
        return;
    };
    if inventory::remove_inventory_item_change(world, player, target_scroll_oid, 1).is_none() {
        send_sm_bare_to_client(world, client_id, sm_ids::INCORRECT_ITEM_COUNT_2);
        punishment::illegal_action(
            world,
            player,
            &format!("{player} tried to bless with a scroll he doesn't have"),
        );
        error(world);
        finish(world, player);
        return;
    }

    if f64::from(world.roll(100)) < world.cfg.rates.blessing_chance {
        bless(world, client_id, player, item_oid, target_scroll_id);
    } else {
        send(
            world,
            client_id,
            sp::ex_bless_option_enchant(target_scroll_id, 0),
        );
    }
    finish(world, player);
}

/// The success branch: the item blessed and stored, the answer, the
/// announce or the plain line, and a worn item's `ON_BLESSING` rows.
fn bless(world: &mut World, client_id: u32, player: i32, item_oid: i32, scroll_id: i32) {
    let Some((item_id, enchant, worn)) = world
        .objects
        .get_component_mut::<Inventory>(&player)
        .and_then(|inv| {
            inv.set_blessed(item_oid, true);
            let worn = inv.paperdoll_slot_of(item_oid).is_some();
            inv.by_object_id(item_oid)
                .map(|it| (it.item_id, it.enchant_level, worn))
        })
    else {
        return;
    };
    let _ = world.db.send(crate::db::DbCommand::SetItemBlessed {
        object_id: item_oid,
        blessed: true,
    });
    send(
        world,
        client_id,
        sp::ex_bless_option_enchant(scroll_id, enchant_result::SUCCESS),
    );

    let (is_armor, name) = world
        .data
        .item_data
        .get(item_id)
        .map_or((false, String::new()), |t| {
            (t.kind == ItemKind::Armor, t.name.clone())
        });
    let cfg = &world.cfg.character;
    let (min, max) = if is_armor {
        (
            cfg.min_armor_enchant_announce,
            cfg.max_armor_enchant_announce,
        )
    } else {
        (
            cfg.min_weapon_enchant_announce,
            cfg.max_weapon_enchant_announce,
        )
    };
    if enchant >= min && enchant <= max {
        let sm = sp::system_message_with(
            sm_ids::C1_HAS_ENCHANTED_S3_UP_TO_S2,
            &[
                SmParam::Text(player_name_or_empty(world, player)),
                SmParam::Int(enchant),
                SmParam::ItemName(item_id),
            ],
        );
        crate::game_loop::net::broadcast::broadcast_including_self(world, player, &sm);
        super::enchant::broadcast_firework(world, player);
    } else {
        send_message(world, client_id, &format!("{name} has been blessed."));
    }

    if worn {
        super::item_skills::on_blessing(world, player, item_id);
    }
}

/// The 3 s answer to an already blessed item.
pub(crate) fn reopen(world: &mut World, player: i32, scroll_item_id: i32) {
    send_to_player(
        world,
        player,
        sp::ex_bless_option_enchant(0, enchant_result::SUCCESS),
    );
    let chance = world.cfg.rates.blessing_chance;
    send_to_player(
        world,
        player,
        sp::ex_open_bless_option_scroll(scroll_item_id, chance),
    );
}

//! The send flow: `RequestSendPost` with its guard chain, fee, and the
//! attachment move into the message container.

// ---------------------------------------------------------------------------
// ex 0x63 RequestSendPost — compose and send
// ---------------------------------------------------------------------------

use super::char_id_by_name;
use super::persist_attachments;
use super::persist_message;
use super::schedule_expiry;
use super::send_unread_count;
use crate::game_loop::character::inventory;
use crate::game_loop::helpers::{send_sm_to_player, send_to_player};
use crate::game_loop::space::zones::in_peace_zone;
use crate::game_loop::world::World;
use commons::number::ToNumber;
/// Java's field caps (`RequestSendPost`).
use data::item_data::ADENA_ID;
use data::model::Player;
use data::model::components::commerce::Trade;
use data::model::inventory::Inventory;
use data::model::mail::Message;
use network::server_packets;
use network::server_packets::SmParam;
use network::server_packets::sm_ids;
const MAX_RECEIVER_LENGTH: usize = 16;
const MAX_SUBJECT_LENGTH: usize = 128;
const MAX_TEXT_LENGTH: usize = 512;

pub(crate) fn handle_send_post(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    if !world.cfg.general.allow_mail {
        return;
    }
    let Some(mut pkt) = network::client_packets::social::RequestSendPost::read(body) else {
        return;
    };

    // `readImpl`'s `attachCount > MAX_ITEM_IN_PACKET`: the read stops before
    // the items, so the mail goes on with none and no payment request.
    if pkt.attach_count > world.cfg.character.max_item_in_packet() {
        pkt.items.clear();
        pkt.req_adena = 0;
    }
    // Java coerces rather than rejecting when attachments are switched off:
    // the message still goes, minus the items and the payment request.
    if !world.cfg.general.allow_attachments {
        pkt.items.clear();
        pkt.is_cod = false;
        pkt.req_adena = 0;
    }

    // --- guard chain, in Java's order ------------------------------------
    if !crate::game_loop::helpers::allows_transaction(world, player) {
        crate::game_loop::helpers::send_message(
            world,
            client_id,
            "Transactions are disabled for your Access Level.",
        );
        return;
    }
    if !pkt.items.is_empty() && !in_peace_zone(world, player) {
        send_sm_to_player(
            world,
            player,
            sm_ids::YOU_CANNOT_FORWARD_IN_A_NON_PEACE_ZONE_LOCATION,
            &[],
        );
        return;
    }
    // `getActiveTradeList() != null`, then `isInventoryDisabled()` (a
    // merchant's window just closed), both with the exchange message.
    if world.objects.has_component::<Trade>(&player) || world.inventory_blocked.contains(&player) {
        send_sm_to_player(
            world,
            player,
            sm_ids::YOU_CANNOT_FORWARD_DURING_AN_EXCHANGE,
            &[],
        );
        return;
    }
    if crate::game_loop::helpers::has_item_request(world, player) {
        send_sm_to_player(
            world,
            player,
            sm_ids::YOU_CANNOT_SEND_MAIL_WHILE_ENCHANTING_AN_ITEM_BESTOWING_AN_ATTRIBUTE_OR_COMBINING_JEWELS,
            &[],
        );
        return;
    }
    if world
        .objects
        .get_component::<Player>(&player)
        .is_some_and(|p| p.store_type != 0)
    {
        send_sm_to_player(
            world,
            player,
            sm_ids::YOU_CANNOT_FORWARD_BECAUSE_THE_PRIVATE_STORE_OR_WORKSHOP_IS_IN_PROGRESS,
            &[],
        );
        return;
    }
    if pkt.receiver.chars().count() > MAX_RECEIVER_LENGTH {
        send_sm_to_player(
            world,
            player,
            sm_ids::THE_ALLOWED_LENGTH_FOR_RECIPIENT_EXCEEDED,
            &[],
        );
        return;
    }
    // Java uses the title message for an over-long body too ("not found
    // message for this").
    if pkt.subject.chars().count() > MAX_SUBJECT_LENGTH
        || pkt.text.chars().count() > MAX_TEXT_LENGTH
    {
        send_sm_to_player(
            world,
            player,
            sm_ids::THE_ALLOWED_LENGTH_FOR_A_TITLE_EXCEEDED,
            &[],
        );
        return;
    }
    if pkt.items.len() > network::client_packets::social::RequestSendPost::MAX_ATTACHMENTS {
        send_sm_to_player(
            world,
            player,
            sm_ids::ITEM_SELECTION_IS_POSSIBLE_UP_TO_8,
            &[],
        );
        return;
    }
    if pkt.req_adena < 0 || pkt.req_adena > world.cfg.character.max_adena {
        return;
    }
    if pkt.is_cod {
        if pkt.req_adena == 0 {
            send_sm_to_player(
                world,
                player,
                sm_ids::WHEN_NOT_ENTERING_THE_AMOUNT_FOR_THE_PAYMENT_REQUEST_YOU_CANNOT_SEND_ANY_MAIL,
                &[],
            );
            return;
        }
        if pkt.items.is_empty() {
            send_sm_to_player(
                world,
                player,
                sm_ids::IT_S_A_PAYMENT_REQUEST_TRANSACTION_PLEASE_ATTACH_THE_ITEM,
                &[],
            );
            return;
        }
    }

    // `FakePlayerData.isTalkable(_receiver)`: a fake player has "blocked" the
    // sender.
    if let Some(name) = crate::game_loop::npc::fake_player::talkable_name(world, &pkt.receiver) {
        send_sm_to_player(
            world,
            player,
            sm_ids::C1_HAS_BLOCKED_YOU_YOU_CANNOT_SEND_MAIL_TO_C1,
            &[network::server_packets::SmParam::Text(name)],
        );
        return;
    }
    let Some(receiver_id) = char_id_by_name(world, &pkt.receiver) else {
        send_sm_to_player(
            world,
            player,
            sm_ids::WHEN_THE_RECIPIENT_DOESN_T_EXIST_OR_THE_CHARACTER_HAS_BEEN_DELETED_SENDING_MAIL_IS_NOT_POSSIBLE,
            &[],
        );
        return;
    };
    if receiver_id == player {
        send_sm_to_player(
            world,
            player,
            sm_ids::YOU_CANNOT_SEND_A_MAIL_TO_YOURSELF,
            &[],
        );
        return;
    }
    // A non-GM may not mail the GM staff; the addressee's level comes from
    // `CharInfoTable`, so an offline GM counts.
    if crate::game_loop::helpers::is_gm(world, receiver_id)
        && !crate::game_loop::helpers::is_gm(world, player)
    {
        send_sm_to_player(
            world,
            player,
            sm_ids::YOUR_MESSAGE_TO_C1_DID_NOT_REACH_ITS_RECIPIENT_YOU_CANNOT_SEND_MAIL_TO_THE_GM_STAFF,
            &[SmParam::Text(pkt.receiver.clone())],
        );
        return;
    }
    // `player.isJailed() && ((JAIL_DISABLE_TRANSACTION && _items != null) ||
    // JAIL_DISABLE_CHAT)`.
    let jailed = world
        .objects
        .get_component::<Player>(&player)
        .is_some_and(|p| p.jailed);
    if jailed
        && ((world.cfg.general.jail_disable_transaction && !pkt.items.is_empty())
            || world.cfg.general.jail_disable_chat)
    {
        send_sm_to_player(
            world,
            player,
            sm_ids::YOU_CANNOT_FORWARD_IN_A_NON_PEACE_ZONE_LOCATION,
            &[],
        );
        return;
    }
    // Java `RequestSendPost`: `BlockList.isInBlockList(receiverId, senderId)`,
    // immediately before the outbox-size check.
    //
    // This is the static, id-based `isInBlockList`: for an addressee who is
    // online it is `isBlocked` (message-refusal mode or the list), for an
    // offline one the stored list alone.
    if crate::game_loop::social::chat::block_list::is_in_block_list_by_id(
        world,
        receiver_id,
        player,
    ) {
        send_sm_to_player(
            world,
            player,
            sm_ids::C1_HAS_BLOCKED_YOU_YOU_CANNOT_SEND_MAIL_TO_C1,
            &[SmParam::Text(pkt.receiver.clone())],
        );
        return;
    }
    if world.mail.outbox_size(player) >= data::model::mail::MAILBOX_LIMIT
        || world.mail.inbox_size(receiver_id) >= data::model::mail::MAILBOX_LIMIT
    {
        send_sm_to_player(
            world,
            player,
            sm_ids::THE_MAIL_LIMIT_240_HAS_BEEN_EXCEEDED_AND_THIS_CANNOT_BE_FORWARDED,
            &[],
        );
        return;
    }
    // `getFloodProtectors().canSendMail()`, charged only once every other
    // check has passed.
    if !crate::game_loop::client::flood::gate(
        world,
        client_id,
        data::config::flood_protector::FloodAction::SendMail,
    ) {
        send_sm_to_player(
            world,
            player,
            sm_ids::THE_PREVIOUS_MAIL_WAS_FORWARDED_LESS_THAN_1_MIN_AGO_AND_THIS_CANNOT_BE_FORWARDED,
            &[],
        );
        return;
    }

    // --- fee + attachment transfer ---------------------------------------
    let Some(message_id) = world.alloc_object_id() else {
        return;
    };
    let fee = server_packets::MESSAGE_FEE
        + server_packets::MESSAGE_FEE_PER_SLOT * pkt.items.len().to_i64();
    // Adena being *attached* is not available to pay the fee.
    let attached_adena: i64 = pkt
        .items
        .iter()
        .filter(|(oid, _)| {
            world
                .objects
                .get_component::<Inventory>(&player)
                .and_then(|inv| inv.item_by_object_id(*oid))
                .is_some_and(|(item_id, _)| item_id == ADENA_ID)
        })
        // The counts are not checked yet: two huge lines must not wrap.
        .fold(0, |sum: i64, (_, count)| sum.saturating_add(*count));

    // `removeItems`' first pass: every attachment must pass
    // `checkItemManipulation(objectId, count, "attach")`, be tradeable and be
    // unequipped, or the whole mail is refused before anything is charged.
    for (object_id, count) in &pkt.items {
        let ok =
            crate::game_loop::items::item_lock::check_item_manipulation(
                world, player, *object_id, *count,
            )
            .is_some_and(|it| {
                world.data.item_data.get(it.item_id).is_some_and(|t| {
                    crate::game_loop::items::item_lock::is_tradeable(world, &it, t)
                }) && world
                    .objects
                    .get_component::<Inventory>(&player)
                    .is_some_and(|inv| inv.paperdoll_slot_of(*object_id).is_none())
            });
        if !ok {
            send_sm_to_player(
                world,
                player,
                sm_ids::THE_ITEM_THAT_YOU_RE_TRYING_TO_SEND_CANNOT_BE_FORWARDED_BECAUSE_IT_ISN_T_PROPER,
                &[],
            );
            return;
        }
    }

    let adena = world
        .objects
        .get_component::<Inventory>(&player)
        .map_or(0, data::model::inventory::Inventory::adena);
    if adena - attached_adena < fee {
        send_sm_to_player(
            world,
            player,
            sm_ids::YOU_CANNOT_FORWARD_BECAUSE_YOU_DON_T_HAVE_ENOUGH_ADENA,
            &[],
        );
        return;
    }

    let mut message = Message::new_player_mail(
        message_id,
        player,
        receiver_id,
        pkt.is_cod,
        pkt.subject.clone(),
        pkt.text.clone(),
        pkt.req_adena,
        commons::util::now_millis(),
    );
    message.has_attachments = !pkt.items.is_empty();
    world.mail.insert(message);

    // Charge the fee, then move each attachment into the message's container.
    if let Some(inv) = world.objects.get_component_mut::<Inventory>(&player) {
        inv.remove_item(ADENA_ID, fee);
    }
    for (object_id, count) in &pkt.items {
        move_to_attachments(world, player, message_id, *object_id, *count);
    }
    // `player.setMultiSell(null)`: "Should not trade during mail."
    world
        .objects
        .remove_component::<data::model::components::commerce::ActiveMultisell>(&player);

    // The letter is stored at once, so the sender is first: the attachments and
    // the fee have left them.
    crate::game_loop::net::store_player_now(world, player);
    persist_message(world, message_id);
    if !pkt.items.is_empty() {
        persist_attachments(world, message_id);
    }
    schedule_expiry(world, message_id);
    // Re-send the full item list rather than a delta — a partial-stack move
    // creates a new object id, which an InventoryUpdate cannot express.
    inventory::send_inventory_item_list(world, player);
    send_to_player(world, player, server_packets::ex_notice_post_sent(true));
    send_sm_to_player(world, player, sm_ids::MAIL_SUCCESSFULLY_SENT, &[]);
    // The recipient, if online, gets the chime and a fresh badge.
    send_to_player(
        world,
        receiver_id,
        server_packets::ex_notice_post_arrived(true),
    );
    send_unread_count(world, receiver_id);
}

/// Move one inventory item (or part of a stack) into a message's attachment
/// container, allocating a fresh object id when the source keeps a remainder.
fn move_to_attachments(
    world: &mut World,
    player: i32,
    message_id: i32,
    object_id: i32,
    count: i64,
) {
    let Some(src) = world
        .objects
        .get_component::<Inventory>(&player)
        .and_then(|inv| inv.by_object_id(object_id).copied())
    else {
        return;
    };
    let have = src.count;
    let moved = count.min(have);
    if moved <= 0 {
        return;
    }
    // A partial stack leaves the original id with the sender.
    let dst_oid = if moved < have {
        match world.alloc_object_id() {
            Some(id) => id,
            None => return,
        }
    } else {
        object_id
    };
    if let Some(inv) = world.objects.get_component_mut::<Inventory>(&player) {
        inv.remove_by_object_id(object_id, moved);
    }
    let catalog = &world.data.item_data;
    world
        .mail
        .attachments
        .entry(message_id)
        .or_default()
        // The item moves whole (Java `transferItem`).
        .insert_moved(catalog, dst_oid, &src, moved);
}

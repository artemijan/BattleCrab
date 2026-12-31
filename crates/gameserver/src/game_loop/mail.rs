//! Both parties to a message may be offline, so nothing here is memory-first:
//! every change is followed by its `DbCommand`.

use crate::game_loop::helpers::{player_and_fields, send_sm_to_player as send_sm, send_to_player};
use crate::game_loop::items::item_lock;
use crate::game_loop::space::zones::in_peace_zone;
use crate::game_loop::world::World;
use commons::network::ReadField;
use commons::number::ToNumber;
use data::model::inventory::ItemInstance;
use data::model::mail::{MailListRow, Message};
use network::server_packets::{self, MailListView, sm_ids};

mod attachments;
pub(crate) mod custom;
mod expiry;
mod read;
mod send;
mod store;

pub(crate) use attachments::{
    handle_cancel_post_attachment, handle_post_attachment, handle_reject_post_attachment,
};
pub(crate) use expiry::{handle_expiry, schedule_all_expiries, schedule_expiry};
pub(crate) use read::{
    handle_delete_received_post, handle_delete_sent_post, handle_received_post, handle_sent_post,
};
pub(crate) use send::handle_send_post;
pub(crate) use store::{
    char_id_by_name, char_name_by_id, delete_message, on_character_created, on_character_deleted,
    on_loaded, persist_attachments, persist_flags, persist_message,
};

pub(crate) fn mail_request<T: ReadField>(
    world: &World,
    client_id: u32,
    body: &[u8],
) -> Option<(i32, T)> {
    if !world.cfg.general.allow_mail {
        return None;
    }
    player_and_fields(world, client_id, body)
}

fn owns_message(
    world: &mut World,
    player: i32,
    message_id: i32,
    side: fn(&Message) -> i32,
    attempt: &str,
) -> bool {
    let Some(owner) = world.mail.get(message_id).map(side) else {
        return false;
    };
    if owner != player {
        crate::game_loop::moderation::punishment::illegal_action(
            world,
            player,
            &format!("Player {player} tried to {attempt}!"),
        );
    }
    owner == player
}

fn refuse_attachments_outside_peace_zone(world: &World, player: i32) -> bool {
    if in_peace_zone(world, player) {
        return false;
    }
    send_sm(
        world,
        player,
        sm_ids::YOU_CANNOT_RECEIVE_OR_SEND_MAIL_WITH_ATTACHED_ITEMS_IN_NON_PEACE_ZONE_REGIONS,
        &[],
    );
    true
}

fn now_seconds() -> i32 {
    (commons::util::now_millis() / 1000).to_i32()
}

/// Sent only at login and on arrival; reading, deleting and expiry do not
/// refresh it.
pub(crate) fn send_unread_count(world: &World, object_id: i32) {
    let count = world.mail.unread_count(object_id);
    send_to_player(
        world,
        object_id,
        server_packets::ex_unread_mail_count(count),
    );
}

/// Send only when there is unread mail: the client keeps the indicator lit
/// until a message is opened.
pub(crate) fn on_enter_world(world: &World, object_id: i32) {
    if world.mail.unread_count(object_id) == 0 {
        return;
    }
    send_unread_count(world, object_id);
    if world.cfg.general.allow_mail {
        send_to_player(
            world,
            object_id,
            server_packets::ex_notice_post_arrived(false),
        );
    }
}

#[allow(dead_code)]
pub(crate) fn attachment_views(
    world: &World,
    message_id: i32,
) -> Vec<(&ItemInstance, &data::item_data::template::ItemTemplate)> {
    world
        .mail
        .attachments
        .get(&message_id)
        .map_or_default(|inv| {
            inv.items()
                .iter()
                .filter_map(|it| world.data.item_data.get(it.item_id).map(|t| (it, t)))
                .collect()
        })
}

fn list_views(world: &World, rows: Vec<MailListRow>) -> Vec<MailListView> {
    rows.into_iter()
        .map(|r| MailListView {
            message_id: r.message_id,
            subject: r.subject,
            counterparty: if r.system_sender {
                "System".to_string()
            } else {
                char_name_by_id(world, r.counterparty_id)
            },
            locked: r.locked,
            expiration_seconds: r.expiration_seconds,
            unread: r.unread,
            has_attachments: r.has_attachments,
            returned: r.returned,
            mail_type: r.mail_type,
        })
        .collect()
}

pub(crate) fn handle_post_list(world: &mut World, client_id: u32, sent: bool) {
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    if !world.cfg.general.allow_mail {
        return;
    }
    let packet = if sent {
        let views = list_views(world, MailListRow::outbox(&world.mail, player));
        server_packets::ex_show_sent_post_list(now_seconds(), &views)
    } else {
        let views = list_views(world, MailListRow::inbox(&world.mail, player));
        server_packets::ex_show_received_post_list(now_seconds(), &views)
    };
    send_to_player(world, player, packet);
}

pub(crate) fn handle_post_item_list(world: &mut World, client_id: u32) {
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    if !world.cfg.general.allow_mail || !world.cfg.general.allow_attachments {
        return;
    }
    if refuse_attachments_outside_peace_zone(world, player) {
        return;
    }
    let items = item_lock::available_items(world, player, false);
    let rows = crate::game_loop::items::conditions::owner_rows(
        world,
        player,
        items.iter().map(|(it, _)| *it),
    );
    let packets = [1, 2].map(|phase| server_packets::ex_reply_post_item_list(phase, &items, &rows));
    for packet in packets {
        send_to_player(world, player, packet);
    }
}

pub(crate) fn send_system_mail(
    world: &mut World,
    char_id: i32,
    subject: String,
    text: String,
    mail_type: data::model::mail::MailType,
    (item_id, count): (i32, i64),
) -> bool {
    let Some(message_id) = world.alloc_object_id() else {
        return false;
    };
    let mut msg = data::model::mail::Message::new_system_mail(
        message_id,
        char_id,
        subject,
        text,
        mail_type,
        commons::util::now_millis(),
    );
    msg.has_attachments = true;
    world.mail.insert(msg);
    let Some(object_id) = world.alloc_object_id() else {
        return false;
    };
    let catalog = &world.data.item_data;
    let mana = catalog.get(item_id).map_or(-1, |t| t.duration);
    world
        .mail
        .attachments
        .entry(message_id)
        .or_default()
        .insert_instance(catalog, object_id, item_id, count, 0, mana);
    deliver(world, message_id);
    true
}

pub(crate) fn deliver(world: &mut World, message_id: i32) {
    let Some(receiver) = world.mail.get(message_id).map(|m| m.receiver_id) else {
        return;
    };
    persist_message(world, message_id);
    if world.mail.attachments.contains_key(&message_id) {
        persist_attachments(world, message_id);
    }
    schedule_expiry(world, message_id);
    send_to_player(
        world,
        receiver,
        network::server_packets::ex_notice_post_arrived(true),
    );
    send_unread_count(world, receiver);
}

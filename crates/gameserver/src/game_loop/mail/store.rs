//! Boot load, the char-name index, and the write-through persistence of
//! messages, flags and attachments.

// ---------------------------------------------------------------------------
// Boot
// ---------------------------------------------------------------------------

use super::schedule_all_expiries;
use crate::model::Player;
/// `DbEvent::MailLoaded` — Java `MailManager.load` + `CharInfoTable`.
use crate::model::inventory::Inventory;
use crate::model::mail::MailManager;
use crate::model::mail::Message;
use crate::world::World;
pub(crate) fn on_loaded(
    world: &mut World,
    messages: Vec<Message>,
    attachments: Vec<(i32, Vec<crate::db::ItemRow>)>,
    char_infos: Vec<crate::db::CharInfoRow>,
    block_lists: Vec<(i32, std::collections::HashSet<i32>)>,
) {
    let mut mgr = MailManager::default();
    for m in messages {
        mgr.insert(m);
    }
    for (message_id, rows) in attachments {
        mgr.attachments
            .insert(message_id, Inventory::from_rows(&rows));
    }
    tracing::info!(
        "Mail: loaded {} message(s), {} with attachments; {} character names.",
        mgr.messages.len(),
        mgr.attachments.len(),
        char_infos.len()
    );
    world.mail = mgr;
    world.char_ids_by_name = char_infos
        .iter()
        .map(|c| (c.name.to_lowercase(), c.char_id))
        .collect();
    world.char_infos = char_infos.into_iter().map(|c| (c.char_id, c)).collect();
    tracing::info!("BlockList: loaded {} ignore list(s).", block_lists.len());
    world.block_lists = block_lists.into_iter().collect();
    schedule_all_expiries(world);
}

/// Keep the `CharInfoTable` equivalent current as characters come and go.
pub(crate) fn on_character_created(world: &mut World, name: &str, object_id: i32) {
    world
        .char_ids_by_name
        .insert(name.to_lowercase(), object_id);
    if let Some(info) = world.char_infos.get_mut(&object_id) {
        info.name = name.to_string();
    }
}

/// `CharInfoTable.setLevel` / `setClassId`, as a character's row stands.
pub(crate) fn set_char_info(
    world: &mut World,
    object_id: i32,
    name: &str,
    level: i32,
    class_id: i32,
) {
    world.char_infos.insert(
        object_id,
        crate::db::CharInfoRow {
            char_id: object_id,
            name: name.to_string(),
            level,
            class_id,
        },
    );
}

/// The level and class a logging-out character leaves in the table.
pub(crate) fn remember_char_info(world: &mut World, object_id: i32) {
    if let Some(p) = world.objects.get_component::<Player>(&object_id) {
        let (name, level, class_id) = (p.name.clone(), p.level, p.class_id);
        set_char_info(world, object_id, &name, level, class_id);
    }
}

pub(crate) fn on_character_deleted(world: &mut World, name: &str) {
    world.char_ids_by_name.remove(&name.to_lowercase());
}

/// Java `MailManager.getMailsInProgress`: the regular mails with attachments
/// that `object_id` sent or received and has neither deleted nor had returned.
pub(crate) fn mails_in_progress(world: &World, object_id: i32) -> usize {
    world
        .mail
        .messages
        .values()
        .filter(|m| {
            m.mail_type == crate::model::mail::MailType::Regular
                && !m.returned
                && m.has_attachments
                && ((m.receiver_id == object_id && !m.deleted_by_receiver)
                    || (m.sender_id == object_id && !m.deleted_by_sender))
        })
        .count()
}

/// Java `CharInfoTable.getIdByName` — works for offline characters, which is
/// the whole point (mail is addressed by name).
#[allow(dead_code)] // consumed by the send/read/attachment flows (slices 4-5)
pub(crate) fn char_id_by_name(world: &World, name: &str) -> Option<i32> {
    world.char_ids_by_name.get(&name.to_lowercase()).copied()
}

/// The reverse lookup for display. Online players win (their name is
/// authoritative); otherwise scan the boot-loaded table.
pub(crate) fn char_name_by_id(world: &World, object_id: i32) -> String {
    if let Some(p) = world.objects.get_component::<Player>(&object_id) {
        return p.name.clone();
    }
    if let Some(info) = world.char_infos.get(&object_id) {
        return info.name.clone();
    }
    world
        .char_ids_by_name
        .iter()
        .find(|(_, id)| **id == object_id)
        .map_or_else(String::new, |(name, _)| name.clone())
}

// ---------------------------------------------------------------------------
// Persistence helpers — every mutation writes through
//
// Consumed by the send/read/delete flows (slice 4) and the attachment flows
// (slice 5); defined here with the store they belong to.
// ---------------------------------------------------------------------------

#[allow(dead_code)] // consumed by the send/read/attachment flows (slices 4-5)
pub(crate) fn persist_message(world: &World, message_id: i32) {
    let Some(m) = world.mail.get(message_id) else {
        return;
    };
    let _ = world.db.send(crate::db::DbCommand::StoreMail {
        message: crate::db::MailRow {
            message_id: m.id,
            sender_id: m.sender_id,
            receiver_id: m.receiver_id,
            subject: m.subject.clone(),
            content: m.content.clone(),
            expiration: m.expiration,
            req_adena: m.req_adena,
            has_attachments: m.has_attachments,
            unread: m.unread,
            deleted_by_sender: m.deleted_by_sender,
            deleted_by_receiver: m.deleted_by_receiver,
            send_by_system: m.mail_type.id(),
            returned: m.returned,
        },
    });
}

#[allow(dead_code)] // consumed by the send/read/attachment flows (slices 4-5)
pub(crate) fn persist_flags(world: &World, message_id: i32) {
    let Some(m) = world.mail.get(message_id) else {
        return;
    };
    let _ = world.db.send(crate::db::DbCommand::UpdateMailFlags {
        message_id,
        unread: m.unread,
        has_attachments: m.has_attachments,
        deleted_by_sender: m.deleted_by_sender,
        deleted_by_receiver: m.deleted_by_receiver,
    });
}

#[allow(dead_code)] // consumed by the send/read/attachment flows (slices 4-5)
pub(crate) fn persist_attachments(world: &World, message_id: i32) {
    let owner_id = world.mail.get(message_id).map_or(0, |m| m.sender_id);
    let items = world
        .mail
        .attachments
        .get(&message_id)
        .map(|inv| inv.to_rows())
        .unwrap_or_default();
    let _ = world.db.send(crate::db::DbCommand::StoreMailItems {
        message_id,
        owner_id,
        items,
    });
}

/// Drop a message everywhere — memory, its row, and its attachment rows.
#[allow(dead_code)] // consumed by the send/read/attachment flows (slices 4-5)
pub(crate) fn delete_message(world: &mut World, message_id: i32) {
    world.mail.remove(message_id);
    let _ = world
        .db
        .send(crate::db::DbCommand::DeleteMail { message_id });
}

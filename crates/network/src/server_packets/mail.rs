use super::opcodes;
use commons::network::{Opcode, PacketWriter};
use commons::number::ToNumber;

use super::sm_ids;
use crate::enter_world::write_item_entry;
use data::item_data::template::ItemTemplate;
use data::model::inventory::ItemInstance;
use data::model::mail::MailType;

pub const MESSAGE_FEE: i64 = 100;
pub const MESSAGE_FEE_PER_SLOT: i64 = 1000;

#[expect(
    clippy::struct_excessive_bools,
    reason = "each is a field of the packet"
)]
pub struct MailListView {
    pub message_id: i32,
    pub subject: String,
    /// Sender name for the inbox, receiver name for the outbox.
    pub counterparty: String,
    pub locked: bool,
    pub expiration_seconds: i32,
    pub unread: bool,
    pub has_attachments: bool,
    pub returned: bool,
    /// `MailType` ordinal, inbox only.
    pub mail_type: i32,
}

impl MailListView {
    fn write_summary(&self, w: &mut PacketWriter) {
        w.write_i32(self.message_id);
        w.write_string(&self.subject);
        w.write_string(&self.counterparty);
        w.write_i32(i32::from(self.locked));
        w.write_i32(self.expiration_seconds);
        w.write_i32(i32::from(self.unread));
    }
}

#[must_use]
pub fn ex_show_received_post_list(now_seconds: i32, mails: &[MailListView]) -> Vec<u8> {
    let mut w = opcodes::EX_SHOW_RECEIVED_POST_LIST.writer();
    w.write_i32(now_seconds);
    w.write_i32(mails.len().to_i32());
    for m in mails {
        w.write_i32(m.mail_type);
        let commission = if m.mail_type == MailType::CommissionItemSold.id() {
            w.write_i32(i32::from(sm_ids::THE_ITEM_YOU_REGISTERED_HAS_BEEN_SOLD));
            true
        } else if m.mail_type == MailType::CommissionItemReturned.id() {
            w.write_i32(i32::from(
                sm_ids::THE_REGISTRATION_PERIOD_FOR_THE_ITEM_YOU_REGISTERED_HAS_EXPIRED,
            ));
            true
        } else {
            false
        };
        m.write_summary(&mut w);
        w.write_i32(i32::from(!commission));
        w.write_i32(i32::from(m.has_attachments));
        w.write_i32(i32::from(m.returned));
        w.write_i32(0);
    }
    w.write_i32(MESSAGE_FEE.to_i32());
    w.write_i32(MESSAGE_FEE_PER_SLOT.to_i32());
    w.into_bytes()
}

#[must_use]
pub fn ex_show_sent_post_list(now_seconds: i32, mails: &[MailListView]) -> Vec<u8> {
    let mut w = opcodes::EX_SHOW_SENT_POST_LIST.writer();
    w.write_i32(now_seconds);
    w.write_i32(mails.len().to_i32());
    for m in mails {
        m.write_summary(&mut w);
        w.write_i32(1);
        w.write_i32(i32::from(m.has_attachments));
        w.write_i32(0);
    }
    w.into_bytes()
}

fn write_attachments(w: &mut PacketWriter, items: &[(&ItemInstance, &ItemTemplate)]) {
    w.write_i32(items.len().to_i32());
    for (item, template) in items {
        write_item_entry(w, item, template, false);
        w.write_i32(item.object_id);
    }
}

#[must_use]
pub fn ex_reply_received_post(
    message: &data::model::mail::Message,
    sender_name: &str,
    items: &[(&ItemInstance, &ItemTemplate)],
) -> Vec<u8> {
    let mut w = opcodes::EX_SHOW_RECEIVED_POST.writer();
    w.write_i32(message.mail_type.id());
    match message.mail_type {
        MailType::CommissionItemReturned => {
            w.write_i32(i32::from(
                sm_ids::THE_REGISTRATION_PERIOD_FOR_THE_ITEM_YOU_REGISTERED_HAS_EXPIRED,
            ));
            w.write_i32(i32::from(
                sm_ids::THE_AUCTION_HOUSE_REGISTRATION_PERIOD_HAS_EXPIRED_AND_THE_CORRESPONDING_ITEM_IS_BEING_FORWARDED,
            ));
        }
        MailType::CommissionItemSold => {
            w.write_i32(message.item_id);
            w.write_i32(message.enchant_lvl);
            for value in message.elementals {
                w.write_i32(value);
            }
            w.write_i32(i32::from(sm_ids::THE_ITEM_YOU_REGISTERED_HAS_BEEN_SOLD));
            w.write_i32(i32::from(sm_ids::S1_HAS_BEEN_SOLD));
        }
        _ => {}
    }
    w.write_i32(message.id);
    w.write_i32(i32::from(message.is_locked()));
    w.write_i32(i32::from(message.returned));
    w.write_string(sender_name);
    w.write_string(&message.subject);
    w.write_string(&message.content);
    write_attachments(&mut w, items);
    w.write_i64(message.req_adena);
    let returnable = message.has_attachments && !message.mail_type.is_system() && !message.returned;
    w.write_i32(i32::from(returnable));
    // The npc whose name heads an `Npc` mail; other types ignore it. Clients
    // released before 2026-12-27 read the returned flag here.
    w.write_i32(if message.mail_type == MailType::Npc {
        message.sender_id
    } else {
        i32::from(message.returned)
    });
    w.into_bytes()
}

/// Unlike the inbox packet, there is no returned int after `locked`.
#[must_use]
pub fn ex_reply_sent_post(
    message_id: i32,
    locked: bool,
    receiver_name: &str,
    subject: &str,
    content: &str,
    items: &[(&ItemInstance, &ItemTemplate)],
    req_adena: i64,
    has_attachments: bool,
    returned: bool,
) -> Vec<u8> {
    let mut w = opcodes::EX_SHOW_SENT_POST.writer();
    w.write_i32(0);
    w.write_i32(message_id);
    w.write_i32(i32::from(locked));
    w.write_string(receiver_name);
    w.write_string(subject);
    w.write_string(content);
    write_attachments(&mut w, items);
    w.write_i64(req_adena);
    w.write_i32(i32::from(has_attachments));
    w.write_i32(i32::from(returned));
    w.into_bytes()
}

/// Two phases: both carry the count, only phase 2 the items. `owner` is the
/// sender's [`OwnerRows`].
///
/// [`OwnerRows`]: crate::enter_world::OwnerRows
#[must_use]
pub fn ex_reply_post_item_list(
    send_type: u8,
    items: &[(&ItemInstance, &ItemTemplate)],
    owner: &crate::enter_world::OwnerRows,
) -> Vec<u8> {
    let mut w = opcodes::EX_REPLY_POST_ITEM_LIST.writer();
    w.write_u8(send_type);
    w.write_i32(items.len().to_i32());
    if send_type == 2 {
        w.write_i32(items.len().to_i32());
        for (item, template) in items {
            crate::enter_world::write_item_row(&mut w, item, template, false, owner);
        }
    }
    w.into_bytes()
}

#[must_use]
pub fn ex_change_post_state(received_board: bool, message_ids: &[i32], change_id: i32) -> Vec<u8> {
    let mut w = opcodes::EX_CHANGE_POST_STATE.writer();
    w.write_i32(i32::from(received_board));
    w.write_i32(message_ids.len().to_i32());
    for id in message_ids {
        w.write_i32(*id);
        w.write_i32(change_id);
    }
    w.into_bytes()
}

#[must_use]
pub fn ex_notice_post_arrived(play_animation: bool) -> Vec<u8> {
    opcodes::EX_NOTICE_POST_ARRIVED.ints(&[i32::from(play_animation)])
}

/// Goes out with the `EX_REPLY_WRITE_POST` opcode on purpose.
#[must_use]
pub fn ex_notice_post_sent(play_animation: bool) -> Vec<u8> {
    opcodes::EX_REPLY_WRITE_POST.ints(&[i32::from(play_animation)])
}

#[must_use]
pub fn ex_unread_mail_count(count: i32) -> Vec<u8> {
    opcodes::EX_UN_READ_MAIL_COUNT.ints(&[count])
}

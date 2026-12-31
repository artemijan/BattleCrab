//! Mail lives on `World`, as both parties may be offline, and every change is
//! written to the DB at once. Attachments are `items` rows at `loc = 'MAIL'`,
//! `loc_data` = message id.

use commons::number::ToNumber;
use rustc_hash::FxHashMap;

use enum_ordinalize::Ordinalize;

/// The ordinal is the wire value: keep every variant in its slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Ordinalize)]
#[repr(i32)]
#[ordinalize(ordinal(pub const fn id, doc = "Java `ordinal()` — the wire value and the stored `messages.send_by_system` column."))]
#[ordinalize(from_ordinal(const fn checked_from_id, doc = "`values()[ordinal]`, `None` for an ordinal no variant has."))]
pub enum MailType {
    Regular = 0,
    NewsInformer = 1,
    Npc = 2,
    Birthday = 3,
    CommissionItemReturned = 4,
    CommissionItemSold = 5,
    MentorNpc = 6,
    PrimeShopGift = 7,
}

impl MailType {
    #[must_use]
    pub fn from_id(v: i32) -> Self {
        Self::checked_from_id(v).unwrap_or(Self::Regular)
    }

    #[must_use]
    pub fn is_system(self) -> bool {
        !matches!(self, Self::Regular)
    }
}

pub const EXPIRATION_HOURS: i64 = 360;
pub const COD_EXPIRATION_HOURS: i64 = 12;

pub const STATE_DELETED: i32 = 0;
pub const STATE_READ: i32 = 1;
pub const STATE_REJECTED: i32 = 2;

#[derive(Debug, Clone)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "the boolean columns of the `messages` table"
)]
pub struct Message {
    pub id: i32,
    pub sender_id: i32,
    pub receiver_id: i32,
    pub subject: String,
    pub content: String,
    pub expiration: i64,
    /// Cash on delivery price; above 0 the message is locked.
    pub req_adena: i64,
    pub has_attachments: bool,
    pub unread: bool,
    pub deleted_by_sender: bool,
    pub deleted_by_receiver: bool,
    pub mail_type: MailType,
    /// Set on the copy made when a receiver rejects the attachments.
    pub returned: bool,
    /// The sold item's preview on a `CommissionItemSold` letter; zero on other
    /// mail.
    pub item_id: i32,
    pub enchant_lvl: i32,
    pub elementals: [i32; 6],
}

impl Message {
    #[must_use]
    pub fn new_player_mail(
        id: i32,
        sender_id: i32,
        receiver_id: i32,
        is_cod: bool,
        subject: String,
        content: String,
        req_adena: i64,
        now_millis: i64,
    ) -> Self {
        let hours = if is_cod {
            COD_EXPIRATION_HOURS
        } else {
            EXPIRATION_HOURS
        };
        Self {
            id,
            sender_id,
            receiver_id,
            subject,
            content,
            expiration: now_millis + hours * 3_600_000,
            req_adena,
            has_attachments: false,
            unread: true,
            deleted_by_sender: false,
            deleted_by_receiver: false,
            mail_type: MailType::Regular,
            returned: false,
            item_id: 0,
            enchant_lvl: 0,
            elementals: [0; 6],
        }
    }

    /// System mail starts as deleted on the sender side, so it never shows in
    /// an outbox.
    #[must_use]
    pub fn new_system_mail(
        id: i32,
        receiver_id: i32,
        subject: String,
        content: String,
        mail_type: MailType,
        now_millis: i64,
    ) -> Self {
        Self {
            id,
            sender_id: -1,
            receiver_id,
            subject,
            content,
            expiration: now_millis + EXPIRATION_HOURS * 3_600_000,
            req_adena: 0,
            has_attachments: false,
            unread: true,
            deleted_by_sender: true,
            deleted_by_receiver: false,
            mail_type,
            returned: false,
            item_id: 0,
            enchant_lvl: 0,
            elementals: [0; 6],
        }
    }

    fn is_in_inbox_of(&self, object_id: i32) -> bool {
        self.receiver_id == object_id && !self.deleted_by_receiver
    }

    fn is_in_outbox_of(&self, object_id: i32) -> bool {
        self.sender_id == object_id && !self.deleted_by_sender
    }

    #[must_use]
    pub fn is_locked(&self) -> bool {
        self.req_adena > 0
    }

    #[must_use]
    pub fn expiration_seconds(&self) -> i32 {
        (self.expiration / 1000).to_i32()
    }

    #[must_use]
    pub fn is_expired(&self, now_millis: i64) -> bool {
        now_millis >= self.expiration
    }
}

#[derive(Debug, Default)]
pub struct MailManager {
    pub messages: FxHashMap<i32, Message>,
    pub attachments: FxHashMap<i32, crate::model::inventory::Inventory>,
}

pub const MAILBOX_LIMIT: usize = 240;

impl MailManager {
    #[must_use]
    pub fn get(&self, id: i32) -> Option<&Message> {
        self.messages.get(&id)
    }

    pub fn get_mut(&mut self, id: i32) -> Option<&mut Message> {
        self.messages.get_mut(&id)
    }

    fn newest_first(&self, wanted: impl Fn(&Message) -> bool) -> Vec<&Message> {
        let mut v: Vec<&Message> = self.messages.values().filter(|m| wanted(m)).collect();
        v.sort_by_key(|m| std::cmp::Reverse(m.id));
        v
    }

    #[must_use]
    pub fn inbox(&self, object_id: i32) -> Vec<&Message> {
        self.newest_first(|m| m.is_in_inbox_of(object_id))
    }

    #[must_use]
    pub fn outbox(&self, object_id: i32) -> Vec<&Message> {
        self.newest_first(|m| m.is_in_outbox_of(object_id))
    }

    #[must_use]
    pub fn inbox_size(&self, object_id: i32) -> usize {
        self.inbox(object_id).len()
    }

    #[must_use]
    pub fn outbox_size(&self, object_id: i32) -> usize {
        self.outbox(object_id).len()
    }

    #[must_use]
    pub fn unread_count(&self, object_id: i32) -> i32 {
        self.inbox(object_id)
            .iter()
            .filter(|m| m.unread)
            .count()
            .to_i32()
    }

    pub fn insert(&mut self, message: Message) {
        self.messages.insert(message.id, message);
    }

    pub fn remove(&mut self, id: i32) -> Option<Message> {
        self.attachments.remove(&id);
        self.messages.remove(&id)
    }
}

#[expect(
    clippy::struct_excessive_bools,
    reason = "the flags the mail list packets write"
)]
pub struct MailListRow {
    pub message_id: i32,
    pub subject: String,
    pub counterparty_id: i32,
    pub system_sender: bool,
    pub locked: bool,
    pub expiration_seconds: i32,
    pub unread: bool,
    pub has_attachments: bool,
    pub returned: bool,
    pub mail_type: i32,
}

impl MailListRow {
    fn of(m: &Message, counterparty_id: i32, system_sender: bool) -> Self {
        Self {
            message_id: m.id,
            subject: m.subject.clone(),
            counterparty_id,
            system_sender,
            locked: m.is_locked(),
            expiration_seconds: m.expiration_seconds(),
            unread: m.unread,
            has_attachments: m.has_attachments,
            returned: m.returned,
            mail_type: m.mail_type.id(),
        }
    }

    #[must_use]
    pub fn inbox(mgr: &MailManager, object_id: i32) -> Vec<Self> {
        mgr.inbox(object_id)
            .into_iter()
            .map(|m| Self::of(m, m.sender_id, m.mail_type.is_system()))
            .collect()
    }

    #[must_use]
    pub fn outbox(mgr: &MailManager, object_id: i32) -> Vec<Self> {
        mgr.outbox(object_id)
            .into_iter()
            .map(|m| Self::of(m, m.receiver_id, false))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_700_000_000_000;

    fn mail(id: i32, sender: i32, receiver: i32) -> Message {
        Message::new_player_mail(id, sender, receiver, false, "s".into(), "c".into(), 0, NOW)
    }

    #[test]
    fn regular_mail_expires_in_fifteen_days_and_cod_in_twelve_hours() {
        let regular = mail(1, 10, 20);
        assert_eq!(regular.expiration, NOW + 360 * 3_600_000);
        let cod = Message::new_player_mail(2, 10, 20, true, "s".into(), "c".into(), 500, NOW);
        assert_eq!(cod.expiration, NOW + 12 * 3_600_000);
        assert!(cod.is_locked() && !regular.is_locked());
        assert!(!cod.is_expired(NOW) && cod.is_expired(cod.expiration));
    }

    #[test]
    fn system_mail_never_appears_in_an_outbox() {
        let mut mgr = MailManager::default();
        mgr.insert(Message::new_system_mail(
            1,
            20,
            "gift".into(),
            String::new(),
            MailType::Birthday,
            NOW,
        ));
        assert_eq!(mgr.inbox(20).len(), 1);
        assert_eq!(mgr.outbox(-1).len(), 0, "deleted_by_sender from the start");
        assert!(MailType::Birthday.is_system());
        assert!(!MailType::Regular.is_system());
    }

    #[test]
    fn deleting_from_one_side_hides_it_only_from_that_side() {
        let mut mgr = MailManager::default();
        mgr.insert(mail(1, 10, 20));
        assert_eq!(mgr.inbox_size(20), 1);
        assert_eq!(mgr.outbox_size(10), 1);

        mgr.get_mut(1).unwrap().deleted_by_receiver = true;
        assert_eq!(mgr.inbox_size(20), 0);
        assert_eq!(mgr.outbox_size(10), 1, "the sender still sees it");
    }

    #[test]
    fn unread_count_ignores_read_and_receiver_deleted_mail() {
        let mut mgr = MailManager::default();
        for id in 1..=3 {
            mgr.insert(mail(id, 10, 20));
        }
        assert_eq!(mgr.unread_count(20), 3);
        mgr.get_mut(1).unwrap().unread = false;
        mgr.get_mut(2).unwrap().deleted_by_receiver = true;
        assert_eq!(mgr.unread_count(20), 1);
    }

    #[test]
    fn removing_a_message_drops_its_attachments_too() {
        let mut mgr = MailManager::default();
        mgr.insert(mail(1, 10, 20));
        mgr.attachments
            .insert(1, crate::model::inventory::Inventory::default());
        assert!(mgr.remove(1).is_some());
        assert!(mgr.messages.is_empty() && mgr.attachments.is_empty());
    }

    #[test]
    fn mail_type_ordinals_match_the_wire() {
        assert_eq!(MailType::Regular.id(), 0);
        assert_eq!(MailType::Birthday.id(), 3);
        assert_eq!(MailType::from_id(3), MailType::Birthday);
        assert_eq!(
            MailType::from_id(99),
            MailType::Regular,
            "unknown ordinals degrade to REGULAR"
        );
    }
}

/// A `drop_time_ms` of -1 means protected: no decay is scheduled.
#[derive(Debug, Clone, Copy)]
pub struct GroundItemRow {
    pub object_id: i32,
    pub item_id: i32,
    pub count: i64,
    pub enchant_level: i32,
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub drop_time_ms: i64,
    pub equipable: bool,
}

#[derive(Debug, Clone)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "the boolean columns of the `messages` table"
)]
pub struct MailRow {
    pub message_id: i32,
    pub sender_id: i32,
    pub receiver_id: i32,
    pub subject: String,
    pub content: String,
    pub expiration: i64,
    pub req_adena: i64,
    pub has_attachments: bool,
    pub unread: bool,
    pub deleted_by_sender: bool,
    pub deleted_by_receiver: bool,
    pub send_by_system: i32,
    pub returned: bool,
    pub item_id: i32,
    pub enchant_lvl: i32,
    pub elementals: [i32; 6],
}

#[derive(Debug, Clone)]
pub struct ManorRow<L> {
    pub castle_id: i32,
    pub next_period: bool,
    pub line: L,
}

#[derive(Debug, Clone)]
pub struct SiegeClanRow {
    pub castle_id: i32,
    pub clan_id: i32,
    pub kind: i32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FortRow {
    pub id: i32,
    pub siege_date: i64,
    pub last_owned_time: i64,
    pub owner_id: i32,
    pub state: i32,
    pub castle_id: i32,
    pub supply_level: i32,
}

pub type ClanHallRow = entities::entity::clanhall::Model;

pub type ClanHallBidRow = entities::entity::clanhall_auctions_bidders::Model;

pub type AnnouncementRow = entities::entity::announcements::Model;

#[derive(Debug, Clone)]
pub struct ResidenceFunctionRow {
    pub residence_id: i32,
    pub func_id: i32,
    pub level: i32,
    pub expiration: i64,
}

#[derive(Debug, Clone)]
pub struct OlympiadNobleRow {
    pub char_id: i32,
    pub name: String,
    pub class_id: i32,
    pub points: i32,
    pub comp_done: i32,
    pub comp_won: i32,
    pub comp_lost: i32,
    pub comp_drawn: i32,
    pub comp_done_week: i32,
}

#[derive(Debug, Clone)]
pub struct BirthdayDay {
    /// `"MM-DD"`, zero-padded.
    pub month_day: String,
    pub year: i32,
}

#[derive(Debug, Clone)]
pub struct BirthdayMatch {
    pub char_id: i32,
    pub name: String,
    pub create_date: String,
    pub year: i32,
}

/// `date` is half of the key, kept as the database returns it so the delete
/// matches; `items` is `itemId count enchant;itemId count;itemId…`.
pub type CustomMailRow = entities::entity::custom_mail::Model;

#[derive(Debug, Clone)]
pub struct HeroRow {
    pub char_id: i32,
    pub class_id: i32,
    pub count: i32,
    pub name: String,
    pub clan_id: i32,
    pub message: String,
    /// Hero status at login needs crowned and claimed.
    pub claimed: bool,
}

#[derive(Debug, Clone)]
pub struct CursedWeaponRow {
    pub item_id: i32,
    pub char_id: i32,
    pub player_reputation: i32,
    pub player_pk_kills: i32,
    pub nb_kills: i32,
    pub end_time: i64,
}

#[derive(Debug, Clone)]
pub struct CommissionItemRow {
    pub commission_id: i64,
    pub owner_id: i32,
    pub item: data::model::char_data::ItemRow,
    pub price_per_unit: i64,
    pub start_millis: i64,
    pub duration_days: i32,
    pub discount_percent: i32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CharDetailRow {
    pub char_id: i32,
    pub level: i32,
    pub class_id: i32,
    pub clan_id: i32,
    pub create_date: String,
    pub last_access: i64,
}

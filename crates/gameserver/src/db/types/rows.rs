//! The plain row structs the `queries` readers hand back — one per table
//! shape, with no behaviour beyond what the loader needs.

/// One `itemsonground` row (Java `ItemsOnGroundManager`'s insert/select tuple).
///
/// `drop_time_ms` carries Java's `-1 = protected` convention verbatim; the
/// loader turns it back into "no decay scheduled".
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

/// The `messages` columns, flattened for binding. Booleans go to the DB as the
/// strings `'true'`/`'false'` exactly like Java (the column is an enum there).
#[derive(Debug, Clone)]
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
    /// The commission sale preview (`itemId`, `enchantLvl`, `elementals`).
    pub item_id: i32,
    pub enchant_lvl: i32,
    pub elementals: [i32; 6],
}

/// One `castle_manor_production` row — a seed the manor sells.
#[derive(Debug, Clone)]
pub struct ManorProductionRow {
    pub castle_id: i32,
    pub seed_id: i32,
    pub amount: i64,
    pub start_amount: i64,
    pub price: i64,
    pub next_period: bool,
}

/// One `castle_manor_procure` row — a crop the manor buys back.
#[derive(Debug, Clone)]
pub struct ManorProcureRow {
    pub castle_id: i32,
    pub crop_id: i32,
    pub amount: i64,
    pub start_amount: i64,
    pub price: i64,
    pub reward_type: i32,
    pub next_period: bool,
}

/// One `siege_clans` row — a clan registered for a castle's siege.
#[derive(Debug, Clone)]
pub struct SiegeClanRow {
    pub castle_id: i32,
    pub clan_id: i32,
    pub kind: i32,
}

/// The mutable half of a `fort` row.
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

/// One `clanhall` row — a hall's persisted ownership.
#[derive(Debug, Clone)]
pub struct ClanHallRow {
    pub id: i32,
    pub owner_id: i32,
    pub paid_until: i64,
}

/// One `clanhall_auctions_bidders` row — a clan's standing bid.
#[derive(Debug, Clone)]
pub struct ClanHallBidRow {
    pub hall_id: i32,
    pub clan_id: i32,
    pub bid: i64,
    pub bid_time: i64,
}

/// One `residence_functions` row — an active hall function upgrade.
#[derive(Debug, Clone)]
pub struct ResidenceFunctionRow {
    pub residence_id: i32,
    pub func_id: i32,
    pub level: i32,
    pub expiration: i64,
}

/// One `olympiad_nobles` row — a noble's persisted Olympiad record.
#[derive(Debug, Clone)]
pub struct OlympiadNobleRow {
    pub char_id: i32,
    /// `characters.char_name`, read through a join and not stored.
    pub name: String,
    pub class_id: i32,
    pub points: i32,
    pub comp_done: i32,
    pub comp_won: i32,
    pub comp_lost: i32,
    pub comp_drawn: i32,
    pub comp_done_week: i32,
}

/// One day `TaskBirthday` checks: the `MM-DD` the `create_date` must end in,
/// and the year whose anniversary it is (the age is measured against that).
#[derive(Debug, Clone)]
pub struct BirthdayDay {
    /// `"MM-DD"`, zero-padded — Java's `"%-" + getNum(month + 1) + "-" + getNum(day)`.
    pub month_day: String,
    pub year: i32,
}

/// One character found by [`super::command::DbCommand::LoadBirthdays`].
#[derive(Debug, Clone)]
pub struct BirthdayMatch {
    pub char_id: i32,
    pub name: String,
    /// `characters.create_date`, `YYYY-MM-DD` — only the year is read back.
    pub create_date: String,
    /// The year whose anniversary this is, from the day that matched.
    pub year: i32,
}

/// One pending `custom_mail` row — the table an operator writes into to hand a
/// character mail from outside the game.
#[derive(Debug, Clone)]
pub struct CustomMailRow {
    /// The timestamp column, half of the composite key. Kept as the string the
    /// DB returns so the delete matches byte-for-byte.
    pub date: String,
    pub receiver: i32,
    pub subject: String,
    pub message: String,
    /// `itemId count enchant;itemId count;itemId…` — see `parse_item_list`.
    pub items: String,
}

/// One `heroes` row (`played = 1`) — a currently-crowned hero.
#[derive(Debug, Clone)]
pub struct HeroRow {
    pub char_id: i32,
    pub class_id: i32,
    /// How many times this character has been a hero (Java `count`).
    pub count: i32,
    /// The hero's character name + clan id (for the `ExHeroList` display),
    /// resolved via a join at load and from the noble/player at crown time. Not
    /// persisted — the `heroes` table has no such columns.
    pub name: String,
    pub clan_id: i32,
    /// The hero's words (`heroes.message`), shown atop the hero diary window.
    pub message: String,
    /// `heroes.claimed` (a `'true'`/`'false'` string column): whether the crowned
    /// character has collected the status at the Monument of Heroes. Java's
    /// `Hero.isHero` — the predicate that grants hero status at login — is
    /// crowned **and** claimed; `isUnclaimedHero` is crowned and not.
    pub claimed: bool,
}

/// One `cursed_weapons` row — the persisted wielder state of a cursed weapon.
#[derive(Debug, Clone)]
pub struct CursedWeaponRow {
    pub item_id: i32,
    pub char_id: i32,
    pub player_reputation: i32,
    pub player_pk_kills: i32,
    pub nb_kills: i32,
    pub end_time: i64,
}

/// One `commission_items` row with its item (`items`, `loc = COMMISSION`), as
/// `ItemCommissionManager`'s constructor pairs them (R9).
#[derive(Debug, Clone)]
pub struct CommissionItemRow {
    pub commission_id: i64,
    /// The item's `owner_id`: the seller.
    pub owner_id: i32,
    pub item: crate::model::char_data::ItemRow,
    pub price_per_unit: i64,
    /// `start_time`, as epoch millis.
    pub start_millis: i64,
    pub duration_days: i32,
    pub discount_percent: i32,
}

/// The character row behind an offline `ExFriendDetailInfo` (Java
/// `CharInfoTable`'s level, class, clan, creation date and last access).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CharDetailRow {
    pub char_id: i32,
    pub level: i32,
    pub class_id: i32,
    pub clan_id: i32,
    /// `characters.create_date`, `YYYY-MM-DD`.
    pub create_date: String,
    /// `characters.lastAccess`, epoch milliseconds.
    pub last_access: i64,
}

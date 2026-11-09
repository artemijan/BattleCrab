//! The DB thread (THREADING_MODEL §1). A dedicated OS thread owns the SQLite
//! pool; the game thread never blocks on the database — it sends [`DbCommand`]s
//! and drains [`DbEvent`]s each tick. Character id allocation lives here too
//! (a minimal `IdManager`).
//!
//! [`spawn`] is the entry point and lives here; the rest is split by role and
//! re-exported, so callers keep saying `db::DbCommand` / `db::load_characters`
//! and never name a submodule:
//!
//! - `types` — the [`DbCommand`] / [`DbEvent`] protocol between the two
//!   threads, plus the payloads each half carries and the plain row structs
//!   the queries return.
//! - `character` — the character-load bundle ([`CharData`] and the rows it
//!   carries), restored for the selection screen and enter-world.
//! - `boot` — the schema check and the unprompted boot loads (`ClansLoaded`
//!   must be sent last; the game loop releases the login link on it).
//! - `commands` — the thread's main loop: receive a [`DbCommand`], run it,
//!   emit any [`DbEvent`].
//! - `queries` — the `load_*` readers and the handful of writers they sit
//!   beside; the only place that speaks sea-orm, split by the same domains
//!   as `commands`.

use std::thread::JoinHandle;

mod boot;
mod character;
mod commands;
mod queries;
mod types;

pub use boot::GroundItemBootConfig;
pub(crate) use boot::{clean_up_database, send_boot_events, verify_schema};
pub use character::{CharData, FriendInfo, ItemRow};
pub(crate) use commands::run;
pub(crate) use queries::account::{
    load_buffer_schemes, load_favorites, load_premium, load_rebirths,
};
pub(crate) use queries::character_load::{load_char_infos, reload};
pub(crate) use queries::character_store::{
    count_characters, create_character, delete_char, name_exists, store_player,
};
pub(crate) use queries::clans::{
    load_clan_notices, load_clan_wars, load_clans, load_crests, load_recruit_applicants,
    load_recruit_clans, load_recruit_waiting,
};
pub use queries::commerce::{OfflinePlayRow, OfflineTraderRow};
pub(crate) use queries::commerce::{
    load_black_coupon, load_buy_list_stock, load_clan_dungeon_ranking, load_gacha_history,
    load_gacha_warehouse, load_item_auctions, load_item_transactions, load_leonas_ranking,
    load_mable_game, load_offline_players, load_offline_traders, load_party_matching_history,
    load_revenge_history, load_world_exchange,
};
pub(crate) use queries::minigames::{load_mdt_bets, load_mdt_history};
pub(crate) use queries::olympiad::{load_hero_counts, load_hero_diary, load_heroes, load_olympiad};
pub(crate) use queries::residences::{
    load_castles, load_clan_hall_bidders, load_clan_hall_owners, load_cursed_weapons, load_forts,
    load_hired_siege_guards, load_manor_procure, load_manor_production, load_residence_functions,
    load_siege_clans, load_siege_guards,
};
pub(crate) use queries::social::{
    BLOCK_RELATION, load_all_block_lists, load_bot_reports, load_mail, load_punishments,
};
pub use queries::world::NpcRespawnRow;
pub(crate) use queries::world::{
    clear_ground_items, load_announcements, load_global_variables, load_grandboss_data,
    load_ground_items, load_instance_times, load_next_id, load_npc_respawns, store_ground_items,
};
pub(crate) use queries::{item_row_model, warn_err};
pub use types::command::DbCommand;
pub use types::event::DbEvent;
pub use types::rows::{
    AchievementBoxRow, AdenLabRow, AnnouncementRow, BirthdayDay, BirthdayMatch, BlackCouponRow,
    CharInfoRow, CharRankRow, ClanDungeonRankingRow, ClanHallBidRow, ClanHallRow, ClanRankRow,
    CursedWeaponRow, CustomMailRow, DailyMissionRow, FreightItemRow, FriendDetailRow,
    GachaHistoryRow, GroundItemRow, HeroRankRow, HeroRow, HuntPassRow, ItemRestoreRow,
    ItemReuseRow, ItemTransactionRow, MableRow, MailRow, ManorProcureRow, ManorProductionRow,
    OlyPlace, OlyRankRow, OlympiadEomRow, OlympiadNobleRow, PetRankRow, PetRow, PrisonerRow,
    PurgeRow, PvpRankRow, RandomCraftRow, RankingRows, RelicCollectionRow, RelicRow,
    ResidenceFunctionRow, RevengePlayer, RevengeRow, SiegeClanRow, SkillBuffRow, SkillReuseRow,
    SpiritRow, SummonRow, WorldExchangeRow,
};
pub use types::save::{NewCharacter, NewItem, NewShortcut, PlayerSaveData, PlayerSnapshot};
pub use types::{CmdTx, CreateResult};

/// The `IdManager.ini` half the DB thread owns: the boot clean-up and the
/// object-id range. One pool for every world-object type (characters, items,
/// …), as Java's `IdManager` is.
#[derive(Debug, Clone, Copy)]
pub struct IdManagerBoot {
    /// `DatabaseCleanUp`.
    pub clean_up: bool,
    /// `FirstObjectId`.
    pub first_object_id: i64,
    /// `LastObjectId`, inclusive.
    pub last_object_id: i64,
}

impl IdManagerBoot {
    /// The dist range, with or without the clean-up.
    pub fn dist(clean_up: bool) -> Self {
        Self {
            clean_up,
            first_object_id: 0x1000_0000,
            last_object_id: i64::from(i32::MAX),
        }
    }
}

/// `WeddingConfig.ALLOW_WEDDING` as `GameClient.deleteCharByObjId` reads
/// it: set by the game thread once its config is in place, since the
/// character deletes run here (some inside a character-list load).
pub(crate) static DELETE_COUPLES_WITH_CHARACTER: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// How many object ids each `IdBlock` reservation hands the game thread.
pub const ID_BLOCK_SIZE: i64 = 5000;

pub type CmdRx = tokio::sync::mpsc::UnboundedReceiver<DbCommand>;

/// Sender facade for the DB thread's share of the unified service→game
/// channel ([`crate::events::GameEvent`]); a send wakes the sleeping game
/// loop, which is what lets a mid-handler read's continuation run the moment
/// the row arrives instead of at the next tick boundary.
#[derive(Clone)]
pub struct EventTx(pub crate::events::GameEventTx);

impl EventTx {
    /// An `Err` means the game thread is gone — callers treat it as shutdown.
    pub fn send(&self, event: DbEvent) -> Result<(), std::sync::mpsc::SendError<()>> {
        self.0
            .send(crate::events::GameEvent::Db(event))
            .map_err(|_| std::sync::mpsc::SendError(()))
    }
}

/// Spawn the DB thread. It creates and owns the pool on its own runtime.
pub fn spawn(
    url: String,
    max_connections: u32,
    max_characters: i32,
    ids: IdManagerBoot,
    ground_items: GroundItemBootConfig,
    cmd_rx: CmdRx,
    event_tx: EventTx,
) -> JoinHandle<()> {
    std::thread::Builder::new()
        .name("db-thread".to_string())
        .spawn(move || {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .expect("db thread runtime");
            rt.block_on(run(
                url,
                max_connections,
                max_characters,
                ids,
                ground_items,
                cmd_rx,
                event_tx,
            ));
        })
        .expect("failed to spawn db thread")
}

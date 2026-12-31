use std::thread::JoinHandle;

pub const ITEM_VAR_VISUAL_ID: &str = "visualId";
pub const ITEM_VAR_APPEARANCE_STONE_ID: &str = "visualAppearanceStoneId";
pub const ITEM_VAR_APPEARANCE_LIFE_TIME: &str = "visualAppearanceLifetime";
pub const SECAUTH_VAR_PWD: &str = "secauth_pwd";
pub const SECAUTH_VAR_WTE: &str = "secauth_wte";

mod boot;
mod commands;
pub mod health;
mod queries;
mod types;

pub use boot::GroundItemBootConfig;
pub(crate) use boot::{clean_up_database, send_boot_events, verify_schema};
pub(crate) use commands::run;
pub(crate) use queries::account::{load_buffer_schemes, load_favorites, load_premium};
pub(crate) use queries::character_load::{load_char_ids_by_name, load_character, reload};
pub(crate) use queries::character_store::{
    count_characters, create_character, create_checks, delete_char, name_exists, store_player,
    store_players,
};
pub(crate) use queries::clans::{
    load_clan_notices, load_clan_wars, load_clans, load_crests, load_recruit_applicants,
    load_recruit_clans, load_recruit_waiting,
};
pub use queries::commerce::OfflineTraderRow;
pub(crate) use queries::commerce::{
    load_commission_items, load_item_auctions, load_offline_traders,
};
pub(crate) use queries::minigames::load_mdt_history;
pub(crate) use queries::olympiad::{load_hero_diary, load_hero_fights, load_heroes, load_olympiad};
pub(crate) use queries::residences::{
    load_castle_functions, load_castles, load_cursed_weapons, load_forts, load_hired_siege_guards,
    load_manor, load_residence_functions, load_siege_clans, load_siege_guards,
};
pub(crate) use queries::social::{
    BLOCK_RELATION, load_all_block_lists, load_mail, load_mentees, load_punishments,
};
pub use queries::world::NpcRespawnRow;
pub(crate) use queries::world::{
    clear_ground_items, load_grandboss_data, load_ground_items, load_instance_times, load_next_id,
    load_npc_respawns, store_ground_items,
};
pub(crate) use queries::{
    delete, insert, insert_new, item_row_model, load_or_empty, store_item_extras, update,
    update_by_id, upsert, warn_err,
};
pub use types::command::DbCommand;
pub use types::event::DbEvent;
pub use types::rows::{
    AnnouncementRow, BirthdayDay, BirthdayMatch, CharDetailRow, ClanHallBidRow, ClanHallRow,
    CommissionItemRow, CursedWeaponRow, CustomMailRow, FortRow, GroundItemRow, HeroRow, MailRow,
    ManorRow, OlympiadNobleRow, ResidenceFunctionRow, SiegeClanRow,
};
pub use types::save::{NewCharacter, NewItem, NewShortcut, PlayerSaveData, PlayerSnapshot};
pub use types::{CmdTx, CreateResult};

#[derive(Debug, Clone, Copy)]
pub struct IdManagerBoot {
    pub clean_up: bool,
    pub first_object_id: i64,
    pub last_object_id: i64,
}

impl IdManagerBoot {
    #[must_use]
    pub fn dist(clean_up: bool) -> Self {
        Self {
            clean_up,
            first_object_id: 0x1000_0000,
            last_object_id: i64::from(i32::MAX),
        }
    }
}

pub const ID_BLOCK_SIZE: i64 = 5000;

pub type CmdRx = tokio::sync::mpsc::UnboundedReceiver<DbCommand>;

/// A send wakes the sleeping game loop, so a waiting handler continues at once.
#[derive(Clone)]
pub struct EventTx(
    pub std::sync::Arc<dyn Fn(DbEvent) -> Result<(), std::sync::mpsc::SendError<()>> + Send + Sync>,
);

impl EventTx {
    /// # Errors
    ///
    /// When the game thread is gone.
    pub fn send(&self, event: DbEvent) -> Result<(), std::sync::mpsc::SendError<()>> {
        self.0(event)
    }
}

#[must_use]
pub fn spawn_with_defaults(url: String, event_tx: EventTx) -> (CmdTx, JoinHandle<()>) {
    let (cmd_tx, cmd_rx) = tokio::sync::mpsc::unbounded_channel();
    let ids = IdManagerBoot::dist(false);
    let ground_items = GroundItemBootConfig::default();
    let thread = spawn(url, 1, 7, ids, ground_items, cmd_rx, event_tx);
    (cmd_tx, thread)
}

/// # Panics
///
/// When the thread cannot be started.
#[must_use]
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

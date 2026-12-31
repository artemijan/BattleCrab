use crate::game_loop::activities::four_sepulchers::FsState;
use crate::game_loop::events::long_time_event::LongTimeEvents;
use crate::game_loop::events::saving_santa::SavingSantaState;
use crate::game_loop::moderation::captcha::CaptchaState;
use crate::game_loop::net::unsaved_moves::UnsavedMoves;
use crate::game_loop::npc::bosses::fight_state::BelethChamber;
use crate::game_loop::npc::bosses::sailren::SailrenFight;
use crate::game_loop::npc::harnak_rooms::Rooms;
use crate::game_loop::panic_guard::PanicLog;
use crate::game_loop::quests::timers::QuestTimers;
use crate::game_loop::quests::timers::ScriptTimers;
use crate::game_loop::upkeep::announcements::Announcements;
use bevy_ecs::component::{Component, Mutable};
use commons::number::ToNumber;
use data::item_data::template::ItemTemplate;
use data::model::boat::BoatRoutes;
use data::model::commission::Commission;
use data::model::components::player::AdminFlags;
use data::model::mentoring::Mentoring;
use rustc_hash::FxHashMap;

use crate::game_loop::scheduler::{ScheduledTask, Scheduler};
use crate::game_loop::session::{ClientSession, ClientTable};
use data::GameData;
use data::model::region::RegionKey;
use data::store::EntityStore;
use geo::GeoEngine;
use network::loginlink::CommandTx;
use network::loginlink::SessionKey;
use rand::RngExt;

/// `add_date` is the display string `yyyy-MM-dd HH:mm:ss`, stored verbatim.
#[derive(Clone, Debug)]
pub struct Favorite {
    pub fav_id: i32,
    pub title: String,
    pub bypass: String,
    pub add_date: String,
}

#[derive(Default, Clone, Debug)]
pub struct RegionIndex {
    columns: rustc_hash::FxHashMap<(i32, i32), Vec<(i32, Vec<i32>)>>,
}

impl RegionIndex {
    #[must_use]
    pub fn get(&self, region: &RegionKey) -> Option<&Vec<i32>> {
        self.columns
            .get(&(region.0, region.1))?
            .iter()
            .find(|(z, _)| *z == region.2)
            .map(|(_, ids)| ids)
    }

    pub fn insert(&mut self, region: RegionKey, id: i32) {
        let layers = self.columns.entry((region.0, region.1)).or_default();
        match layers.iter_mut().find(|(z, _)| *z == region.2) {
            Some((_, ids)) => ids.push(id),
            None => layers.push((region.2, vec![id])),
        }
    }

    pub fn remove(&mut self, region: &RegionKey, id: i32) -> bool {
        let col = (region.0, region.1);
        let Some(layers) = self.columns.get_mut(&col) else {
            return false;
        };
        let Some(li) = layers.iter().position(|(z, _)| *z == region.2) else {
            return false;
        };
        let ids = &mut layers[li].1;
        let before = ids.len();
        ids.retain(|&x| x != id);
        let found = ids.len() != before;
        if ids.is_empty() {
            layers.swap_remove(li);
            if layers.is_empty() {
                self.columns.remove(&col);
            }
        }
        found
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.columns.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = (RegionKey, &Vec<i32>)> + '_ {
        self.columns
            .iter()
            .flat_map(|(&(x, y), layers)| layers.iter().map(move |(z, ids)| ((x, y, *z), ids)))
    }

    pub fn keys(&self) -> impl Iterator<Item = RegionKey> + '_ {
        self.iter().map(|(k, _)| k)
    }

    pub fn values(&self) -> impl Iterator<Item = &Vec<i32>> + '_ {
        self.iter().map(|(_, ids)| ids)
    }

    pub fn retain_ids(&mut self, mut keep: impl FnMut(i32) -> bool) {
        self.columns.retain(|_, layers| {
            layers.retain_mut(|(_, ids)| {
                ids.retain(|&id| keep(id));
                !ids.is_empty()
            });
            !layers.is_empty()
        });
    }

    pub fn visible_from(&self, region: RegionKey) -> impl Iterator<Item = i32> + '_ {
        let nobody = self.columns.len() < 9
            && !self
                .columns
                .keys()
                .any(|&(x, y)| (x - region.0).abs() <= 1 && (y - region.1).abs() <= 1);
        let columns = if nobody { 0..0 } else { -1..2 };
        columns.flat_map(move |dx| {
            (-1..=1).flat_map(move |dy| {
                self.columns
                    .get(&(region.0 + dx, region.1 + dy))
                    .into_iter()
                    .flatten()
                    .filter(move |(z, _)| (z - region.2).abs() <= 1)
                    .flat_map(|(_, ids)| ids.iter().copied())
            })
        })
    }
}

pub struct WaitingClient {
    pub client_id: u32,
    pub session_key: SessionKey,
}

pub struct LoginState {
    pub link: CommandTx,
    pub waiting: FxHashMap<String, WaitingClient>,
    /// Account name → client id.
    pub accounts_in_gameserver: FxHashMap<String, u32>,
    pub server_id: Option<i32>,
    pub server_name: Option<String>,
    pub server_status: i32,
    pub max_players: i32,
    /// Releases the login-link task once all boot data is loaded, so players
    /// are not routed to a half-loaded world.
    pub ready: Option<tokio::sync::oneshot::Sender<()>>,
}

pub struct AuthGuard {
    pub cfg: data::config::SecurityConfig,
    /// Address → epoch ms of each recent strike, oldest first.
    pub strikes: FxHashMap<std::net::IpAddr, Vec<i64>>,
}

impl Default for AuthGuard {
    /// Off by default, so a test's unauthenticated session is not dropped while
    /// the clock runs.
    fn default() -> Self {
        Self {
            cfg: data::config::SecurityConfig {
                unauthenticated_timeout_ms: 0,
                ..Default::default()
            },
            strikes: FxHashMap::default(),
        }
    }
}

impl LoginState {
    fn new(link: CommandTx) -> Self {
        Self {
            link,
            waiting: FxHashMap::default(),
            accounts_in_gameserver: FxHashMap::default(),
            server_id: None,
            server_name: None,
            server_status: network::loginlink::status::STATUS_AUTO,
            max_players: 0,
            ready: None,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct RegionActivation {
    pub activate_at: u64,
    pub active_until: u64,
}

#[expect(
    clippy::struct_excessive_bools,
    reason = "server-wide switches of unrelated features"
)]
pub struct World {
    pub tick: u64,
    pub scheduler: Scheduler,
    pub clients: ClientTable,
    pub hwids: FxHashMap<u32, network::client_packets::session::HardwareInfo>,
    pub protocol_versions: FxHashMap<u32, i32>,
    pub client_tracerts: FxHashMap<u32, [[u8; 4]; 5]>,
    pub(crate) secondary_auth:
        FxHashMap<u32, crate::game_loop::client::secondary_auth::SecondaryAuth>,
    pub(crate) secondary_auth_waiting: rustc_hash::FxHashSet<u32>,
    /// Players whose `RequestItemList` is ignored: the client sends spurious
    /// ones while a shop, warehouse or wear window opens, and answering them
    /// clobbers the window.
    pub inventory_blocked: rustc_hash::FxHashSet<i32>,
    /// Players with a running siege fame chain → its generation; arm only
    /// without an entry, or every zone revalidation starts another earner.
    pub siege_fame_armed: rustc_hash::FxHashMap<i32, u64>,
    /// Unattended private shops are in `objects` but not in `clients`, so
    /// visibility scans must read this too.
    pub offline_traders: FxHashMap<i32, crate::game_loop::commerce::offline_trade::OfflineTrader>,
    pub objects: EntityStore,
    pub npc_regions: RegionIndex,
    /// The summons of `npc_regions`, in the same cells; write only through
    /// `set_summon_owner`, `move_npc_region` and `unindex_npc`.
    summon_regions: RegionIndex,
    pub panics: crate::game_loop::panic_guard::PanicLog,
    pub npcs_by_id: rustc_hash::FxHashMap<i32, Vec<i32>>,
    /// Players by region cell, offline shops included; write only through
    /// `set_player_region`, `index_player` and `unindex_player`.
    player_regions: RegionIndex,
    pub effect_zone_next_tick: FxHashMap<usize, u64>,
    /// Shadow items with a mana beat in flight → the tick it is due, which
    /// tells a beat left by an earlier session from this one's.
    pub item_mana_consuming: FxHashMap<i32, u64>,
    pub item_life_checks: FxHashMap<i32, u64>,
    /// Items linked in chat: item object id → publisher's object id; dropped
    /// when the publisher logs out.
    pub published_items: FxHashMap<i32, i32>,
    /// Object id → unix ms when the next world chat line is allowed. Not
    /// cleared on logout, or relogging would skip the cooldown.
    pub world_chat_reuse: FxHashMap<i32, i64>,
    /// Per target: trigger casts (caster, skill, ignore target type) that
    /// arrived while an earlier one was still running.
    pub trigger_casts:
        FxHashMap<i32, std::collections::VecDeque<(i32, data::model::skill::Skill, bool)>>,
    pub minions_placed: usize,
    pub fog_kill_count: i32,
    pub mammon_spawns: Vec<i32>,
    pub trasken: Option<crate::game_loop::npc::bosses::fight_state::TraskenFight>,
    pub lindvior: Option<crate::game_loop::npc::bosses::fight_state::LindviorFight>,
    pub helios: Option<crate::game_loop::npc::bosses::fight_state::HeliosFight>,
    pub ramona: Option<crate::game_loop::npc::bosses::fight_state::RamonaFight>,
    pub kelbim: Option<crate::game_loop::npc::bosses::fight_state::KelbimFight>,
    pub energy_seeds: FxHashMap<i32, usize>,
    pub necropolis: [Option<crate::game_loop::npc::bosses::fight_state::NecropolisRaid>; 2],
    pub beleth: crate::game_loop::npc::bosses::fight_state::BelethChamber,
    pub harnak_rooms: crate::game_loop::npc::harnak_rooms::Rooms,
    pub arcan_ceremony: bool,
    pub gainak_at_war: bool,
    pub megalith_kills: u32,
    pub atelia_captains_killed: u32,
    pub four_sepulchers: crate::game_loop::activities::four_sepulchers::FsState,
    pub pending_boss_spawns: Vec<(usize, usize, usize)>,
    pub boss_spawn_refs: FxHashMap<i32, (usize, usize, usize)>,
    /// `despawn_group` bumps the generation, so a pending `NpcRespawn` carrying
    /// an older one does nothing.
    pub respawn_epochs: FxHashMap<(usize, usize), u32>,
    pub door_regions: RegionIndex,
    pub static_regions: RegionIndex,
    pub next_npc_object_id: i32,
    pub id_pool: std::ops::Range<i64>,
    pub login: LoginState,
    pub auth_guard: AuthGuard,
    pub max_characters_per_account: i32,
    /// 0 = delete characters immediately.
    pub delete_days: i32,
    pub starting_adena: i64,
    pub data: GameData,
    pub boat_routes: data::model::boat::BoatRoutes,
    pub boats: Vec<i32>,
    pub air_ships: Vec<i32>,
    pub shuttles: Vec<i32>,
    pub fences: Vec<i32>,
    pub air_ship_licenses: rustc_hash::FxHashMap<i32, i32>,
    pub air_ship_docks: [crate::game_loop::space::clan_airships::Dock; 4],
    pub geo: std::sync::Arc<GeoEngine>,
    /// Non-zero = geodata movement checks are enforced.
    pub path_finding: i32,
    pub path: geo::worker::PathReqTx,
    pub path_cfg: data::config::geoengine::PathConfig,
    pub geoedit_path: String,
    pub spawn_xml_root: Option<String>,
    pub path_seq: u64,
    pub debug_packets: bool,
    pub shutdown_signal: Option<crate::game_loop::Shutdown>,
    /// (deadline tick, restart?)
    pub pending_shutdown: Option<(u64, bool)>,
    pub cfg: data::config::CombatConfig,

    pub quests: std::sync::Arc<crate::game_loop::quests::QuestRegistry>,
    pub(crate) script_hooks: &'static crate::game_loop::script_hooks::ScriptHooks,
    pub script_timers: crate::game_loop::quests::timers::ScriptTimers,
    pub quest_timers: crate::game_loop::quests::timers::QuestTimers,
    pub long_time_events: crate::game_loop::events::long_time_event::LongTimeEvents,
    pub saving_santa: crate::game_loop::events::saving_santa::SavingSantaState,
    pub region_activation: rustc_hash::FxHashMap<RegionKey, RegionActivation>,

    pub clans: FxHashMap<i32, data::model::clan::Clan>,
    pub clan_wars: Vec<data::model::clan::ClanWar>,
    pub crests: FxHashMap<i32, data::model::clan::Crest>,
    /// Crest ids are never reused, so a client's cached image never shows for a
    /// new crest.
    pub next_crest_id: i32,
    pub clan_ranks: FxHashMap<i32, i32>,
    pub recruit_waiting: FxHashMap<i32, data::model::clan_entry::PledgeWaitingInfo>,
    pub recruit_clans: FxHashMap<i32, data::model::clan_entry::PledgeRecruitInfo>,
    /// Clan id → applicant player id → application.
    pub recruit_applicants:
        FxHashMap<i32, FxHashMap<i32, data::model::clan_entry::PledgeApplicantInfo>>,
    /// The value is the tick the re-registration cooldown expires.
    pub recruit_player_lock: FxHashMap<i32, u64>,
    pub recruit_clan_lock: FxHashMap<i32, u64>,

    pub grand_bosses: FxHashMap<i32, data::model::grand_boss::GrandBoss>,

    /// Only ever increments: after 200 entries the lair locks until restart.
    pub valakas_entry_count: u32,
    pub sailren: crate::game_loop::npc::bosses::sailren::SailrenFight,

    pub cursed_weapons: Vec<data::model::cursed_weapon::CursedWeapon>,

    pub castles: Vec<data::model::castle::Castle>,
    pub castle_side_npcs: FxHashMap<i32, Vec<i32>>,

    pub sieges: FxHashMap<i32, data::model::siege::Siege>,
    /// Clan id → (kills, deaths). Belongs to the clan, not to a siege: only the
    /// end of a castle siege zeroes it, for that siege's clans.
    pub siege_kill_counts: FxHashMap<i32, (i32, i32)>,

    pub forts: std::collections::BTreeMap<i32, data::model::fort::Fort>,

    pub manor: data::model::manor::ManorState,

    pub clan_halls: FxHashMap<i32, data::model::clan_hall::ClanHall>,

    /// Hall id → clan id → bid.
    pub clan_hall_bids: FxHashMap<i32, FxHashMap<i32, data::model::clan_hall::ClanHallBid>>,

    /// Hall id → function id → function.
    pub clan_hall_functions: FxHashMap<i32, FxHashMap<i32, data::model::clan_hall::ActiveFunction>>,

    /// (castle id, function type). Runtime only: bought functions do not
    /// survive a restart.
    pub castle_functions: FxHashMap<(i32, i32), data::model::castle::CastleFunc>,

    /// Clan id → (enabled, notice).
    pub clan_notices: FxHashMap<i32, (bool, String)>,

    pub auction_end_tick: u64,

    pub siege_guards: FxHashMap<i32, Vec<data::model::siege::StationedGuard>>,

    pub zone_debug_items: Vec<i32>,

    /// (list id, item id) → limited stock; an absent key means full stock.
    pub buy_list_stock: FxHashMap<(i32, i32), crate::game_loop::commerce::shop::ProductStock>,

    pub mercenaries: FxHashMap<i32, Vec<data::model::siege::Mercenary>>,

    pub olympiad: data::model::olympiad::OlympiadState,

    pub instances: data::model::instance::InstanceManager,

    pub events: data::model::event::EventManager,

    pub item_auctions: data::model::item_auction::ItemAuctionManager,

    pub matching_rooms: data::model::matching_room::MatchingRoomManager,

    pub mail: data::model::mail::MailManager,
    pub mentoring: data::model::mentoring::Mentoring,
    pub commission: data::model::commission::Commission,

    /// Keys are lowercased.
    pub char_ids_by_name: FxHashMap<String, i32>,
    pub char_names_by_id: FxHashMap<i32, String>,
    pub char_access_levels: FxHashMap<i32, i32>,

    /// Owner id → blocked ids, offline characters included; ask through
    /// `block_list::is_blocked`, which also covers block-all.
    pub block_lists: FxHashMap<i32, rustc_hash::FxHashSet<i32>>,

    pub monster_race: data::model::monster_race::MonsterRaceState,

    pub punishments: data::model::punishment::PunishmentManager,

    pub bot_reports: crate::game_loop::moderation::bot_report::BotReportTable,
    pub captcha: crate::game_loop::moderation::captcha::CaptchaState,

    pub petitions: data::model::petition::PetitionManager,

    /// Account name (lowercase) → expiry in unix ms.
    pub premium: FxHashMap<String, i64>,

    /// Scheme names are matched case-insensitively.
    pub buffer_schemes: FxHashMap<i32, Vec<(String, Vec<i32>)>>,

    /// Newest first.
    pub bbs_favorites: FxHashMap<i32, Vec<Favorite>>,

    pub next_fav_id: i32,

    /// Player → (title, bypass) of the last board page visited.
    pub cb_last_bypass: FxHashMap<i32, (String, String)>,

    pub parties: FxHashMap<u32, data::model::party::Party>,
    pub next_party_id: u32,
    pub command_channels: FxHashMap<u32, data::model::command_channel::CommandChannel>,
    pub next_command_channel_id: u32,
    /// Target → channeled skill id → channelers. The number of channelers is
    /// the level the skill lands at.
    pub channelized: FxHashMap<i32, FxHashMap<i32, rustc_hash::FxHashSet<i32>>>,
    pub global_vars: FxHashMap<String, String>,
    pub(crate) announcements: crate::game_loop::upkeep::announcements::Announcements,
    pub duels: FxHashMap<u32, crate::game_loop::combat::duel::Duel>,
    pub next_duel_id: u32,
    pub ground_item_regions: RegionIndex,
    pub request_seq: u64,
    pub reco_give_seq: u64,
    pub pc_cafe_seq: u64,
    /// World-wide, so a timer armed in an earlier session of the same object id
    /// never matches a later one.
    pub decay_task_seq: u64,
    pub db: db::CmdTx,
    pub player_autosave_due: FxHashMap<i32, u64>,
    /// Players tied by items that changed hands since their last save are saved
    /// in one transaction.
    pub unsaved_moves: crate::game_loop::net::unsaved_moves::UnsavedMoves,
    /// Items stored for characters during boot, which the offline shops being
    /// loaded do not have yet.
    pub(crate) boot_deliveries: Vec<(
        i32,
        crate::game_loop::items::delivery::Container,
        data::model::inventory::Inventory,
    )>,
    /// Object id → id of its `itemsonground` row (differs for an item restored
    /// at boot). Delete the row when the item leaves the ground.
    pub stored_ground_items: FxHashMap<i32, i32>,
    pub teleport_watchdog_due: FxHashMap<i32, u64>,
    pub auto_potion_players: rustc_hash::FxHashSet<i32>,
    pub auto_play_idle: FxHashMap<i32, u32>,
    pub rng: std::cell::RefCell<rand::rngs::StdRng>,
    pub(crate) quest_attack_skill: Option<i32>,
    pub(crate) skill_item_potion: bool,
    /// (player, item id, newly created); run at the end of the tick.
    pub(crate) pending_item_events: Vec<(i32, i32, bool)>,
    /// (npc, target) hate changes found through `&World`, settled after each
    /// NPC think and at the end of the tick.
    pub(crate) pending_hate_write_backs: std::cell::RefCell<Vec<(i32, i32)>>,
    #[cfg(test)]
    pub forced_rolls: std::cell::RefCell<std::collections::VecDeque<i32>>,
    #[cfg(test)]
    pub forced_now_millis: Option<i64>,
    pub max_connected: usize,
}

impl World {
    #[must_use]
    pub fn new(
        link: CommandTx,
        max_characters_per_account: i32,
        delete_days: i32,
        starting_adena: i64,
        data: GameData,
        db: db::CmdTx,
    ) -> Self {
        Self {
            tick: 0,
            scheduler: Scheduler::new(),
            clients: ClientTable::new(),
            hwids: FxHashMap::default(),
            protocol_versions: FxHashMap::default(),
            client_tracerts: FxHashMap::default(),
            secondary_auth: FxHashMap::default(),
            secondary_auth_waiting: rustc_hash::FxHashSet::default(),
            inventory_blocked: rustc_hash::FxHashSet::default(),
            siege_fame_armed: rustc_hash::FxHashMap::default(),
            offline_traders: FxHashMap::default(),
            objects: EntityStore::new(),
            npc_regions: RegionIndex::default(),
            summon_regions: RegionIndex::default(),
            panics: PanicLog::default(),
            npcs_by_id: rustc_hash::FxHashMap::default(),
            player_regions: RegionIndex::default(),
            effect_zone_next_tick: FxHashMap::default(),
            item_mana_consuming: FxHashMap::default(),
            item_life_checks: FxHashMap::default(),
            published_items: FxHashMap::default(),
            world_chat_reuse: FxHashMap::default(),
            trigger_casts: FxHashMap::default(),
            minions_placed: 0,
            fog_kill_count: 0,
            mammon_spawns: Vec::new(),
            trasken: None,
            lindvior: None,
            helios: None,
            ramona: None,
            kelbim: None,
            energy_seeds: FxHashMap::default(),
            necropolis: Default::default(),
            beleth: BelethChamber::default(),
            harnak_rooms: Rooms::default(),
            arcan_ceremony: false,
            gainak_at_war: false,
            megalith_kills: 0,
            atelia_captains_killed: 0,
            four_sepulchers: FsState::default(),
            pending_boss_spawns: Vec::new(),
            boss_spawn_refs: FxHashMap::default(),
            door_regions: RegionIndex::default(),
            respawn_epochs: FxHashMap::default(),
            static_regions: RegionIndex::default(),
            next_npc_object_id: crate::game_loop::npc::FIRST_NPC_OBJECT_ID,
            id_pool: 0..0,
            login: LoginState::new(link),
            auth_guard: AuthGuard::default(),
            max_characters_per_account,
            delete_days,
            starting_adena,
            data,
            boat_routes: BoatRoutes::default(),
            boats: Vec::new(),
            air_ships: Vec::new(),
            shuttles: Vec::new(),
            fences: Vec::new(),
            air_ship_licenses: FxHashMap::default(),
            air_ship_docks: Default::default(),
            geo: std::sync::Arc::new(GeoEngine::empty()),
            path_finding: 2,
            path: std::sync::mpsc::channel().0,
            path_cfg: data::config::geoengine::PathConfig::default(),
            geoedit_path: "saves/".to_string(),
            spawn_xml_root: None,
            path_seq: 0,
            debug_packets: false,
            shutdown_signal: None,
            pending_shutdown: None,
            cfg: data::config::CombatConfig::default(),
            quests: std::sync::Arc::new(crate::game_loop::quests::QuestRegistry::new(Vec::new())),
            script_hooks: &crate::game_loop::script_hooks::ScriptHooks::NONE,
            script_timers: ScriptTimers::default(),
            quest_timers: QuestTimers::default(),
            long_time_events: LongTimeEvents::default(),
            saving_santa: SavingSantaState::default(),
            region_activation: rustc_hash::FxHashMap::default(),
            clans: FxHashMap::default(),
            clan_wars: Vec::new(),
            crests: FxHashMap::default(),
            next_crest_id: 1,
            clan_ranks: FxHashMap::default(),
            recruit_waiting: FxHashMap::default(),
            recruit_clans: FxHashMap::default(),
            recruit_applicants: FxHashMap::default(),
            recruit_player_lock: FxHashMap::default(),
            recruit_clan_lock: FxHashMap::default(),
            grand_bosses: FxHashMap::default(),
            valakas_entry_count: 0,
            sailren: SailrenFight::default(),
            cursed_weapons: Vec::new(),
            castles: Vec::new(),
            castle_side_npcs: FxHashMap::default(),
            sieges: FxHashMap::default(),
            siege_kill_counts: FxHashMap::default(),
            forts: std::collections::BTreeMap::new(),
            manor: data::model::manor::ManorState::default(),
            clan_halls: FxHashMap::default(),
            clan_hall_bids: FxHashMap::default(),
            clan_hall_functions: FxHashMap::default(),
            castle_functions: FxHashMap::default(),
            clan_notices: FxHashMap::default(),
            auction_end_tick: 0,
            siege_guards: FxHashMap::default(),
            buy_list_stock: FxHashMap::default(),
            mercenaries: FxHashMap::default(),
            zone_debug_items: Vec::new(),
            olympiad: data::model::olympiad::OlympiadState::default(),
            bot_reports: crate::game_loop::moderation::bot_report::BotReportTable::default(),
            captcha: CaptchaState::default(),
            instances: data::model::instance::InstanceManager::default(),
            events: data::model::event::EventManager::default(),
            item_auctions: data::model::item_auction::ItemAuctionManager::default(),
            matching_rooms: data::model::matching_room::MatchingRoomManager::default(),
            mail: data::model::mail::MailManager::default(),
            mentoring: Mentoring::default(),
            commission: Commission::default(),
            char_ids_by_name: FxHashMap::default(),
            char_names_by_id: FxHashMap::default(),
            char_access_levels: FxHashMap::default(),
            block_lists: FxHashMap::default(),
            monster_race: data::model::monster_race::MonsterRaceState::default(),
            punishments: data::model::punishment::PunishmentManager::default(),
            petitions: data::model::petition::PetitionManager::default(),
            premium: FxHashMap::default(),
            buffer_schemes: FxHashMap::default(),
            bbs_favorites: FxHashMap::default(),
            next_fav_id: 1,
            cb_last_bypass: FxHashMap::default(),
            parties: FxHashMap::default(),
            next_party_id: 1,
            command_channels: FxHashMap::default(),
            next_command_channel_id: 1,
            channelized: FxHashMap::default(),
            global_vars: FxHashMap::default(),
            announcements: Announcements::default(),
            duels: FxHashMap::default(),
            next_duel_id: 1,
            ground_item_regions: RegionIndex::default(),
            request_seq: 0,
            reco_give_seq: 0,
            decay_task_seq: 0,
            pc_cafe_seq: 0,
            db,
            player_autosave_due: FxHashMap::default(),
            unsaved_moves: UnsavedMoves::default(),
            boot_deliveries: Vec::new(),
            stored_ground_items: FxHashMap::default(),
            teleport_watchdog_due: FxHashMap::default(),
            auto_potion_players: rustc_hash::FxHashSet::default(),
            auto_play_idle: FxHashMap::default(),
            #[cfg(test)]
            rng: std::cell::RefCell::new(rand::SeedableRng::seed_from_u64(0x5EED)),
            #[cfg(not(test))]
            rng: std::cell::RefCell::new(rand::make_rng()),
            quest_attack_skill: None,
            skill_item_potion: false,
            pending_item_events: Vec::new(),
            pending_hate_write_backs: std::cell::RefCell::new(Vec::new()),
            #[cfg(test)]
            forced_rolls: std::cell::RefCell::new(std::collections::VecDeque::new()),
            #[cfg(test)]
            forced_now_millis: None,
            max_connected: 0,
        }
    }

    /// Use this for times that gate something a client sees, so tests can pin
    /// the clock.
    #[cfg_attr(
        not(test),
        expect(
            clippy::unused_self,
            reason = "only a test build reads the pinned clock"
        )
    )]
    pub(crate) fn now_millis(&self) -> i64 {
        #[cfg(test)]
        if let Some(t) = self.forced_now_millis {
            return t;
        }
        commons::util::now_millis()
    }

    pub fn next_path_seq(&mut self) -> u64 {
        self.path_seq += 1;
        self.path_seq
    }

    pub fn next_request_seq(&mut self) -> u64 {
        self.request_seq += 1;
        self.request_seq
    }

    pub fn next_decay_task_seq(&mut self) -> u64 {
        self.decay_task_seq += 1;
        self.decay_task_seq
    }

    pub fn next_reco_give_seq(&mut self) -> u64 {
        self.reco_give_seq += 1;
        self.reco_give_seq
    }

    pub fn next_pc_cafe_seq(&mut self) -> u64 {
        self.pc_cafe_seq += 1;
        self.pc_cafe_seq
    }

    pub(crate) fn comp_opt<T: Component>(&self, id: i32) -> Option<&T> {
        self.objects.get_component(&id)
    }

    pub(crate) fn has<T: Component>(&self, id: i32) -> bool {
        self.objects.has_component::<T>(&id)
    }

    pub(crate) fn comp_shared<T: Component + PartialEq>(&self, a: i32, b: i32) -> bool {
        self.comp_is::<T>(a, |of_a| self.comp_opt(b) == Some(of_a))
    }

    pub(crate) fn item_is(&self, item_id: i32, test: impl FnOnce(&ItemTemplate) -> bool) -> bool {
        self.data.item_data.get(item_id).is_some_and(test)
    }

    pub(crate) fn comp_is<T: Component>(&self, id: i32, test: impl FnOnce(&T) -> bool) -> bool {
        self.comp_opt(id).is_some_and(test)
    }

    pub(crate) fn comp_or_default<T: Component + Clone + Default>(&self, id: i32) -> T {
        self.comp_opt(id).cloned().unwrap_or_default()
    }

    pub(crate) fn admin_flags(&self, id: i32) -> AdminFlags {
        self.comp_or_default(id)
    }

    pub(crate) fn comp_or<T: Component, R>(
        &self,
        id: i32,
        default: R,
        read: impl FnOnce(&T) -> R,
    ) -> R {
        self.comp_opt(id).map_or(default, read)
    }

    pub(crate) fn comp_edit<T: Component<Mutability = Mutable>>(
        &mut self,
        id: i32,
        edit: impl FnOnce(&mut T),
    ) {
        if let Some(component) = self.objects.get_component_mut(&id) {
            edit(component);
        }
    }

    pub(crate) fn comp_or_insert<T: Component<Mutability = Mutable> + Default>(
        &mut self,
        id: i32,
    ) -> Option<&mut T> {
        if !self.has::<T>(id) {
            self.objects.add_components(&id, T::default());
        }
        self.objects.get_component_mut(&id)
    }

    pub(crate) fn schedule_in(&mut self, ticks: u64, task: ScheduledTask) {
        self.scheduler.schedule(self.tick + ticks, task);
    }

    pub fn player_oid(&self, client_id: u32) -> Option<i32> {
        match self.clients.get(&client_id)? {
            ClientSession::InGame(s) => Some(s.player_object_id()),
            _ => None,
        }
    }

    /// Order is unspecified: sort where it can be observed.
    pub fn in_game_player_oids(&self) -> impl Iterator<Item = i32> + '_ {
        self.in_game_clients().map(|(_, object_id)| object_id)
    }

    pub fn in_game_clients(&self) -> impl Iterator<Item = (u32, i32)> + '_ {
        self.clients.iter().filter_map(|(&client_id, cs)| match cs {
            ClientSession::InGame(s) => Some((client_id, s.player_object_id())),
            _ => None,
        })
    }

    pub fn index_player(&mut self, object_id: i32, region: RegionKey) {
        if !self
            .player_regions
            .get(&region)
            .is_some_and(|ids| ids.contains(&object_id))
        {
            self.player_regions.insert(region, object_id);
        }
    }

    /// Call before despawning, while the `RegionCell` is still readable.
    pub fn unindex_player(&mut self, object_id: i32) {
        use data::model::components::space::RegionCell;
        if let Some(region) = self
            .objects
            .get_component::<RegionCell>(&object_id)
            .map(|r| r.0)
            && self.player_regions.remove(&region, object_id)
        {
            return;
        }
        self.player_regions.retain_ids(|id| id != object_id);
    }

    /// Every move of a player must go through here so the component and the
    /// index agree. Returns the previous cell only when it changed.
    pub fn set_player_region(&mut self, object_id: i32, new: RegionKey) -> Option<RegionKey> {
        use data::model::components::space::RegionCell;
        let is_player = self
            .objects
            .has_component::<data::model::Player>(&object_id);
        let cell = self.objects.get_component_mut::<RegionCell>(&object_id)?;
        let old = cell.0;
        if old == new {
            return None;
        }
        cell.0 = new;
        if !is_player {
            return Some(old);
        }
        self.player_regions.remove(&old, object_id);
        self.player_regions.insert(new, object_id);
        Some(old)
    }

    /// Leaves out offline shops, which must not count as present players.
    pub fn in_game_players_visible_from(
        &self,
        region: RegionKey,
    ) -> impl Iterator<Item = i32> + '_ {
        self.players_visible_from(region)
            .filter(|&oid| self.clients.client_of_player(oid).is_some())
    }

    /// Offline shops do not make a cell occupied.
    pub fn occupied_player_cells(&self) -> impl Iterator<Item = RegionKey> + '_ {
        self.player_regions.iter().filter_map(|(cell, ids)| {
            ids.iter()
                .any(|&oid| self.clients.client_of_player(oid).is_some())
                .then_some(cell)
        })
    }

    /// Includes offline shops; order is unspecified.
    pub fn players_visible_from(&self, region: RegionKey) -> impl Iterator<Item = i32> + '_ {
        self.player_regions.visible_from(region)
    }

    /// # Panics
    /// When a player is in the index under another region, or not at all.
    #[cfg(debug_assertions)]
    pub fn debug_check_player_regions(&mut self) {
        use data::model::components::space::RegionCell;
        let mut expected: rustc_hash::FxHashMap<RegionKey, Vec<i32>> =
            rustc_hash::FxHashMap::default();
        self.objects
            .for_each_mut::<(&data::model::Player, &RegionCell)>(|(p, cell)| {
                expected.entry(cell.0).or_default().push(p.object_id);
            });
        let mut actual: rustc_hash::FxHashMap<RegionKey, Vec<i32>> = self
            .player_regions
            .iter()
            .map(|(k, ids)| (k, ids.clone()))
            .collect();
        for ids in expected.values_mut() {
            ids.sort_unstable();
        }
        for ids in actual.values_mut() {
            ids.sort_unstable();
        }
        assert_eq!(
            actual, expected,
            "player region index drifted from the RegionCell components — a \
             player was moved without World::set_player_region"
        );
    }

    /// # Panics
    /// When the two disagree.
    #[cfg(debug_assertions)]
    pub fn debug_check_summon_regions(&mut self) {
        use data::model::components::{space::RegionCell, summons::ServitorOf};
        let mut expected: Vec<(RegionKey, i32)> = Vec::new();
        let npc_regions = &self.npc_regions;
        self.objects
            .for_each_mut::<(&data::model::npc::Npc, &RegionCell, &ServitorOf)>(
                |(npc, cell, _)| {
                    if npc_regions
                        .get(&cell.0)
                        .is_some_and(|ids| ids.contains(&npc.object_id))
                    {
                        expected.push((cell.0, npc.object_id));
                    }
                },
            );
        let mut actual: Vec<(RegionKey, i32)> = self
            .summon_regions
            .iter()
            .flat_map(|(cell, ids)| ids.iter().map(move |&id| (cell, id)))
            .collect();
        expected.sort_unstable();
        actual.sort_unstable();
        assert_eq!(
            actual, expected,
            "summon index drifted from npc_regions: use World::set_summon_owner, \
             move_npc_region and unindex_npc"
        );
    }

    pub fn broadcast_to_all_online(&self, packet: &[u8]) {
        let shared = bytes::Bytes::copy_from_slice(packet);
        for cs in self.clients.values() {
            if matches!(cs, ClientSession::InGame(_)) {
                cs.send(shared.clone());
            }
        }
    }

    pub fn npcs_visible_from(&self, region: RegionKey) -> Vec<i32> {
        self.npc_regions.visible_from(region).collect()
    }

    pub fn summons_visible_from(&self, region: RegionKey) -> impl Iterator<Item = i32> + '_ {
        self.summon_regions.visible_from(region)
    }

    pub fn set_summon_owner(
        &mut self,
        npc_oid: i32,
        link: data::model::components::summons::ServitorOf,
    ) {
        use data::model::components::{space::RegionCell, summons::ServitorOf};
        let known = self.objects.has_component::<ServitorOf>(&npc_oid);
        self.objects.add_components(&npc_oid, link);
        let cell = self
            .objects
            .get_component::<RegionCell>(&npc_oid)
            .map(|c| c.0);
        if let Some(cell) = cell
            && !known
            && self
                .npc_regions
                .get(&cell)
                .is_some_and(|ids| ids.contains(&npc_oid))
        {
            self.summon_regions.insert(cell, npc_oid);
        }
    }

    pub fn move_npc_region(&mut self, old: RegionKey, new: RegionKey, npc_oid: i32) {
        self.npc_regions.remove(&old, npc_oid);
        self.npc_regions.insert(new, npc_oid);
        if self.summon_regions.remove(&old, npc_oid) {
            self.summon_regions.insert(new, npc_oid);
        }
    }

    pub fn unindex_npc(&mut self, region: RegionKey, npc_oid: i32) {
        self.npc_regions.remove(&region, npc_oid);
        self.summon_regions.remove(&region, npc_oid);
    }

    pub fn ground_items_visible_from(&self, region: RegionKey) -> Vec<i32> {
        self.ground_item_regions.visible_from(region).collect()
    }

    pub fn doors_visible_from(&self, region: RegionKey) -> Vec<i32> {
        self.door_regions.visible_from(region).collect()
    }

    pub fn statics_visible_from(&self, region: RegionKey) -> Vec<i32> {
        self.static_regions.visible_from(region).collect()
    }

    /// `None` when the reserved id block runs out before the refill arrives.
    pub fn alloc_object_id(&mut self) -> Option<i32> {
        const LOW_WATER: i64 = 200;
        let remaining = self.id_pool.end - self.id_pool.start;
        if remaining == LOW_WATER {
            let _ = self.db.send(db::DbCommand::ReserveIds {
                count: db::ID_BLOCK_SIZE,
            });
        }
        self.id_pool.next().and_then(|id| i32::try_from(id).ok())
    }

    #[cfg(test)]
    pub fn force_roll(&self, value: i32) {
        self.forced_rolls.borrow_mut().push_back(value);
    }

    #[cfg(test)]
    pub fn force_rolls(&self, values: impl IntoIterator<Item = i32>) {
        self.forced_rolls.borrow_mut().extend(values);
    }

    #[cfg(test)]
    pub fn clear_forced_rolls(&self) {
        self.forced_rolls.borrow_mut().clear();
    }

    #[cfg(test)]
    pub fn forced_rolls_front(&self) -> Option<i32> {
        self.forced_rolls.borrow().front().copied()
    }

    #[cfg(test)]
    pub fn forced_rolls_len(&self) -> usize {
        self.forced_rolls.borrow().len()
    }

    pub fn castle(&self, castle_id: i32) -> Option<&data::model::castle::Castle> {
        self.castles.iter().find(|c| c.id == castle_id)
    }

    pub(crate) fn geo_of(&self, oid: i32) -> geo::GeoView<'_> {
        self.geo
            .within(crate::game_loop::helpers::instance_of(self, oid))
    }

    /// Includes NPCs that are dead but not yet decayed.
    pub fn npcs_with_id(&self, npc_id: i32) -> &[i32] {
        self.npcs_by_id.get(&npc_id).map_or(&[], |v| v.as_slice())
    }

    pub fn castle_mut(&mut self, castle_id: i32) -> Option<&mut data::model::castle::Castle> {
        self.castles.iter_mut().find(|c| c.id == castle_id)
    }

    /// 1 until the login server has answered.
    pub fn server_id(&self) -> i32 {
        self.login.server_id.unwrap_or(1)
    }

    pub fn roll(&self, bound: i32) -> i32 {
        #[cfg(test)]
        if let Some(v) = self.forced_rolls.borrow_mut().pop_front() {
            return v;
        }
        self.rng.borrow_mut().random_range(0..bound.max(1))
    }

    pub fn roll_index(&self, length: usize) -> usize {
        self.roll(length.to_i32()).to_usize()
    }

    /// Panics on an empty slice.
    pub fn pick<'a, T>(&self, among: &'a [T]) -> &'a T {
        &among[self.roll_index(among.len())]
    }

    /// A seeded draw that skips the forced-roll queue, so incidental AI draws
    /// do not eat the rolls a test forces.
    pub fn draw(&self, n: i32) -> i32 {
        if n <= 0 {
            return 0;
        }
        self.rng.borrow_mut().random_range(0..n)
    }

    pub fn draw_range(&self, min: i32, max: i32) -> i32 {
        if min >= max {
            return min;
        }
        self.rng.borrow_mut().random_range(min..=max)
    }

    pub fn draw_chance(&self, chance: f64) -> bool {
        self.rng.borrow_mut().random_range(0.0..100.0) < chance
    }

    pub fn draw_shuffle<T>(&self, slice: &mut [T]) {
        rand::seq::SliceRandom::shuffle(slice, &mut *self.rng.borrow_mut());
    }

    /// In [0, 1), through `roll()`: a forced value `v` reads as `v /
    /// 1_000_000`.
    pub fn roll_f64(&self) -> f64 {
        f64::from(self.roll(1_000_000)) / 1_000_000.0
    }

    pub fn roll_gaussian(&self) -> f64 {
        // `u1` must be non-zero for `ln`; `roll_f64` is [0, 1).
        let u1 = self.roll_f64().max(f64::MIN_POSITIVE);
        let u2 = self.roll_f64();
        (-2.0 * u1.ln()).sqrt() * (std::f64::consts::TAU * u2).cos()
    }

    pub fn roll_augment(&self, mineral_id: i32, is_magic_weapon: bool) -> Option<(i32, i32)> {
        let mut roll = || self.roll_f64();
        self.data
            .variations
            .generate(mineral_id, is_magic_weapon, &mut roll)
    }

    pub fn drain_due_tasks(&mut self) -> Vec<ScheduledTask> {
        self.scheduler.drain_due(self.tick)
    }
}

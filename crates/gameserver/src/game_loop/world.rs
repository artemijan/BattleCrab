//! `org.l2jmobius.gameserver.model.World` — the single owner of all mutable
//! game state. Exactly one thread (the game thread) ever touches it, so it holds
//! no locks (`THREADING_MODEL` §1).
//!
//! Through G2 it carries the tick counter, the scheduler, the connected-client
//! sessions, and the login-link bookkeeping. Object registries, the region grid,
//! and managers land in the world/enter-world milestones (G3–G5).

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

/// One community-board favorite row (Java `bbs_favorites`). `add_date` is the
/// display string (`yyyy-MM-dd HH:mm:ss`, matching SQL `CURRENT_TIMESTAMP` and
/// Java's `SimpleDateFormat`), stored verbatim so it survives a round-trip.
#[derive(Clone, Debug)]
pub struct Favorite {
    pub fav_id: i32,
    pub title: String,
    pub bypass: String,
    pub add_date: String,
}

/// Object ids per region cell: the materialized side of Java's per-region
/// `_visibleObjects` sets.
///
/// Stored as columns (the 2D `(x, y)` cell) holding their occupied z layers,
/// so a surrounding-block query costs nine map lookups, as the 2D grid did,
/// not the 27 a map keyed by the full 3D cell would. A column rarely has more
/// than one or two occupied layers, so the layer scan is a compare or two.
#[derive(Default, Clone, Debug)]
pub struct RegionIndex {
    columns: rustc_hash::FxHashMap<(i32, i32), Vec<(i32, Vec<i32>)>>,
}

impl RegionIndex {
    /// The ids in exactly this cell.
    #[must_use]
    pub fn get(&self, region: &RegionKey) -> Option<&Vec<i32>> {
        self.columns
            .get(&(region.0, region.1))?
            .iter()
            .find(|(z, _)| *z == region.2)
            .map(|(_, ids)| ids)
    }

    /// Add `id` to the cell.
    pub fn insert(&mut self, region: RegionKey, id: i32) {
        let layers = self.columns.entry((region.0, region.1)).or_default();
        match layers.iter_mut().find(|(z, _)| *z == region.2) {
            Some((_, ids)) => ids.push(id),
            None => layers.push((region.2, vec![id])),
        }
    }

    /// Drop `id` from the cell, pruning an emptied layer and column. Whether
    /// it was there.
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

    /// Whether no cell holds an id.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.columns.is_empty()
    }

    /// Every cell with its ids.
    pub fn iter(&self) -> impl Iterator<Item = (RegionKey, &Vec<i32>)> + '_ {
        self.columns
            .iter()
            .flat_map(|(&(x, y), layers)| layers.iter().map(move |(z, ids)| ((x, y, *z), ids)))
    }

    /// Every occupied cell.
    pub fn keys(&self) -> impl Iterator<Item = RegionKey> + '_ {
        self.iter().map(|(k, _)| k)
    }

    /// Every cell's ids.
    pub fn values(&self) -> impl Iterator<Item = &Vec<i32>> + '_ {
        self.iter().map(|(_, ids)| ids)
    }

    /// Keep the ids `keep` accepts, pruning emptied cells.
    pub fn retain_ids(&mut self, mut keep: impl FnMut(i32) -> bool) {
        self.columns.retain(|_, layers| {
            layers.retain_mut(|(_, ids)| {
                ids.retain(|&id| keep(id));
                !ids.is_empty()
            });
            !layers.is_empty()
        });
    }

    /// The ids of every cell in `region`'s 3×3×3×3 surrounding block (Java
    /// `World.forEachVisibleObject`'s walk over `getSurroundingRegions`).
    pub fn visible_from(&self, region: RegionKey) -> impl Iterator<Item = i32> + '_ {
        // An index with few columns (summons, or players on a quiet server)
        // is quicker to read through than to probe nine times, and mostly
        // says there is nobody here: every aggressive mob asks once a second.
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

/// A client that finished `AuthLogin` and is awaiting the login server's
/// `PlayerAuthResponse` (Java `LoginServerThread.WaitingClient`).
pub struct WaitingClient {
    pub client_id: u32,
    pub session_key: SessionKey,
}

/// Login-link bookkeeping owned by the game thread (Java `LoginServerThread`'s
/// `_waitingClients` / `_accountsInGameServer`, moved here per the single-owner
/// model). The link task itself is just the encrypted pipe.
pub struct LoginState {
    /// Command channel to the login-link task.
    pub link: CommandTx,
    /// Accounts awaiting `PlayerAuthResponse`, keyed by account name.
    pub waiting: FxHashMap<String, WaitingClient>,
    /// Accounts currently logged into this game server → their client id.
    pub accounts_in_gameserver: FxHashMap<String, u32>,
    /// Assigned once the login server registers us.
    pub server_id: Option<i32>,
    pub server_name: Option<String>,
    /// The last `SERVER_LIST_STATUS` pushed over the link (Java
    /// `LoginServerThread._status`, which starts at `STATUS_AUTO`). Kept
    /// because `//server_login`'s page prints it back.
    pub server_status: i32,
    /// The last `MAX_PLAYERS` pushed (Java `LoginServerThread._maxPlayer`,
    /// seeded from `MaximumOnlineUsers`). Same reason.
    pub max_players: i32,
    /// Fired once all boot data is loaded (static datapack synchronously at
    /// startup, then the DB's boot stream) to release the login-link task into
    /// its connect loop — Java runs `LoginServerThread.start()` dead-last,
    /// after `OfflineTraderTable.restoreOfflineTraders`. Taken and signalled
    /// when `DbEvent::OfflineTradersLoaded`, the stream's last event, is
    /// processed; `None` in tests (nothing gates them).
    pub ready: Option<tokio::sync::oneshot::Sender<()>>,
}

/// The authentication deadline's state (`game_loop::net::auth_guard`):
/// `Security.ini`'s settings and the recent strikes per address.
pub struct AuthGuard {
    pub cfg: data::config::SecurityConfig,
    /// Address → epoch ms of each recent strike, oldest first.
    pub strikes: FxHashMap<std::net::IpAddr, Vec<i64>>,
}

impl Default for AuthGuard {
    /// Off: the game loop installs `Security.ini` at start. A test world keeps
    /// it off, so a fixture session left unauthenticated is not dropped
    /// halfway through a test that runs the clock.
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

/// One region's grid-activation timers (Java `WorldRegion._active` plus its
/// `_neighborsTask`, which is a scheduled activate/deactivate rather than a
/// pair of deadlines — the deadlines are the same thing without a task to
/// cancel).
#[derive(Debug, Clone, Copy)]
pub struct RegionActivation {
    /// Tick from which this region counts as active (`GridNeighborTurnOnTime`).
    pub activate_at: u64,
    /// Tick until which it stays active (`GridNeighborTurnOffTime`).
    pub active_until: u64,
}

#[expect(
    clippy::struct_excessive_bools,
    reason = "server-wide switches of unrelated features"
)]
pub struct World {
    /// Monotonic tick counter (10 ticks/s). This *is* `GameTimeTaskManager` —
    /// no dedicated game-time thread (`THREADING_MODEL` §1).
    pub tick: u64,
    pub scheduler: Scheduler,
    /// Connected clients keyed by network id, as type-state sessions (§3.1).
    /// Carries its own object-id → client-id reverse index; see [`ClientTable`].
    pub clients: ClientTable,
    /// Per-connection hardware fingerprint (Java `GameClient._hardwareInfo`,
    /// G31), keyed by client id — reported by `RequestHardWareInfo`, read by the
    /// HWID punishment matching and `//hwid`. Cleared on disconnect.
    pub hwids: FxHashMap<u32, network::client_packets::session::HardwareInfo>,
    /// Per-connection client protocol version (Java
    /// `GameClient._protocolVersion`), keyed by client id. Reported by the
    /// handshake, read only by `//charinfo`. Cleared on disconnect alongside
    /// [`World::hwids`], for the same reason: it belongs to the connection,
    /// not the character.
    pub protocol_versions: FxHashMap<u32, i32>,
    /// Per-connection route trace (Java `GameClient._trace`,
    /// `setClientTracert`): the five addresses `EnterWorld` reports, the
    /// client's own first. Read by `//tracert` and `//strict_find_dualbox`;
    /// cleared with [`World::hwids`].
    pub client_tracerts: FxHashMap<u32, [[u8; 4]; 5]>,
    /// Per-connection character-select PIN state (Java `GameClient.
    /// _secondaryAuth`), present only with `SecondaryAuth.xml` on; cleared
    /// with [`World::hwids`].
    pub(crate) secondary_auth:
        FxHashMap<u32, crate::game_loop::client::secondary_auth::SecondaryAuth>,
    /// Clients whose PIN window was asked for (`CharacterSelect`,
    /// `RequestEx2ndPasswordCheck`) before their [`World::secondary_auth`]
    /// rows came back from the DB: the window opens as the rows arrive (Java
    /// reads them synchronously, so it opens at once). Cleared with
    /// [`World::hwids`].
    pub(crate) secondary_auth_waiting: rustc_hash::FxHashSet<u32>,
    /// Players whose inventory refreshes are suppressed (Java
    /// `Player._inventoryDisable`), by object id.
    ///
    /// Set when a shop / warehouse / wear window opens and cleared 1500 ms
    /// later by [`ScheduledTask::InventoryEnable`]. The
    /// client emits spurious `RequestItemList`s while such a window is coming
    /// up, and answering them clobbers the window it just drew.
    pub inventory_blocked: rustc_hash::FxHashSet<i32>,
    /// Players whose siege-zone fame task is already running, with the
    /// generation (`next_decay_task_seq`) of the running chain. Java holds a
    /// per-player `ScheduledFuture` and null-checks it; this map is that check
    /// — without it, every zone revalidation inside the zone would arm another
    /// earner on top of the last. The leave path drops the entry
    /// (`stopAllTasks` → `stopFameTask`), so a quick relog starts a fresh
    /// chain and the old session's firing no longer matches.
    pub siege_fame_armed: rustc_hash::FxHashMap<i32, u64>,
    /// The unattended private shops (Java: players whose `GameClient` is
    /// *detached*), keyed by player object id. They are the only players in
    /// `objects` with no entry in `clients`, so the visibility scans — which
    /// enumerate players through `clients` — read this as a second source of
    /// subjects. See `game_loop::commerce::offline_trade`.
    pub offline_traders: FxHashMap<i32, crate::game_loop::commerce::offline_trade::OfflineTrader>,
    /// Every in-world object — players and NPCs — as entities in one
    /// `bevy_ecs` world, keyed by object id (stage 2 phase 6; the `Player`/
    /// `Npc` residual-core components are the kind markers). The `InGame`
    /// session links here by id.
    pub objects: EntityStore,
    /// Region cell → NPC object ids in it — the materialized side of Java's
    /// per-region object lists, built at spawn and kept current by
    /// `visibility::update_npc_region`.
    pub npc_regions: RegionIndex,
    /// The summons (servitors and pets) out of `npc_regions`, in the same
    /// cells: the aggro scans look for them on every think of every aggressive
    /// monster, and there are few among many NPCs. Kept by
    /// [`set_summon_owner`](Self::set_summon_owner),
    /// [`move_npc_region`](Self::move_npc_region) and
    /// [`unindex_npc`](Self::unindex_npc); checked every tick in debug and test
    /// builds.
    summon_regions: RegionIndex,
    /// Panics contained on this thread (`game_loop::panic_guard`).
    pub panics: crate::game_loop::panic_guard::PanicLog,
    /// Live NPC object ids grouped by template id — maintained by
    /// `spawn_npc_entity` and `death::despawn_npc`, so "find NPCs of template
    /// X" is a map hit instead of a sweep of the whole entity store.
    pub npcs_by_id: rustc_hash::FxHashMap<i32, Vec<i32>>,
    /// Region cell → **player** object ids in it — the player half of the same
    /// index, and the reason a broadcast no longer costs one adjacency compare
    /// per connected client.
    ///
    /// Every broadcast is scoped to a 3×3×3×3 block of cells
    /// ([`regions_adjacent`]), so the recipients of one are the occupants of at
    /// most nine columns. Enumerating sessions instead made every send O(players
    /// online) — fine at 20 players, quadratic at a siege.
    ///
    /// Indexes **every** object carrying a `Player` component, including
    /// unattended shops (`offline_traders`), which have no session; consumers
    /// resolve a session per id and skip the misses. Maintained only through
    /// [`set_player_region`](Self::set_player_region) /
    /// [`index_player`](Self::index_player) /
    /// [`unindex_player`](Self::unindex_player) — never written directly, so it
    /// cannot drift from the `RegionCell` components it mirrors.
    /// [`debug_check_player_regions`](Self::debug_check_player_regions)
    /// re-derives it from the ECS and is asserted on every tick in debug and
    /// test builds.
    player_regions: RegionIndex,
    /// `dbSave` spawn definitions the static spawn pass deliberately left
    /// unplaced, awaiting their `npc_respawns` rows — see
    /// `crate::game_loop::npc::bosses::boss_respawn`. Drained once at boot.
    /// Running tally of minions placed by the current spawn pass, so
    /// `spawn_all`'s reported count matches the world's NPC population.
    /// Per-effect-zone next-fire tick, keyed by index into
    /// `data.zone_data.zones` — see `crate::game_loop::space::effect_zones`.
    pub effect_zone_next_tick: FxHashMap<usize, u64>,
    /// The shadow items with a mana beat already in flight, keyed by object id
    /// and valued with the tick that beat is due to fire — Java's per-`Item`
    /// `_consumingMana` flag, which `ItemManaTaskManager.add` consults so one
    /// item never queues twice. The due tick is the staleness check a bare set
    /// cannot give us: Java's flag dies with the `Item` instance at logout, so
    /// a beat left in flight by a previous session must not be mistaken for
    /// this one's. See `crate::game_loop::items::item_mana`.
    pub item_mana_consuming: FxHashMap<i32, u64>,
    /// Player → the tick their armed `ItemLifeTimeCheck` is due
    /// (`game_loop::items::life_time`).
    pub item_life_checks: FxHashMap<i32, u64>,
    /// Items shift-clicked into a chat line, as item object id → the object id
    /// of the player who linked it — Java's per-`Item` `_published` flag, set
    /// by `Say2.parseAndPublishItem` and read by `RequestExRqItemLink` before
    /// it answers a reader's click on the link. Held world-side (not on the
    /// item) because it is session state, not saved item state; the publisher
    /// id lets it die with that player's logout, as Java's flag does with the
    /// `Item` instance. See `crate::game_loop::social::chat`.
    pub published_items: FxHashMap<i32, i32>,
    /// World-chat reuse: speaker object id → the unix-millis instant at which
    /// their next line is allowed (Java `ChatWorld`'s static `REUSE` map).
    ///
    /// **Deliberately not cleared on logout.** Java sweeps it only lazily
    /// (`REUSE.values().removeIf(now::isAfter)` at the top of each call), so an
    /// entry outlives its speaker's session and a relog inside the window is
    /// still refused. Clearing it in `on_player_leave_world` would turn a
    /// logout into a way to skip the cooldown.
    pub world_chat_reuse: FxHashMap<i32, i64>,
    /// `WorldObject._triggerCastQueue`, per object being drained: the
    /// `(caster, skill, ignoreTargetType)` trigger casts aimed at it that
    /// arrived while an earlier one was still running
    /// (`skills::cast::trigger_cast`).
    pub trigger_casts:
        FxHashMap<i32, std::collections::VecDeque<(i32, data::model::skill::Skill, bool)>>,
    pub minions_placed: usize,
    /// Forge of the Gods: kills since the last 15 s `FogRefresh` reset — the
    /// escalation counter behind the Lavasaurus ambush tiers (Java's static
    /// `_npcCount`).
    pub fog_kill_count: i32,
    /// The Mammons' script-owned spawns (`ai/others/Mammons`, Java's
    /// `_mammons`): the copies the script placed and deletes on its next beat.
    pub mammon_spawns: Vec<i32>,
    /// The fight in Trasken's cave, while there is one.
    pub trasken: Option<crate::game_loop::npc::bosses::fight_state::TraskenFight>,
    /// The fight at the Altar of Sacrifice, while there is one.
    pub lindvior: Option<crate::game_loop::npc::bosses::fight_state::LindviorFight>,
    /// The fight at Helios's throne, while there is one.
    pub helios: Option<crate::game_loop::npc::bosses::fight_state::HeliosFight>,
    /// The fight in Queen Ramona's room, while there is one.
    pub ramona: Option<crate::game_loop::npc::bosses::fight_state::RamonaFight>,
    /// The fight in the Atelia Castle, while there is one.
    pub kelbim: Option<crate::game_loop::npc::bosses::fight_state::KelbimFight>,
    /// What `EnergySeeds` has out, and the place in its list of each.
    pub energy_seeds: FxHashMap<i32, usize>,
    /// The raids on Anakim and on Lilith, while there are any.
    pub necropolis: [Option<crate::game_loop::npc::bosses::fight_state::NecropolisRaid>; 2],
    /// What goes on in Beleth's chamber.
    pub beleth: crate::game_loop::npc::bosses::fight_state::BelethChamber,
    /// The alarm in the rooms of the Harnak Underground Ruins.
    pub harnak_rooms: crate::game_loop::npc::harnak_rooms::Rooms,
    /// The ceremony in Ancient Arcan City is under way.
    pub arcan_ceremony: bool,
    /// Gainak is at war (`GainakSiege._isInSiege`).
    pub gainak_at_war: bool,
    /// Killed at the Enchanted Megaliths since the last stage.
    pub megalith_kills: u32,
    /// Trial Guardian Captains killed since the doors they guard last shut.
    pub atelia_captains_killed: u32,
    /// Four Sepulchers per-hall run state (progress, entry clock, tracked
    /// wave spawns).
    pub four_sepulchers: crate::game_loop::activities::four_sepulchers::FsState,
    pub pending_boss_spawns: Vec<(usize, usize, usize)>,
    /// npc id → its `dbSave` spawn definition, for the death/respawn writes
    /// (Java's `DBSpawnManager._spawns`).
    pub boss_spawn_refs: FxHashMap<i32, (usize, usize, usize)>,
    /// Spawn group `(spawn_idx, group_idx)` → its respawn generation. A
    /// pending `NpcRespawn` carries the generation it was armed in, and
    /// `despawn_group` (`SpawnGroup.despawnAll` → `stopRespawn`) bumps it, so
    /// the respawns it calls off no-op when they fire instead of being
    /// searched out of the whole timer queue.
    pub respawn_epochs: FxHashMap<(usize, usize), u32>,
    /// Region cell → door object ids in it — same shape as `npc_regions`
    /// (doors are static; built once by `game_loop::npc::doors::spawn_doors`).
    pub door_regions: RegionIndex,
    /// Region cell → static-object (town map/throne) object ids.
    pub static_regions: RegionIndex,
    /// Next transient NPC object id (see `model::npc::FIRST_NPC_OBJECT_ID`).
    pub next_npc_object_id: i32,
    /// Persistent object-id block `[start, end)` reserved from the DB
    /// thread's `IdManager` counter (`DbEvent::IdBlock`) — runtime item
    /// creation (loot) allocates from here synchronously.
    pub id_pool: std::ops::Range<i64>,
    pub login: LoginState,
    /// Drops connections that do not authenticate in time, and bans the
    /// addresses that keep doing it.
    pub auth_guard: AuthGuard,
    /// `Config.MAX_CHARACTERS_NUMBER_PER_ACCOUNT`, needed by `CharSelectionInfo`.
    pub max_characters_per_account: i32,
    /// `Config.DELETE_DAYS`: 0 = delete immediately, else mark with a timer.
    pub delete_days: i32,
    /// `Config.STARTING_ADENA`, applied at character creation.
    pub starting_adena: i64,
    /// Static game data (templates, experience table, …).
    pub data: GameData,
    /// Ferry route definitions (waypoints + dock schedules), registered by
    /// `boats::spawn_boats` at boot (tests register synthetic routes). `Boat`
    /// components and boat scheduler tasks refer to these by `RouteId`.
    pub boat_routes: data::model::boat::BoatRoutes,
    /// Every ferry in the world (`BoatManager._boats`), by object id.
    pub boats: Vec<i32>,
    /// Every airship in the world (`AirShipManager`'s ships), by object id.
    pub air_ships: Vec<i32>,
    /// The lifts (`ShuttleData._shuttleInstances`), by object id.
    pub shuttles: Vec<i32>,
    /// The fences (`FenceData._fences`), by object id.
    pub fences: Vec<i32>,
    /// `AirShipManager._airShipsInfo`: clan (or player) id → fuel, one per
    /// airship licence.
    pub air_ship_licenses: rustc_hash::FxHashMap<i32, i32>,
    /// The four `AirShipController` docks, in `airships::DOCKS` order.
    pub air_ship_docks: [crate::game_loop::space::clan_airships::Dock; 4],
    /// Geodata queries (LOS, walkability, heights). Constructed empty
    /// (`NullRegion` behaviour everywhere) and replaced with the loaded
    /// engine at boot — tests install synthetic regions instead. Shared with
    /// the path-worker thread, hence the `Arc` (read-only after boot).
    pub geo: std::sync::Arc<GeoEngine>,
    /// `Config.PATHFINDING` (`GeoEngine.ini`): non-zero = geodata movement
    /// checks are enforced and blocked moves are handed to the path worker.
    pub path_finding: i32,
    /// Request channel to the path-worker thread (`geo::worker`). `new()`
    /// installs a closed dummy channel (requests vanish — `NullRegion`-style
    /// no-op); boot and pathfinding tests replace it with a live worker's.
    pub path: geo::worker::PathReqTx,
    /// The same `GeoEngine.ini` pathfinding tuning the worker runs with, for
    /// the one caller that searches on the game thread: `//path_find` (Java's
    /// `AdminPathNode` calls `PathFinding.findPath` inline as well).
    pub path_cfg: data::config::geoengine::PathConfig,
    /// `Config.GEOEDIT_PATH` (`GeoEngine.ini` `GeoEditPath`) — where
    /// `//geosave`/`//geosaveall` export edited regions.
    pub geoedit_path: String,
    /// The datapack root `SpawnData.addNewSpawn` / `deleteSpawn` edit spawn
    /// files under (`admin::spawn_file`). The live root at boot; `None` in
    /// tests, so a GM spawn there writes nothing.
    pub spawn_xml_root: Option<String>,
    /// Last issued path-request sequence number (`next_path_seq`) — replies
    /// carrying anything older than the requester's `PathWait` are stale.
    pub path_seq: u64,
    /// `Config.DEBUG_CLIENT_PACKETS` — runtime-mutable from the GM Debug
    /// panel (`//debug packets on|off`); `dispatch::on_packet` logs every
    /// inbound opcode at info level while set.
    pub debug_packets: bool,
    /// The game thread's shutdown handle (`//server_shutdown`); `None` only in
    /// tests, where requesting it is a no-op.
    pub shutdown_signal: Option<crate::game_loop::Shutdown>,
    /// A running `//server_shutdown|restart` countdown: (deadline tick,
    /// restart?). Cleared by `//server_abort`.
    pub pending_shutdown: Option<(u64, bool)>,
    /// Combat/AI/reward config keys (`Player.ini`/`NPC.ini`/`Rates.ini`).
    /// Defaults (Java's, rates ×1) unless boot replaces it — same pattern as
    /// `geo`/`path_finding`.
    pub cfg: data::config::CombatConfig,

    /// The compiled-in script registry (Java `QuestManager` + the boot-time
    /// `ScriptEngineManager` pass, minus the runtime compilation). `Arc` for
    /// the same reason as `geo`: call sites clone the handle, then hand
    /// `&mut World` into the script — no self-borrow. Immutable after boot.
    /// Empty from [`World::new`]; `scripts::install` fills it.
    pub quests: std::sync::Arc<crate::game_loop::quests::QuestRegistry>,
    /// The engine's direct calls into named scripts (see
    /// `game_loop::script_hooks`). Unlike `quests`, `NoQuests` leaves it alone:
    /// these are the core's own calls, not registered listeners.
    /// [`ScriptHooks::NONE`] from [`World::new`]; `scripts::install` fills it.
    ///
    /// [`ScriptHooks::NONE`]: crate::game_loop::script_hooks::ScriptHooks::NONE
    pub(crate) script_hooks: &'static crate::game_loop::script_hooks::ScriptHooks,
    /// Every script's `getTimers()` holders (see `quests::timers`).
    pub script_timers: crate::game_loop::quests::timers::ScriptTimers,
    /// Every script's pending `startQuestTimer` (`Quest._questTimers`).
    pub quest_timers: crate::game_loop::quests::timers::QuestTimers,
    pub long_time_events: crate::game_loop::events::long_time_event::LongTimeEvents,
    pub saving_santa: crate::game_loop::events::saving_santa::SavingSantaState,
    /// Java `WorldRegion`'s activation state, one entry per region the grid
    /// currently cares about. See `npc::ai::refresh_active_regions`.
    pub region_activation: rustc_hash::FxHashMap<RegionKey, RegionActivation>,

    /// Every clan, keyed by clan id (Java `ClanTable._clans`). Loaded once
    /// at boot (`DbEvent::ClansLoaded`); `create_clan` inserts.
    pub clans: FxHashMap<i32, data::model::clan::Clan>,
    /// Live clan wars (Java: the shared `ClanWar` objects both clans map in
    /// `_atWarWith`; here one flat list, looked up by either side's id).
    /// Loaded from `clan_wars` at boot, mutated by `game_loop/clans.rs`.
    pub clan_wars: Vec<data::model::clan::ClanWar>,
    /// Java `CrestTable._crests` — every stored crest bitmap, keyed by id.
    /// Loaded from `crests` at boot, mutated by `game_loop/clans.rs`.
    pub crests: FxHashMap<i32, data::model::clan::Crest>,
    /// Java `CrestTable._nextId` — the next id `create_crest` allocates.
    /// Never reused even after the crest is deleted, so a stale client-side
    /// cache never shows the wrong image for a new crest at the same id.
    pub next_crest_id: i32,
    /// Java `Clan._rank`, keyed by clan id: the cached `ClanTable.getClanRank`
    /// that `updateClanRanks` refreshes every 20 minutes (and `changeLevel`
    /// for its own clan). A clan with no entry reads 0, as a new one does.
    pub clan_ranks: FxHashMap<i32, i32>,
    /// Java `ClanEntryManager._waitingList` — clanless players advertising
    /// themselves, keyed by player id.
    pub recruit_waiting: FxHashMap<i32, data::model::clan_entry::PledgeWaitingInfo>,
    /// Java `ClanEntryManager._clanList` — clans advertising on the
    /// recruitment board, keyed by clan id.
    pub recruit_clans: FxHashMap<i32, data::model::clan_entry::PledgeRecruitInfo>,
    /// Java `ClanEntryManager._applicantList` — pending applications, keyed
    /// by clan id then applicant player id.
    pub recruit_applicants:
        FxHashMap<i32, FxHashMap<i32, data::model::clan_entry::PledgeApplicantInfo>>,
    /// Java `ClanEntryManager._playerLocked`/`_clanLocked` — the 5-minute
    /// re-registration cooldown after a cancelled waiting-list/board entry,
    /// as the tick it expires at.
    pub recruit_player_lock: FxHashMap<i32, u64>,
    pub recruit_clan_lock: FxHashMap<i32, u64>,

    /// Grand-boss spawn/status records, keyed by boss NPC id (Java
    /// `GrandBossManager._storedInfo`/`_bossStatus`). Loaded once at boot
    /// (`DbEvent::GrandBossesLoaded`), filtered to bosses with a known NPC
    /// template. Backs the read-only `//grandboss` admin panel.
    pub grand_bosses: FxHashMap<i32, data::model::grand_boss::GrandBoss>,

    /// Valakas's lifetime lair-entry count (Java `ValakasTeleporters`'s
    /// `static int playerCount`). It **only ever increments** — never reset on
    /// spawn/death/window — so after 200 entries the lair locks until restart.
    /// Ported faithfully (the Core-minions precedent); the 200 cap and the
    /// Klein crowding htmls both read it.
    pub valakas_entry_count: u32,
    /// Sailren's fight state (Java's in-memory `_raidStatus`).
    pub sailren: crate::game_loop::npc::bosses::sailren::SailrenFight,

    /// The cursed weapons (Java `CursedWeaponsManager._cursedWeapons`), built at
    /// boot from `CursedWeapons.xml` config + the `cursed_weapons` state table
    /// (`DbEvent::CursedWeaponsLoaded`). Two on this dist (Zariche/Akamanah).
    pub cursed_weapons: Vec<data::model::cursed_weapon::CursedWeapon>,

    /// The castles (Java `CastleManager._castles`), keyed by residence id.
    /// Loaded once at boot (`DbEvent::CastlesLoaded`); ownership is resolved
    /// against `clans` (the owning clan's `castle_id`).
    pub castles: Vec<data::model::castle::Castle>,
    /// Castle → the NPCs its side has standing (Java `Castle._sideNpcs`).
    pub castle_side_npcs: FxHashMap<i32, Vec<i32>>,

    /// Each castle's siege (Java `Castle.getSiege()`), keyed by residence id.
    /// One per castle, built at boot (`DbEvent::SiegesLoaded`) from the
    /// `siege_clans` table. In-progress state is runtime-only.
    pub sieges: FxHashMap<i32, data::model::siege::Siege>,
    /// Java `Clan._siegeKills` / `_siegeDeaths` as `clan id → (kills,
    /// deaths)`. They belong to the **clan**, not to a siege: any kill between
    /// two clanned non-friends standing in an active siege zone (castle or
    /// fortress, registered or not) counts (`Player.onPlayerKill`), and only
    /// `Siege.endSiege` zeroes them, for that castle siege's attacker and
    /// defender clans. Runtime only; a destroyed clan's entry goes with it.
    pub siege_kill_counts: FxHashMap<i32, (i32, i32)>,

    /// The fortresses (Java `FortManager._forts`) by residence id, loaded at
    /// boot (`DbEvent::FortsLoaded`). Their sieges are in [`Self::sieges`].
    pub forts: std::collections::BTreeMap<i32, data::model::fort::Fort>,

    /// Castle-manor production/procure state (Java `CastleManorManager`), loaded
    /// at boot (`DbEvent::ManorLoaded`) from `castle_manor_production` /
    /// `castle_manor_procure`. The static seed catalogue is on `data.manor`.
    pub manor: data::model::manor::ManorState,

    /// The clan halls (Java `ClanHallData`), keyed by id — the static defs from
    /// `GameData` with ownership overlaid at boot (`DbEvent::ClanHallsLoaded`
    /// from the `clanhall` table).
    pub clan_halls: FxHashMap<i32, data::model::clan_hall::ClanHall>,

    /// Live clan-hall auction bids (Java `ClanHallAuction._bidders`), keyed by
    /// `hall_id → clan_id → bid`. Loaded from `clanhall_auctions_bidders`.
    pub clan_hall_bids: FxHashMap<i32, FxHashMap<i32, data::model::clan_hall::ClanHallBid>>,

    /// Active clan-hall functions (Java `ClanHall._functions`), keyed by
    /// `hall_id → func_id → function`. Loaded from `residence_functions`.
    pub clan_hall_functions: FxHashMap<i32, FxHashMap<i32, data::model::clan_hall::ActiveFunction>>,

    /// Active castle functions, keyed `(castle_id, func_type)` (Java
    /// `Castle._function`). **Runtime-only, like Java on this dist**: the
    /// reference's `Castle` constructor has `initFunctions()` commented out,
    /// so bought functions never survive a restart there either — the only
    /// divergence is that Java still writes the (never-read) DB rows.
    pub castle_functions: FxHashMap<(i32, i32), data::model::castle::CastleFunc>,

    /// Clan notices (`clan_notices`, Java `Clan._notice`/`_noticeEnabled`),
    /// keyed by clan id — the board's clan page edits them. Loaded at boot
    /// beside the clans, saved through `DbCommand::SaveClanNotice`.
    pub clan_notices: FxHashMap<i32, (bool, String)>,

    /// The `tick` the current clan-hall auction cycle closes (Java
    /// `ClanHallAuctionManager.getRemainingTime`); set when the weekly close is
    /// armed. Drives the auctioneer's countdown fields.
    pub auction_end_tick: u64,

    /// Per-castle siege-guard spawn points (`castle_siege_guards`, the stationed
    /// garrison), spawned at siege start (`DbEvent::SiegeGuardsLoaded`).
    pub siege_guards: FxHashMap<i32, Vec<data::model::siege::StationedGuard>>,

    /// `ZoneManager._debugItems` — the adena markers `//zone_visual` drops
    /// along zone borders, so `//zone_visual_clear` can decay exactly those and
    /// nothing else a player happens to have dropped nearby.
    pub zone_debug_items: Vec<i32>,

    /// The mutable half of a buy-list `Product`: how many of a limited-stock
    /// line are left, and when it restocks. Java keeps both *on* the `Product`
    /// (`AtomicLong _count`); `world.data` is shared and immutable here, so the
    /// counts hang off the world instead, keyed `(list_id, item_id)`.
    ///
    /// **Sparse — an absent key means full stock.** Java pre-fills every
    /// product at construction, but "unseen" and "untouched since the last
    /// restock" are the same state, so there is nothing to pre-fill; see
    /// `crate::game_loop::commerce::shop`.
    pub buy_list_stock: FxHashMap<(i32, i32), crate::game_loop::commerce::shop::ProductStock>,

    /// Per-castle **hired** mercenaries — the same table's `isHired = 1` rows,
    /// posted by the owning clan with tickets between sieges and spawned
    /// alongside the garrison when the siege starts (Java
    /// `SiegeGuardManager._droppedTickets`).
    pub mercenaries: FxHashMap<i32, Vec<data::model::siege::Mercenary>>,

    /// The Grand Olympiad (G25): period state, the noble registry, and the two
    /// registration queues (Java `Olympiad` + `OlympiadManager`).
    pub olympiad: data::model::olympiad::OlympiadState,

    /// Instance allocator + live-instance registry (G27, Java `InstanceManager`).
    pub instances: data::model::instance::InstanceManager,

    /// The event engine's runtime (`TvT` and future events — G28).
    pub events: data::model::event::EventManager,

    /// The item-auction house runtime (G30.5).
    pub item_auctions: data::model::item_auction::ItemAuctionManager,

    /// Party matching rooms + the looking-for-party waiting list (G30) — the
    /// party half of Java `MatchingRoomManager`.
    pub matching_rooms: data::model::matching_room::MatchingRoomManager,

    /// Every mail message in the world + their attachment containers (G30) —
    /// Java `MailManager`. Both parties to a message can be offline, so this
    /// is world state with write-through persistence, not a player component.
    pub mail: data::model::mail::MailManager,
    /// `MentorManager` (R7).
    pub mentoring: data::model::mentoring::Mentoring,
    /// `ItemCommissionManager` (R9): the auction house listings.
    pub commission: data::model::commission::Commission,

    /// Offline character name -> object id, loaded once at boot (Java
    /// `CharInfoTable`). Mail is addressed by name to characters who need not
    /// be online, which is the only reason this exists. Keys are lowercased.
    pub char_ids_by_name: FxHashMap<String, i32>,
    /// Object id -> the character's name as stored (Java
    /// `CharInfoTable.getNameById`), for showing an offline character. Kept
    /// beside [`Self::char_ids_by_name`], whose keys are lowercased and so
    /// cannot be shown.
    pub char_names_by_id: FxHashMap<i32, String>,
    /// Java `CharInfoTable._accessLevels`: every character's access level,
    /// for the checks that must answer it for an offline character (mail to
    /// a GM, the block list). Loaded with [`Self::char_ids_by_name`] and
    /// rewritten wherever the port changes an access level.
    pub char_access_levels: FxHashMap<i32, i32>,

    /// Every character's ignore list — owner id → blocked ids (Java
    /// `BlockList`, the `relation = 1` rows of `character_friends`).
    ///
    /// **World state rather than a player component, because the party that
    /// matters can be offline.** `RequestSendPost` must know whether an offline
    /// addressee has blocked the sender; Java answers that with a static
    /// `OFFLINE_LIST` sitting beside the per-player object, and this map is
    /// both of those at once. Loaded whole at boot next to
    /// [`Self::char_ids_by_name`] and kept current on every add/remove — which
    /// can only happen while the *owner* is online, so it cannot go stale.
    ///
    /// Holds only the `isInBlockList` half of Java's `isBlocked`; the
    /// `isBlockAll` half is the live message-refusal flag. Always ask through
    /// `game_loop::block_list::is_blocked`.
    pub block_lists: FxHashMap<i32, rustc_hash::FxHashSet<i32>>,

    /// The Monster Race Track runtime (G26.5).
    pub monster_race: data::model::monster_race::MonsterRaceState,

    /// The active-punishment registry — jail/ban/chat-ban (G31).
    pub punishments: data::model::punishment::PunishmentManager,

    /// Java `BotReportTable`'s three registries — who reported whom, each
    /// reporter's daily point budget, and the per-address cooldown.
    pub bot_reports: crate::game_loop::moderation::bot_report::BotReportTable,
    /// Java `CaptchaManager`'s maps: the kill counters and the checks awaiting
    /// an answer.
    pub captcha: crate::game_loop::moderation::captcha::CaptchaState,

    /// The in-memory GM petition queue (G31).
    pub petitions: data::model::petition::PetitionManager,

    /// Account premium expirations (`account_name` lowercase → enddate millis),
    /// the in-memory mirror of `account_premium` (Java `PremiumManager._premiumData`).
    /// Boot-loaded from the whole table (`DbEvent::PremiumLoaded`) rather than
    /// Java's lazy per-login load, so `//premium_*` works for any account.
    pub premium: FxHashMap<String, i64>,

    /// Community-board buffer schemes, the in-memory mirror of `buffer_schemes`
    /// (Java `SchemeBufferTable._schemesTable`): character object-id → its list
    /// of `(scheme_name, skill_ids)`. Boot-loaded from the whole table
    /// (`DbEvent::BufferSchemesLoaded`); create/delete write through immediately
    /// (Java bulk-saves at shutdown — this port avoids the shutdown hook the same
    /// way `premium` does). Scheme names are matched case-insensitively, like
    /// Java's `TreeMap(CASE_INSENSITIVE_ORDER)`.
    pub buffer_schemes: FxHashMap<i32, Vec<(String, Vec<i32>)>>,

    /// Community-board favorites, the in-memory mirror of `bbs_favorites`
    /// (Java `FavoriteBoard`): character object-id (`playerId`) → its favorites,
    /// newest first (Java `ORDER BY favAddDate DESC`). Boot-loaded from the whole
    /// table (`DbEvent::FavoritesLoaded`); add/delete write through immediately,
    /// mirroring `buffer_schemes` (Java re-queries the DB after each change).
    pub bbs_favorites: FxHashMap<i32, Vec<Favorite>>,

    /// Next global `favId` to assign. `bbs_favorites.favId` is a table-wide
    /// AUTOINCREMENT primary key, so ids must be globally unique — Java lets SQL
    /// assign it, but the memory-first mirror needs the id up front to render the
    /// delete button, so this port allocates on the game thread. Seeded from the
    /// max loaded id + 1 at boot (`DbEvent::FavoritesLoaded`).
    pub next_fav_id: i32,

    /// Java `CommunityBoardHandler._bypasses`: the last board bypass a player
    /// navigated to (`title` → `bypass`), captured on `_bbshome`/`_bbstop` and
    /// popped by `bbs_add_fav` to build the favorite. Only the `HomeBoard` home
    /// branch registers one under the custom board.
    pub cb_last_bypass: FxHashMap<i32, (String, String)>,

    /// Live parties (`Party` objects have no Java-side registry — they only
    /// exist through member references; an id-keyed map is the Rust shape).
    pub parties: FxHashMap<u32, data::model::party::Party>,
    pub next_party_id: u32,
    /// Live command channels (Java `CommandChannel` objects, also
    /// registry-less there — linked from each `Party`).
    pub command_channels: FxHashMap<u32, data::model::command_channel::CommandChannel>,
    pub next_command_channel_id: u32,
    /// Running duels (Java `DuelManager._duels`), keyed by duel id.
    /// Java `Creature.getSkillChannelized()` — per target, which channelers are
    /// currently holding which `channelingSkillId` on them.
    ///
    /// Keyed target → channeled-skill-id → set of channeler object ids. The set
    /// **size is the level** the channeled skill lands at, so this is not
    /// bookkeeping: it is the mechanic. Entries are added every channeling tick
    /// and dropped by `stop_channelizing` when a cast ends.
    pub channelized: FxHashMap<i32, FxHashMap<i32, rustc_hash::FxHashSet<i32>>>,
    /// Java `GlobalVariablesManager` — the `global_variables` table, in memory.
    ///
    /// A flat string map on purpose: Java's is the same, and its keys are
    /// composed at the call site (`"FourSepulchers" + npcId`). Read through
    /// `crate::game_loop::upkeep::global_vars`, which owns the typed accessors and
    /// the write-through to the DB.
    pub global_vars: FxHashMap<String, String>,
    /// Java `AnnouncementsTable`.
    pub(crate) announcements: crate::game_loop::upkeep::announcements::Announcements,
    pub duels: FxHashMap<u32, crate::game_loop::combat::duel::Duel>,
    pub next_duel_id: u32,
    /// Region cell → ground-item object ids in it (same shape as `npc_regions`;
    /// `ItemsOnGroundManager` visibility index).
    pub ground_item_regions: RegionIndex,
    /// Generation counter for `PendingRequest`s (stale `RequestTimeout`
    /// tasks no-op on mismatch, like `path_seq`).
    pub request_seq: u64,
    /// Generation counter for the per-player `RecoGive` task (stale firings
    /// left over from a previous session no-op on mismatch).
    pub reco_give_seq: u64,
    /// Same, for the per-player `PcCafeReward` task.
    pub pc_cafe_seq: u64,
    /// Generation counter for the Force and soul decay timers
    /// (`Player::charges_seq` / `souls_seq`) and the siege fame chain
    /// (`siege_fame_armed`): world-wide, so a timer armed in
    /// an earlier session of the same object id can never match one armed in
    /// the next (Java's `stopAllTasks` cancels both at logout).
    pub decay_task_seq: u64,
    /// Command channel to the DB thread.
    pub db: db::CmdTx,
    /// Staggered periodic-autosave schedule (Java `PlayerAutoSaveTaskManager`):
    /// player object id → the tick its next flush is due. Populated on
    /// enter-world, drained one-per-cycle by `game_loop::autosave_tick`, and
    /// cleared on logout (where the final flush happens instead). The
    /// memory-first model's timer that bounds how much a crash can lose.
    pub player_autosave_due: FxHashMap<i32, u64>,
    /// The players tied together by items that changed hands since their last
    /// save: they are saved in one transaction.
    pub unsaved_moves: crate::game_loop::net::unsaved_moves::UnsavedMoves,
    /// Items stored for characters while the boot data is still coming in, which
    /// the offline shops in it do not have yet (`items::delivery`).
    pub(crate) boot_deliveries: Vec<(
        i32,
        crate::game_loop::items::delivery::Container,
        data::model::inventory::Inventory,
    )>,
    /// Ground items with a row in `itemsonground` (`SaveDroppedItem`): object
    /// id → the id the row is stored under, which differs for an item restored
    /// at boot. The row goes when the item leaves the ground.
    pub stored_ground_items: FxHashMap<i32, i32>,
    /// Java `Player._teleportWatchdog` (`TeleportWatchdogTask`): player object
    /// id → the tick its teleport is force-completed on if the client's
    /// `Appearing` never arrives. One entry per in-flight teleport; armed by
    /// `death::teleport_player` when `TeleportWatchdogTimeout > 0`, and removed
    /// on completion (`Appearing`) or logout — Java's `ScheduledFuture` handle
    /// and its `cancel(false)` calls, expressed as a map rather than a
    /// scheduler entry precisely because it has to be cancellable.
    pub teleport_watchdog_due: FxHashMap<i32, u64>,
    /// Java `AutoPotionTaskManager.PLAYERS` — who has `.apon` switched on.
    /// Transient: a relog needs the command again, as it does in Java.
    pub auto_potion_players: rustc_hash::FxHashSet<i32>,
    /// Java `AutoPlayTaskManager.IDLE_COUNT` — passes an auto-player has spent
    /// doing nothing, which drives the unstick nudge.
    pub auto_play_idle: FxHashMap<i32, u32>,
    /// Game RNG (Java `Rnd`) — owned here so handlers roll through `roll()`,
    /// which tests can force (`forced_rolls`) for deterministic combat.
    ///
    /// Behind a `RefCell` so [`roll`](Self::roll) can take `&self`. Advancing a
    /// PRNG needs `&mut`, but a roll does not logically *mutate the world* —
    /// it reads a number. Exposing that as `&mut World` made every roll
    /// conflict with any live read borrow, which is why `roll_augment` below
    /// exists at all and why callers could not roll inside a `match` on
    /// something borrowed from the world. `World` is built inside the game
    /// thread and never shared, so the cell is a borrow-check formality with
    /// no synchronisation.
    pub rng: std::cell::RefCell<rand::rngs::StdRng>,
    /// The skill id driving the damage currently being applied, so quest
    /// `onAttack` handlers can tell a skill hit from a melee swing (Java passes
    /// `Skill skill` to `onAttack`). Set by the skill-damage path around
    /// `apply_physical_damage` and read by `quests::notify_attack`; `None` on
    /// the auto-attack path. Transient — never persisted, cleared after use.
    pub(crate) quest_attack_skill: Option<i32>,
    /// Java's `Item item` argument to `instant`/`onStart`, reduced to
    /// `item.isPotion() || item.isElixir()`: set while a potion or elixir's
    /// skill lands, so the heal handlers add the `ADDITIONAL_POTION_*`
    /// bonuses. Transient — set around the apply and cleared after it.
    pub(crate) skill_item_potion: bool,
    /// Items that reached a player's inventory with a script listening to
    /// them: `(player, item_id, created)`, `created` when a new instance was
    /// made. Java's `ON_PLAYER_ITEM_ADD` / `ON_ITEM_CREATE` are
    /// `notifyEventAsync`; the port runs them at the end of the tick
    /// ([`crate::game_loop::quests::drain_item_events`]).
    pub(crate) pending_item_events: Vec<(i32, i32, bool)>,
    /// `Attackable.getHating`'s write-back (an entry struck off, or its hate
    /// stopped) owed by a `getHating` asked through `&World`
    /// (`Npc.isAutoAttackable`): `(npc, target)` pairs, settled by
    /// [`crate::game_loop::npc::ai::hate::settle_hate_write_backs`] after each
    /// NPC think and at the end of the tick.
    pub(crate) pending_hate_write_backs: std::cell::RefCell<Vec<(i32, i32)>>,
    /// Test hook: pre-queued values returned by `roll()` before touching the
    /// RNG. Cheaper and more explicit than seed archaeology in tests.
    #[cfg(test)]
    pub forced_rolls: std::cell::RefCell<std::collections::VecDeque<i32>>,
    /// Test hook: a fixed wall clock for handlers that read [`World::now_millis`].
    ///
    /// Some Java behaviour is calendar-gated — the teleport fee halves from
    /// 20:00 on Mondays and Tuesdays, for one. A test that asserts a price
    /// while reading the real clock passes for most of the week and fails
    /// inside the window, which is a flake that reproduces on a schedule
    /// rather than at random and so reads as a broken build.
    #[cfg(test)]
    pub forced_now_millis: Option<i64>,
    /// Java `World.MAX_CONNECTED_COUNT`: the peak player count since boot,
    /// sampled once a second (`admin::gm_util::sample_max_connected`).
    pub max_connected: usize,
}

impl World {
    /// A world without scripts: the quest registry is empty and every script
    /// hook does nothing, until `scripts::install` puts the real ones in. The
    /// boot (`game_loop::spawn`, through `GameThreadChannels::install_scripts`)
    /// and the test fixtures call it right after this.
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
            // A test world draws from a fixed seed, so a roll a test does not
            // force is still the same on every run (no run-to-run flakes).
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

    /// The wall clock as handlers should read it — `commons::util::now_millis`,
    /// except that tests can pin it via `forced_now_millis`.
    ///
    /// Use this instead of calling `now_millis()` directly wherever the value
    /// feeds a *decision the client can observe* (a price, a gate, an
    /// availability window). Timestamps merely being *recorded* — a respawn
    /// deadline, a siege date — can keep using the free function.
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

    /// Next path-request sequence number (see `path_seq`).
    pub fn next_path_seq(&mut self) -> u64 {
        self.path_seq += 1;
        self.path_seq
    }

    /// Next transaction-request sequence number (see `request_seq`).
    pub fn next_request_seq(&mut self) -> u64 {
        self.request_seq += 1;
        self.request_seq
    }

    /// Next Force/soul decay timer generation (see `decay_task_seq`).
    pub fn next_decay_task_seq(&mut self) -> u64 {
        self.decay_task_seq += 1;
        self.decay_task_seq
    }

    /// Next `RecoGive` task generation (see `reco_give_seq`).
    pub fn next_reco_give_seq(&mut self) -> u64 {
        self.reco_give_seq += 1;
        self.reco_give_seq
    }

    /// Next `PcCafeReward` task generation (see `pc_cafe_seq`).
    pub fn next_pc_cafe_seq(&mut self) -> u64 {
        self.pc_cafe_seq += 1;
        self.pc_cafe_seq
    }

    /// One component of an object, or `None` when the object is gone or
    /// lacks it.
    pub(crate) fn comp_opt<T: Component>(&self, id: i32) -> Option<&T> {
        self.objects.get_component(&id)
    }

    /// Whether the object has the component at all: `has::<Player>` is "is
    /// this a player?".
    pub(crate) fn has<T: Component>(&self, id: i32) -> bool {
        self.objects.has_component::<T>(&id)
    }

    /// Whether `a` and `b` both have a `T`, and the same one.
    pub(crate) fn comp_shared<T: Component + PartialEq>(&self, a: i32, b: i32) -> bool {
        self.comp_is::<T>(a, |of_a| self.comp_opt(b) == Some(of_a))
    }

    /// Whether there is a template for `item_id` and it passes `test`.
    pub(crate) fn item_is(&self, item_id: i32, test: impl FnOnce(&ItemTemplate) -> bool) -> bool {
        self.data.item_data.get(item_id).is_some_and(test)
    }

    /// Whether the object has the component and it passes `test`.
    pub(crate) fn comp_is<T: Component>(&self, id: i32, test: impl FnOnce(&T) -> bool) -> bool {
        self.comp_opt(id).is_some_and(test)
    }

    /// A copy of the component, or the default one without it.
    pub(crate) fn comp_or_default<T: Component + Clone + Default>(&self, id: i32) -> T {
        self.comp_opt(id).cloned().unwrap_or_default()
    }

    /// The object's flags; without the component every one is off.
    pub(crate) fn admin_flags(&self, id: i32) -> AdminFlags {
        self.comp_or_default(id)
    }

    /// What `read` takes from the component, or `default` without one.
    pub(crate) fn comp_or<T: Component, R>(
        &self,
        id: i32,
        default: R,
        read: impl FnOnce(&T) -> R,
    ) -> R {
        self.comp_opt(id).map_or(default, read)
    }

    /// Changes the component in place; nothing happens without one.
    pub(crate) fn comp_edit<T: Component<Mutability = Mutable>>(
        &mut self,
        id: i32,
        edit: impl FnOnce(&mut T),
    ) {
        if let Some(component) = self.objects.get_component_mut(&id) {
            edit(component);
        }
    }

    /// The component for writing, attached at its default when the object has
    /// none yet; `None` when the object is gone.
    pub(crate) fn comp_or_insert<T: Component<Mutability = Mutable> + Default>(
        &mut self,
        id: i32,
    ) -> Option<&mut T> {
        if !self.has::<T>(id) {
            self.objects.add_components(&id, T::default());
        }
        self.objects.get_component_mut(&id)
    }

    /// Runs `task` in `ticks` ticks from now.
    pub(crate) fn schedule_in(&mut self, ticks: u64, task: ScheduledTask) {
        self.scheduler.schedule(self.tick + ticks, task);
    }

    /// The player object id behind `client_id`, or `None` when that client has
    /// no session or has not reached `InGame` — Java's `GameClient.getPlayer()`
    /// null check, which nearly every packet handler opens with.
    ///
    /// Handlers spell this `let Some(oid) = world.player_oid(client_id) else {
    /// return; };`, matching Java's "no player, no packet" bail.
    pub fn player_oid(&self, client_id: u32) -> Option<i32> {
        match self.clients.get(&client_id)? {
            ClientSession::InGame(s) => Some(s.player_object_id()),
            _ => None,
        }
    }

    /// Object ids of every in-game player — Java `World.getPlayers()`.
    ///
    /// Lazy on purpose: callers that only iterate pay no allocation. Anything
    /// needing `&mut World` inside the loop must `.collect::<Vec<_>>()` first,
    /// since the iterator borrows `self`.
    ///
    /// Iteration order follows the `clients` hash map and is therefore
    /// **unspecified** — sort at the call site when order is observable (as
    /// the admin character list does).
    pub fn in_game_player_oids(&self) -> impl Iterator<Item = i32> + '_ {
        self.in_game_clients().map(|(_, object_id)| object_id)
    }

    /// `(client id, player object id)` for every in-game player — the pair form
    /// of [`in_game_player_oids`], for the sweeps that send each player a packet
    /// on its own connection and so need the client id too.
    ///
    /// Same laziness and same unspecified iteration order as
    /// [`in_game_player_oids`].
    ///
    /// [`in_game_player_oids`]: Self::in_game_player_oids
    pub fn in_game_clients(&self) -> impl Iterator<Item = (u32, i32)> + '_ {
        self.clients.iter().filter_map(|(&client_id, cs)| match cs {
            ClientSession::InGame(s) => Some((client_id, s.player_object_id())),
            _ => None,
        })
    }

    /// Add a freshly spawned player object to the region index. Called once,
    /// where the entity enters the store (enter-world).
    pub fn index_player(&mut self, object_id: i32, region: RegionKey) {
        if !self
            .player_regions
            .get(&region)
            .is_some_and(|ids| ids.contains(&object_id))
        {
            self.player_regions.insert(region, object_id);
        }
    }

    /// Drop a player object from the region index — the despawn half. Call it
    /// **before** despawning, while the `RegionCell` is still readable.
    ///
    /// Finds the cell itself rather than trusting a caller-supplied one, and
    /// falls back to a full sweep if the id is not where its component says it
    /// is: a dangling entry would send a dead object id's packets forever.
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

    /// **The** writer of a player's `RegionCell`: moves the component and the
    /// index together, so the two cannot disagree. Returns the previous cell
    /// when it actually changed (the callers' "did I switch region?" test),
    /// `None` when the object stayed put or has no region cell.
    ///
    /// Every site that relocates a player — the movement tick, respawn, the
    /// teleport skill effects — must go through here.
    ///
    /// Objects that are **not** players (an NPC caught by a teleport effect)
    /// get their cell written and nothing else, exactly as the direct
    /// component writes this replaced did. Their own index, `npc_regions`, is
    /// `update_npc_region`'s business.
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

    /// [`players_visible_from`](Self::players_visible_from) narrowed to players
    /// with a live `InGame` session.
    ///
    /// The plain form also yields unattended shops (`offline_traders`), which
    /// are `Player` objects with no connection. Anything that used to enumerate
    /// `clients` and test adjacency wants **this** one, or it would start
    /// counting shops as present players — the difference between an empty town
    /// and one that keeps every nearby monster's region awake.
    pub fn in_game_players_visible_from(
        &self,
        region: RegionKey,
    ) -> impl Iterator<Item = i32> + '_ {
        self.players_visible_from(region)
            .filter(|&oid| self.clients.client_of_player(oid).is_some())
    }

    /// The region cells holding at least one **connected** player — the seed
    /// set the NPC AI expands into Java's "active regions"
    /// (`WorldRegion.areNeighborsActive`).
    ///
    /// Unattended shops do not make a cell occupied: a town full of offline
    /// stores must not keep every monster around it thinking.
    pub fn occupied_player_cells(&self) -> impl Iterator<Item = RegionKey> + '_ {
        self.player_regions.iter().filter_map(|(cell, ids)| {
            ids.iter()
                .any(|&oid| self.clients.client_of_player(oid).is_some())
                .then_some(cell)
        })
    }

    /// Object ids of every player whose region cell lies in `region`'s
    /// surrounding block — the player half of Java's
    /// `World.forEachVisibleObject`, and the scope of every broadcast.
    ///
    /// Includes unattended shops; see
    /// [`in_game_players_visible_from`](Self::in_game_players_visible_from)
    /// when only connected players count.
    ///
    /// Borrows `self`, so a caller needing `&mut World` inside the loop must
    /// collect first. Order is unspecified (hash-map order), matching what the
    /// session scan it replaced gave.
    pub fn players_visible_from(&self, region: RegionKey) -> impl Iterator<Item = i32> + '_ {
        self.player_regions.visible_from(region)
    }

    /// Re-derive the player region index straight from the ECS and panic if it
    /// disagrees with the maintained one.
    ///
    /// The index is only correct while every `RegionCell` write on a player
    /// goes through [`set_player_region`](Self::set_player_region) — and a site
    /// that forgets does not fail to compile, it silently stops delivering
    /// broadcasts to whoever is nearby. So the game loop asserts this on every
    /// tick in debug and test builds, which puts the whole test suite behind
    /// the invariant; release builds pay nothing.
    ///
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

    /// Panic if the summon index is not exactly the summons of `npc_regions`:
    /// a summon it misses would silently never be attacked by monsters.
    ///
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

    /// Java `Broadcast.toAllOnlinePlayers` — every session that has finished
    /// entering the world, with no region or instance filter at all.
    ///
    /// The `InGame` test is the whole point and is easy to drop: sessions still
    /// authenticating or sitting in character select are in [`World::clients`]
    /// too, and have no player to draw the packet against. Unattended private
    /// shops ([`World::offline_traders`]) have no session, so they never receive
    /// one of these — which matches Java, where a detached client is not an
    /// online player.
    ///
    /// This is the server-wide announcement channel: sieges, cursed weapons, `TvT`, GM `//announce`, raid-boss spawns. Anything a player could
    /// plausibly *see* belongs on a region broadcast instead.
    pub fn broadcast_to_all_online(&self, packet: &[u8]) {
        // One refcounted buffer rather than a `to_vec()` per recipient — this
        // fans out to every player on the server.
        let shared = bytes::Bytes::copy_from_slice(packet);
        for cs in self.clients.values() {
            if matches!(cs, ClientSession::InGame(_)) {
                cs.send(shared.clone());
            }
        }
    }

    /// Object ids of every NPC whose region cell lies in `region`'s
    /// surrounding block (the NPC half of Java's
    /// `World.forEachVisibleObject`), via the `npc_regions` index.
    pub fn npcs_visible_from(&self, region: RegionKey) -> Vec<i32> {
        self.npc_regions.visible_from(region).collect()
    }

    /// The summons among [`npcs_visible_from`](Self::npcs_visible_from), in the
    /// same order.
    pub fn summons_visible_from(&self, region: RegionKey) -> impl Iterator<Item = i32> + '_ {
        self.summon_regions.visible_from(region)
    }

    /// **The** way to make an NPC in the world somebody's summon: attaches the
    /// owner link and enters it in the summon index.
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

    /// Move an NPC between cells of `npc_regions`.
    pub fn move_npc_region(&mut self, old: RegionKey, new: RegionKey, npc_oid: i32) {
        self.npc_regions.remove(&old, npc_oid);
        self.npc_regions.insert(new, npc_oid);
        if self.summon_regions.remove(&old, npc_oid) {
            self.summon_regions.insert(new, npc_oid);
        }
    }

    /// Take an NPC out of `npc_regions`.
    pub fn unindex_npc(&mut self, region: RegionKey, npc_oid: i32) {
        self.npc_regions.remove(&region, npc_oid);
        self.summon_regions.remove(&region, npc_oid);
    }

    /// Ground-item object ids visible from a region's surrounding block (same
    /// shape as `npcs_visible_from`).
    pub fn ground_items_visible_from(&self, region: RegionKey) -> Vec<i32> {
        self.ground_item_regions.visible_from(region).collect()
    }

    /// Door object ids visible from a region's surrounding block (the door half
    /// of `npcs_visible_from`).
    pub fn doors_visible_from(&self, region: RegionKey) -> Vec<i32> {
        self.door_regions.visible_from(region).collect()
    }

    /// Static-object ids visible from a region's surrounding block.
    pub fn statics_visible_from(&self, region: RegionKey) -> Vec<i32> {
        self.static_regions.visible_from(region).collect()
    }

    /// Allocate one persistent object id from the reserved block, topping the
    /// block up (`DbCommand::ReserveIds`) when it runs low. `None` only when
    /// the pool is exhausted before the DB thread's refill lands — callers
    /// (loot) skip the item and log; Java can't hit this because `IdManager`
    /// is a shared in-process bitmap.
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

    /// Queue one forced [`roll`](Self::roll) outcome (test hook).
    #[cfg(test)]
    pub fn force_roll(&self, value: i32) {
        self.forced_rolls.borrow_mut().push_back(value);
    }

    /// Queue several, in order (test hook).
    #[cfg(test)]
    pub fn force_rolls(&self, values: impl IntoIterator<Item = i32>) {
        self.forced_rolls.borrow_mut().extend(values);
    }

    /// Drop any queued outcomes, so a later phase rolls for real (test hook).
    #[cfg(test)]
    pub fn clear_forced_rolls(&self) {
        self.forced_rolls.borrow_mut().clear();
    }

    /// Peek the next forced outcome without consuming it (test hook) — for
    /// asserting that a code path did *not* reach the roll.
    #[cfg(test)]
    pub fn forced_rolls_front(&self) -> Option<i32> {
        self.forced_rolls.borrow().front().copied()
    }

    /// How many forced outcomes are still queued (test hook).
    #[cfg(test)]
    pub fn forced_rolls_len(&self) -> usize {
        self.forced_rolls.borrow().len()
    }

    /// Java `Rnd.get(bound)`: uniform in `[0, bound)`. Tests can pre-queue
    /// outcomes via `forced_rolls`.
    /// The castle row for `castle_id` — Java `CastleManager.getCastleById`,
    /// which fifteen call sites re-derived with a linear find.
    pub fn castle(&self, castle_id: i32) -> Option<&data::model::castle::Castle> {
        self.castles.iter().find(|c| c.id == castle_id)
    }

    /// The geodata with the doors of the instance `oid` is in.
    pub(crate) fn geo_of(&self, oid: i32) -> geo::GeoView<'_> {
        self.geo
            .within(crate::game_loop::helpers::instance_of(self, oid))
    }

    /// The live NPCs carrying template id `npc_id` — spawned, possibly dead
    /// but not yet decayed. Backed by the spawn/despawn-maintained index.
    pub fn npcs_with_id(&self, npc_id: i32) -> &[i32] {
        self.npcs_by_id.get(&npc_id).map_or(&[], |v| v.as_slice())
    }

    /// Mutable [`Self::castle`].
    pub fn castle_mut(&mut self, castle_id: i32) -> Option<&mut data::model::castle::Castle> {
        self.castles.iter_mut().find(|c| c.id == castle_id)
    }

    /// Java `Config.SERVER_ID`: the id the login server registered this game
    /// server under, 1 until it has answered. Crest names carry it.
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

    /// `Rnd.get(length)`, one [`Self::roll`], as an index.
    pub fn roll_index(&self, length: usize) -> usize {
        self.roll(length.to_i32()).to_usize()
    }

    /// `array[Rnd.get(array.length)]`, one [`Self::roll`]. Panics on none.
    pub fn pick<'a, T>(&self, among: &'a [T]) -> &'a T {
        &among[self.roll_index(among.len())]
    }

    /// `Rnd.get(n)` from the seeded world rng, past the forced-roll queue: the
    /// AI's incidental draws (animation timers, heading, follow offsets, which
    /// skill of a bucket) stay reproducible under a seed without eating the
    /// rolls a test forces for the outcome it asserts.
    pub fn draw(&self, n: i32) -> i32 {
        if n <= 0 {
            return 0;
        }
        self.rng.borrow_mut().random_range(0..n)
    }

    /// `Rnd.get(min, max)`, inclusive, as [`Self::draw`].
    pub fn draw_range(&self, min: i32, max: i32) -> i32 {
        if min >= max {
            return min;
        }
        self.rng.borrow_mut().random_range(min..=max)
    }

    /// `Rnd.chance(percent)`, as [`Self::draw`].
    pub fn draw_chance(&self, chance: f64) -> bool {
        self.rng.borrow_mut().random_range(0.0..100.0) < chance
    }

    /// `Collections.shuffle`, as [`Self::draw`].
    pub fn draw_shuffle<T>(&self, slice: &mut [T]) {
        rand::seq::SliceRandom::shuffle(slice, &mut *self.rng.borrow_mut());
    }

    /// Java `Rnd.nextDouble()` in `[0, 1)`, quantized through `roll()` so
    /// tests can force it with the same `forced_rolls` queue (a forced value
    /// `v` reads as `v / 1_000_000`).
    pub fn roll_f64(&self) -> f64 {
        f64::from(self.roll(1_000_000)) / 1_000_000.0
    }

    /// Java `Rnd.nextGaussian()` — a standard normal draw (mean 0, sd 1),
    /// used by `Formulas.calcMagicAffected`.
    ///
    /// Box–Muller over two [`roll_f64`](Self::roll_f64) draws rather than a
    /// distribution crate, so tests can still force the outcome through the
    /// same `forced_rolls` queue every other roll uses. The stream will not
    /// match Java's `java.util.Random` draw-for-draw — no RNG on this port
    /// does — only the distribution.
    pub fn roll_gaussian(&self) -> f64 {
        // `u1` must be non-zero for `ln`; `roll_f64` is [0, 1).
        let u1 = self.roll_f64().max(f64::MIN_POSITIVE);
        let u2 = self.roll_f64();
        (-2.0 * u1.ln()).sqrt() * (std::f64::consts::TAU * u2).cos()
    }

    /// Roll an augmentation's two option ids (Java `generateRandomVariation`).
    ///
    /// This used to take `&mut self` and destructure `World` by hand to keep
    /// the `data.variations` read disjoint from the RNG draw. With
    /// [`roll_f64`](Self::roll_f64) on `&self` that split is gone and the body
    /// is the obvious one.
    pub fn roll_augment(&self, mineral_id: i32, is_magic_weapon: bool) -> Option<(i32, i32)> {
        let mut roll = || self.roll_f64();
        self.data
            .variations
            .generate(mineral_id, is_magic_weapon, &mut roll)
    }

    /// Every task the scheduler says is due this tick, drained for the caller
    /// to dispatch (`game_loop::apply_due_tasks`) — task handlers need to send
    /// packets to `self.clients`, so dispatch lives on the game-loop side
    /// rather than here (mirrors how packet handlers already work).
    pub fn drain_due_tasks(&mut self) -> Vec<ScheduledTask> {
        self.scheduler.drain_due(self.tick)
    }
}

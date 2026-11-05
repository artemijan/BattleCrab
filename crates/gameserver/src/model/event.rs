//! Event-engine runtime state — the World-side counterpart of the
//! `Event`-derived event scripts (`Event extends Quest`). Only Team vs Team
//! exists this milestone (G28); its static Java fields (`PLAYER_LIST`,
//! `PLAYER_SCORES`, `BLUE_TEAM`, `EVENT_ACTIVE`, …) live here as [`TvtState`],
//! driven by `game_loop/events/`.

use std::collections::HashMap;

/// The TvT lifecycle phase. Java tracks this implicitly through `EVENT_ACTIVE`
/// plus which quest timers are armed; the port makes it explicit so the
/// registration-close handler and (later) the fight handlers can guard on it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TvtPhase {
    /// No event running.
    #[default]
    Inactive,
    /// The manager NPC is spawned and the registration window is open.
    Registration,
    /// Teams are in the arena behind closed doors; the fight hasn't started
    /// (Java's `WAIT_TIME` countdown between teleport and `StartFight`).
    Warmup,
    /// The doors are open and the fight is on (`StartFight` → `EndFight`).
    Fighting,
    /// The fight is over: winner resolved and rewarded, players frozen, waiting
    /// on the scoreboard + teleport-out timers (`EndFight` → `TeleportOut`).
    Ending,
}

/// TvT runtime — port of the static fields in `custom/events/TeamVsTeam/TvT.java`.
#[derive(Debug, Default)]
pub struct TvtState {
    pub phase: TvtPhase,
    /// Registered participants, in join order (Java `PLAYER_LIST`, a set; the
    /// Vec de-dups via `contains`). Object ids.
    pub player_list: Vec<i32>,
    /// Per-player kill score (Java `PLAYER_SCORES`). Object id → kills.
    pub scores: HashMap<i32, i32>,
    /// Team rosters, filled at teleport-to-arena (Java `BLUE_TEAM`/`RED_TEAM`).
    pub blue_team: Vec<i32>,
    pub red_team: Vec<i32>,
    /// Team kill totals (Java `BLUE_SCORE`/`RED_SCORE`).
    pub blue_score: i32,
    pub red_score: i32,
    /// The spawned event-manager NPC (Giran), despawned when registration
    /// closes (Java `MANAGER_NPC_INSTANCE`).
    pub manager_oid: Option<i32>,
    /// The PvP instance world id, once the arena stands up (Java `PVP_WORLD`;
    /// slice 2).
    pub world_id: Option<i32>,
    /// The two arena manager copies (Java's `addSpawn(MANAGER, …_BUFFER_SPAWN_LOC,
    /// …, PVP_WORLD)`), which serve the in-arena buff/heal window. Cleared with
    /// the arena.
    pub arena_managers: Vec<i32>,
    /// Per-player generation of the inactivity clock (Java cancels the
    /// `KickPlayer<oid>` timers by name; the port bumps this instead).
    pub inactivity_seq: HashMap<i32, u64>,
    /// Generation of the running countdown chain (Java cancels its `"10"`…`"1"`
    /// timers by name; the port bumps this instead). Ticks carrying a stale
    /// value are dropped.
    pub countdown_seq: u64,
}

impl TvtState {
    pub fn is_active(&self) -> bool {
        self.phase != TvtPhase::Inactive
    }

    /// Java's `PLAYER_LIST.clear()` + friends at `eventStart`/end.
    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

/// `custom/events/Elpies`' statics.
#[derive(Debug, Default)]
pub struct ElpiesState {
    /// `EVENT_ACTIVE`.
    pub active: bool,
    /// `CURRENT_ELPY_COUNT`.
    pub count: i32,
    /// `_eventTask`: the time-up task's token.
    pub task_seq: u64,
}

/// `custom/events/Rabbits`' fields.
#[derive(Debug, Default)]
pub struct RabbitsState {
    /// `_isActive`.
    pub active: bool,
    /// `_npcs`: the manager and the chests.
    pub npcs: Vec<i32>,
    /// `_players`: who asked to transform.
    pub players: Vec<i32>,
    /// `END_RABBITS_EVENT`'s token.
    pub end_seq: u64,
}

/// `custom/events/Race`' fields.
#[derive(Debug)]
pub struct RaceState {
    /// `_isactive`.
    pub active: bool,
    /// `_isRaceStarted`.
    pub started: bool,
    /// `_npc`: the start manager.
    pub start_npc: i32,
    /// `_npclist`.
    pub npcs: Vec<i32>,
    /// `_players`.
    pub players: Vec<i32>,
    /// `_skill`: the transformation skill (Frog, 6201, by default — a static
    /// in Java, so a GM's choice outlives the event).
    pub skill: i32,
    /// `_randspawn`: the finish line, kept for the radar (static too).
    pub finish: Option<(i32, i32, i32, i32)>,
    /// `_eventTask`'s token (`StartRace`, then `timeUp`).
    pub task_seq: u64,
}

impl Default for RaceState {
    fn default() -> Self {
        Self {
            active: false,
            started: false,
            start_npc: 0,
            npcs: Vec::new(),
            players: Vec::new(),
            skill: 6201,
            finish: None,
            task_seq: 0,
        }
    }
}

/// The events' runtime state. Java keeps it in each `Event` script; the
/// port's scripts are shared and stateless, so it lives here.
#[derive(Debug, Default)]
pub struct EventManager {
    /// Name of the running TvT, `None` when idle (mirrors Java `EVENT_ACTIVE`
    /// but carries identity).
    pub active: Option<&'static str>,
    pub tvt: TvtState,
    pub elpies: ElpiesState,
    pub rabbits: RabbitsState,
    pub race: RaceState,
}

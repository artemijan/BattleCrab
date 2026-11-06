//! Event-engine runtime state — the World-side counterpart of the
//! `Event`-derived event scripts (`Event extends Quest`). Java keeps each
//! script's state in static fields (`PLAYER_LIST`, `PLAYER_SCORES`,
//! `BLUE_TEAM`, `EVENT_ACTIVE`, …); they live here, driven by
//! `game_loop/events/`.

use std::collections::HashMap;

/// Java `TvT.EventState` / `CtF.EventState`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TeamPhase {
    #[default]
    Inactive,
    /// The manager is out and registration is open.
    Participating,
    /// Teams are in the arena behind closed doors (`TeleportToArena` →
    /// `StartFight`).
    Starting,
    /// From `StartFight` until `TeleportOut`.
    Started,
}

/// A team event's runtime — port of the static fields in
/// `custom/events/TeamVsTeam/TvT.java`, which `CaptureTheFlag/CtF.java`
/// copies.
#[derive(Debug, Default)]
pub struct TeamState {
    pub phase: TeamPhase,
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
    /// The token of the countdown chain and `EndFight`, which
    /// `manageForfeit` cancels on their own.
    pub countdown_seq: u64,
    /// The token of every other running quest timer; `eventStart`/`eventStop`
    /// cancel them all by moving it.
    pub timer_seq: u64,
    /// `TEAM_FORFEIT`.
    pub forfeit: bool,
    /// Whether any start has spawned a manager (Java's unguarded `eventStop`
    /// throws before the first).
    pub ever_started: bool,
}

impl TeamState {
    pub fn is_active(&self) -> bool {
        self.phase != TeamPhase::Inactive
    }
}

/// `custom/events/CaptureTheFlag`'s flag statics.
#[derive(Debug, Default)]
pub struct CtfFlags {
    /// `FLAG_BLUE_SPAWN` / `FLAG_RED_SPAWN`: the flag NPCs at their bases.
    pub blue_flag: Option<i32>,
    pub red_flag: Option<i32>,
    /// `BLUE_TEAM_CARRIER` / `RED_TEAM_CARRIER`: who carries the flag that
    /// team took.
    pub blue_carrier: Option<i32>,
    pub red_carrier: Option<i32>,
    /// `<TEAM>_CARRIER_R_HAND` / `_L_HAND`: the `(object id, item id)` the
    /// carrier held in each hand before the flag.
    pub blue_hands: [Option<(i32, i32)>; 2],
    pub red_hands: [Option<(i32, i32)>; 2],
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
    pub tvt: TeamState,
    /// Capture the Flag's copy of the team statics.
    pub ctf: TeamState,
    /// Capture the Flag's own statics.
    pub ctf_flags: CtfFlags,
    pub elpies: ElpiesState,
    pub rabbits: RabbitsState,
    pub race: RaceState,
    pub deathmatch: DeathmatchState,
}

/// `custom/events/Deathmatch`' statics.
#[derive(Debug, Default)]
pub struct DeathmatchState {
    /// `EVENT_ACTIVE`.
    pub active: bool,
    /// `PLAYER_LIST` (a set; the Vec de-dups via `contains`). Kept after
    /// `TeleportOut`, as in Java, until the next `eventStart` clears it.
    pub player_list: Vec<i32>,
    /// `PLAYER_SCORES`.
    pub scores: HashMap<i32, i32>,
    /// `MANAGER_NPC_INSTANCE`.
    pub manager_oid: Option<i32>,
    /// `PVP_WORLD`.
    pub world_id: Option<i32>,
    /// The token of every running quest timer: `eventStart`/`eventStop`
    /// cancel them all by moving it.
    pub timer_seq: u64,
    /// Per-player `KickPlayer<oid>` / `KickPlayerWarning<oid>` token
    /// (`resetActivityTimers` cancels the pair by name).
    pub kick_seq: HashMap<i32, u64>,
}

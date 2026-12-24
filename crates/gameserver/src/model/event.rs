//! Event-engine runtime state — the World-side counterpart of the
//! `Event`-derived event scripts (`Event extends Quest`). Only Team vs Team
//! exists this milestone (G28); its static Java fields (`PLAYER_LIST`,
//! `PLAYER_SCORES`, `BLUE_TEAM`, `EVENT_ACTIVE`, …) live here as [`TvtState`],
//! driven by `game_loop/events/`.

use std::collections::{HashMap, HashSet};

/// One of Handy's four Block Checker arenas: Java's `ArenaParticipantsHolder`
/// (the two rosters) and the `BlockCheckerManager` it owns (the match).
#[derive(Debug, Default)]
pub struct BlockCheckerArena {
    /// Team 0.
    pub red: Vec<i32>,
    /// Team 1.
    pub blue: Vec<i32>,
    /// Who has answered "ready" (Java counts answers; see F50).
    pub votes: HashSet<i32>,
    /// `HandysBlockCheckerManager._arenaStatus`: a match holds the arena.
    pub in_use: bool,
    /// `BlockCheckerManager._isStarted`.
    pub started: bool,
    /// Bumped per match, so a scheduled round or end from an earlier match
    /// does nothing (Java cancels `_task`).
    pub game: u32,
    pub red_points: i32,
    pub blue_points: i32,
    /// `_redTeamPoints` / `_blueTeamPoints`: each player's flips.
    pub red_scores: HashMap<i32, i32>,
    pub blue_scores: HashMap<i32, i32>,
    /// The blocks on the floor.
    pub blocks: Vec<i32>,
    /// Bonds and Land Mines the blocks dropped.
    pub drops: Vec<i32>,
    /// `_startedTime`: when the match ends.
    pub ends_at_tick: u64,
    pub red_won: bool,
}

/// `HandysBlockCheckerManager`.
#[derive(Debug, Default)]
pub struct BlockCheckerState {
    pub arenas: [BlockCheckerArena; 4],
    /// `_registrationPenalty`: who left a roster, and until when they wait.
    pub penalty_until: HashMap<i32, u64>,
}

/// One arena of Krateis' Cube (`KrateiArena`).
#[derive(Debug, Default)]
pub struct KrateisArenaState {
    /// Who is registered for the next match, in order.
    pub queue: Vec<i32>,
    /// The players of the running match and their points (`KrateiCubePlayer`).
    pub players: Vec<(i32, i32)>,
    /// Bumped per match, so a task of an earlier match does nothing.
    pub game: u32,
    /// `_isActiveNow`: the fight is on.
    pub active: bool,
    pub watchers: Vec<i32>,
    /// `_watcherRotation`: the next watchers are the other kind.
    pub watcher_flip: bool,
    /// `_doorsRotation`
    pub doors_flip: bool,
}

/// `KrateisCubeManager`
#[derive(Debug, Default)]
pub struct KrateisState {
    pub arenas: Vec<KrateisArenaState>,
    /// `_registerActive`
    pub registering: bool,
    /// Generation of the half-hourly clock.
    pub clock: u32,
    /// Tests pin the wall time the registration window is measured from
    /// (`recalcEventTime` reads the clock); unset, the real clock is used.
    #[cfg(test)]
    pub now_ms: Option<i64>,
}

/// What the half-hourly clock of Krateis' Cube does next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KrateisClock {
    /// So many minutes are left to register.
    Shout(u8),
    /// `closeRegistration`
    Close,
    /// `prepareEvent`
    Prepare,
    /// `startEvent`
    Start,
    /// `recalcEventTime`
    Reopen,
}

/// What a running match of Krateis' Cube does next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KrateisStep {
    /// "The match will start in N sec."
    StartsIn(i32),
    /// "The game will end in N sec."
    EndsIn(i32),
    Doors,
    Watchers,
    End,
    /// `RespawnTask`: this player has so many seconds left to lie there.
    Respawn {
        player: i32,
        left: i32,
    },
}

/// `UCWaiting`: a registered party.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ColiseumEntry {
    pub party: u32,
    /// `_registerMillis`: the earlier one wins a tie.
    pub since: i64,
}

/// `UCTeam`. The first of an arena is blue, the second red.
#[derive(Debug, Default)]
pub struct ColiseumTeam {
    pub party: Option<ColiseumEntry>,
    /// Who was brought into the arena.
    pub members: Vec<i32>,
    /// `_lastParty`: whom it beat last, which pays nothing a second time.
    pub last_opponent: Option<u32>,
    pub kills: i32,
    /// `_consecutiveWins`
    pub wins: i32,
    pub tower: Option<i32>,
}

/// A fighter in the Underground Coliseum (`UC_STATE_*` and the `UC` counters
/// of `Player`).
#[derive(bevy_ecs::component::Component, Debug, Clone, Copy)]
pub struct ColiseumFighter {
    pub arena: usize,
    pub team: usize,
    /// The room they started in, while they are in it (`UC_STATE_POINT`).
    pub room: Option<usize>,
    pub kills: i32,
    pub deaths: i32,
    /// `RESTORE_LOCATION`
    pub from: (i32, i32, i32),
}

/// `UCArena`
#[derive(Debug, Default)]
pub struct ColiseumState {
    pub waiting: Vec<ColiseumEntry>,
    pub teams: [ColiseumTeam; 2],
    /// `_isBattleNow`: two parties are in, from the countdown on.
    pub busy: bool,
    /// The two parties are in the arena.
    pub fighting: bool,
    /// The team that was wiped out, until the match is closed.
    pub loser: Option<usize>,
    /// Generation of the arena's task.
    pub seq: u32,
}

/// `UndergroundColiseumManager`
#[derive(Debug, Default)]
pub struct UndergroundColiseumState {
    pub arenas: Vec<ColiseumState>,
    pub open: bool,
    /// Arena → the leader of its best team and how many wins in a row.
    pub best_teams: HashMap<i32, (String, i32)>,
}

/// What an arena of the Underground Coliseum does next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColiseumStep {
    /// `UCRunningTask`
    Next,
    /// `prepareStart`: so many seconds until the match.
    Countdown(i32),
    /// A fallen fighter gets up at the team's tower.
    Resurrect(i32),
}

/// A fighter of the Ceremony of Chaos.
#[derive(Debug, Clone)]
pub struct Challenger {
    pub player: i32,
    /// `CEREMONY_OF_CHAOS_SCORE`
    pub score: i32,
    /// `COC_DEFEATED`
    pub defeated: bool,
    /// `setLastLocation`
    pub from: (i32, i32, i32),
}

/// One arena of the Ceremony of Chaos.
#[derive(Debug, Clone)]
pub struct CeremonyMatch {
    pub id: u32,
    pub instance: i32,
    pub challengers: Vec<Challenger>,
    pub phase: CeremonyPhase,
    /// When the fight is over, at the latest.
    pub ends_at_tick: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CeremonyPhase {
    Waiting,
    Fighting,
    Ended,
}

/// The `CeremonyOfChaos` script's state.
#[derive(Debug, Default)]
pub struct CeremonyState {
    pub registering: bool,
    /// `REGISTERED_PLAYERS`
    pub registered: Vec<i32>,
    pub matches: Vec<CeremonyMatch>,
    pub next_id: u32,
}

/// What the Ceremony of Chaos does next. A `u32` is the match it is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CeremonyStep {
    /// `startEvent`
    Open,
    /// `registrationEnd`
    Close,
    /// `count_down`: the registered are moved in so many seconds.
    MovesIn(i32),
    /// `teleport_message1` to `3`
    Words(u32, u8),
    /// `match_start_countdown`
    StartsIn(u32, i32),
    /// `update`
    Update(u32),
    /// `match_end_countdown`
    LeavesIn(u32, i32),
}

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
    /// A team emptied mid-match (Java `TEAM_FORFEIT`): the other one wins.
    pub team_forfeit: bool,
}

impl TvtState {
    pub fn is_active(&self) -> bool {
        self.phase != TvtPhase::Inactive
    }

    /// Java's `PLAYER_LIST.clear()` + friends at `eventStart`/end.
    ///
    /// The countdown generation goes on counting: Java cancels every timer of
    /// the event, so a tick armed by the last event finds a newer one.
    pub fn reset(&mut self) {
        let seq = self.countdown_seq + 1;
        *self = Self::default();
        self.countdown_seq = seq;
    }
}

/// The event lifecycle manager. Java has no single "EventManager" class — each
/// `Event` script drives itself off its schedule — so this is the port's thin
/// adaptor: it names the running event (for the re-entry guard and the admin
/// panel) and owns its runtime state. `game_loop/events::{start,stop}` dispatch
/// by name.
#[derive(Debug, Default)]
pub struct EventManager {
    /// Name of the running event, `None` when idle (mirrors Java `EVENT_ACTIVE`
    /// but carries identity).
    pub active: Option<&'static str>,
    pub tvt: TvtState,
    pub block_checker: BlockCheckerState,
    pub krateis: KrateisState,
    pub underground_coliseum: UndergroundColiseumState,
    pub ceremony: CeremonyState,
}

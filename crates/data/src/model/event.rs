use rustc_hash::{FxHashMap, FxHashSet};

#[derive(Debug, Default)]
pub struct BlockCheckerArena {
    pub red: Vec<i32>,
    pub blue: Vec<i32>,
    pub votes: FxHashSet<i32>,
    pub in_use: bool,
    pub started: bool,
    /// Bumped per match, so a round or end scheduled by an earlier match does
    /// nothing.
    pub game: u32,
    pub red_points: i32,
    pub blue_points: i32,
    pub red_scores: FxHashMap<i32, i32>,
    pub blue_scores: FxHashMap<i32, i32>,
    pub blocks: Vec<i32>,
    pub drops: Vec<i32>,
    pub ends_at_tick: u64,
    pub red_won: bool,
}

#[derive(Debug, Default)]
pub struct BlockCheckerState {
    pub arenas: [BlockCheckerArena; 4],
    /// Who left a roster → the tick until which they must wait.
    pub penalty_until: FxHashMap<i32, u64>,
}

#[derive(Debug, Default)]
pub struct KrateisArenaState {
    pub queue: Vec<i32>,
    pub players: Vec<(i32, i32)>,
    /// Bumped per match, so a task of an earlier match does nothing.
    pub game: u32,
    pub active: bool,
    pub watchers: Vec<i32>,
    /// Flips which kind of watcher comes next.
    pub watcher_flip: bool,
    pub doors_flip: bool,
}

#[derive(Debug, Default)]
pub struct KrateisState {
    pub arenas: Vec<KrateisArenaState>,
    pub registering: bool,
    pub clock: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KrateisClock {
    Shout(u8),
    Close,
    Prepare,
    Start,
    Reopen,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KrateisStep {
    StartsIn(i32),
    EndsIn(i32),
    Doors,
    Watchers,
    End,
    Respawn { player: i32, left: i32 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ColiseumEntry {
    pub party: u32,
    /// The earlier one wins a tie.
    pub since: i64,
}

/// The first team of an arena is blue, the second red.
#[derive(Debug, Default)]
pub struct ColiseumTeam {
    pub party: Option<ColiseumEntry>,
    pub members: Vec<i32>,
    /// Beating the same opponent again pays nothing.
    pub last_opponent: Option<u32>,
    pub kills: i32,
    pub wins: i32,
    pub tower: Option<i32>,
}

#[derive(bevy_ecs::component::Component, Debug, Clone, Copy)]
pub struct ColiseumFighter {
    pub arena: usize,
    pub team: usize,
    pub room: Option<usize>,
    pub kills: i32,
    pub deaths: i32,
    pub from: (i32, i32, i32),
}

#[derive(Debug, Default)]
pub struct ColiseumState {
    pub waiting: Vec<ColiseumEntry>,
    pub teams: [ColiseumTeam; 2],
    /// Set from the countdown on.
    pub busy: bool,
    pub fighting: bool,
    pub loser: Option<usize>,
    pub seq: u32,
}

#[derive(Debug, Default)]
pub struct UndergroundColiseumState {
    pub arenas: Vec<ColiseumState>,
    pub open: bool,
    /// Arena → `(leader of its best team, wins in a row)`.
    pub best_teams: FxHashMap<i32, (String, i32)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColiseumStep {
    Next,
    Countdown(i32),
    Resurrect(i32),
}

#[derive(Debug, Clone)]
pub struct Challenger {
    pub player: i32,
    pub score: i32,
    pub defeated: bool,
    pub from: (i32, i32, i32),
}

#[derive(Debug, Clone)]
pub struct CeremonyMatch {
    pub id: u32,
    pub instance: i32,
    pub challengers: Vec<Challenger>,
    pub phase: CeremonyPhase,
    pub ends_at_tick: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CeremonyPhase {
    Waiting,
    Fighting,
    Ended,
}

#[derive(Debug, Default)]
pub struct CeremonyState {
    pub registering: bool,
    pub registered: Vec<i32>,
    pub matches: Vec<CeremonyMatch>,
    pub next_id: u32,
}

/// A `u32` is the match the step is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CeremonyStep {
    Open,
    Close,
    MovesIn(i32),
    Words(u32, u8),
    StartsIn(u32, i32),
    Update(u32),
    LeavesIn(u32, i32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TvtPhase {
    #[default]
    Inactive,
    Registration,
    Warmup,
    Fighting,
    Ending,
}

#[derive(Debug, Default)]
pub struct TvtState {
    pub phase: TvtPhase,
    /// Object ids in join order, no duplicates.
    pub player_list: Vec<i32>,
    pub scores: FxHashMap<i32, i32>,
    pub blue_team: Vec<i32>,
    pub red_team: Vec<i32>,
    pub blue_score: i32,
    pub red_score: i32,
    pub manager_oid: Option<i32>,
    pub world_id: Option<i32>,
    pub arena_managers: Vec<i32>,
    /// Bumping a player's value cancels their pending inactivity kick.
    pub inactivity_seq: FxHashMap<i32, u64>,
    /// A countdown tick with an older value is dropped.
    pub countdown_seq: u64,
    /// A team emptied mid-match, so the other one wins.
    pub team_forfeit: bool,
}

impl TvtState {
    #[must_use]
    pub fn is_active(&self) -> bool {
        self.phase != TvtPhase::Inactive
    }

    /// `countdown_seq` must keep counting across a reset, so a tick armed by
    /// the last event stays stale.
    pub fn reset(&mut self) {
        let seq = self.countdown_seq + 1;
        *self = Self::default();
        self.countdown_seq = seq;
    }
}

#[derive(Debug, Default)]
pub struct EventManager {
    pub active: Option<&'static str>,
    pub tvt: TvtState,
    pub block_checker: BlockCheckerState,
    pub krateis: KrateisState,
    pub underground_coliseum: UndergroundColiseumState,
    pub ceremony: CeremonyState,
}

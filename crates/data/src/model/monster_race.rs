use rustc_hash::FxHashMap;

pub const LANES: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RaceState {
    AcceptingBets,
    Waiting,
    StartingRace,
    #[default]
    RaceEnd,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct HistoryInfo {
    pub race_id: i32,
    pub first: i32,
    pub second: i32,
    pub odd_rate: f64,
}

#[derive(Debug, Default)]
pub struct MonsterRaceState {
    pub race_number: i32,
    /// 0..=1200, one step a second.
    pub countdown: i32,
    pub state: RaceState,
    pub bets: FxHashMap<i32, i64>,
    pub odds: Vec<f64>,
    pub history: Vec<HistoryInfo>,
    /// Used in packets only: these ids are never spawned into the world. 0 =
    /// none.
    pub monsters: [i32; LANES],
    pub monster_templates: [i32; LANES],
    pub speeds: [[i32; 20]; LANES],
    pub first: (i32, i32),
    pub second: (i32, i32),
}

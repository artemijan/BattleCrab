use rustc_hash::{FxHashMap, FxHashSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompetitionType {
    Classed,
    NonClassed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum MatchState {
    Begin,
    TeleportToArena,
    GameStarted,
    BattleCountdownFirst,
    BattleCountdownSecond,
    BattleStarted,
    BattleInProgress,
    GameStopped,
    TeleportToTown,
    Cleanup,
}

#[derive(Debug, Clone)]
pub struct Fighter {
    pub object_id: i32,
    pub name: String,
    pub base_class: i32,
    pub clan_name: String,
    pub clan_id: i32,
    pub damage: i32,
    pub defaulted: bool,
    /// Left the world after the game had started; a relog does not undo it.
    pub disconnected: bool,
    pub return_pos: Option<(i32, i32, i32)>,
}

impl Fighter {
    #[must_use]
    pub fn new(object_id: i32, name: String, base_class: i32) -> Self {
        Self {
            object_id,
            name,
            base_class,
            clan_name: String::new(),
            clan_id: 0,
            damage: 0,
            defaulted: false,
            disconnected: false,
            return_pos: None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct OlympiadMatch {
    /// Stadium id, 0 to 79.
    pub arena: usize,
    pub kind: CompetitionType,
    pub state: MatchState,
    /// Seconds in the countdowns, milliseconds fought in
    /// [`MatchState::BattleInProgress`].
    pub countdown: i64,
    pub start_time: i64,
    pub fighters: [Fighter; 2],
}

impl OlympiadMatch {
    #[must_use]
    pub fn new(arena: usize, kind: CompetitionType, one: Fighter, two: Fighter) -> Self {
        Self {
            arena,
            kind,
            state: MatchState::Begin,
            countdown: 0,
            start_time: 0,
            fighters: [one, two],
        }
    }

    #[must_use]
    pub fn contains(&self, object_id: i32) -> bool {
        self.side_of(object_id).is_some()
    }

    #[must_use]
    pub fn side_of(&self, object_id: i32) -> Option<usize> {
        self.fighters.iter().position(|f| f.object_id == object_id)
    }

    #[must_use]
    pub fn is_game_started(&self) -> bool {
        self.state >= MatchState::GameStarted
    }

    #[must_use]
    pub fn is_battle_started(&self) -> bool {
        self.state == MatchState::BattleInProgress
    }
}

#[derive(Debug, Clone)]
pub struct FightRecord {
    pub opponent: String,
    pub opponent_class: i32,
    pub start: i64,
    pub time: i64,
    pub classed: bool,
    pub won: Option<bool>,
}

#[derive(Debug, Clone)]
pub struct NobleStats {
    pub class_id: i32,
    pub name: String,
    pub points: i32,
    pub comp_done: i32,
    pub comp_won: i32,
    pub comp_lost: i32,
    pub comp_drawn: i32,
    pub comp_done_week: i32,
}

impl NobleStats {
    #[must_use]
    pub fn fresh(class_id: i32, name: String, start_points: i32) -> Self {
        Self {
            class_id,
            name,
            points: start_points,
            comp_done: 0,
            comp_won: 0,
            comp_lost: 0,
            comp_drawn: 0,
            comp_done_week: 0,
        }
    }
}

pub const DEFAULT_POINTS: i32 = 10;
pub const REG_CLOSE_BEFORE_END_MS: u64 = 1_200_000;

pub const OLYMPIAD_MANAGER_NPC: i32 = 31688;

#[derive(Debug, Default)]
pub struct OlympiadState {
    /// 0 = competition period (matches run), 1 = validation period (heroes
    /// crowned, no registration).
    pub period: i32,
    pub current_cycle: i32,
    pub in_comp_period: bool,
    pub comp_end_tick: u64,
    pub olympiad_end: i64,
    pub validation_end: i64,
    pub next_weekly_change: i64,
    pub nobles: FxHashMap<i32, NobleStats>,
    pub non_class_registers: FxHashSet<i32>,
    pub class_registers: FxHashMap<i32, FxHashSet<i32>>,
    pub matches: Vec<OlympiadMatch>,
    /// Each stadium's instance is made on first use and kept: spectators stay
    /// in it between bouts.
    pub stadiums: FxHashMap<usize, i32>,
    pub to_announce: std::collections::VecDeque<usize>,
    pub delayed_sweeps: u32,
    pub in_mode: FxHashSet<i32>,
    /// The previous cycle's snapshot: the class leaderboard shows the last
    /// completed cycle, not the live one.
    pub eom_nobles: Vec<crate::model::rows::OlympiadEomRow>,
    pub heroes: Vec<(i32, i32)>,
    /// A crown alone does not make a hero: the status must also be claimed at
    /// the Monument of Heroes.
    pub claimed_heroes: FxHashSet<i32>,
    pub hero_counts: FxHashMap<i32, i32>,
    pub hero_info: FxHashMap<i32, HeroInfo>,
    pub hero_diary: FxHashMap<i32, Vec<DiaryEntry>>,
    pub hero_fights: FxHashMap<i32, Vec<FightRecord>>,
}

#[derive(Debug, Clone, Default)]
pub struct HeroInfo {
    pub name: String,
    pub clan_id: i32,
    pub message: String,
}

#[derive(Debug, Clone, Copy)]
pub struct DiaryEntry {
    pub time: i64,
    /// 1 = raid killed, 2 = gained hero, 3 = castle taken.
    pub action: i8,
    pub param: i32,
}

impl OlympiadState {
    #[must_use]
    pub fn is_hero(&self, object_id: i32) -> bool {
        self.is_crowned(object_id) && self.claimed_heroes.contains(&object_id)
    }

    #[must_use]
    pub fn is_unclaimed_hero(&self, object_id: i32) -> bool {
        self.is_crowned(object_id) && !self.claimed_heroes.contains(&object_id)
    }

    #[must_use]
    pub fn is_crowned(&self, object_id: i32) -> bool {
        self.heroes.iter().any(|(id, _)| *id == object_id)
    }
}

impl OlympiadState {
    #[must_use]
    pub fn class_group(
        categories: &crate::category_data::CategoryData,
        class_id: i32,
        base_class_id: i32,
    ) -> i32 {
        const GROUPS: [(&str, i32); 9] = [
            ("SIXTH_TIR_GROUP", 1001),
            ("SIXTH_SIGEL_GROUP", 1002),
            ("SIXTH_OTHEL_GROUP", 1003),
            ("SIXTH_FEOH_GROUP", 1004),
            ("SIXTH_IS_GROUP", 1005),
            ("SIXTH_EOLH_GROUP", 1006),
            ("SIXTH_WYNN_GROUP", 1007),
            ("SIXTH_YR_GROUP", 1008),
            ("ERTHEIA_FOURTH_CLASS_GROUP", 1009),
        ];
        GROUPS
            .iter()
            .find(|(name, _)| categories.contains(name, class_id))
            .map_or(base_class_id, |&(_, group)| group)
    }

    pub fn noble_points_or_create(
        &mut self,
        object_id: i32,
        base_class_id: i32,
        name: &str,
        start_points: i32,
    ) -> i32 {
        self.nobles
            .entry(object_id)
            .or_insert_with(|| NobleStats::fresh(base_class_id, name.to_string(), start_points))
            .points
    }

    /// Class-free registrants plus the number of populated class groups (not of
    /// class registrants).
    #[must_use]
    pub fn count_opponents(&self) -> usize {
        self.non_class_registers.len() + self.class_registers.len()
    }

    #[must_use]
    pub fn remaining_weekly_matches(&self, object_id: i32, max: i32) -> i32 {
        let done = self.nobles.get(&object_id).map_or(0, |n| n.comp_done_week);
        (max - done).max(0)
    }

    #[must_use]
    pub fn is_in_competition(&self, object_id: i32) -> bool {
        self.matches.iter().any(|m| m.contains(object_id))
    }

    #[must_use]
    pub fn is_in_mode(&self, object_id: i32) -> bool {
        self.in_mode.contains(&object_id)
    }

    #[must_use]
    pub fn match_of(&self, object_id: i32) -> Option<&OlympiadMatch> {
        self.matches.iter().find(|m| m.contains(object_id))
    }

    #[must_use]
    pub fn match_in(&self, arena: usize) -> Option<&OlympiadMatch> {
        self.matches.iter().find(|m| m.arena == arena)
    }

    #[must_use]
    pub fn is_registered(&self, object_id: i32) -> bool {
        self.non_class_registers.contains(&object_id)
            || self
                .class_registers
                .values()
                .any(|set| set.contains(&object_id))
    }

    pub fn remove_registration(&mut self, object_id: i32) -> Option<CompetitionType> {
        if self.non_class_registers.remove(&object_id) {
            return Some(CompetitionType::NonClassed);
        }
        for set in self.class_registers.values_mut() {
            if set.remove(&object_id) {
                return Some(CompetitionType::Classed);
            }
        }
        None
    }
}

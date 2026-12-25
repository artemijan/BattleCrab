//! Grand Olympiad (G25) — the state model and noble registry.
//! Java `model/olympiad/{Olympiad, OlympiadManager}`.
//!
//! Slices 1–2 cover the noble records, the registration queues and the Grand
//! Olympiad Manager NPC dialog (`scripts/ai/others/oly_manager.rs`). The daily
//! competition-window / weekly / monthly period scheduling, DB persistence,
//! match execution and hero calculation are later slices (see
//! `PLAN_G25_OLYMPIAD.md`).

use rustc_hash::{FxHashMap, FxHashSet};

/// Which match queue a noble registers for (Java `CompetitionType`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompetitionType {
    /// A 1v1 against the same class group (`_classBasedRegisters`).
    Classed,
    /// A 1v1 against anyone, class-irrelevant (`_nonClassBasedRegisters`).
    NonClassed,
}

/// `OlympiadGameTask.OlympiadGameState`, without `IDLE`: an idle stadium has no
/// [`OlympiadMatch`].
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

/// One side of a bout (Java `Participant`). The name, class and clan are the
/// ones it was drawn with; they outlive a disconnect.
#[derive(Debug, Clone)]
pub struct Fighter {
    pub object_id: i32,
    pub name: String,
    pub base_class: i32,
    pub clan_name: String,
    pub clan_id: i32,
    /// `_damageP1` / `_damageP2`: what this side dealt, the tie-break of a
    /// bout nobody lost.
    pub damage: i32,
    /// Failed `checkDefaulted` when the arena was ready.
    pub defaulted: bool,
    /// Left the world after the game had started (`handleDisconnect`). A
    /// relog does not take it back.
    pub disconnected: bool,
    /// `_lastLoc`: where it stood before the port to the arena.
    pub return_pos: Option<(i32, i32, i32)>,
}

impl Fighter {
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

/// A 1v1 bout attached to a stadium (Java an `OlympiadGameNormal` in its
/// `OlympiadGameTask`).
#[derive(Debug, Clone)]
pub struct OlympiadMatch {
    /// The stadium id, 0 to 79.
    pub arena: usize,
    pub kind: CompetitionType,
    pub state: MatchState,
    /// `_countDown`: seconds in the countdowns, milliseconds fought in
    /// [`MatchState::BattleInProgress`].
    pub countdown: i64,
    /// `_startTime`: epoch millis of the start of the battle.
    pub start_time: i64,
    /// Sides 1 and 2, in that order.
    pub fighters: [Fighter; 2],
}

impl OlympiadMatch {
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

    /// `containsParticipant`.
    pub fn contains(&self, object_id: i32) -> bool {
        self.side_of(object_id).is_some()
    }

    /// The index of `object_id` in [`Self::fighters`].
    pub fn side_of(&self, object_id: i32) -> Option<usize> {
        self.fighters.iter().position(|f| f.object_id == object_id)
    }

    /// `OlympiadGameTask.isGameStarted`.
    pub fn is_game_started(&self) -> bool {
        self.state >= MatchState::GameStarted
    }

    /// `OlympiadGameTask.isBattleStarted`, which is also each fighter's
    /// `isOlympiadStart()`.
    pub fn is_battle_started(&self) -> bool {
        self.state == MatchState::BattleInProgress
    }
}

/// One `olympiad_fights` row as the hero's fight history shows it.
#[derive(Debug, Clone)]
pub struct FightRecord {
    pub opponent: String,
    pub opponent_class: i32,
    pub start: i64,
    pub time: i64,
    pub classed: bool,
    /// `Some(true)` won, `Some(false)` lost, `None` a draw.
    pub won: Option<bool>,
}

/// A noble's persistent Olympiad record (Java `Olympiad.NOBLES` `StatSet`).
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
    /// A noble's very first record: `OlympiadStartPoints`, no matches yet
    /// (Java `registerNoble`'s fresh `StatSet`).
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

// Tunables — dist `config/Olympiad.ini` (authoritative). Hard-coded here in
// slice 1; live-config plumbing is a later concern.
/// `OlympiadEnabled` — **True** on this dist. Java's `Config.OLYMPIAD_ENABLED`
/// gates `/olympiadstat` (and the manager's registration menus).
pub const OLYMPIAD_ENABLED: bool = true;

/// `OlympiadStartPoints` — a noble's starting Olympiad points.
/// `OlympiadStartPoints`'s shipped value, kept for the tests that assert a fresh
/// noble's balance without loading a config.
pub const DEFAULT_POINTS: i32 = 10;
/// Registration closes this long before the competition window ends (Java
/// `getMillisToCompEnd() < 1_200_000`, i.e. 20 minutes).
pub const REG_CLOSE_BEFORE_END_MS: u64 = 1_200_000;

/// The Grand Olympiad Manager NPC (`ai/others/OlyManager` `MANAGER`).
pub const OLYMPIAD_MANAGER_NPC: i32 = 31688;

/// The Olympiad's live state (Java `Olympiad` singleton fields + the
/// `OlympiadManager` registration queues), held on `World`.
#[derive(Debug, Default)]
pub struct OlympiadState {
    /// 0 = competition period (matches run); 1 = validation period (heroes
    /// crowned, no registration). Java `Olympiad._period`.
    pub period: i32,
    /// The monthly cycle number (Java `_currentCycle`).
    pub current_cycle: i32,
    /// Whether the daily competition window is open (Java `_inCompPeriod`).
    pub in_comp_period: bool,
    /// The game tick at which the current competition window closes; the
    /// "registration closed" gate compares against it.
    pub comp_end_tick: u64,
    /// Persisted wall-clock milestones (Java `olympiad_data`): the current
    /// month's end, the validation-period end, and the next weekly refresh.
    /// Loaded/saved as-is; the window scheduler (a later slice) consumes them.
    pub olympiad_end: i64,
    pub validation_end: i64,
    pub next_weekly_change: i64,
    /// Every noble who has ever registered, by character object id.
    pub nobles: FxHashMap<i32, NobleStats>,
    /// Object ids waiting in the class-irrelevant queue.
    pub non_class_registers: FxHashSet<i32>,
    /// Object ids waiting in each class-group queue, keyed by class group.
    pub class_registers: FxHashMap<i32, FxHashSet<i32>>,
    /// The matches currently running, one per busy stadium (Java the
    /// `OlympiadGameManager._tasks` with an attached game).
    pub matches: Vec<OlympiadMatch>,
    /// Each stadium's instance, made the first time it is needed and kept:
    /// spectators stay in it between two bouts (Java `OlympiadStadium._instance`).
    pub stadiums: FxHashMap<usize, i32>,
    /// Stadiums whose bout the Olympiad Managers have still to announce
    /// (`OlympiadGameTask._needAnnounce`).
    pub to_announce: std::collections::VecDeque<usize>,
    /// `OlympiadGameManager._delay`: sweeps in a row with too few waiting.
    pub delayed_sweeps: u32,
    /// Everyone in Olympiad mode (Java `Player.isInOlympiadMode`): from the
    /// port into the arena to the port back.
    pub in_mode: FxHashSet<i32>,
    /// The **previous** cycle's noble snapshot (`olympiad_nobles_eom`), which is
    /// what the Olympiad Manager's class leaderboard shows —
    /// `OlympiadShowMonthlyWinners = True` on this dist, so the board is the last
    /// completed cycle, not the live one. Refreshed at each round end.
    pub eom_nobles: Vec<crate::model::rows::OlympiadEomRow>,
    /// The heroes crowned for the current cycle — `(char_id, hero_class_id)`
    /// (Java the `heroes` table). Recomputed at each olympiad end.
    pub heroes: Vec<(i32, i32)>,
    /// Which of them have collected the status at the Monument of Heroes
    /// (`heroes.claimed`). A crown alone does **not** make a hero: Java's
    /// `Hero.isHero` — the predicate `EnterWorld` reads to call `setHero` —
    /// requires the claim, so a crowned-but-unclaimed character logs in as an
    /// ordinary noble until they visit the monument.
    pub claimed_heroes: FxHashSet<i32>,
    /// How many times each character has ever been a hero (Java `heroes.count`),
    /// kept so a re-crown increments the tally.
    pub hero_counts: FxHashMap<i32, i32>,
    /// A crowned hero's display data (name + clan id) for the `ExHeroList`
    /// window — resolved even for offline heroes (Java `Hero._heroes` `StatSet`s).
    pub hero_info: FxHashMap<i32, HeroInfo>,
    /// Each hero's diary entries by char id (Java `Hero.HERO_DIARY`), oldest
    /// first — the notable-deeds log shown in the hero-diary window.
    pub hero_diary: FxHashMap<i32, Vec<DiaryEntry>>,
    /// Each hero's bouts by char id (Java `Hero.HERO_FIGHTS`), oldest first.
    pub hero_fights: FxHashMap<i32, Vec<FightRecord>>,
}

/// The `ExHeroList` display fields for one hero (Java's per-hero `StatSet`).
#[derive(Debug, Clone, Default)]
pub struct HeroInfo {
    pub name: String,
    pub clan_id: i32,
    /// The hero's words (`heroes.message`), shown atop the diary window.
    pub message: String,
}

/// One hero-diary entry (Java a `heroes_diary` row): a timestamped notable deed.
#[derive(Debug, Clone, Copy)]
pub struct DiaryEntry {
    pub time: i64,
    /// Action code (Java `ACTION_*`): 1 = raid killed, 2 = gained hero,
    /// 3 = castle taken.
    pub action: i8,
    /// Action parameter (raid NPC id, or castle id), by action.
    pub param: i32,
}

impl OlympiadState {
    /// Whether `object_id` holds hero status — crowned **and** claimed (Java
    /// `Hero.isHero`).
    pub fn is_hero(&self, object_id: i32) -> bool {
        self.is_crowned(object_id) && self.claimed_heroes.contains(&object_id)
    }

    /// Whether `object_id` was crowned this cycle but has not collected the
    /// status yet (Java `Hero.isUnclaimedHero`).
    pub fn is_unclaimed_hero(&self, object_id: i32) -> bool {
        self.is_crowned(object_id) && !self.claimed_heroes.contains(&object_id)
    }

    /// Membership of the current crown, claimed or not (Java
    /// `HEROES.containsKey`).
    pub fn is_crowned(&self, object_id: i32) -> bool {
        self.heroes.iter().any(|(id, _)| *id == object_id)
    }
}

impl OlympiadState {
    /// The class-group key a player competes within (Java
    /// `OlympiadManager.getClassGroup`, by the class played).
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

    /// A noble's points, creating the record with the starting points if this
    /// is the first time it is asked for (Java `getNoblePoints`).
    /// `start_points` is `OlympiadStartPoints`, used only when the record has to
    /// be created.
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

    /// Java `OlympiadManager.getCountOpponents` — the non-class registrants plus
    /// the number of populated class groups (Java sums a Set size and a Map size).
    pub fn count_opponents(&self) -> usize {
        self.non_class_registers.len() + self.class_registers.len()
    }

    /// Matches a noble may still enter this week (Java
    /// `getRemainingWeeklyMatches`). An unknown noble has the full allowance.
    /// `max` is `OlympiadMaxWeeklyMatches`.
    pub fn remaining_weekly_matches(&self, object_id: i32, max: i32) -> i32 {
        let done = self.nobles.get(&object_id).map_or(0, |n| n.comp_done_week);
        (max - done).max(0)
    }

    /// Whether `object_id` has been drawn for a match that is not over yet
    /// (Java `OlympiadManager.isInCompetition`).
    pub fn is_in_competition(&self, object_id: i32) -> bool {
        self.matches.iter().any(|m| m.contains(object_id))
    }

    /// `Player.isInOlympiadMode()`.
    pub fn is_in_mode(&self, object_id: i32) -> bool {
        self.in_mode.contains(&object_id)
    }

    /// The match `object_id` is drawn for.
    pub fn match_of(&self, object_id: i32) -> Option<&OlympiadMatch> {
        self.matches.iter().find(|m| m.contains(object_id))
    }

    /// The match running in a stadium.
    pub fn match_in(&self, arena: usize) -> Option<&OlympiadMatch> {
        self.matches.iter().find(|m| m.arena == arena)
    }

    /// Whether `object_id` sits in either registration queue (Java
    /// `OlympiadManager.isRegistered`).
    pub fn is_registered(&self, object_id: i32) -> bool {
        self.non_class_registers.contains(&object_id)
            || self
                .class_registers
                .values()
                .any(|set| set.contains(&object_id))
    }

    /// Drop `object_id` from whichever queue holds it; returns the queue it was
    /// removed from, or `None` if it was not registered.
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

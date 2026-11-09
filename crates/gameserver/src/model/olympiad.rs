//! Grand Olympiad (G25) — the state model and noble registry.
//! Java `model/olympiad/{Olympiad, OlympiadManager}`.
//!
//! Slices 1–2 cover the noble records, the registration queues and the Grand
//! Olympiad Manager NPC dialog (`scripts/oly_manager.rs`). The daily
//! competition-window / weekly / monthly period scheduling, DB persistence,
//! match execution and hero calculation are later slices (see
//! `PLAN_G25_OLYMPIAD.md`).

use std::collections::{HashMap, HashSet};

/// Which match queue a noble registers for (Java `CompetitionType`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompetitionType {
    /// A 1v1 against the same class group (`_classBasedRegisters`).
    Classed,
    /// A 1v1 against anyone, class-irrelevant (`_nonClassBasedRegisters`).
    NonClassed,
}

/// Java `OlympiadGameState`, in its declaration order (`isGameStarted` compares
/// ordinals).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub enum GameState {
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
    #[default]
    Idle,
}

/// Java `Participant`: a fighter's snapshot taken when the game is created.
/// The points live in the noble record (`getNobleStats` hands Java the live
/// `StatSet`), so they are read from [`OlympiadState::nobles`] instead.
///
/// `_className` is left out: it is only shown under `OlympiadHideNames`,
/// which is off on this dist.
#[derive(Debug, Clone)]
pub struct Participant {
    pub object_id: i32,
    pub name: String,
    /// 1 blue, 2 red (`OlympiadMode` ordinal).
    pub side: i32,
    pub base_class: i32,
    pub clan_name: String,
    pub clan_id: i32,
    pub level: i32,
    pub disconnected: bool,
    pub defaulted: bool,
}

/// Java `OlympiadGameNormal` (a non-classed 1v1): the two participants and the
/// damage each has dealt.
///
/// Java's `_aborted` is never set, so every `if (_aborted)` branch is dead and
/// the flag is not kept.
#[derive(Debug, Clone)]
pub struct OlympiadGame {
    pub stadium_id: usize,
    pub one: Participant,
    pub two: Participant,
    pub damage_one: i32,
    pub damage_two: i32,
    /// `_startTime`: wall-clock millis the battle began.
    pub start_time_ms: i64,
}

impl OlympiadGame {
    /// `containsParticipant`.
    pub fn contains(&self, object_id: i32) -> bool {
        self.one.object_id == object_id || self.two.object_id == object_id
    }
}

/// One NPC of a stadium's buffer spawns (`OlympiadStadium._buffers`).
#[derive(Debug, Clone, Copy)]
pub struct BufferSpawn {
    pub npc_id: i32,
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub heading: i32,
}

/// Java `OlympiadStadium` with its `OlympiadGameTask`: a permanent instance
/// of the zone's template, its doors and buffers, and the task's state.
#[derive(Debug, Clone)]
pub struct OlympiadStadium {
    /// Index into `ZoneData::olympiad_stadiums`.
    pub zone: usize,
    pub instance_id: i32,
    /// The template's doors (`_instance.getDoors()`).
    pub doors: Vec<i32>,
    pub buffers: Vec<BufferSpawn>,
    /// The live buffer NPCs (`Spawn.getLastSpawn`), while spawned.
    pub buffer_oids: Vec<i32>,
    pub state: GameState,
    /// `_countDown`: seconds before the battle, milliseconds during it.
    pub countdown: i32,
    pub need_announce: bool,
    pub game: Option<OlympiadGame>,
}

impl OlympiadStadium {
    /// `OlympiadGameTask.isRunning`.
    pub fn is_running(&self) -> bool {
        self.state != GameState::Idle
    }

    /// `isGameStarted`: `GAME_STARTED` through `CLEANUP`.
    pub fn is_game_started(&self) -> bool {
        self.state >= GameState::GameStarted && self.state <= GameState::Cleanup
    }

    /// `isBattleStarted`.
    pub fn is_battle_started(&self) -> bool {
        self.state == GameState::BattleInProgress
    }

    /// `isBattleFinished`.
    pub fn is_battle_finished(&self) -> bool {
        self.state == GameState::TeleportToTown
    }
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
/// `OlympiadMaxWeeklyMatches` — matches a noble may enter per week.
/// `OlympiadClassedParticipants` — cap per class-based queue.
pub const CLASSED_PARTICIPANTS: usize = 20;
/// `OlympiadNonClassedParticipants` — cap on the non-class queue.
pub const NONCLASSED_PARTICIPANTS: usize = 20;
/// Registration closes this long before the competition window ends (Java
/// `getMillisToCompEnd() < 1_200_000`, i.e. 20 minutes).
pub const REG_CLOSE_BEFORE_END_MS: i64 = 1_200_000;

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
    /// Wall-clock start and end of the current or next competition window
    /// (Java `_compStart` / `_compEnd`), shown on `//checkolympiad`. Zero
    /// until the first window is scheduled.
    pub comp_start_ms: i64,
    pub comp_end_ms: i64,
    /// Persisted wall-clock milestones (Java `olympiad_data`): the current
    /// month's end, the validation-period end, and the next weekly refresh.
    /// Loaded/saved as-is; the window scheduler (a later slice) consumes them.
    pub olympiad_end: i64,
    pub validation_end: i64,
    pub next_weekly_change: i64,
    /// Every noble who has ever registered, by character object id.
    pub nobles: HashMap<i32, NobleStats>,
    /// Object ids waiting in the class-irrelevant queue.
    pub non_class_registers: HashSet<i32>,
    /// Object ids waiting in each class-group queue, keyed by class group.
    pub class_registers: HashMap<i32, HashSet<i32>>,
    /// Java `OlympiadGameManager._tasks`: the stadiums, created on first use.
    pub stadiums: Vec<OlympiadStadium>,
    /// `OlympiadGameManager._battleStarted`: a game reached `startGame` this
    /// window; `endCompetition` waits for it to clear.
    pub battle_started: bool,
    /// `OlympiadGameManager._delay`: sweeps in a row with too few registered.
    pub delay: i32,
    /// `OlympiadAnnouncer._currentStadium`: where the next sweep starts.
    pub announcer_stadium: usize,
    /// The **previous** cycle's noble snapshot (`olympiad_nobles_eom`), which is
    /// what the Olympiad Manager's class leaderboard shows —
    /// `OlympiadShowMonthlyWinners = True` on this dist, so the board is the last
    /// completed cycle, not the live one. Refreshed at each round end.
    pub eom_nobles: Vec<crate::db::OlympiadEomRow>,
    /// The heroes crowned for the current cycle — `(char_id, hero_class_id)`
    /// (Java the `heroes` table). Recomputed at each olympiad end.
    pub heroes: Vec<(i32, i32)>,
    /// Which of them have collected the status at the Monument of Heroes
    /// (`heroes.claimed`). A crown alone does **not** make a hero: Java's
    /// `Hero.isHero` — the predicate `EnterWorld` reads to call `setHero` —
    /// requires the claim, so a crowned-but-unclaimed character logs in as an
    /// ordinary noble until they visit the monument.
    pub claimed_heroes: HashSet<i32>,
    /// How many times each character has ever been a hero (Java `heroes.count`),
    /// kept so a re-crown increments the tally.
    pub hero_counts: HashMap<i32, i32>,
    /// A crowned hero's display data (name + clan id) for the `ExHeroList`
    /// window — resolved even for offline heroes (Java `Hero._heroes` `StatSet`s).
    pub hero_info: HashMap<i32, HeroInfo>,
    /// Each hero's diary entries by char id (Java `Hero.HERO_DIARY`), oldest
    /// first — the notable-deeds log shown in the hero-diary window.
    pub hero_diary: HashMap<i32, Vec<DiaryEntry>>,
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
    /// `OlympiadManager.getClassGroup`). The later-chronicle `SIXTH_*` /
    /// `ERTHEIA_*` category branches are unreachable in Interlude, so this is
    /// always the base class id.
    pub fn class_group(base_class_id: i32) -> i32 {
        base_class_id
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
    /// the number of populated class groups (Java sums a Set size and a Map size;
    /// this build only uses the non-class list, so it is that count).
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

    /// Java `OlympiadManager.isInCompetition`: inside the competition window,
    /// a game attached to some stadium names the player. The game stays
    /// attached from its creation to the end of `CLEANUP`.
    pub fn is_in_competition(&self, object_id: i32) -> bool {
        self.in_comp_period
            && self
                .stadiums
                .iter()
                .any(|s| s.game.as_ref().is_some_and(|g| g.contains(object_id)))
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

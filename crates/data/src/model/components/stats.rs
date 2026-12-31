use crate::model::movement::Position;
use crate::model::stats::{BaseStatValues, MoveType, Stat};
use bevy_ecs::component::Component;
use commons::number::ToNumber;
use rustc_hash::FxHashMap;

#[derive(Component, Debug, Clone, Copy)]
pub struct Vitals {
    pub max_hp: i32,
    pub cur_hp: f64,
    pub max_mp: i32,
    pub cur_mp: f64,
    pub dead: bool,
}

impl Vitals {
    #[must_use]
    pub fn hp_full(max_hp: i32, max_mana: i32) -> Self {
        Self {
            max_hp,
            cur_hp: f64::from(max_hp),
            max_mp: max_mana,
            cur_mp: f64::from(max_mana),
            dead: false,
        }
    }
}

/// The last `MAX_MP` / `CUR_MP` broadcast, so an unchanged value is left out.
/// Absent = the spawn values (full MP).
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct MpStatusSent {
    pub max_mp: i32,
    pub cur_mp: i32,
}

#[derive(Component, Debug, Clone, Copy)]
pub struct NpcRegenTask {
    pub next_tick: u64,
}

/// A party window hears of the bar only once it leaves its last pixel bracket.
#[derive(Debug, Clone, Copy)]
pub struct BarCheck {
    pub inc: f64,
    pub dec: f64,
    pub interval: f64,
}

impl BarCheck {
    #[must_use]
    pub fn new(max: f64) -> Self {
        let interval = max / BAR_PX;
        Self {
            inc: max,
            dec: max - interval,
            interval,
        }
    }

    /// True, moving the bracket, when `cur` left it; always true at 1 or below,
    /// or when the maximum is under 352.
    #[expect(
        clippy::float_cmp,
        reason = "`cur` is a copy of `max` at a full bar, and Java compares them so"
    )]
    pub fn need(&mut self, cur: f64, max: f64) -> bool {
        if cur <= 1.0 || max < BAR_PX {
            return true;
        }
        if cur > self.dec && cur < self.inc {
            return false;
        }
        if cur == max {
            self.inc = cur + 1.0;
            self.dec = cur - self.interval;
        } else {
            let multi = (cur / self.interval).trunc();
            self.dec = self.interval * multi;
            self.inc = self.dec + self.interval;
        }
        true
    }
}

const BAR_PX: f64 = 352.0;

/// Seeded as for a level 1 character of the class with no gear, not from the
/// current values.
#[derive(Component, Debug, Clone, Copy)]
pub struct BarUpdateChecks {
    pub cp: BarCheck,
    pub hp: BarCheck,
    pub mp: BarCheck,
}

#[derive(Component, Debug, Clone, Copy)]
pub struct PlayerVitals {
    pub max_cp: i32,
    pub cur_cp: f64,
}

/// `//gmspeed` on a non-player: its modifiers are rebuilt on every recompute,
/// so the multiplier is kept here and turned back into fixed values.
#[derive(Component, Debug, Clone, Copy)]
pub struct GmSpeedFixed(pub f64);

#[derive(Component, Debug, Clone, Copy)]
pub struct Speeds {
    pub swamp_multiplier: f64,
    pub run_spd: f64,
    pub walk_spd: f64,
    pub swim_run_spd: f64,
    pub swim_walk_spd: f64,
    pub move_multiplier: f64,
    /// Unbuffed template value, used only as the divisor in
    /// [`Speeds::client_move_multiplier`].
    pub base_run_spd: f64,
    pub base_walk_spd: f64,
    pub base_swim_run_spd: f64,
    pub base_swim_walk_spd: f64,
    pub running: bool,
    pub swimming: bool,
}

impl Speeds {
    #[must_use]
    pub fn move_speed(&self) -> f64 {
        let (run, walk) = if self.swimming {
            (self.swim_run_spd, self.swim_walk_spd)
        } else {
            (self.run_spd, self.walk_spd)
        };
        (if self.running { run } else { walk }) * self.move_multiplier
    }

    /// Current speed over the template base of the current movement mode: the
    /// client's leg animation rate, so derive it, never set it apart. 1.0 when
    /// the base is 0.
    #[must_use]
    pub fn client_move_multiplier(&self) -> f64 {
        let base = match (self.swimming, self.running) {
            (true, true) => self.base_swim_run_spd,
            (true, false) => self.base_swim_walk_spd,
            (false, true) => self.base_run_spd,
            (false, false) => self.base_walk_spd,
        };
        if base <= 0.0 {
            return 1.0;
        }
        self.move_speed() * (1.0 / base)
    }

    /// In wire order, divided by [`Speeds::client_move_multiplier`] as the
    /// client multiplies it back. The first two are the swim speeds while in
    /// water; the last two always are.
    #[must_use]
    pub fn client_speed_fields(&self) -> [i16; 4] {
        let mult = self.client_move_multiplier();
        let div = |v: f64| {
            if mult > 0.0 {
                (v / mult).round().to_i16()
            } else {
                v.to_i16()
            }
        };
        let (run, walk) = if self.swimming {
            (self.swim_run_spd, self.swim_walk_spd)
        } else {
            (self.run_spd, self.walk_spd)
        };
        [
            div(run),
            div(walk),
            div(self.swim_run_spd),
            div(self.swim_walk_spd),
        ]
    }

    #[must_use]
    pub fn client_fly_speeds(&self, flying: bool) -> [i16; 2] {
        if !flying {
            return [0, 0];
        }
        let [run, walk, ..] = self.client_speed_fields();
        [run, walk]
    }
}

#[derive(Component, Debug, Clone, Copy, Default)]
pub struct CombatStats {
    pub p_atk: f64,
    pub m_atk: f64,
    pub p_def: f64,
    pub m_def: f64,
    pub p_atk_spd: i32,
    pub m_atk_spd: i32,
    pub crit_hit: f64,
    pub m_crit_hit: f64,
    pub p_skill_crit_rate: f64,
    pub evasion: i32,
    pub accuracy: i32,
    pub magic_evasion: i32,
    pub magic_accuracy: i32,
    pub atk_range: i32,
    pub random_dmg: i32,
    /// The shots bonus minus one, so that `Default` means no bonus rather than
    /// shots that deal nothing.
    pub shots_bonus_add: f64,
}

impl CombatStats {
    /// The client's attack animation rate; it must follow `p_atk_spd`.
    #[must_use]
    pub fn client_atk_speed_multiplier(&self) -> f64 {
        f64::from(self.p_atk_spd) / 333.0
    }

    #[must_use]
    pub fn shots_bonus(&self) -> f64 {
        1.0 + self.shots_bonus_add
    }
}

/// Derefs to the finalized values. `composed` (template, hennas, armor sets) is
/// what the `StatUp` modifiers are folded onto.
#[derive(Component, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BaseStats {
    values: BaseStatValues<i32>,
    composed: [i32; 8],
}

impl std::ops::Deref for BaseStats {
    type Target = BaseStatValues<i32>;

    fn deref(&self) -> &Self::Target {
        &self.values
    }
}

impl std::ops::DerefMut for BaseStats {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.values
    }
}

impl BaseStats {
    #[must_use]
    pub fn from_template(t: &crate::player_template::PlayerTemplate) -> Self {
        Self::composed([
            t.base_str, t.base_dex, t.base_con, t.base_int, t.base_wit, t.base_men, t.base_luc,
            t.base_cha,
        ])
    }

    #[must_use]
    pub fn composed(v: [i32; 8]) -> Self {
        Self {
            values: BaseStatValues {
                str_: v[0],
                dex: v[1],
                con: v[2],
                int_: v[3],
                wit: v[4],
                men: v[5],
                luc: v[6],
                cha: v[7],
            },
            composed: v,
        }
    }

    /// With no `STAT_*` modifier the composed values stand unclamped, so zeroed
    /// test bases stay zero.
    pub fn refinalize(&mut self, mods: &StatModifiers) {
        const STATS: [Stat; 8] = [
            Stat::StatStr,
            Stat::StatDex,
            Stat::StatCon,
            Stat::StatInt,
            Stat::StatWit,
            Stat::StatMen,
            Stat::StatLuc,
            Stat::StatCha,
        ];
        let modified = STATS.iter().any(|s| {
            mods.add.contains_key(s) || mods.mul.contains_key(s) || mods.fixed.contains_key(s)
        });
        let mut v = self.composed;
        if modified {
            for (value, stat) in v.iter_mut().zip(STATS) {
                let finalized =
                    crate::model::stat_finalize::finalize(mods, stat, f64::from(*value));
                *value = finalized.clamp(1.0, 200.0).to_i32();
            }
        }
        let composed = self.composed;
        *self = Self::composed(v);
        self.composed = composed;
    }
}

#[derive(Component, Debug, Clone, Default)]
pub struct StatModifiers {
    pub add: FxHashMap<Stat, f64>,
    pub mul: FxHashMap<Stat, f64>,
    /// Returned verbatim, ignoring base and buffs. Survives recomputes; only
    /// `//unsetparam` clears it.
    pub fixed: FxHashMap<Stat, f64>,
    /// Percent chance to dodge a skill, by `magicType` (0 = physical). Every
    /// source appends to its list and only the last one counts, not the sum.
    pub skill_evasion: FxHashMap<i32, Vec<f64>>,
    /// Additive, identity 0.0. Not folded into `add`: it is read against the
    /// live move type, with no recompute.
    pub by_move_type: FxHashMap<(Stat, MoveType), f64>,
    /// Multiplicative, identity 1.0.
    pub by_position: FxHashMap<(Stat, Position), f64>,
    /// Set by `rebuild_modifiers` before the effects merge, since
    /// `AttackAttributeAdd` reads the element values.
    pub item_elements: crate::model::attributes::ItemElementBase,
    /// HP percent as of this recalculation, which a buff's `<hpPercent>` is
    /// tested against.
    pub hp_percent: i32,
}

impl StatModifiers {
    #[must_use]
    pub fn add_of(&self, stat: Stat) -> f64 {
        self.add.get(&stat).copied().unwrap_or(0.0)
    }

    #[must_use]
    pub fn mul_of(&self, stat: Stat) -> f64 {
        self.mul.get(&stat).copied().unwrap_or(1.0)
    }
}

impl StatModifiers {
    #[must_use]
    pub fn move_type_value(&self, stat: Stat, move_type: MoveType) -> f64 {
        *self.by_move_type.get(&(stat, move_type)).unwrap_or(&0.0)
    }

    #[must_use]
    pub fn position_value(&self, stat: Stat, position: Position) -> f64 {
        *self.by_position.get(&(stat, position)).unwrap_or(&1.0)
    }
}

/// Per property `(level, tick the 15 s window ends)`; expiry is checked on
/// read.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct BasicPropertyResists {
    physical: (i32, u64),
    magic: (i32, u64),
}

impl BasicPropertyResists {
    #[must_use]
    pub fn get(&self, property: crate::model::skill::BasicProperty) -> (i32, u64) {
        match property {
            crate::model::skill::BasicProperty::Physical => self.physical,
            crate::model::skill::BasicProperty::Magic => self.magic,
            crate::model::skill::BasicProperty::None => (0, 0),
        }
    }

    pub fn set(&mut self, property: crate::model::skill::BasicProperty, level: i32, end: u64) {
        match property {
            crate::model::skill::BasicProperty::Physical => self.physical = (level, end),
            crate::model::skill::BasicProperty::Magic => self.magic = (level, end),
            crate::model::skill::BasicProperty::None => {}
        }
    }
}

/// Merged and unmerged on effect start and exit, not by the stat recalculation.
#[derive(Component, Debug, Clone, Default)]
pub struct DefenceTraits {
    pub resist: FxHashMap<crate::model::skill::traits::TraitType, f64>,
    pub invulnerable: rustc_hash::FxHashSet<crate::model::skill::traits::TraitType>,
}

/// The identity is 1.0, not 0, as formulas use `attack - defence`. A trait's
/// presence in the map matters apart from its value.
#[derive(Component, Debug, Clone, Default)]
pub struct AttackTraits {
    pub values: FxHashMap<crate::model::skill::traits::TraitType, f64>,
}

impl AttackTraits {
    #[must_use]
    pub fn of(&self, trait_type: crate::model::skill::traits::TraitType) -> f64 {
        self.values.get(&trait_type).copied().unwrap_or(1.0)
    }
}

/// Keyed by the effect's `magicType` (0 physical, 1 magic, 3 dance), matched
/// against the cast skill's. Multiplied in on start and divided out on exit.
#[derive(Component, Debug, Clone, Default)]
pub struct SkillRateStats {
    pub mp_consume: FxHashMap<i32, f64>,
    pub reuse: FxHashMap<i32, f64>,
    /// Passives stay out of the buff tables: those are divided out on exit, and
    /// a passive has no matching exit.
    pub passive_mp_consume: FxHashMap<i32, f64>,
    pub passive_reuse: FxHashMap<i32, f64>,
}

#[derive(Component, Debug, Clone, Copy, Default)]
pub struct WeightPenalty {
    pub level: i32,
    /// Not the same as `level > 0`: the penalty starts at half of the maximum
    /// load.
    pub overloaded: bool,
}

#[derive(Component, Debug, Clone, Copy, Default)]
pub struct ExpertisePenalty {
    pub weapon: i32,
    pub armor: i32,
}

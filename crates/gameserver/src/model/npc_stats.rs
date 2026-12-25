//! NPC-side stat composition — the config multipliers (`NpcStatMods`) and the
//! finalized combat stats an NPC template plus its buffs produce.

use crate::data::GameData;
use crate::data::npc_data::NpcTemplate;

use super::components::skills::Buffs;
use super::components::stats::{CombatStats, Speeds, StatModifiers, Vitals};
use super::stat_finalize::{apply_modifier, finalize, finalize_def, finalize_speed, validate};
use super::stats::Stat;

/// The permanent stat modifiers an NPC's *passive* template skills contribute.
/// Java's `Creature` constructor copies every `template.getSkills()` onto the
/// mob (`for (Skill s : template.getSkills().values()) addSkill(s)`); the
/// passive ones (operateType `P`) pump stats through the same add/mul maps as
/// buffs — this is where a retail mob's real HP/atk/def come from (skills 4408
/// HP Increase, 4410 P.Atk, 4412 P.Def, …), on top of the raw `<vitals>`/
/// `<attack>` base. The NPC counterpart of the player's `conditioned_passive_buffs`.
///
/// Weapon-conditioned effects (4415 "One-handed Sword" mastery, …) evaluate
/// against the template's `<attack type>` — Java's `ConditionUsingItemType`
/// reads `getAttackType()` for a non-player, and an NPC's active weapon is
/// always null, so its `<equipment>` right hand is never asked. Armor-conditioned ones stay skipped: an NPC
/// wears no armor pieces, and Java's `<using kind="Heavy">` evaluates false
/// there too.
fn npc_passive_mods(data: &GameData, t: &crate::data::npc_data::NpcTemplate) -> StatModifiers {
    use crate::model::skill::effects::SkillEffect;
    use crate::model::skill::target::OperateType;
    let mut mods = StatModifiers::default();
    for &(skill_id, level) in &t.skill_list {
        let Some(skill) = data.skill_data.get(skill_id, level) else {
            continue;
        };
        if skill.operate_type != OperateType::Passive {
            continue;
        }
        for effect in &skill.effects {
            if let SkillEffect::StatModifier(m) = effect
                && m.armor_condition == 0
                // `ConditionUsingItemType` for a non-player:
                // `_mask & effector.getAttackType().mask()` — the
                // template's base type, never the weapon it holds.
                && (m.weapon_condition == 0
                    || m.weapon_condition & t.attack_type().mask_bit() != 0)
            {
                apply_modifier(&mut mods, m);
            }
        }
    }
    mods
}

/// An NPC's whole modifier set: its passive template skills, then every
/// active buff on top through the same maps — what `CreatureStat` holds after
/// `recalculateStats` pumps passives and effects.
pub(crate) fn npc_modifiers(
    data: &GameData,
    t: &crate::data::npc_data::NpcTemplate,
    buffs: &Buffs,
) -> StatModifiers {
    let mut mods = npc_passive_mods(data, t);
    // A buff parked hidden (an herb's, or one behind an irreplaceable buff)
    // adds nothing while it waits.
    for buff in buffs.0.iter().filter(|b| b.in_use) {
        for effect in &buff.effects {
            apply_modifier(&mut mods, effect);
        }
    }
    mods
}

/// The champion multipliers that reach the NPC stat pipeline, resolved from
/// `Custom/ChampionMonsters.ini` for one NPC. Neutral (all ×1) for an ordinary
/// mob and whenever `ChampionEnable` is off, so a caller that has no champion
/// state to offer can pass `Default` and change nothing.
///
/// This exists so the finalizers stay pure functions of (template, buffs,
/// mods) — the config itself lives on `World`, which the stat layer has no
/// access to.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct NpcStatMods {
    /// `ChampionAtk` — P.Atk and M.Atk.
    pub atk: f64,
    /// `ChampionSpdAtk` — P.Atk speed and M.Atk speed.
    pub spd_atk: f64,
    /// `RaidPAttackMultiplier` / `RaidMAttackMultiplier` — the raid-only pass
    /// in `P|MAttackFinalizer`, applied *after* the champion one.
    pub raid_p_atk: f64,
    pub raid_m_atk: f64,
    /// `RaidPDefenceMultiplier` / `RaidMDefenceMultiplier` — same, in
    /// `P|MDefenseFinalizer`. All four are 1.0 on this dist.
    pub raid_p_def: f64,
    pub raid_m_def: f64,
    /// `creature.isPlayable()` — a servitor or pet. Only a playable is held
    /// to the `Max*` caps (P/M Atk, both attack speeds, crit, skill crit,
    /// evasion); for every other NPC Java's bound is `Double.MAX_VALUE`.
    pub playable: bool,
    /// The `(pDef, mDef)` the defence finalizers floor at (× 0.2):
    /// `getTemplate().getBaseValue(stat, 0)`, the NPC template's own value.
    /// `None` takes the passed template's. A pet passes its NPC template's,
    /// because its stats run over a template rewritten with the pet row
    /// (Java's base is the row, the floor the NPC template; round 23).
    pub def_floor_base: Option<(f64, f64)>,
    /// `//gmspeed`'s multiplier ([`crate::model::components::stats::GmSpeedFixed`]):
    /// the speed stats fixed at template base × it.
    pub gm_speed: Option<f64>,
    /// `SpeedFinalizer.getBaseSpeed`'s `baseValue *= zone.getMoveBonus()` for
    /// a playable inside a `SwampZone` (the summon's cached
    /// [`Speeds::swamp_multiplier`]); 1.0 elsewhere and for every other NPC.
    pub swamp: f64,
    /// `Creature.getLevelMod()` of a transformed NPC (`Transform.getLevelMod`,
    /// the form's level row); `None` keeps `(level + 89) / 100`.
    pub level_mod: Option<f64>,
}

impl Default for NpcStatMods {
    fn default() -> Self {
        Self {
            atk: 1.0,
            spd_atk: 1.0,
            raid_p_atk: 1.0,
            raid_m_atk: 1.0,
            raid_p_def: 1.0,
            raid_m_def: 1.0,
            playable: false,
            def_floor_base: None,
            gm_speed: None,
            swamp: 1.0,
            level_mod: None,
        }
    }
}

impl NpcStatMods {
    /// The two guards the finalizers repeat: champion multipliers need
    /// `Config.CHAMPION_ENABLE && creature.isChampion()`, raid multipliers need
    /// `creature.isRaid()`. They are independent — a champion raid minion takes
    /// both.
    ///
    /// `is_raid` is the caller's, not the template's, because Java's `_isRaid`
    /// is an *instance* flag: `Monster.onSpawn` calls
    /// `setIsRaidMinion(_master.isRaid())`, which sets the very same field, so
    /// a raid boss's escort scales like the boss. Only the spawn site knows
    /// whether it is building a minion.
    pub(crate) fn of(cfg: &crate::config::CombatConfig, champion: bool, is_raid: bool) -> Self {
        let mut m = Self::default();
        if cfg.champion.enable && champion {
            m.atk = cfg.champion.atk;
            m.spd_atk = cfg.champion.spd_atk;
        }
        if is_raid {
            m.raid_p_atk = cfg.npc.raid_p_atk_multiplier;
            m.raid_m_atk = cfg.npc.raid_m_atk_multiplier;
            m.raid_p_def = cfg.npc.raid_p_def_multiplier;
            m.raid_m_def = cfg.npc.raid_m_def_multiplier;
        }
        m
    }
}

/// `NpcStat`'s finalizer outputs for a template — the finalizer *bases* that
/// [`npc_finalized_stats`] then folds passive template skills and
/// buffs into (via `Stat.defaultValue`'s mul/add). Ports each Java finalizer:
/// - `p_atk`: `PAttackFinalizer` — base × STR bonus × level mod (linear).
/// - `m_atk`: `MAttackFinalizer` — base × (INT bonus × level mod)^2.2072 (a
///   power, *not* linear — a mob's m.atk is well above its raw `<attack
///   magical>` base).
/// - `p_def`/`m_def`: `P/MDefenseFinalizer` — base × level mod (m_def also
///   × MEN bonus).
/// - `p_atk_spd`/`m_atk_spd`: `P/MAttackSpeedFinalizer` — base × DEX/WIT bonus.
/// - `crit_hit`: `PCriticalRateFinalizer` — base × DEX bonus × 10;
///   `m_crit_hit`: `MCritRateFinalizer` — the template's 5 × WIT bonus × 10.
/// - accuracy/evasion and their magic twins: see [`npc_base_accuracy`] and
///   its siblings.
///
/// The integer fields are Java's `(int) getValue(…)` getters of the unbuffed
/// value — truncated, never rounded.
pub fn npc_combat_stats(
    t: &NpcTemplate,
    sb: &crate::data::stat_bonus::StatBonus,
) -> crate::model::components::stats::CombatStats {
    use crate::model::stats::BaseStat;
    let level_mod = (t.level as f64 + 89.0) / 100.0;
    // `calcBonus` answers 1 for a stat below 1, which is what Java's
    // `getX() > 0 ? bonus : 1` guards also give.
    crate::model::components::stats::CombatStats {
        p_atk: t.base_p_atk * sb.bonus(BaseStat::Str, t.base_str) * level_mod,
        // `MAttackFinalizer`: `base × (INT bonus × levelMod)^2.2072` — a power,
        // not the linear `× INT × levelMod` p.atk uses. (This is why a mob's
        // m.atk is far above its raw `<attack magical>` base.)
        m_atk: t.base_m_atk * (sb.bonus(BaseStat::Int, t.base_int) * level_mod).powf(2.2072),
        p_def: t.base_p_def * level_mod,
        m_def: t.base_m_def * sb.bonus(BaseStat::Men, t.base_men) * level_mod,
        p_atk_spd: (t.base_p_atk_spd * sb.bonus(BaseStat::Dex, t.base_dex)) as i32,
        m_atk_spd: (t.base_m_atk_spd as f64 * sb.bonus(BaseStat::Wit, t.base_wit)) as i32,
        crit_hit: t.base_crit_rate * sb.bonus(BaseStat::Dex, t.base_dex) * 10.0,
        m_crit_hit: npc_base_m_crit_rate(t, sb),
        // `PSkillCritRateFinalizer`: `CreatureTemplate` defaults
        // `basePSkillCritRate` to 5 and `NpcData` never sets it, so every NPC
        // starts at 5 × STR bonus (`getSTR() > 0 ? bonus : 1`).
        p_skill_crit_rate: 5.0 * sb.bonus(BaseStat::Str, t.base_str),
        evasion: npc_base_evasion(t) as i32,
        accuracy: npc_base_accuracy(t) as i32,
        magic_evasion: npc_base_magic_evasion(t) as i32,
        magic_accuracy: npc_base_magic_accuracy(t) as i32,
        // `ShotsBonusFinalizer` bails on a null `getActingPlayer()`, which is
        // every plain NPC — a flat 1, i.e. no increment.
        shots_bonus_add: 0.0,
        atk_range: t.base_atk_range,
        random_dmg: t.base_rnd_dam,
    }
}

/// `PAccuracyFinalizer` for an NPC: `sqrt(DEX)·5 + level`, plus the full
/// high-level ladder (the same for players and NPCs). The NPC XML `accuracy`
/// attribute is unimplemented in Java too.
pub(crate) fn npc_base_accuracy(t: &NpcTemplate) -> f64 {
    let level = t.level;
    let mut accuracy = (t.base_dex as f64).sqrt() * 5.0 + f64::from(level);
    if level > 69 {
        accuracy += f64::from(level - 69);
    }
    if level > 77 {
        accuracy += 1.0;
    }
    if level > 80 {
        accuracy += 2.0;
    }
    if level > 87 {
        accuracy += 2.0;
    }
    if level > 92 {
        accuracy += 1.0;
    }
    if level > 97 {
        accuracy += 1.0;
    }
    accuracy
}

/// `PEvasionRateFinalizer`'s NPC (`else`) branch: `sqrt(DEX)·5 + level` with a
/// *single* `>69` tier of `(level-69)+2` — not the accuracy ladder.
pub(crate) fn npc_base_evasion(t: &NpcTemplate) -> f64 {
    let mut evasion = (t.base_dex as f64).sqrt() * 5.0 + f64::from(t.level);
    if t.level > 69 {
        evasion += f64::from(t.level - 69) + 2.0;
    }
    evasion
}

/// `MAccuracyFinalizer`: `sqrt(WIT)·3 + level·2`, no level ladder for anyone.
pub(crate) fn npc_base_magic_accuracy(t: &NpcTemplate) -> f64 {
    (t.base_wit as f64).sqrt() * 3.0 + f64::from(t.level) * 2.0
}

/// `MEvasionRateFinalizer`'s NPC (`else`) branch: `sqrt(WIT)·3 + level·2`, and
/// the same single `>69` tier of `(level-69)+2` as physical evasion.
pub(crate) fn npc_base_magic_evasion(t: &NpcTemplate) -> f64 {
    let mut evasion = npc_base_magic_accuracy(t);
    if t.level > 69 {
        evasion += f64::from(t.level - 69) + 2.0;
    }
    evasion
}

/// `MCritRateFinalizer` before the modifiers: `calcWeaponPlusBaseValue` is the
/// template's `baseMCritRate`, which `CreatureTemplate` defaults to 5 and
/// `NpcData` never sets, × WIT bonus × 10 (per mille).
pub(crate) fn npc_base_m_crit_rate(
    t: &NpcTemplate,
    sb: &crate::data::stat_bonus::StatBonus,
) -> f64 {
    5.0 * sb.bonus(crate::model::stats::BaseStat::Wit, t.base_wit) * 10.0
}

/// Finalize an NPC's `CombatStats`, `Speeds`, and max HP/MP from its template
/// base → passive template skills → active buffs, through the same add/mul maps
/// and `finalize*` the player uses. Max HP/MP fold in the CON/MEN bonus exactly
/// like Java's `Max{Hp,Mp}Finalizer` (`base × statBonus`, then the passive/buff
/// `mul`/`add`) — NPCs are uncapped there (the HP_LIMIT branch is player-only).
/// Shared by spawn ([`crate::model::npc::spawn`]) and buff recompute.
pub(crate) fn npc_finalized_stats(
    data: &GameData,
    t: &crate::data::npc_data::NpcTemplate,
    buffs: &Buffs,
    mods_in: NpcStatMods,
) -> (CombatStats, Speeds, f64, f64) {
    use super::stats::BaseStat;
    let sb = &data.stat_bonus;
    let caps = &data.combat_caps;
    let mut base = npc_combat_stats(t, sb);
    // `PAttackFinalizer`/`MAttackFinalizer`/`P|MAttackSpeedFinalizer`:
    // `baseValue *= CHAMPION_ATK | CHAMPION_SPD_ATK` **before** the STR/DEX
    // bonus and before the buff mul/add. Multiplication commutes with the
    // bonus `npc_combat_stats` has already folded in, so scaling the base here
    // lands on the same number Java's chain does, and the caps below still
    // clamp last exactly like `validateValue`.
    // A transformed NPC's level mod replaces `(level + 89) / 100` in the
    // P.Atk, P.Def and M.Def products and inside M.Atk's power.
    if let Some(level_mod) = mods_in.level_mod {
        let ratio = level_mod / ((t.level as f64 + 89.0) / 100.0);
        base.p_atk *= ratio;
        base.p_def *= ratio;
        base.m_def *= ratio;
        base.m_atk *= ratio.powf(2.2072);
    }
    base.p_atk *= mods_in.atk * mods_in.raid_p_atk;
    base.m_atk *= mods_in.atk * mods_in.raid_m_atk;
    // The attack speeds are taken from the template again rather than from
    // `base`, whose integer fields are already Java's truncating getter: the
    // finalizer carries the fraction through the modifiers and truncates once.
    let p_atk_spd = t.base_p_atk_spd * sb.bonus(BaseStat::Dex, t.base_dex) * mods_in.spd_atk;
    let m_atk_spd = t.base_m_atk_spd as f64 * sb.bonus(BaseStat::Wit, t.base_wit) * mods_in.spd_atk;
    // `P|MDefenseFinalizer`'s raid pass. There is no champion equivalent —
    // a champion hits harder but is no tougher.
    base.p_def *= mods_in.raid_p_def;
    base.m_def *= mods_in.raid_m_def;
    let mut mods = npc_modifiers(data, t, buffs);
    if let Some(mult) = mods_in.gm_speed {
        mods.fixed.insert(Stat::RunSpeed, t.base_run_spd * mult);
        mods.fixed.insert(Stat::WalkSpeed, t.base_walk_spd * mult);
    }
    // `creature.isPlayable() ? Max… : Double.MAX_VALUE`.
    let cap = |max: f64| if mods_in.playable { max } else { f64::MAX };
    let (floor_p_def, floor_m_def) = mods_in
        .def_floor_base
        .unwrap_or((t.base_p_def, t.base_m_def));
    // `validateValue` behind the fixed-value short-circuit.
    let fin = |stat: Stat, base: f64, min: f64, max: f64| {
        validate(&mods, stat, finalize(&mods, stat, base), min, max)
    };
    let fin_speed = |stat: Stat, base: f64, max: f64| {
        validate(&mods, stat, finalize_speed(&mods, stat, base), 1.0, max)
    };
    let combat = CombatStats {
        p_atk: fin(Stat::PhysicalAttack, base.p_atk, 0.0, cap(caps.max_p_atk)),
        m_atk: fin(Stat::MagicalAttack, base.m_atk, 0.0, cap(caps.max_m_atk)),
        // `P|MDefenseFinalizer.defaultValue`'s floor is
        // `getTemplate().getBaseValue(stat, 0) × 0.2` — the raw template
        // value, before the level mod and the raid multiplier.
        p_def: finalize_def(&mods, Stat::PhysicalDefence, base.p_def, floor_p_def * 0.2),
        m_def: finalize_def(&mods, Stat::MagicalDefence, base.m_def, floor_m_def * 0.2),
        p_atk_spd: fin_speed(
            Stat::PhysicalAttackSpeed,
            p_atk_spd,
            cap(caps.max_p_atk_speed),
        ) as i32,
        m_atk_spd: fin_speed(Stat::MagicAttackSpeed, m_atk_spd, cap(caps.max_m_atk_speed)) as i32,
        crit_hit: fin(
            Stat::CriticalRate,
            base.crit_hit,
            0.0,
            cap(caps.max_p_crit_rate),
        ),
        // A playable's cap is `MaxMCritRate + getValue(ADD_MAX_MAGIC_CRITICAL_RATE, 0)`.
        m_crit_hit: fin(
            Stat::MagicCriticalRate,
            base.m_crit_hit,
            0.0,
            cap(caps.max_m_crit_rate) + finalize(&mods, Stat::AddMaxMagicCriticalRate, 0.0),
        ),
        p_skill_crit_rate: fin(
            Stat::CriticalRateSkill,
            base.p_skill_crit_rate,
            0.0,
            cap(caps.max_p_skill_crit_rate),
        ),
        accuracy: finalize(&mods, Stat::AccuracyCombat, npc_base_accuracy(t)) as i32,
        // No floor: Java's lower bound is `NEGATIVE_INFINITY`.
        evasion: fin(
            Stat::EvasionRate,
            npc_base_evasion(t),
            f64::NEG_INFINITY,
            cap(caps.max_evasion),
        ) as i32,
        magic_evasion: fin(
            Stat::MagicEvasionRate,
            npc_base_magic_evasion(t),
            f64::NEG_INFINITY,
            cap(caps.max_evasion),
        ) as i32,
        magic_accuracy: finalize(&mods, Stat::AccuracyMagic, npc_base_magic_accuracy(t)) as i32,
        // `PRangeFinalizer`: `Stat.defaultValue` over the template range.
        atk_range: finalize(&mods, Stat::PhysicalAttackRange, f64::from(base.atk_range)) as i32,
        random_dmg: base.random_dmg,
        // Buffs cannot move it: no skill on this dist declares a `shotBonus`
        // modifier, so an NPC's stays at the template's flat 1.
        shots_bonus_add: base.shots_bonus_add,
    };
    // `SpeedFinalizer.validateValue`: a summon is held to `[1,
    // MaxRunSpeedSummon]` (350 — "in retail maximum run speed is 350 for
    // summons and 300 for players"); any other NPC is unbounded above.
    // `SummonStat.getRunSpeed`/`getWalkSpeed` then add `RunSpeedBoost` and
    // cap at `MaxRunSpeedSummon` again.
    let speed = |stat: Stat, base: f64| {
        // The swamp bonus scales the base, ahead of the buff mul/add
        // (`getBaseSpeed`); `swamp` is 1.0 for anything but a playable.
        let v = finalize(&mods, stat, base * mods_in.swamp);
        if mods_in.playable {
            // `SummonStat`'s boost-and-cap runs on `getValue`'s result, fixed
            // or not; only the finalizer's own clamp is skipped.
            (validate(&mods, stat, v, 1.0, caps.max_run_speed_summon) + caps.run_spd_boost)
                .min(caps.max_run_speed_summon)
        } else {
            v
        }
    };
    let speeds = Speeds {
        // No `RUN_SPD_BOOST` for NPCs (that's a player-only base add).
        run_spd: speed(Stat::RunSpeed, t.base_run_spd),
        walk_spd: speed(Stat::WalkSpeed, t.base_walk_spd),
        swim_run_spd: 0.0,
        swim_walk_spd: 0.0,
        move_multiplier: 1.0,
        base_run_spd: t.base_run_spd,
        base_walk_spd: t.base_walk_spd,
        // NPC templates on this dist declare no `<speed><…swim=…>`, so the
        // swim bases are 0 — `client_move_multiplier` falls back to 1.0 for
        // them, and nothing flips `swimming` on an NPC anyway (zone
        // revalidation is player-only in the port).
        base_swim_run_spd: 0.0,
        base_swim_walk_spd: 0.0,
        running: false,
        swimming: false,
        swamp_multiplier: mods_in.swamp,
    };
    // `Max{Hp,Mp}Finalizer`: `mul × (baseMax × {CON,MEN} bonus) + add`; the
    // bonus is skipped when the stat is 0 (`getX() > 0 ? bonus : 1`).
    let con_bonus = if t.base_con > 0 {
        sb.con_bonus(t.base_con)
    } else {
        1.0
    };
    let men_bonus = if t.base_men > 0 {
        sb.men_bonus(t.base_men)
    } else {
        1.0
    };
    let hp_mul = mods.mul.get(&Stat::MaxHp).copied().unwrap_or(1.0);
    let hp_add = mods.add.get(&Stat::MaxHp).copied().unwrap_or(0.0);
    let mp_mul = mods.mul.get(&Stat::MaxMp).copied().unwrap_or(1.0);
    let mp_add = mods.add.get(&Stat::MaxMp).copied().unwrap_or(0.0);
    let max_hp = hp_mul * (t.base_hp_max * con_bonus) + hp_add;
    let max_mp = mp_mul * (t.base_mp_max * men_bonus) + mp_add;
    (combat, speeds, max_hp, max_mp)
}

/// Java `Formulas.calcAtkSpdMultiplier` for an NPC-backed creature — what a
/// summon's `PetSummonInfo` sends as its attack-speed multiplier:
/// `dexBonus × (weaponBase / 333) × mul + add / 333`, over the template's
/// passives plus `buffs`. Java's `getMul`/`getAdd` are the raw sums, so there
/// is no 0.7 floor and no `MaxPAtkSpeed` cap here, unlike the finalized
/// attack speed; `calcBonus` answers 1 for a DEX below 1.
pub(crate) fn npc_atk_spd_multiplier(
    data: &GameData,
    t: &crate::data::npc_data::NpcTemplate,
    buffs: &Buffs,
) -> f64 {
    let mods = npc_modifiers(data, t, buffs);
    let dex_bonus = if t.base_dex > 0 {
        data.stat_bonus
            .bonus(crate::model::stats::BaseStat::Dex, t.base_dex)
    } else {
        1.0
    };
    let mul = mods
        .mul
        .get(&Stat::PhysicalAttackSpeed)
        .copied()
        .unwrap_or(1.0);
    let add = mods
        .add
        .get(&Stat::PhysicalAttackSpeed)
        .copied()
        .unwrap_or(0.0);
    dex_bonus * (t.base_p_atk_spd / 333.0) * mul + add / 333.0
}

/// Rebuild an NPC's `CombatStats`/`Speeds`/max-HP·MP from its template (incl.
/// passive template skills) plus its active buffs — the NPC counterpart of
/// `Player::recalculate_stats` + `apply_buff`/`remove_buff`. Called on every
/// buff apply/expire, so it starts from a clean base each time and can't drift.
/// Current HP/MP are only clamped *down* to a new max (Java never heals on a
/// max increase).
pub(crate) fn recompute_npc_stats_from_buffs(
    data: &GameData,
    t: &crate::data::npc_data::NpcTemplate,
    buffs: &Buffs,
    mods_in: NpcStatMods,
    combat: &mut CombatStats,
    speeds: &mut Speeds,
    vitals: &mut Vitals,
) {
    let (new_combat, new_speeds, max_hp, max_mp) = npc_finalized_stats(data, t, buffs, mods_in);
    *combat = new_combat;
    // Preserve the live running/swimming state (a mid-chase mob is running);
    // only the speed magnitudes recompute.
    speeds.run_spd = new_speeds.run_spd;
    speeds.walk_spd = new_speeds.walk_spd;
    vitals.max_hp = max_hp as i32;
    vitals.max_mp = max_mp as i32;
    vitals.cur_hp = vitals.cur_hp.min(max_hp);
    vitals.cur_mp = vitals.cur_mp.min(max_mp);
}

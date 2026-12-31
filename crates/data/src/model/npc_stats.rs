use crate::GameData;
use crate::npc_data::NpcTemplate;
use commons::number::ToNumber;

use super::components::skills::Buffs;
use super::components::stats::{CombatStats, Speeds, StatModifiers, Vitals};
use super::stat_finalize::{
    add_high_level_steps, apply_modifier, finalize, finalize_def, finalize_speed, validate,
};
use super::stats::Stat;

/// Passive template skills give much of a mob's HP, attack and defence. Weapon
/// conditions test the template's attack type, never the held weapon; armor
/// conditions never hold.
fn npc_passive_mods(data: &GameData, t: &NpcTemplate) -> StatModifiers {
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
                && (m.weapon_condition == 0 || m.weapon_condition & t.attack_type().mask_bit() != 0)
            {
                apply_modifier(&mut mods, m);
            }
        }
    }
    mods
}

#[must_use]
pub fn npc_modifiers(data: &GameData, t: &NpcTemplate, buffs: &Buffs) -> StatModifiers {
    let mut mods = npc_passive_mods(data, t);
    for buff in buffs.0.iter().filter(|b| b.in_use) {
        for effect in &buff.effects {
            apply_modifier(&mut mods, effect);
        }
    }
    mods
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NpcStatMods {
    pub atk: f64,
    pub spd_atk: f64,
    pub raid_p_atk: f64,
    pub raid_m_atk: f64,
    pub raid_p_def: f64,
    pub raid_m_def: f64,
    /// A servitor or pet. Only these are held to the `Max*` caps.
    pub playable: bool,
    /// `(pDef, mDef)` that the defence floor (× 0.2) is taken from; `None` =
    /// the passed template's. A pet passes its NPC template's, not the pet
    /// row's.
    pub def_floor_base: Option<(f64, f64)>,
    pub gm_speed: Option<f64>,
    pub swamp: f64,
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
    /// `is_raid` is the caller's, not the template's: a raid boss's minion
    /// counts as a raid. Champion and raid multipliers can both apply.
    #[must_use]
    pub fn of(cfg: &crate::config::CombatConfig, champion: bool, is_raid: bool) -> Self {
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

/// The unbuffed bases. The integer fields are truncated, never rounded.
#[must_use]
pub fn npc_combat_stats(t: &NpcTemplate, sb: &crate::stat_bonus::StatBonus) -> CombatStats {
    use crate::model::stats::BaseStat;
    let level_mod = (f64::from(t.level) + 89.0) / 100.0;
    CombatStats {
        p_atk: t.base_p_atk * sb.bonus(BaseStat::Str, t.base_str) * level_mod,
        // M.Atk is a power of `INT bonus × level mod`, not linear as P.Atk is.
        m_atk: t.base_m_atk * (sb.bonus(BaseStat::Int, t.base_int) * level_mod).powf(2.2072),
        p_def: t.base_p_def * level_mod,
        m_def: t.base_m_def * sb.bonus(BaseStat::Men, t.base_men) * level_mod,
        p_atk_spd: (t.base_p_atk_spd * sb.bonus(BaseStat::Dex, t.base_dex)).to_i32(),
        m_atk_spd: (f64::from(t.base_m_atk_spd) * sb.bonus(BaseStat::Wit, t.base_wit)).to_i32(),
        crit_hit: t.base_crit_rate * sb.bonus(BaseStat::Dex, t.base_dex) * 10.0,
        m_crit_hit: npc_base_m_crit_rate(t, sb),
        p_skill_crit_rate: 5.0 * sb.bonus(BaseStat::Str, t.base_str),
        evasion: npc_base_evasion(t).to_i32(),
        accuracy: npc_base_accuracy(t).to_i32(),
        magic_evasion: npc_base_magic_evasion(t).to_i32(),
        magic_accuracy: npc_base_magic_accuracy(t).to_i32(),
        shots_bonus_add: 0.0,
        atk_range: t.base_atk_range,
        random_dmg: t.base_rnd_dam,
    }
}

/// The NPC XML `accuracy` attribute is not used, on purpose.
pub(crate) fn npc_base_accuracy(t: &NpcTemplate) -> f64 {
    let base = f64::from(t.base_dex).sqrt() * 5.0 + f64::from(t.level);
    add_high_level_steps(base, t.level)
}

/// Not the accuracy ladder: a single tier above level 69.
pub(crate) fn npc_base_evasion(t: &NpcTemplate) -> f64 {
    let mut evasion = f64::from(t.base_dex).sqrt() * 5.0 + f64::from(t.level);
    if t.level > 69 {
        evasion += f64::from(t.level - 69) + 2.0;
    }
    evasion
}

pub(crate) fn npc_base_magic_accuracy(t: &NpcTemplate) -> f64 {
    f64::from(t.base_wit).sqrt() * 3.0 + f64::from(t.level) * 2.0
}

pub(crate) fn npc_base_magic_evasion(t: &NpcTemplate) -> f64 {
    let mut evasion = npc_base_magic_accuracy(t);
    if t.level > 69 {
        evasion += f64::from(t.level - 69) + 2.0;
    }
    evasion
}

pub(crate) fn npc_base_m_crit_rate(t: &NpcTemplate, sb: &crate::stat_bonus::StatBonus) -> f64 {
    5.0 * sb.bonus(crate::model::stats::BaseStat::Wit, t.base_wit) * 10.0
}

#[must_use]
pub fn npc_finalized_stats(
    data: &GameData,
    t: &NpcTemplate,
    buffs: &Buffs,
    mods_in: NpcStatMods,
) -> (CombatStats, Speeds, f64, f64) {
    use super::stats::BaseStat;
    let sb = &data.stat_bonus;
    let caps = &data.combat_caps;
    let mut base = npc_combat_stats(t, sb);
    if let Some(level_mod) = mods_in.level_mod {
        let ratio = level_mod / ((f64::from(t.level) + 89.0) / 100.0);
        base.p_atk *= ratio;
        base.p_def *= ratio;
        base.m_def *= ratio;
        base.m_atk *= ratio.powf(2.2072);
    }
    base.p_atk *= mods_in.atk * mods_in.raid_p_atk;
    base.m_atk *= mods_in.atk * mods_in.raid_m_atk;
    // Taken from the template again: the integer fields of `base` are already
    // truncated, and truncation must happen only once, at the end.
    let p_atk_spd = t.base_p_atk_spd * sb.bonus(BaseStat::Dex, t.base_dex) * mods_in.spd_atk;
    let m_atk_spd =
        f64::from(t.base_m_atk_spd) * sb.bonus(BaseStat::Wit, t.base_wit) * mods_in.spd_atk;
    base.p_def *= mods_in.raid_p_def;
    base.m_def *= mods_in.raid_m_def;
    let mut mods = npc_modifiers(data, t, buffs);
    if let Some(mult) = mods_in.gm_speed {
        mods.fixed.insert(Stat::RunSpeed, t.base_run_spd * mult);
        mods.fixed.insert(Stat::WalkSpeed, t.base_walk_spd * mult);
    }
    let cap = |max: f64| if mods_in.playable { max } else { f64::MAX };
    let (floor_p_def, floor_magic_def) = mods_in
        .def_floor_base
        .unwrap_or((t.base_p_def, t.base_m_def));
    let fin = |stat: Stat, base: f64, min: f64, max: f64| {
        validate(&mods, stat, finalize(&mods, stat, base), min, max)
    };
    let fin_speed = |stat: Stat, base: f64, max: f64| {
        validate(&mods, stat, finalize_speed(&mods, stat, base), 1.0, max)
    };
    let combat = CombatStats {
        p_atk: fin(Stat::PhysicalAttack, base.p_atk, 0.0, cap(caps.max_p_atk)),
        m_atk: fin(Stat::MagicalAttack, base.m_atk, 0.0, cap(caps.max_m_atk)),
        // The floor is taken from the raw template value, before the level mod
        // and the raid multiplier.
        p_def: finalize_def(&mods, Stat::PhysicalDefence, base.p_def, floor_p_def * 0.2),
        m_def: finalize_def(
            &mods,
            Stat::MagicalDefence,
            base.m_def,
            floor_magic_def * 0.2,
        ),
        p_atk_spd: fin_speed(
            Stat::PhysicalAttackSpeed,
            p_atk_spd,
            cap(caps.max_p_atk_speed),
        )
        .to_i32(),
        m_atk_spd: fin_speed(Stat::MagicAttackSpeed, m_atk_spd, cap(caps.max_m_atk_speed)).to_i32(),
        crit_hit: fin(
            Stat::CriticalRate,
            base.crit_hit,
            0.0,
            cap(caps.max_p_crit_rate),
        ),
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
        accuracy: finalize(&mods, Stat::AccuracyCombat, npc_base_accuracy(t)).to_i32(),
        evasion: fin(
            Stat::EvasionRate,
            npc_base_evasion(t),
            f64::NEG_INFINITY,
            cap(caps.max_evasion),
        )
        .to_i32(),
        magic_evasion: fin(
            Stat::MagicEvasionRate,
            npc_base_magic_evasion(t),
            f64::NEG_INFINITY,
            cap(caps.max_evasion),
        )
        .to_i32(),
        magic_accuracy: finalize(&mods, Stat::AccuracyMagic, npc_base_magic_accuracy(t)).to_i32(),
        atk_range: finalize(&mods, Stat::PhysicalAttackRange, f64::from(base.atk_range)).to_i32(),
        random_dmg: base.random_dmg,
        shots_bonus_add: base.shots_bonus_add,
    };
    // A summon is held to `[1, MaxRunSpeedSummon]`; other NPCs are unbounded
    // above.
    let speed = |stat: Stat, base: f64| {
        let v = finalize(&mods, stat, base * mods_in.swamp);
        if mods_in.playable {
            // The boost and cap apply even to a fixed value.
            (validate(&mods, stat, v, 1.0, caps.max_run_speed_summon) + caps.run_spd_boost)
                .min(caps.max_run_speed_summon)
        } else {
            v
        }
    };
    let speeds = Speeds {
        run_spd: speed(Stat::RunSpeed, t.base_run_spd),
        walk_spd: speed(Stat::WalkSpeed, t.base_walk_spd),
        swim_run_spd: 0.0,
        swim_walk_spd: 0.0,
        move_multiplier: 1.0,
        base_run_spd: t.base_run_spd,
        base_walk_spd: t.base_walk_spd,
        base_swim_run_spd: 0.0,
        base_swim_walk_spd: 0.0,
        running: false,
        swimming: false,
        swamp_multiplier: mods_in.swamp,
    };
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
    let max_mana = mp_mul * (t.base_mp_max * men_bonus) + mp_add;
    (combat, speeds, max_hp, max_mana)
}

/// Unlike the finalized attack speed this has no 0.7 floor and no
/// `MaxPAtkSpeed` cap.
#[must_use]
pub fn npc_atk_spd_multiplier(data: &GameData, t: &NpcTemplate, buffs: &Buffs) -> f64 {
    let mods = npc_modifiers(data, t, buffs);
    let dex_bonus = if t.base_dex > 0 {
        data.stat_bonus
            .bonus(crate::model::stats::BaseStat::Dex, t.base_dex)
    } else {
        1.0
    };
    let mul = mods.mul_of(Stat::PhysicalAttackSpeed);
    let add = mods.add_of(Stat::PhysicalAttackSpeed);
    dex_bonus * (t.base_p_atk_spd / 333.0) * mul + add / 333.0
}

/// Current HP and MP are only clamped down to a new maximum, never raised.
pub fn recompute_npc_stats_from_buffs(
    data: &GameData,
    t: &NpcTemplate,
    buffs: &Buffs,
    mods_in: NpcStatMods,
    combat: &mut CombatStats,
    speeds: &mut Speeds,
    vitals: &mut Vitals,
) {
    let (new_combat, new_speeds, max_hp, max_mana) = npc_finalized_stats(data, t, buffs, mods_in);
    *combat = new_combat;
    speeds.run_spd = new_speeds.run_spd;
    speeds.walk_spd = new_speeds.walk_spd;
    vitals.max_hp = max_hp.to_i32();
    vitals.max_mp = max_mana.to_i32();
    vitals.cur_hp = vitals.cur_hp.min(max_hp);
    vitals.cur_mp = vitals.cur_mp.min(max_mana);
}

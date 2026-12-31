use crate::GameData;
use crate::model::Player;
use crate::model::skill::Skill;
use crate::model::stats::{BaseStat, Stat};
use commons::number::ToNumber;

const SKILL_LAUNCH_TIME_MS: f64 = 500.0;

#[must_use]
pub fn calc_atk_spd_multiplier(
    p: &Player,
    base: &crate::model::components::stats::BaseStats,
    mods: &crate::model::components::stats::StatModifiers,
    data: &GameData,
    // `None` bare-handed; otherwise it replaces the class base.
    weapon_p_atk_spd: Option<f64>,
) -> f64 {
    let t = data
        .player_templates
        .get_or_base(p.class_id, p.base_class_id)
        .cloned()
        .unwrap_or_default();
    let dex_bonus = data.stat_bonus.bonus(BaseStat::Dex, base.dex);
    let mul = mods.mul_of(Stat::PhysicalAttackSpeed);
    let add = mods.add_of(Stat::PhysicalAttackSpeed);
    // A transform other than COMBAT or MODE_CHANGE swings at its own base
    // attack speed, else the class base, and ignores the weapon.
    // `recalculate_stats` applies the same rule.
    let tf_base = (p.transform_id != 0)
        .then(|| data.transforms.get(p.transform_id))
        .flatten()
        .filter(|tf| !tf.kind.weapon_overrides_base())
        .map(|tf| tf.template(p.is_female).base.as_ref());
    let weapon_attack_speed = match tf_base {
        Some(b) => b
            .and_then(|b| b.attack_speed)
            .unwrap_or(f64::from(t.base_p_atk_spd)),
        None => weapon_p_atk_spd.unwrap_or(f64::from(t.base_p_atk_spd)),
    };
    dex_bonus * (weapon_attack_speed / 333.0) * mul + add / 333.0
}

#[must_use]
pub fn calc_m_atk_spd_multiplier(
    base: &crate::model::components::stats::BaseStats,
    mods: &crate::model::components::stats::StatModifiers,
    data: &GameData,
) -> f64 {
    let wit_bonus = data.stat_bonus.bonus(BaseStat::Wit, base.wit);
    let mul = mods.mul_of(Stat::MagicAttackSpeed);
    let add = mods.add_of(Stat::MagicAttackSpeed);
    wit_bonus * mul + add / 333.0
}

#[must_use]
pub fn calc_skill_time_factor(
    p: &Player,
    base: &crate::model::components::stats::BaseStats,
    mods: &crate::model::components::stats::StatModifiers,
    data: &GameData,
    skill: &Skill,
    // A charged spiritshot speeds a magic cast to `matkSpdMul · 1.4`; other
    // skills ignore it.
    spiritshot_charged: bool,
    weapon_p_atk_spd: Option<f64>,
) -> f64 {
    // A channeled skill has fixed timing: factor 1, and its cancel time is not
    // divided by cast speed.
    if skill.operate_type == crate::model::skill::target::OperateType::Channeling
        || skill.magic_type == 2
        || skill.magic_type == 4
        || skill.magic_type == 21
    {
        return 1.0;
    }
    let factor = if skill.magic_type == 1 {
        let m = calc_m_atk_spd_multiplier(base, mods, data);
        m + (m * if spiritshot_charged { 0.4 } else { 0.0 })
    } else {
        calc_atk_spd_multiplier(p, base, mods, data, weapon_p_atk_spd)
    };
    factor.max(0.01)
}

#[must_use]
pub fn calc_skill_cancel_time(
    p: &Player,
    base: &crate::model::components::stats::BaseStats,
    mods: &crate::model::components::stats::StatModifiers,
    data: &GameData,
    skill: &Skill,
    spiritshot_charged: bool,
    weapon_p_atk_spd: Option<f64>,
) -> f64 {
    ((skill.hit_cancel_time * 1000.0)
        / calc_skill_time_factor(
            p,
            base,
            mods,
            data,
            skill,
            spiritshot_charged,
            weapon_p_atk_spd,
        ))
    .max(SKILL_LAUNCH_TIME_MS)
}

#[must_use]
pub fn skill_time_at_speed(
    combat: &crate::model::components::stats::CombatStats,
    skill: &Skill,
    skill_time: f64,
) -> i32 {
    if skill.magic_type == 1 {
        (skill_time / f64::from(combat.m_atk_spd.max(1)) * 333.0).to_i32()
    } else {
        (skill_time / f64::from(combat.p_atk_spd.max(1)) * 300.0).to_i32()
    }
}

/// `(hit_ms, cancel_ms, cool_ms)`; the client's cast bar is `hit + cancel`.
#[must_use]
pub fn calc_cast_times(
    p: &Player,
    base: &crate::model::components::stats::BaseStats,
    mods: &crate::model::components::stats::StatModifiers,
    combat: &crate::model::components::stats::CombatStats,
    data: &GameData,
    skill: &Skill,
    spiritshot_charged: bool,
    weapon_p_atk_spd: Option<f64>,
) -> (i32, i32, i32) {
    let factor = calc_skill_time_factor(
        p,
        base,
        mods,
        data,
        skill,
        spiritshot_charged,
        weapon_p_atk_spd,
    );
    let cancel = calc_skill_cancel_time(
        p,
        base,
        mods,
        data,
        skill,
        spiritshot_charged,
        weapon_p_atk_spd,
    );
    if skill.operate_type == crate::model::skill::target::OperateType::Channeling {
        let hit = (f64::from(skill.hit_time) - cancel).max(0.0).to_i32();
        let cool = skill_time_at_speed(combat, skill, f64::from(skill.cool_time));
        return (hit, 2866, cool);
    }
    let hit = (f64::from(skill.hit_time) / factor - cancel)
        .max(0.0)
        .to_i32();
    let cool = skill_time_at_speed(combat, skill, f64::from(skill.cool_time));
    (hit, cancel.to_i32(), cool)
}

#[must_use]
pub fn calculate_time_between_attacks(p_atk_spd: i32) -> i32 {
    (500_000 / p_atk_spd.max(1)).max(50)
}

#[must_use]
pub fn calculate_time_to_hit(
    total_attack_time: i32,
    attack_type: crate::item_data::kinds::WeaponType,
    two_handed: bool,
    second_hit: bool,
) -> i32 {
    use crate::item_data::kinds::WeaponType as W;
    let fraction = match attack_type {
        W::Bow | W::Crossbow | W::TwoHandCrossbow => 0.95,
        W::DualBlunt | W::DualDagger | W::Dual | W::DualFist => {
            if second_hit {
                0.6
            } else {
                0.2726
            }
        }
        _ if two_handed => 0.735,
        _ => 0.644,
    };
    (f64::from(total_attack_time) * fraction).to_i32()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn time_between_attacks_matches_java() {
        assert_eq!(calculate_time_between_attacks(300), 1666);
        assert_eq!(calculate_time_between_attacks(1_000_000), 50);
    }

    #[test]
    fn time_to_hit_by_weapon_kind() {
        use crate::item_data::kinds::WeaponType as W;
        for (weapon, two_handed, second_hit, ms) in [
            (W::Sword, false, false, 1072),
            (W::Fist, false, false, 1072),
            (W::Sword, true, false, 1224),
            (W::Pole, true, false, 1224),
            (W::Bow, true, false, 1582),
            (W::Crossbow, false, false, 1582),
            (W::TwoHandCrossbow, true, false, 1582),
            (W::Dual, true, false, 454),
            (W::DualDagger, true, true, 999),
        ] {
            assert_eq!(
                calculate_time_to_hit(1666, weapon, two_handed, second_hit),
                ms,
                "{weapon:?}, two-handed {two_handed}, second hit {second_hit}"
            );
        }
    }
}

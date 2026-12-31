use commons::number::ToNumber;

/// Nothing at `max_level_diff` levels or more either way; inside that only an
/// 85+ attacker 3 to 10 levels below the mob is cut.
#[must_use]
pub fn exp_sp_level_gap_multiplier(
    attacker_level: i32,
    npc_level: i32,
    max_level_diff: i32,
) -> f64 {
    let level_diff = attacker_level - npc_level;
    if level_diff >= max_level_diff || level_diff <= -max_level_diff {
        return 0.0;
    }
    if attacker_level <= 84 {
        return 1.0;
    }
    match level_diff {
        -3 => 0.97,
        -4 => 0.67,
        -5 => 0.42,
        -6 => 0.25,
        -7 => 0.15,
        -8 => 0.09,
        -9 => 0.05,
        -10 => 0.03,
        _ => 1.0,
    }
}

#[must_use]
pub fn map_range(value: f64, from_min: f64, from_max: f64, to_min: f64, to_max: f64) -> f64 {
    let value = value.clamp(from_min.min(from_max), from_min.max(from_max));
    (value - from_min) * (to_max - to_min) / (from_max - from_min) + to_min
}

/// `applies` is false unless `AltGameCancelByHit` matches what the target is
/// doing; damage then interrupts nothing.
#[must_use]
pub fn calc_atk_break(
    dmg: f64,
    men_bonus: f64,
    roll: i32,
    cancel_add: f64,
    cancel_mul: f64,
    applies: bool,
) -> bool {
    if !applies {
        return false;
    }
    let init = 15.0 + (13.0 * dmg).sqrt() - (men_bonus * 100.0 - 100.0);
    let rate = (init * cancel_mul + cancel_add).clamp(1.0, 99.0);
    f64::from(roll) < rate
}

/// A difference of multipliers, not a product. The raid `*_DEFENCE` terms are
/// read off the attacker, as the game does. The caller applies the 0.05 floor
/// and the `PvP` `dragonDefense` factor.
#[allow(clippy::too_many_arguments)]
#[must_use]
pub fn calculate_pvp_pve_bonus(
    attack_mul: f64,
    defence_mul: f64,
    raid_attack_mul: f64,
    raid_defence_mul: f64,
    pve_penalty: f64,
) -> f64 {
    (1.0 + ((attack_mul * raid_attack_mul) - (defence_mul * raid_defence_mul))) * pve_penalty
}

/// Applies to a non-raid NPC target of `MinNPCLevelForDmgPenalty` or more, 2+
/// levels above the player; `levelDiff − 1` indexes the table, and past its end
/// the last entry applies.
#[must_use]
pub fn npc_level_damage_penalty(
    table: &[f64],
    target_level: i32,
    attacker_level: i32,
    target_is_raid: bool,
    min_npc_level: i32,
) -> f64 {
    if target_is_raid || target_level < min_npc_level || (target_level - attacker_level) < 2 {
        return 1.0;
    }
    if table.is_empty() {
        return 1.0;
    }
    let idx = (target_level - attacker_level - 1).to_usize();
    table[idx.min(table.len() - 1)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exp_gap_table() {
        assert_eq!(exp_sp_level_gap_multiplier(10, 20, 11), 1.0);
        assert_eq!(exp_sp_level_gap_multiplier(20, 10, 11), 1.0);
        assert_eq!(exp_sp_level_gap_multiplier(21, 10, 11), 0.0);
        assert_eq!(exp_sp_level_gap_multiplier(10, 21, 11), 0.0);
        assert_eq!(exp_sp_level_gap_multiplier(85, 88, 11), 0.97);
        assert_eq!(exp_sp_level_gap_multiplier(85, 95, 11), 0.03);
        assert_eq!(exp_sp_level_gap_multiplier(84, 88, 11), 1.0);
    }

    #[test]
    fn map_range_matches_util_map() {
        assert!((map_range(-8.0, -15.0, -8.0, 10.0, 100.0) - 100.0).abs() < 1e-9);
        assert!((map_range(-15.0, -15.0, -8.0, 10.0, 100.0) - 10.0).abs() < 1e-9);
        assert!(
            (map_range(-20.0, -15.0, -8.0, 10.0, 100.0) - 10.0).abs() < 1e-9,
            "clamped below"
        );
        assert!(
            (map_range(3.0, -15.0, -8.0, 10.0, 100.0) - 100.0).abs() < 1e-9,
            "clamped above"
        );
    }

    /// `15 + √(13·dmg) − (MEN bonus·100 − 100) + ATTACK_CANCEL`, clamped to [1,
    /// 99].
    #[test]
    fn atk_break_rate_and_clamps() {
        for (why, dmg, men_bonus, cancel_add, last) in [
            ("damage 100: 51.06", 100.0, 1.0, 0.0, 51),
            ("Concentration's -18: 33.06", 100.0, 1.0, -18.0, 33),
            ("a huge MEN bonus stops at 1%", 0.0, 2.0, 0.0, 0),
            ("massive damage stops at 99%", 1e9, 1.0, 0.0, 98),
        ] {
            let breaks = |roll: i32| calc_atk_break(dmg, men_bonus, roll, cancel_add, 1.0, true);
            assert!(breaks(last), "{why}: roll {last} breaks");
            assert!(!breaks(last + 1), "{why}: roll {} does not", last + 1);
        }
        assert!(
            !calc_atk_break(1e9, 1.0, 0, 0.0, 1.0, false),
            "nothing AltGameCancelByHit covers, nothing to break"
        );
    }
}

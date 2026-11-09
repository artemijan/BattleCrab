//! `config/Custom/ClassBalance.ini` (Java `ClassBalanceConfig`): per-class
//! multipliers on damage, defence, crit chance and damage, healing, skill
//! mastery, reuse and the EXP/SP a kill gives. Every table starts at 1.0 for
//! all 264 class ids; an entry is `class*multiplier`, the class a number or
//! a `PlayerClass` name, entries split by `;`.
//!
//! Differences: Java throws on an unknown class name, an id past the table
//! or a bad float, which aborts the load; the port warns and skips that
//! entry.

use commons::config::PropertiesParser;

pub const CLASS_BALANCE_CONFIG_FILE: &str = "config/Custom/ClassBalance.ini";

/// The table size, Java's `new float[264]`.
const CLASS_COUNT: usize = 264;

/// One `float[264]` table.
#[derive(Debug, Clone)]
pub struct ClassMultipliers(Vec<f32>);

impl Default for ClassMultipliers {
    fn default() -> Self {
        Self(vec![1.0; CLASS_COUNT])
    }
}

impl ClassMultipliers {
    /// The table's value for a class id, widened as Java's float is.
    pub fn get(&self, class_id: i32) -> f64 {
        usize::try_from(class_id)
            .ok()
            .and_then(|i| self.0.get(i))
            .map_or(1.0, |&v| f64::from(v))
    }

    /// Set a class's value, for tests.
    pub fn set(&mut self, class_id: usize, value: f32) {
        self.0[class_id] = value;
    }

    /// `value.trim().split(";")`, each `info.trim().split("[*]")` of length
    /// 2 (Java's split drops trailing empty parts, so `a*b*` counts).
    fn parse(value: &str, key: &str) -> Self {
        let mut table = Self::default();
        for info in value.trim().split(';') {
            let mut parts: Vec<&str> = info.trim().split('*').collect();
            while parts.last().is_some_and(|p| p.is_empty()) {
                parts.pop();
            }
            let [id, mul] = parts[..] else {
                continue;
            };
            let id = id.trim();
            let class_id = if !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()) {
                id.parse::<usize>().ok()
            } else {
                crate::model::class_names::class_id_by_name(id)
                    .and_then(|c| usize::try_from(c).ok())
            };
            let Some(class_id) = class_id.filter(|&c| c < CLASS_COUNT) else {
                tracing::warn!("{key}: unknown class {id:?}, entry skipped");
                continue;
            };
            let Ok(mul) = mul.trim().parse::<f32>() else {
                tracing::warn!("{key}: bad multiplier {mul:?}, entry skipped");
                continue;
            };
            table.0[class_id] = mul;
        }
        table
    }
}

#[derive(Debug, Clone, Default)]
pub struct ClassBalanceConfig {
    /// `PveMagicalSkillDamageMultipliers`.
    pub pve_magical_skill_damage: ClassMultipliers,
    /// `PvpMagicalSkillDamageMultipliers`.
    pub pvp_magical_skill_damage: ClassMultipliers,
    /// `PveMagicalSkillDefenceMultipliers`.
    pub pve_magical_skill_defence: ClassMultipliers,
    /// `PvpMagicalSkillDefenceMultipliers`.
    pub pvp_magical_skill_defence: ClassMultipliers,
    /// `PveMagicalSkillCriticalChanceMultipliers`.
    pub pve_magical_skill_critical_chance: ClassMultipliers,
    /// `PvpMagicalSkillCriticalChanceMultipliers`.
    pub pvp_magical_skill_critical_chance: ClassMultipliers,
    /// `PveMagicalSkillCriticalDamageMultipliers`.
    pub pve_magical_skill_critical_damage: ClassMultipliers,
    /// `PvpMagicalSkillCriticalDamageMultipliers`.
    pub pvp_magical_skill_critical_damage: ClassMultipliers,
    /// `PvePhysicalSkillDamageMultipliers`.
    pub pve_physical_skill_damage: ClassMultipliers,
    /// `PvpPhysicalSkillDamageMultipliers`.
    pub pvp_physical_skill_damage: ClassMultipliers,
    /// `PvePhysicalSkillDefenceMultipliers`.
    pub pve_physical_skill_defence: ClassMultipliers,
    /// `PvpPhysicalSkillDefenceMultipliers`.
    pub pvp_physical_skill_defence: ClassMultipliers,
    /// `PvePhysicalSkillCriticalChanceMultipliers`.
    pub pve_physical_skill_critical_chance: ClassMultipliers,
    /// `PvpPhysicalSkillCriticalChanceMultipliers`.
    pub pvp_physical_skill_critical_chance: ClassMultipliers,
    /// `PvePhysicalSkillCriticalDamageMultipliers`.
    pub pve_physical_skill_critical_damage: ClassMultipliers,
    /// `PvpPhysicalSkillCriticalDamageMultipliers`.
    pub pvp_physical_skill_critical_damage: ClassMultipliers,
    /// `PvePhysicalAttackDamageMultipliers`.
    pub pve_physical_attack_damage: ClassMultipliers,
    /// `PvpPhysicalAttackDamageMultipliers`.
    pub pvp_physical_attack_damage: ClassMultipliers,
    /// `PvePhysicalAttackDefenceMultipliers`.
    pub pve_physical_attack_defence: ClassMultipliers,
    /// `PvpPhysicalAttackDefenceMultipliers`.
    pub pvp_physical_attack_defence: ClassMultipliers,
    /// `PvePhysicalAttackCriticalChanceMultipliers`.
    pub pve_physical_attack_critical_chance: ClassMultipliers,
    /// `PvpPhysicalAttackCriticalChanceMultipliers`.
    pub pvp_physical_attack_critical_chance: ClassMultipliers,
    /// `PvePhysicalAttackCriticalDamageMultipliers`.
    pub pve_physical_attack_critical_damage: ClassMultipliers,
    /// `PvpPhysicalAttackCriticalDamageMultipliers`.
    pub pvp_physical_attack_critical_damage: ClassMultipliers,
    /// `PveBlowSkillDamageMultipliers`.
    pub pve_blow_skill_damage: ClassMultipliers,
    /// `PvpBlowSkillDamageMultipliers`.
    pub pvp_blow_skill_damage: ClassMultipliers,
    /// `PveBlowSkillDefenceMultipliers`.
    pub pve_blow_skill_defence: ClassMultipliers,
    /// `PvpBlowSkillDefenceMultipliers`.
    pub pvp_blow_skill_defence: ClassMultipliers,
    /// `PveEnergySkillDamageMultipliers`.
    pub pve_energy_skill_damage: ClassMultipliers,
    /// `PvpEnergySkillDamageMultipliers`.
    pub pvp_energy_skill_damage: ClassMultipliers,
    /// `PveEnergySkillDefenceMultipliers`.
    pub pve_energy_skill_defence: ClassMultipliers,
    /// `PvpEnergySkillDefenceMultipliers`.
    pub pvp_energy_skill_defence: ClassMultipliers,
    /// `PlayerHealingSkillMultipliers`.
    pub player_healing_skill: ClassMultipliers,
    /// `SkillMasteryChanceMultipliers`.
    pub skill_mastery_chance: ClassMultipliers,
    /// `SkillReuseMultipliers`.
    pub skill_reuse: ClassMultipliers,
    /// `ExpAmountMultipliers`.
    pub exp_amount: ClassMultipliers,
    /// `SpAmountMultipliers`.
    pub sp_amount: ClassMultipliers,
}

impl ClassBalanceConfig {
    pub fn load_from(root: &str) -> Self {
        let p = PropertiesParser::load_rel(root, CLASS_BALANCE_CONFIG_FILE);
        Self {
            pve_magical_skill_damage: ClassMultipliers::parse(
                &p.get_string("PveMagicalSkillDamageMultipliers", ""),
                "PveMagicalSkillDamageMultipliers",
            ),
            pvp_magical_skill_damage: ClassMultipliers::parse(
                &p.get_string("PvpMagicalSkillDamageMultipliers", ""),
                "PvpMagicalSkillDamageMultipliers",
            ),
            pve_magical_skill_defence: ClassMultipliers::parse(
                &p.get_string("PveMagicalSkillDefenceMultipliers", ""),
                "PveMagicalSkillDefenceMultipliers",
            ),
            pvp_magical_skill_defence: ClassMultipliers::parse(
                &p.get_string("PvpMagicalSkillDefenceMultipliers", ""),
                "PvpMagicalSkillDefenceMultipliers",
            ),
            pve_magical_skill_critical_chance: ClassMultipliers::parse(
                &p.get_string("PveMagicalSkillCriticalChanceMultipliers", ""),
                "PveMagicalSkillCriticalChanceMultipliers",
            ),
            pvp_magical_skill_critical_chance: ClassMultipliers::parse(
                &p.get_string("PvpMagicalSkillCriticalChanceMultipliers", ""),
                "PvpMagicalSkillCriticalChanceMultipliers",
            ),
            pve_magical_skill_critical_damage: ClassMultipliers::parse(
                &p.get_string("PveMagicalSkillCriticalDamageMultipliers", ""),
                "PveMagicalSkillCriticalDamageMultipliers",
            ),
            pvp_magical_skill_critical_damage: ClassMultipliers::parse(
                &p.get_string("PvpMagicalSkillCriticalDamageMultipliers", ""),
                "PvpMagicalSkillCriticalDamageMultipliers",
            ),
            pve_physical_skill_damage: ClassMultipliers::parse(
                &p.get_string("PvePhysicalSkillDamageMultipliers", ""),
                "PvePhysicalSkillDamageMultipliers",
            ),
            pvp_physical_skill_damage: ClassMultipliers::parse(
                &p.get_string("PvpPhysicalSkillDamageMultipliers", ""),
                "PvpPhysicalSkillDamageMultipliers",
            ),
            pve_physical_skill_defence: ClassMultipliers::parse(
                &p.get_string("PvePhysicalSkillDefenceMultipliers", ""),
                "PvePhysicalSkillDefenceMultipliers",
            ),
            pvp_physical_skill_defence: ClassMultipliers::parse(
                &p.get_string("PvpPhysicalSkillDefenceMultipliers", ""),
                "PvpPhysicalSkillDefenceMultipliers",
            ),
            pve_physical_skill_critical_chance: ClassMultipliers::parse(
                &p.get_string("PvePhysicalSkillCriticalChanceMultipliers", ""),
                "PvePhysicalSkillCriticalChanceMultipliers",
            ),
            pvp_physical_skill_critical_chance: ClassMultipliers::parse(
                &p.get_string("PvpPhysicalSkillCriticalChanceMultipliers", ""),
                "PvpPhysicalSkillCriticalChanceMultipliers",
            ),
            pve_physical_skill_critical_damage: ClassMultipliers::parse(
                &p.get_string("PvePhysicalSkillCriticalDamageMultipliers", ""),
                "PvePhysicalSkillCriticalDamageMultipliers",
            ),
            pvp_physical_skill_critical_damage: ClassMultipliers::parse(
                &p.get_string("PvpPhysicalSkillCriticalDamageMultipliers", ""),
                "PvpPhysicalSkillCriticalDamageMultipliers",
            ),
            pve_physical_attack_damage: ClassMultipliers::parse(
                &p.get_string("PvePhysicalAttackDamageMultipliers", ""),
                "PvePhysicalAttackDamageMultipliers",
            ),
            pvp_physical_attack_damage: ClassMultipliers::parse(
                &p.get_string("PvpPhysicalAttackDamageMultipliers", ""),
                "PvpPhysicalAttackDamageMultipliers",
            ),
            pve_physical_attack_defence: ClassMultipliers::parse(
                &p.get_string("PvePhysicalAttackDefenceMultipliers", ""),
                "PvePhysicalAttackDefenceMultipliers",
            ),
            pvp_physical_attack_defence: ClassMultipliers::parse(
                &p.get_string("PvpPhysicalAttackDefenceMultipliers", ""),
                "PvpPhysicalAttackDefenceMultipliers",
            ),
            pve_physical_attack_critical_chance: ClassMultipliers::parse(
                &p.get_string("PvePhysicalAttackCriticalChanceMultipliers", ""),
                "PvePhysicalAttackCriticalChanceMultipliers",
            ),
            pvp_physical_attack_critical_chance: ClassMultipliers::parse(
                &p.get_string("PvpPhysicalAttackCriticalChanceMultipliers", ""),
                "PvpPhysicalAttackCriticalChanceMultipliers",
            ),
            pve_physical_attack_critical_damage: ClassMultipliers::parse(
                &p.get_string("PvePhysicalAttackCriticalDamageMultipliers", ""),
                "PvePhysicalAttackCriticalDamageMultipliers",
            ),
            pvp_physical_attack_critical_damage: ClassMultipliers::parse(
                &p.get_string("PvpPhysicalAttackCriticalDamageMultipliers", ""),
                "PvpPhysicalAttackCriticalDamageMultipliers",
            ),
            pve_blow_skill_damage: ClassMultipliers::parse(
                &p.get_string("PveBlowSkillDamageMultipliers", ""),
                "PveBlowSkillDamageMultipliers",
            ),
            pvp_blow_skill_damage: ClassMultipliers::parse(
                &p.get_string("PvpBlowSkillDamageMultipliers", ""),
                "PvpBlowSkillDamageMultipliers",
            ),
            pve_blow_skill_defence: ClassMultipliers::parse(
                &p.get_string("PveBlowSkillDefenceMultipliers", ""),
                "PveBlowSkillDefenceMultipliers",
            ),
            pvp_blow_skill_defence: ClassMultipliers::parse(
                &p.get_string("PvpBlowSkillDefenceMultipliers", ""),
                "PvpBlowSkillDefenceMultipliers",
            ),
            pve_energy_skill_damage: ClassMultipliers::parse(
                &p.get_string("PveEnergySkillDamageMultipliers", ""),
                "PveEnergySkillDamageMultipliers",
            ),
            pvp_energy_skill_damage: ClassMultipliers::parse(
                &p.get_string("PvpEnergySkillDamageMultipliers", ""),
                "PvpEnergySkillDamageMultipliers",
            ),
            pve_energy_skill_defence: ClassMultipliers::parse(
                &p.get_string("PveEnergySkillDefenceMultipliers", ""),
                "PveEnergySkillDefenceMultipliers",
            ),
            pvp_energy_skill_defence: ClassMultipliers::parse(
                &p.get_string("PvpEnergySkillDefenceMultipliers", ""),
                "PvpEnergySkillDefenceMultipliers",
            ),
            player_healing_skill: ClassMultipliers::parse(
                &p.get_string("PlayerHealingSkillMultipliers", ""),
                "PlayerHealingSkillMultipliers",
            ),
            skill_mastery_chance: ClassMultipliers::parse(
                &p.get_string("SkillMasteryChanceMultipliers", ""),
                "SkillMasteryChanceMultipliers",
            ),
            skill_reuse: ClassMultipliers::parse(
                &p.get_string("SkillReuseMultipliers", ""),
                "SkillReuseMultipliers",
            ),
            exp_amount: ClassMultipliers::parse(
                &p.get_string("ExpAmountMultipliers", ""),
                "ExpAmountMultipliers",
            ),
            sp_amount: ClassMultipliers::parse(
                &p.get_string("SpAmountMultipliers", ""),
                "SpAmountMultipliers",
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Numbers and class names, the trailing-empty split, and the entries
    /// Java would throw on.
    #[test]
    fn entries_parse_as_java_splits_them() {
        let t = ClassMultipliers::parse(" 0*1.5; WARCRYER*0.5 ;10*2*;11*;12*x;NOPE*3;300*2", "K");
        assert_eq!(t.get(0), 1.5);
        assert_eq!(
            t.get(crate::model::class_names::class_id_by_name("WARCRYER").unwrap()),
            0.5
        );
        assert_eq!(t.get(10), 2.0);
        assert_eq!(t.get(11), 1.0);
        assert_eq!(t.get(12), 1.0);
        assert_eq!(t.get(263), 1.0);
        assert_eq!(ClassMultipliers::parse("", "K").get(5), 1.0);
    }
}

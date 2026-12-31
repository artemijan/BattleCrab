use commons::config::{IniSection, PropertiesParser};
use commons::number::ToNumber;

pub const PREMIUM_SYSTEM_CONFIG_FILE: &str = "config/Custom/PremiumSystem.ini";

#[derive(Debug, Clone)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "the on/off keys of PremiumSystem.ini"
)]
pub struct PremiumConfig {
    pub enabled: bool,
    pub rate_xp: f64,
    pub rate_sp: f64,
    pub rate_drop_chance: f64,
    pub rate_drop_amount: f64,
    pub rate_spoil_chance: f64,
    pub rate_spoil_amount: f64,
    pub rate_quest_xp: f64,
    pub rate_quest_sp: f64,
    /// Per-item rates replace the flat rate rather than stack with it, so ids
    /// listed at x1 get no premium bonus.
    pub rate_drop_chance_by_id: rustc_hash::FxHashMap<i32, f64>,
    pub rate_drop_amount_by_id: rustc_hash::FxHashMap<i32, f64>,

    pub henna_slot_enabled: bool,
    pub only_fishing: bool,
    pub henna_slot_for_all: bool,
    pub henna_slot_all_dyes: bool,

    pub pc_cafe_enabled: bool,
    pub pc_cafe_only_premium: bool,
    /// Retail-like pays a flat amount on a timer and disables the
    /// exp-proportional path.
    pub pc_cafe_retail_like: bool,
    /// Milliseconds. Must be above 0.
    pub pc_cafe_reward_time: i32,
    pub pc_cafe_max_points: i32,
    pub pc_cafe_enable_double_points: bool,
    pub pc_cafe_double_points_chance: i32,
    pub acquisition_pc_cafe_retail_like_points: i32,
    pub pc_cafe_point_rate: f64,
    pub pc_cafe_random_point: bool,
    pub pc_cafe_reward_low_exp_kills: bool,
    pub pc_cafe_low_exp_kills_chance: i32,
}

impl Default for PremiumConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            rate_xp: 2.0,
            rate_sp: 2.0,
            rate_drop_chance: 2.0,
            rate_drop_amount: 1.0,
            rate_spoil_chance: 2.0,
            rate_spoil_amount: 1.0,
            rate_quest_xp: 1.0,
            rate_quest_sp: 1.0,
            rate_drop_chance_by_id: rustc_hash::FxHashMap::default(),
            rate_drop_amount_by_id: rustc_hash::FxHashMap::default(),
            henna_slot_enabled: true,
            only_fishing: true,
            henna_slot_for_all: true,
            henna_slot_all_dyes: false,
            pc_cafe_enabled: false,
            pc_cafe_only_premium: false,
            pc_cafe_retail_like: true,
            pc_cafe_reward_time: 300_000,
            pc_cafe_max_points: 200_000,
            pc_cafe_enable_double_points: false,
            pc_cafe_double_points_chance: 1,
            acquisition_pc_cafe_retail_like_points: 10,
            pc_cafe_point_rate: 1.0,
            pc_cafe_random_point: false,
            pc_cafe_reward_low_exp_kills: true,
            pc_cafe_low_exp_kills_chance: 50,
        }
    }
}

impl IniSection for PremiumConfig {
    const FILE: &'static str = PREMIUM_SYSTEM_CONFIG_FILE;

    fn from_parser(p: &PropertiesParser) -> Self {
        let d = Self::default();
        Self {
            enabled: p.get_bool("EnablePremiumSystem", d.enabled),
            rate_xp: f64::from(p.get_float("PremiumRateXp", d.rate_xp.to_f32())),
            rate_sp: f64::from(p.get_float("PremiumRateSp", d.rate_sp.to_f32())),
            rate_drop_chance: f64::from(
                p.get_float("PremiumRateDropChance", d.rate_drop_chance.to_f32()),
            ),
            rate_drop_amount: f64::from(
                p.get_float("PremiumRateDropAmount", d.rate_drop_amount.to_f32()),
            ),
            rate_spoil_chance: f64::from(
                p.get_float("PremiumRateSpoilChance", d.rate_spoil_chance.to_f32()),
            ),
            rate_spoil_amount: f64::from(
                p.get_float("PremiumRateSpoilAmount", d.rate_spoil_amount.to_f32()),
            ),
            rate_quest_xp: f64::from(p.get_float("PremiumRateQuestXp", d.rate_quest_xp.to_f32())),
            rate_quest_sp: f64::from(p.get_float("PremiumRateQuestSp", d.rate_quest_sp.to_f32())),
            rate_drop_chance_by_id: super::rates::parse_id_multiplier_list(
                &p.get_string("PremiumRateDropChanceByItemId", ""),
            ),
            rate_drop_amount_by_id: super::rates::parse_id_multiplier_list(
                &p.get_string("PremiumRateDropAmountByItemId", ""),
            ),
            henna_slot_enabled: p.get_bool("EnablePremiumHennaSlot", d.henna_slot_enabled),
            only_fishing: p.get_bool("PremiumOnlyFishing", d.only_fishing),
            henna_slot_for_all: p
                .get_bool("EnablePremiumHennaSlotforNonPremium", d.henna_slot_for_all),
            henna_slot_all_dyes: p.get_bool("EnableAnyHennaAtPremiumSlot", d.henna_slot_all_dyes),
            pc_cafe_enabled: p.get_bool("PcCafeEnabled", d.pc_cafe_enabled),
            pc_cafe_only_premium: p.get_bool("PcCafeOnlyPremium", d.pc_cafe_only_premium),
            pc_cafe_retail_like: p.get_bool("PcCafeRetailLike", d.pc_cafe_retail_like),
            pc_cafe_reward_time: p.get_int("PcCafeRewardTime", d.pc_cafe_reward_time),
            pc_cafe_max_points: p.get_int("MaxPcCafePoints", d.pc_cafe_max_points).max(0),
            pc_cafe_enable_double_points: p
                .get_bool("DoublingAcquisitionPoints", d.pc_cafe_enable_double_points),
            pc_cafe_double_points_chance: match p.get_int(
                "DoublingAcquisitionPointsChance",
                d.pc_cafe_double_points_chance,
            ) {
                v @ 0..=100 => v,
                _ => 1,
            },
            acquisition_pc_cafe_retail_like_points: p.get_int(
                "AcquisitionPointsRetailLikePoints",
                d.acquisition_pc_cafe_retail_like_points,
            ),
            pc_cafe_point_rate: {
                let v =
                    f64::from(p.get_float("AcquisitionPointsRate", d.pc_cafe_point_rate.to_f32()));
                if v < 0.0 { 1.0 } else { v }
            },
            pc_cafe_random_point: p.get_bool("AcquisitionPointsRandom", d.pc_cafe_random_point),
            pc_cafe_reward_low_exp_kills: p
                .get_bool("RewardLowExpKills", d.pc_cafe_reward_low_exp_kills),
            pc_cafe_low_exp_kills_chance: p
                .get_int("RewardLowExpKillsChance", d.pc_cafe_low_exp_kills_chance)
                .clamp(0, 100),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_per_item_rates_are_read_from_their_own_keys() {
        let c = PremiumConfig::from_parser(&PropertiesParser::from_content(
            "PremiumSystem.ini",
            "PremiumRateDropChanceByItemId = 57,2;6656,1\nPremiumRateDropAmountByItemId = 57,3\n",
        ));
        assert_eq!(c.rate_drop_chance_by_id.get(&57), Some(&2.0));
        assert_eq!(c.rate_drop_chance_by_id.get(&6656), Some(&1.0));
        assert_eq!(c.rate_drop_amount_by_id.get(&57), Some(&3.0));
        assert_eq!(c.rate_drop_amount_by_id.get(&6656), None);
    }
}

use commons::config::{IniSection, PropertiesParser};

#[derive(Debug, Clone)]
pub struct FeatureConfig {
    pub allow_ride_wyvern_always: bool,
    pub allow_ride_wyvern_during_siege: bool,
    pub allow_ride_mounts_during_siege: bool,
    pub castle_buy_tax_neutral: i32,
    pub castle_buy_tax_light: i32,
    pub castle_buy_tax_dark: i32,
    pub castle_sell_tax_neutral: i32,
    pub castle_sell_tax_light: i32,
    pub castle_sell_tax_dark: i32,
    /// Scaled by the level the member joined at: max at 16 or below, min at 39
    /// or above, `max - (level - 16) * 20` in between.
    pub complete_academy_min_points: i32,
    pub complete_academy_max_points: i32,
    pub hero_points: i32,
    /// Ratios are periods in milliseconds.
    pub cs_tele_fee_ratio: i64,
    pub cs_tele_fee: [i64; 2],
    pub cs_support_fee_ratio: i64,
    pub cs_support_fee: [i64; 2],
    pub cs_mpreg_fee_ratio: i64,
    pub cs_mpreg_fee: [i64; 2],
    pub cs_hpreg_fee_ratio: i64,
    pub cs_hpreg_fee: [i64; 2],
    pub cs_expreg_fee_ratio: i64,
    pub cs_expreg_fee: [i64; 2],
    /// Indexed `[type-1][slot]`; the slots hold the level 2 / 3 / 5 prices.
    pub door_upgrade_price: [[i64; 3]; 3],
    pub trap_upgrade_price: [i64; 4],

    pub siege_hour_list: Vec<u32>,
    pub take_castle_points: i32,
    pub castle_defended_points: i32,
    pub loose_castle_points: i32,
    pub reputation_score_per_kill: i32,
    pub clan_contribution_reward_for_raid: i32,
    pub clan_contribution_reward_for_enemy: i32,
    pub clan_contribution_required: i32,
    pub clan_contribution_fame_reward: i32,
    pub create_royal_guard_cost: i32,
    pub create_knight_unit_cost: i32,
    pub reinforce_knight_unit_cost: i32,
    pub fortress_blood_oath_count: i32,
    pub fortress_fees: [FortFee; 5],
    pub fortress_update_minutes: i32,
    pub fortress_max_supply_level: i32,
    pub fortress_fee_for_castle: i64,
    /// Hours; 0 means forever.
    pub fortress_max_own_hours: i32,
    pub take_fort_points: i32,
    pub loose_fort_points: i32,
    pub kill_ballista_points: i32,
    pub blood_alliance_points: i32,
    pub blood_oath_points: i32,
    pub knights_epaulette_points: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FortFee {
    pub rate_ms: i64,
    pub fee: [i64; 2],
}

impl FortFee {
    const fn new(rate_ms: i64, low: i64, high: i64) -> Self {
        Self {
            rate_ms,
            fee: [low, high],
        }
    }

    fn read(p: &PropertiesParser, ratio: &str, fee: &str, d: Self) -> Self {
        Self {
            rate_ms: p.get_long(&format!("Fortress{ratio}FunctionFeeRatio"), d.rate_ms),
            fee: [
                p.get_long(&format!("Fortress{fee}FeeLvl1"), d.fee[0]),
                p.get_long(&format!("Fortress{fee}FeeLvl2"), d.fee[1]),
            ],
        }
    }
}

impl Default for FeatureConfig {
    fn default() -> Self {
        Self {
            allow_ride_wyvern_always: false,
            allow_ride_wyvern_during_siege: true,
            allow_ride_mounts_during_siege: false,
            castle_buy_tax_neutral: 15,
            castle_buy_tax_light: 0,
            castle_buy_tax_dark: 30,
            castle_sell_tax_neutral: 15,
            castle_sell_tax_light: 0,
            castle_sell_tax_dark: 30,
            complete_academy_min_points: 190,
            complete_academy_max_points: 650,
            hero_points: 1000,
            cs_tele_fee_ratio: 604_800_000,
            cs_tele_fee: [1000, 10000],
            cs_support_fee_ratio: 604_800_000,
            cs_support_fee: [49000, 120_000],
            cs_mpreg_fee_ratio: 604_800_000,
            cs_mpreg_fee: [45000, 65000],
            cs_hpreg_fee_ratio: 604_800_000,
            cs_hpreg_fee: [12000, 20000],
            cs_expreg_fee_ratio: 604_800_000,
            cs_expreg_fee: [63000, 70000],
            door_upgrade_price: [
                [3_000_000, 4_000_000, 5_000_000],
                [750_000, 900_000, 1_000_000],
                [1_600_000, 1_800_000, 2_000_000],
            ],
            trap_upgrade_price: [3_000_000, 4_000_000, 5_000_000, 6_000_000],
            siege_hour_list: vec![16, 20],
            take_castle_points: 1500,
            castle_defended_points: 750,
            loose_castle_points: 3000,
            reputation_score_per_kill: 1,
            clan_contribution_reward_for_raid: 1,
            clan_contribution_reward_for_enemy: 1,
            clan_contribution_required: 100,
            clan_contribution_fame_reward: 300,
            create_royal_guard_cost: 5000,
            create_knight_unit_cost: 10_000,
            reinforce_knight_unit_cost: 5000,
            fortress_blood_oath_count: 1,
            fortress_fees: [
                FortFee::new(604_800_000, 1000, 10_000),
                FortFee::new(86_400_000, 2000, 3500),
                FortFee::new(86_400_000, 6500, 9300),
                FortFee::new(86_400_000, 9000, 10_000),
                FortFee::new(86_400_000, 7000, 17_000),
            ],
            fortress_update_minutes: 360,
            fortress_max_supply_level: 6,
            fortress_fee_for_castle: 25_000,
            fortress_max_own_hours: 168,
            take_fort_points: 200,
            loose_fort_points: 0,
            kill_ballista_points: 500,
            blood_alliance_points: 500,
            blood_oath_points: 200,
            knights_epaulette_points: 20,
        }
    }
}

impl IniSection for FeatureConfig {
    const FILE: &'static str = "config/Feature.ini";

    fn from_parser(p: &PropertiesParser) -> Self {
        let d = Self::default();
        Self {
            allow_ride_wyvern_always: p
                .get_bool("AllowRideWyvernAlways", d.allow_ride_wyvern_always),
            allow_ride_wyvern_during_siege: p.get_bool(
                "AllowRideWyvernDuringSiege",
                d.allow_ride_wyvern_during_siege,
            ),
            allow_ride_mounts_during_siege: p.get_bool(
                "AllowRideMountsDuringSiege",
                d.allow_ride_mounts_during_siege,
            ),
            castle_buy_tax_neutral: p.get_int("BuyTaxForNeutralSide", d.castle_buy_tax_neutral),
            castle_buy_tax_light: p.get_int("BuyTaxForLightSide", d.castle_buy_tax_light),
            castle_buy_tax_dark: p.get_int("BuyTaxForDarkSide", d.castle_buy_tax_dark),
            hero_points: p.get_int("HeroPoints", d.hero_points),
            complete_academy_min_points: p
                .get_int("CompleteAcademyMinPoints", d.complete_academy_min_points),
            complete_academy_max_points: p
                .get_int("CompleteAcademyMaxPoints", d.complete_academy_max_points),
            castle_sell_tax_neutral: p.get_int("SellTaxForNeutralSide", d.castle_sell_tax_neutral),
            castle_sell_tax_light: p.get_int("SellTaxForLightSide", d.castle_sell_tax_light),
            castle_sell_tax_dark: p.get_int("SellTaxForDarkSide", d.castle_sell_tax_dark),
            cs_tele_fee_ratio: i64::from(p.get_int("CastleTeleportFunctionFeeRatio", 604_800_000)),
            cs_tele_fee: [
                i64::from(p.get_int("CastleTeleportFunctionFeeLvl1", 1000)),
                i64::from(p.get_int("CastleTeleportFunctionFeeLvl2", 10000)),
            ],
            cs_support_fee_ratio: i64::from(
                p.get_int("CastleSupportFunctionFeeRatio", 604_800_000),
            ),
            cs_support_fee: [
                i64::from(p.get_int("CastleSupportFeeLvl1", 49000)),
                i64::from(p.get_int("CastleSupportFeeLvl2", 120_000)),
            ],
            cs_mpreg_fee_ratio: i64::from(
                p.get_int("CastleMpRegenerationFunctionFeeRatio", 604_800_000),
            ),
            cs_mpreg_fee: [
                i64::from(p.get_int("CastleMpRegenerationFeeLvl1", 45000)),
                i64::from(p.get_int("CastleMpRegenerationFeeLvl2", 65000)),
            ],
            cs_hpreg_fee_ratio: i64::from(
                p.get_int("CastleHpRegenerationFunctionFeeRatio", 604_800_000),
            ),
            cs_hpreg_fee: [
                i64::from(p.get_int("CastleHpRegenerationFeeLvl1", 12000)),
                i64::from(p.get_int("CastleHpRegenerationFeeLvl2", 20000)),
            ],
            cs_expreg_fee_ratio: i64::from(
                p.get_int("CastleExpRegenerationFunctionFeeRatio", 604_800_000),
            ),
            cs_expreg_fee: [
                i64::from(p.get_int("CastleExpRegenerationFeeLvl1", 63000)),
                i64::from(p.get_int("CastleExpRegenerationFeeLvl2", 70000)),
            ],
            door_upgrade_price: [
                [
                    i64::from(p.get_int("OuterDoorUpgradePriceLvl2", 3_000_000)),
                    i64::from(p.get_int("OuterDoorUpgradePriceLvl3", 4_000_000)),
                    i64::from(p.get_int("OuterDoorUpgradePriceLvl5", 5_000_000)),
                ],
                [
                    i64::from(p.get_int("InnerDoorUpgradePriceLvl2", 750_000)),
                    i64::from(p.get_int("InnerDoorUpgradePriceLvl3", 900_000)),
                    i64::from(p.get_int("InnerDoorUpgradePriceLvl5", 1_000_000)),
                ],
                [
                    i64::from(p.get_int("WallUpgradePriceLvl2", 1_600_000)),
                    i64::from(p.get_int("WallUpgradePriceLvl3", 1_800_000)),
                    i64::from(p.get_int("WallUpgradePriceLvl5", 2_000_000)),
                ],
            ],
            trap_upgrade_price: [
                i64::from(p.get_int("TrapUpgradePriceLvl1", 3_000_000)),
                i64::from(p.get_int("TrapUpgradePriceLvl2", 4_000_000)),
                i64::from(p.get_int("TrapUpgradePriceLvl3", 5_000_000)),
                i64::from(p.get_int("TrapUpgradePriceLvl4", 6_000_000)),
            ],
            siege_hour_list: {
                let hrs: Vec<u32> = p.get_list("SiegeHourList", "", ',');
                if hrs.is_empty() {
                    d.siege_hour_list.clone()
                } else {
                    hrs
                }
            },
            take_castle_points: p.get_int("TakeCastlePoints", d.take_castle_points),
            castle_defended_points: p.get_int("CastleDefendedPoints", d.castle_defended_points),
            loose_castle_points: p.get_int("LooseCastlePoints", d.loose_castle_points),
            reputation_score_per_kill: p
                .get_int("ReputationScorePerKill", d.reputation_score_per_kill),
            clan_contribution_reward_for_raid: p.get_int(
                "ClanContributionRewardForRaid",
                d.clan_contribution_reward_for_raid,
            ),
            clan_contribution_reward_for_enemy: p.get_int(
                "ClanContributionRewardForEnemy",
                d.clan_contribution_reward_for_enemy,
            ),
            clan_contribution_required: p
                .get_int("ClanContributionRequired", d.clan_contribution_required),
            clan_contribution_fame_reward: p.get_int(
                "ClanContributionFameReward",
                d.clan_contribution_fame_reward,
            ),
            create_royal_guard_cost: p.get_int("CreateRoyalGuardCost", d.create_royal_guard_cost),
            create_knight_unit_cost: p.get_int("CreateKnightUnitCost", d.create_knight_unit_cost),
            reinforce_knight_unit_cost: p
                .get_int("ReinforceKnightUnitCost", d.reinforce_knight_unit_cost),
            fortress_blood_oath_count: p
                .get_int("FortressBloodOathCount", d.fortress_blood_oath_count),
            fortress_fees: [
                FortFee::read(p, "Teleport", "TeleportFunction", d.fortress_fees[0]),
                FortFee::read(p, "HpRegeneration", "HpRegeneration", d.fortress_fees[1]),
                FortFee::read(p, "MpRegeneration", "MpRegeneration", d.fortress_fees[2]),
                FortFee::read(p, "ExpRegeneration", "ExpRegeneration", d.fortress_fees[3]),
                FortFee::read(p, "Support", "Support", d.fortress_fees[4]),
            ],
            fortress_update_minutes: p
                .get_int("FortressPeriodicUpdateFrequency", d.fortress_update_minutes),
            fortress_max_supply_level: p
                .get_int("FortressMaxSupplyLevel", d.fortress_max_supply_level),
            fortress_fee_for_castle: p.get_long("FortressFeeForCastle", d.fortress_fee_for_castle),
            fortress_max_own_hours: p.get_int("FortressMaximumOwnTime", d.fortress_max_own_hours),
            take_fort_points: p.get_int("TakeFortPoints", d.take_fort_points),
            loose_fort_points: p.get_int("LooseFortPoints", d.loose_fort_points),
            kill_ballista_points: p.get_int("KillBallistaPoints", d.kill_ballista_points),
            blood_alliance_points: p.get_int("BloodAlliancePoints", d.blood_alliance_points),
            blood_oath_points: p.get_int("BloodOathPoints", d.blood_oath_points),
            knights_epaulette_points: p
                .get_int("KnightsEpaulettePoints", d.knights_epaulette_points),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn feature(body: &str) -> FeatureConfig {
        FeatureConfig::from_parser(&PropertiesParser::from_content("Feature.ini", body))
    }

    #[test]
    fn siege_hours_skip_junk_and_fall_back_when_none_is_left() {
        let default = FeatureConfig::default().siege_hour_list;
        for (raw, expected) in [
            ("12, x,22", vec![12, 22]),
            ("", default.clone()),
            ("noon", default),
        ] {
            let f = feature(&format!("SiegeHourList = {raw}\n"));
            assert_eq!(f.siege_hour_list, expected, "{raw:?}");
        }
    }

    #[test]
    fn a_fortress_fee_lands_on_its_function() {
        let f = feature(
            "FortressTeleportFunctionFeeLvl1 = 11\n\
             FortressHpRegenerationFeeLvl2 = 22\n\
             FortressMpRegenerationFeeLvl1 = 33\n\
             FortressExpRegenerationFeeLvl1 = 44\n\
             FortressSupportFunctionFeeRatio = 55\n",
        );
        let mut expected = FeatureConfig::default().fortress_fees;
        expected[0].fee[0] = 11;
        expected[1].fee[1] = 22;
        expected[2].fee[0] = 33;
        expected[3].fee[0] = 44;
        expected[4].rate_ms = 55;
        assert_eq!(f.fortress_fees, expected);
    }
}

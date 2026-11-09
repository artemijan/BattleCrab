//! `Feature.ini` — the residence-feature keys the port reads. Only the wyvern
//! riding gates so far (the siege calendar and clan-hall data come from their
//! own sources); the rest of the file lands with the subsystems that read it.
//!
//! Not read: the fortress function keys (`Fortress*FunctionFeeRatio`,
//! `Fortress*FunctionFeeLvl*`). Only `FortManager`'s bypasses read them, and
//! its one Essence NPC, the Orc Fortress Gatekeeper 34146, has its first talk
//! taken by the `GateKeeper` script, which shows the owning clan no page, so
//! no `FortManager` bypass is ever offered.

use commons::config::PropertiesParser;

pub const FEATURE_CONFIG_FILE: &str = "config/Feature.ini";

#[derive(Debug, Clone)]
pub struct FeatureConfig {
    /// `AllowRideWyvernAlways` — ride wyvern ignoring the Seven Signs Seal of
    /// Strife. **False** on this dist, which means every *castle* wyvern
    /// manager serves the Dusk-block page (`wyvernmanager-dusk.html`) and only
    /// a clan-hall manager can hand out wyverns — exactly Java's behavior
    /// with Seven Signs removed from the codebase but the flag kept.
    pub allow_ride_wyvern_always: bool,
    /// `AllowRideWyvernDuringSiege` — when false, the manager refuses while
    /// its residence's siege is active or the player is inside an active siege
    /// zone. **True** on this dist.
    pub allow_ride_wyvern_during_siege: bool,
    /// `AllowRideMountsDuringSiege` (**False** here) — the strider/wolf
    /// equivalent, read by `Player.mount` (which refuses inside a live siege
    /// zone) and by `SiegeZone.onEnter` (which dismounts / untransforms a rider
    /// who walks in).
    pub allow_ride_mounts_during_siege: bool,
    /// `BuyTaxForNeutralSide` (15 here) — the percent a castle takes off every
    /// taxed purchase made inside its tax zone while it is `NEUTRAL`.
    /// Java `Config.CASTLE_BUY_TAX_NEUTRAL`, read by `Castle.getTaxPercent`.
    pub castle_buy_tax_neutral: i32,
    /// `BuyTaxForLightSide` (0 here).
    pub castle_buy_tax_light: i32,
    /// `BuyTaxForDarkSide` (30 here).
    pub castle_buy_tax_dark: i32,
    /// `SellTaxForNeutralSide` (15 here). `TaxType.SELL` has **no consumer** in
    /// this Java build (nothing calls `getTaxPercent(SELL)`), so the sell keys
    /// are parsed for completeness and drive nothing — same as Java.
    pub castle_sell_tax_neutral: i32,
    /// `SellTaxForLightSide` (0 here).
    pub castle_sell_tax_light: i32,
    /// `SellTaxForDarkSide` (30 here).
    pub castle_sell_tax_dark: i32,
    /// `CompleteAcademyMinPoints` (190) / `CompleteAcademyMaxPoints` (650) —
    /// the clan-reputation reward for graduating an academy member, scaled by
    /// the level they *joined* at: max at ≤16, min at ≥39, and
    /// `max - (level - 16) * 20` in between (Java `Player.setClassId`).
    pub complete_academy_min_points: i32,
    pub complete_academy_max_points: i32,
    /// `HeroPoints` (1000) — the clan reputation a clan of level ≥ 3 earns when
    /// one of its members claims hero status (Java `Hero.claimHero`).
    pub hero_points: i32,
    /// The castle-function fees (`Castle<X>FunctionFeeRatio` / `…FeeLvl1/2`,
    /// Java `CS_*_FEE*`): rental cost per period, per function level. Ratios
    /// are in milliseconds (the dist ships 7 days for every castle function).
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
    /// Door/wall upgrade prices (`OuterDoorUpgradePriceLvlN` …): indexed
    /// `[type-1][slot]` where the slots hold the level 2 / 3 / 5 prices.
    pub door_upgrade_price: [[i64; 3]; 3],
    /// `TrapUpgradePriceLvlN` — the flame-tower (damage-zone) upgrade prices.
    pub trap_upgrade_price: [i64; 4],

    // --- the clan-reputation economy -------------------------------------
    /// `SiegeHourList` — the hours a castle owner may pick for their siege.
    pub siege_hour_list: Vec<u32>,
    /// `TakeCastlePoints` — reputation the captor gains (`Castle
    /// .updateClansReputation`). Capped by what the former owner *had* when
    /// there was one, which is Java's `min(TAKE, maxreward)`.
    pub take_castle_points: i32,
    /// `CastleDefendedPoints` — reputation for holding your own castle.
    pub castle_defended_points: i32,
    /// `LooseCastlePoints` — reputation the former owner loses.
    pub loose_castle_points: i32,
    /// `TakeFortPoints` and `LooseFortPoints` — the same for a fortress
    /// (`Fort.updateClansReputation`), uncapped.
    pub take_fort_points: i32,
    pub loose_fort_points: i32,
    /// `ReputationScorePerKill` — moved between clans on a mutual-war kill.
    pub reputation_score_per_kill: i32,
    /// `CreateRoyalGuardCost` / `CreateKnightUnitCost` /
    /// `ReinforceKnightUnitCost` — sub-pledge reputation prices.
    pub create_royal_guard_cost: i32,
    pub create_knight_unit_cost: i32,
    pub reinforce_knight_unit_cost: i32,
    /// `LevelUp20And25ReputationScore` … `LevelUp91PlusReputationScore` — the
    /// clan reputation a member's new level earns, by band: 20–25, 26–30, …,
    /// 76–80 in fives, then 81–90 and 91–120.
    pub level_up_reputation_score: [i32; 14],
    /// `LevelObtainedReputationScoreMultiplier` — scales the sum, rounded up.
    pub level_obtained_reputation_score_multiplier: f64,
    /// `ClanWarKillMessage` (dist **False**) — a mutual-war kill shows both
    /// clans `ExEnemyKillLog` instead of the two system messages.
    pub clan_war_kill_message: bool,
    /// `FortressBloodOathCount` — Blood Oaths the fortress owner's clan gets
    /// at each periodic update (dist 0).
    pub fortress_blood_oath_count: i32,
    /// `FortressPeriodicUpdateFrequency` — minutes between the fortress
    /// owner's periodic updates.
    pub fortress_update_frequency: i32,
    /// `FortressMaximumOwnTime` — hours a clan can hold a fortress; 0 for no
    /// limit.
    pub fortress_max_own_time: i32,
    /// `GiranDayEffect` / `GiranNightEffect`: the `ExChangeClientEffectInfo`
    /// value (`0, 0, value`) the Giran town zone shows by day and by night.
    /// 1 Normal, 2 Petals, 3 Snow, 4 Flowers, 5 Water, 6 Autumn; anything
    /// else is Normal. Dist: Normal by day, Flowers by night.
    pub giran_day_effect: i32,
    pub giran_night_effect: i32,
    /// `PkPenaltyList` — keep the PK penalty list. **False** on this dist:
    /// both list windows come back empty.
    pub pk_penalty_list: bool,
    /// `PkPenaltyMinimumCount` — a character joins the list above this many
    /// PKs.
    pub pk_penalty_list_minimum_count: i32,
    /// `PkPenaltyRestoreAdenaCost` — a penalty item's adena price.
    pub item_penalty_restore_adena: i32,
    /// `PkPenaltyRestoreLCoinCost` — its L-Coin price.
    pub item_penalty_restore_lcoin: i32,
}

/// `FeatureConfig`'s `GiranDayEffect` / `GiranNightEffect` switch.
fn giran_effect(name: &str) -> i32 {
    match name {
        "Petals" => 2,
        "Snow" => 3,
        "Flowers" => 4,
        "Water" => 5,
        "Autumn" => 6,
        _ => 1,
    }
}

/// `ExChangeClientEffectInfo.GIRAN_WATER`'s value. The Giran square water
/// zone is enabled only while this effect is showing.
pub const GIRAN_WATER_EFFECT: i32 = 5;

impl Default for FeatureConfig {
    fn default() -> Self {
        // Java's config defaults (== this dist's ini values).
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
            take_fort_points: 200,
            loose_fort_points: 0,
            reputation_score_per_kill: 1,
            create_royal_guard_cost: 5000,
            create_knight_unit_cost: 10_000,
            reinforce_knight_unit_cost: 5000,
            level_up_reputation_score: [4, 8, 12, 16, 25, 30, 35, 40, 54, 63, 75, 90, 120, 150],
            level_obtained_reputation_score_multiplier: 1.0,
            clan_war_kill_message: false,
            giran_day_effect: 1,
            giran_night_effect: 1,
            pk_penalty_list: false,
            pk_penalty_list_minimum_count: 9,
            item_penalty_restore_adena: 100,
            item_penalty_restore_lcoin: 100,
            fortress_blood_oath_count: 1,
            fortress_update_frequency: 360,
            fortress_max_own_time: 168,
        }
    }
}

/// The `LevelUp*ReputationScore` keys, in band order.
const LEVEL_UP_REPUTATION_KEYS: [&str; 14] = [
    "LevelUp20And25ReputationScore",
    "LevelUp26And30ReputationScore",
    "LevelUp31And35ReputationScore",
    "LevelUp36And40ReputationScore",
    "LevelUp41And45ReputationScore",
    "LevelUp46And50ReputationScore",
    "LevelUp51And55ReputationScore",
    "LevelUp56And60ReputationScore",
    "LevelUp61And65ReputationScore",
    "LevelUp66And70ReputationScore",
    "LevelUp71And75ReputationScore",
    "LevelUp76And80ReputationScore",
    "LevelUp81And90ReputationScore",
    "LevelUp91PlusReputationScore",
];

impl FeatureConfig {
    /// The `LevelUp*ReputationScore` value for reaching `level`; 0 outside
    /// 20–120.
    pub fn level_up_reputation(&self, level: i32) -> i32 {
        let band = match level {
            20..=25 => 0,
            26..=80 => (level - 26) / 5 + 1,
            81..=90 => 12,
            91..=120 => 13,
            _ => return 0,
        };
        self.level_up_reputation_score[band as usize]
    }

    pub fn load_from(root: &str) -> Self {
        Self::from_parser(&PropertiesParser::load_rel(root, FEATURE_CONFIG_FILE))
    }

    pub fn from_parser(p: &PropertiesParser) -> Self {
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
            cs_tele_fee_ratio: p.get_int("CastleTeleportFunctionFeeRatio", 604_800_000) as i64,
            cs_tele_fee: [
                p.get_int("CastleTeleportFunctionFeeLvl1", 1000) as i64,
                p.get_int("CastleTeleportFunctionFeeLvl2", 10000) as i64,
            ],
            cs_support_fee_ratio: p.get_int("CastleSupportFunctionFeeRatio", 604_800_000) as i64,
            cs_support_fee: [
                p.get_int("CastleSupportFeeLvl1", 49000) as i64,
                p.get_int("CastleSupportFeeLvl2", 120_000) as i64,
            ],
            cs_mpreg_fee_ratio: p.get_int("CastleMpRegenerationFunctionFeeRatio", 604_800_000)
                as i64,
            cs_mpreg_fee: [
                p.get_int("CastleMpRegenerationFeeLvl1", 45000) as i64,
                p.get_int("CastleMpRegenerationFeeLvl2", 65000) as i64,
            ],
            cs_hpreg_fee_ratio: p.get_int("CastleHpRegenerationFunctionFeeRatio", 604_800_000)
                as i64,
            cs_hpreg_fee: [
                p.get_int("CastleHpRegenerationFeeLvl1", 12000) as i64,
                p.get_int("CastleHpRegenerationFeeLvl2", 20000) as i64,
            ],
            cs_expreg_fee_ratio: p.get_int("CastleExpRegenerationFunctionFeeRatio", 604_800_000)
                as i64,
            cs_expreg_fee: [
                p.get_int("CastleExpRegenerationFeeLvl1", 63000) as i64,
                p.get_int("CastleExpRegenerationFeeLvl2", 70000) as i64,
            ],
            door_upgrade_price: [
                [
                    p.get_int("OuterDoorUpgradePriceLvl2", 3_000_000) as i64,
                    p.get_int("OuterDoorUpgradePriceLvl3", 4_000_000) as i64,
                    p.get_int("OuterDoorUpgradePriceLvl5", 5_000_000) as i64,
                ],
                [
                    p.get_int("InnerDoorUpgradePriceLvl2", 750_000) as i64,
                    p.get_int("InnerDoorUpgradePriceLvl3", 900_000) as i64,
                    p.get_int("InnerDoorUpgradePriceLvl5", 1_000_000) as i64,
                ],
                [
                    p.get_int("WallUpgradePriceLvl2", 1_600_000) as i64,
                    p.get_int("WallUpgradePriceLvl3", 1_800_000) as i64,
                    p.get_int("WallUpgradePriceLvl5", 2_000_000) as i64,
                ],
            ],
            trap_upgrade_price: [
                p.get_int("TrapUpgradePriceLvl1", 3_000_000) as i64,
                p.get_int("TrapUpgradePriceLvl2", 4_000_000) as i64,
                p.get_int("TrapUpgradePriceLvl3", 5_000_000) as i64,
                p.get_int("TrapUpgradePriceLvl4", 6_000_000) as i64,
            ],
            siege_hour_list: {
                let raw = p.get_string("SiegeHourList", "");
                let hrs: Vec<u32> = raw
                    .split(',')
                    .filter_map(|h| h.trim().parse().ok())
                    .collect();
                if hrs.is_empty() {
                    d.siege_hour_list.clone()
                } else {
                    hrs
                }
            },
            take_castle_points: p.get_int("TakeCastlePoints", d.take_castle_points),
            castle_defended_points: p.get_int("CastleDefendedPoints", d.castle_defended_points),
            loose_castle_points: p.get_int("LooseCastlePoints", d.loose_castle_points),
            take_fort_points: p.get_int("TakeFortPoints", d.take_fort_points),
            loose_fort_points: p.get_int("LooseFortPoints", d.loose_fort_points),
            reputation_score_per_kill: p
                .get_int("ReputationScorePerKill", d.reputation_score_per_kill),
            create_royal_guard_cost: p.get_int("CreateRoyalGuardCost", d.create_royal_guard_cost),
            create_knight_unit_cost: p.get_int("CreateKnightUnitCost", d.create_knight_unit_cost),
            reinforce_knight_unit_cost: p
                .get_int("ReinforceKnightUnitCost", d.reinforce_knight_unit_cost),
            level_up_reputation_score: {
                let mut scores = d.level_up_reputation_score;
                for (score, key) in scores.iter_mut().zip(LEVEL_UP_REPUTATION_KEYS) {
                    *score = p.get_int(key, *score);
                }
                scores
            },
            level_obtained_reputation_score_multiplier: p.get_float(
                "LevelObtainedReputationScoreMultiplier",
                d.level_obtained_reputation_score_multiplier as f32,
            ) as f64,
            clan_war_kill_message: p.get_bool("ClanWarKillMessage", d.clan_war_kill_message),
            fortress_blood_oath_count: p
                .get_int("FortressBloodOathCount", d.fortress_blood_oath_count),
            fortress_update_frequency: p.get_int(
                "FortressPeriodicUpdateFrequency",
                d.fortress_update_frequency,
            ),
            fortress_max_own_time: p.get_int("FortressMaximumOwnTime", d.fortress_max_own_time),
            giran_day_effect: giran_effect(&p.get_string("GiranDayEffect", "")),
            giran_night_effect: giran_effect(&p.get_string("GiranNightEffect", "")),
            pk_penalty_list: p.get_bool("PkPenaltyList", d.pk_penalty_list),
            pk_penalty_list_minimum_count: p
                .get_int("PkPenaltyMinimumCount", d.pk_penalty_list_minimum_count),
            item_penalty_restore_adena: p
                .get_int("PkPenaltyRestoreAdenaCost", d.item_penalty_restore_adena),
            item_penalty_restore_lcoin: p
                .get_int("PkPenaltyRestoreLCoinCost", d.item_penalty_restore_lcoin),
        }
    }
}

#[cfg(test)]
mod row14_tests {
    use super::*;

    /// The clan-reputation block added for row 14, held to the shipped file.
    #[test]
    fn the_reputation_block_matches_the_shipped_ini() {
        let f = FeatureConfig::load_from(crate::data::DIST_GAME);
        assert_eq!(f.siege_hour_list, vec![16]);
        assert_eq!(f.take_castle_points, 1500);
        assert_eq!(f.castle_defended_points, 750);
        assert_eq!(f.loose_castle_points, 3000);
        assert_eq!((f.take_fort_points, f.loose_fort_points), (200, 0));
        assert_eq!(
            (
                f.fortress_blood_oath_count,
                f.fortress_update_frequency,
                f.fortress_max_own_time
            ),
            (0, 360, 168)
        );
        assert_eq!(f.reputation_score_per_kill, 1);
        assert_eq!(f.create_royal_guard_cost, 5000);
        assert_eq!(f.create_knight_unit_cost, 10_000);
        assert_eq!(f.reinforce_knight_unit_cost, 5000);
        assert_eq!(
            f.level_up_reputation_score,
            FeatureConfig::default().level_up_reputation_score
        );
        assert_eq!(f.level_obtained_reputation_score_multiplier, 1.0);
        assert!(!f.clan_war_kill_message);
        assert_eq!((f.giran_day_effect, f.giran_night_effect), (1, 4));
        assert_eq!(
            (20..=26)
                .map(|l| f.level_up_reputation(l))
                .collect::<Vec<_>>(),
            vec![4, 4, 4, 4, 4, 4, 8]
        );
        assert_eq!(
            [19, 75, 76, 80, 81, 90, 91, 120, 121].map(|l| f.level_up_reputation(l)),
            [0, 75, 90, 90, 120, 120, 150, 150, 0]
        );
    }
}

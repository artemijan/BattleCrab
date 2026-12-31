use rustc_hash::FxHashMap;

use commons::config::{PropertiesParser, list_entry};
use commons::number::ToNumber;

pub const RATES_CONFIG_FILE: &str = "config/Rates.ini";

#[derive(Debug, Clone)]
pub struct RatesConfig {
    pub rate_xp: f64,
    pub rate_sp: f64,
    /// -1 in the ini means `RateXp`, resolved at load, so this field never
    /// holds -1.
    pub rate_karma_lost: f64,
    pub rate_raidboss_points: f64,
    pub rate_siege_guards_price: f64,
    pub rate_karma_exp_lost: f64,
    pub pet_xp_rate: f64,
    pub sin_eater_xp_rate: f64,
    /// A negative ini value is replaced at load by the matching non-instance
    /// rate.
    pub rate_instance_xp: f64,
    pub rate_instance_sp: f64,
    pub rate_instance_party_xp: f64,
    pub rate_instance_party_sp: f64,
    pub rate_extractable: f64,
    pub use_quest_reward_multipliers: bool,
    pub rate_quest_reward_potion: f64,
    pub rate_quest_reward_scroll: f64,
    pub rate_quest_reward_recipe: f64,
    pub rate_quest_reward_material: f64,
    pub herb_drop_amount_multiplier: f64,
    pub herb_drop_chance_multiplier: f64,
    pub lucky_chance_multiplier: f64,
    pub drop_max_occurrences_raidboss: i32,
    pub event_item_max_level_difference: i32,
    pub monster_exp_max_level_difference: i32,
    pub boss_drop_enable: bool,
    pub boss_drop_min_level: i32,
    pub boss_drop_max_level: i32,
    pub boss_drop_list: Vec<(i32, i64, i64, f64)>,
    pub pet_food_rate: i32,
    pub rate_drop_manor: i32,
    pub rate_party_xp: f64,
    pub rate_party_sp: f64,

    pub death_drop_chance_multiplier: f64,
    pub death_drop_amount_multiplier: f64,
    /// The per-item drop overrides do not apply to spoil.
    pub spoil_drop_chance_multiplier: f64,
    pub spoil_drop_amount_multiplier: f64,
    pub drop_chance_by_id: FxHashMap<i32, f64>,
    pub drop_amount_by_id: FxHashMap<i32, f64>,
    pub raid_drop_chance_multiplier: f64,
    pub raid_drop_amount_multiplier: f64,

    pub drop_max_occurrences_normal: i32,

    pub quest_item_drop_amount_multiplier: f64,
    pub rate_quest_reward: f64,
    pub rate_quest_reward_adena: f64,
    pub rate_quest_reward_xp: f64,
    pub rate_quest_reward_sp: f64,
    pub rate_quest_reward_fp: f64,

    /// Full drop chance while `mobLevel - playerLevel >= -minDiff`, scaling
    /// linearly down to `minGapChance`% at `-maxDiff`.
    pub drop_adena_min_level_difference: i32,
    pub drop_adena_max_level_difference: i32,
    pub drop_adena_min_level_gap_chance: f64,
    pub drop_item_min_level_difference: i32,
    pub drop_item_max_level_difference: i32,
    pub drop_item_min_level_gap_chance: f64,

    pub rate_vitality_exp_multiplier: f64,
    pub rate_vitality_gain: f64,
    pub rate_vitality_lost: f64,
    pub player_drop_limit: i32,
    pub player_rate_drop: i32,
    pub player_rate_drop_item: i32,
    pub player_rate_drop_equip: i32,
    pub player_rate_drop_equip_weapon: i32,
    pub karma_drop_limit: i32,
    pub karma_rate_drop: i32,
    pub karma_rate_drop_item: i32,
    pub karma_rate_drop_equip: i32,
    pub karma_rate_drop_equip_weapon: i32,
    pub karma_pk_limit: i32,
    /// Must stay sorted: the drop filter binary-searches it.
    pub karma_nondroppable_items: Vec<i32>,
    pub karma_nondroppable_pet_items: Vec<i32>,
    pub vitality_max_items_allowed: i32,
}

impl Default for RatesConfig {
    fn default() -> Self {
        Self {
            rate_xp: 1.0,
            rate_sp: 1.0,
            rate_karma_lost: 1.0,
            rate_raidboss_points: 1.0,
            rate_siege_guards_price: 1.0,
            rate_karma_exp_lost: 1.0,
            pet_xp_rate: 1.0,
            sin_eater_xp_rate: 1.0,
            rate_instance_xp: 1.0,
            rate_instance_sp: 1.0,
            rate_instance_party_xp: 1.0,
            rate_instance_party_sp: 1.0,
            rate_extractable: 1.0,
            use_quest_reward_multipliers: false,
            rate_quest_reward_potion: 1.0,
            rate_quest_reward_scroll: 1.0,
            rate_quest_reward_recipe: 1.0,
            rate_quest_reward_material: 1.0,
            herb_drop_amount_multiplier: 1.0,
            herb_drop_chance_multiplier: 1.0,
            lucky_chance_multiplier: 1.0,
            drop_max_occurrences_raidboss: 1,
            event_item_max_level_difference: 9,
            monster_exp_max_level_difference: 11,
            boss_drop_enable: false,
            boss_drop_min_level: 40,
            boss_drop_max_level: 999,
            boss_drop_list: vec![(4356, 1, 2, 100.0)],
            pet_food_rate: 1,
            rate_drop_manor: 1,
            rate_party_xp: 1.0,
            rate_party_sp: 1.0,
            death_drop_chance_multiplier: 1.0,
            death_drop_amount_multiplier: 1.0,
            spoil_drop_chance_multiplier: 1.0,
            spoil_drop_amount_multiplier: 1.0,
            drop_chance_by_id: FxHashMap::default(),
            drop_amount_by_id: FxHashMap::default(),
            raid_drop_chance_multiplier: 1.0,
            raid_drop_amount_multiplier: 1.0,
            drop_max_occurrences_normal: 2,
            quest_item_drop_amount_multiplier: 1.0,
            rate_quest_reward: 1.0,
            rate_quest_reward_adena: 1.0,
            rate_quest_reward_xp: 1.0,
            rate_quest_reward_sp: 1.0,
            rate_quest_reward_fp: 1.0,
            drop_adena_min_level_difference: 8,
            drop_adena_max_level_difference: 15,
            drop_adena_min_level_gap_chance: 10.0,
            drop_item_min_level_difference: 5,
            drop_item_max_level_difference: 10,
            drop_item_min_level_gap_chance: 10.0,
            rate_vitality_exp_multiplier: 2.0,
            rate_vitality_gain: 1.0,
            rate_vitality_lost: 1.0,
            vitality_max_items_allowed: 999,
            player_drop_limit: 0,
            player_rate_drop: 0,
            player_rate_drop_item: 0,
            player_rate_drop_equip: 0,
            player_rate_drop_equip_weapon: 0,
            karma_drop_limit: 0,
            karma_rate_drop: 0,
            karma_rate_drop_item: 0,
            karma_rate_drop_equip: 0,
            karma_rate_drop_equip_weapon: 0,
            karma_pk_limit: 4,
            karma_nondroppable_items: Vec::new(),
            karma_nondroppable_pet_items: Vec::new(),
        }
    }
}

impl RatesConfig {
    #[must_use]
    pub fn load() -> Self {
        Self::load_from("")
    }

    #[must_use]
    pub fn load_from(root: &str) -> Self {
        Self::from_parsers(
            &PropertiesParser::load_rel(root, RATES_CONFIG_FILE),
            &PropertiesParser::load_rel(root, super::pvp::PVP_CONFIG_FILE),
        )
    }

    #[must_use]
    pub fn from_parsers(p: &PropertiesParser, pvp: &PropertiesParser) -> Self {
        let d = Self::default();
        let or_base = |raw: f32, base_key: &str| {
            if raw < 0.0 {
                f64::from(p.get_float(base_key, 1.0))
            } else {
                f64::from(raw)
            }
        };
        Self {
            rate_xp: f64::from(p.get_float("RateXp", 1.0)),
            rate_sp: f64::from(p.get_float("RateSp", 1.0)),
            rate_karma_lost: {
                let raw = f64::from(p.get_float("RateKarmaLost", -1.0));
                #[expect(clippy::float_cmp, reason = "exactly -1 in the file, as Java compares it")]
                let as_rate_xp = raw == -1.0;
                if as_rate_xp {
                    f64::from(p.get_float("RateXp", 1.0))
                } else {
                    raw
                }
            },
            rate_raidboss_points: f64::from(p.get_float("RateRaidbossPointsReward", 1.0)),
            rate_siege_guards_price: f64::from(p.get_float("RateSiegeGuardsPrice", 1.0)),
            rate_karma_exp_lost: f64::from(p.get_float("RateKarmaExpLost", 1.0)),
            pet_xp_rate: f64::from(p.get_float("PetXpRate", 1.0)),
            sin_eater_xp_rate: f64::from(p.get_float("SinEaterXpRate", 1.0)),
            rate_instance_xp: or_base(p.get_float("RateInstanceXp", -1.0), "RateXp"),
            rate_instance_sp: or_base(p.get_float("RateInstanceSp", -1.0), "RateSp"),
            rate_instance_party_xp: or_base(p.get_float("RateInstancePartyXp", -1.0), "RatePartyXp"),
            rate_instance_party_sp: or_base(p.get_float("RateInstancePartySp", -1.0), "RatePartySp"),
            rate_extractable: f64::from(p.get_float("RateExtractable", 1.0)),
            use_quest_reward_multipliers: p.get_bool("UseQuestRewardMultipliers", false),
            rate_quest_reward_potion: f64::from(p.get_float("RateQuestRewardPotion", 1.0)),
            rate_quest_reward_scroll: f64::from(p.get_float("RateQuestRewardScroll", 1.0)),
            rate_quest_reward_recipe: f64::from(p.get_float("RateQuestRewardRecipe", 1.0)),
            rate_quest_reward_material: f64::from(p.get_float("RateQuestRewardMaterial", 1.0)),
            herb_drop_amount_multiplier: f64::from(p.get_float("HerbDropAmountMultiplier", 1.0)),
            herb_drop_chance_multiplier: f64::from(p.get_float("HerbDropChanceMultiplier", 1.0)),
            lucky_chance_multiplier: f64::from(p.get_float("LuckyChanceMultiplier", 1.0)),
            drop_max_occurrences_raidboss: p.get_int("DropMaxOccurrencesRaidboss", 1),
            event_item_max_level_difference: p.get_int("EventItemMaxLevelDifference", 9),
            monster_exp_max_level_difference: p.get_int("MonsterExpMaxLevelDifference", 11),
            boss_drop_enable: p.get_bool("BossDropEnable", false),
            boss_drop_min_level: p.get_int("BossDropMinLevel", 40),
            boss_drop_max_level: p.get_int("BossDropMaxLevel", 999),
            boss_drop_list: p
                .get_string("BossDropList", "")
                .split(';')
                .filter_map(|e| {
                    let f: Vec<&str> = e.split(',').map(str::trim).collect();
                    match f[..] {
                        [id, lo, hi, ch] => Some((
                            list_entry("BossDropList", id)?,
                            list_entry("BossDropList", lo)?,
                            list_entry("BossDropList", hi)?,
                            list_entry("BossDropList", ch)?,
                        )),
                        _ => None,
                    }
                })
                .collect(),
            pet_food_rate: p.get_int("PetFoodRate", 1),
            rate_drop_manor: p.get_int("RateDropManor", 1),
            rate_party_xp: f64::from(p.get_float("RatePartyXp", 1.0)),
            rate_party_sp: f64::from(p.get_float("RatePartySp", 1.0)),
            death_drop_chance_multiplier: f64::from(p.get_float("DeathDropChanceMultiplier", 1.0)),
            death_drop_amount_multiplier: f64::from(p.get_float("DeathDropAmountMultiplier", 1.0)),
            spoil_drop_chance_multiplier: f64::from(p.get_float("SpoilDropChanceMultiplier", 1.0)),
            spoil_drop_amount_multiplier: f64::from(p.get_float("SpoilDropAmountMultiplier", 1.0)),
            raid_drop_chance_multiplier: f64::from(p.get_float("RaidDropChanceMultiplier", 1.0)),
            raid_drop_amount_multiplier: f64::from(p.get_float("RaidDropAmountMultiplier", 1.0)),
            drop_chance_by_id: parse_id_multiplier_list(
                &p.get_string("DropChanceMultiplierByItemId", ""),
            ),
            drop_amount_by_id: parse_id_multiplier_list(
                &p.get_string("DropAmountMultiplierByItemId", ""),
            ),
            drop_max_occurrences_normal: p
                .get_int("DropMaxOccurrencesNormal", d.drop_max_occurrences_normal),
            quest_item_drop_amount_multiplier: f64::from(p.get_float("QuestItemDropAmountMultiplier", 1.0)),
            rate_quest_reward: f64::from(p.get_float("RateQuestReward", 1.0)),
            rate_quest_reward_adena: f64::from(p.get_float("RateQuestRewardAdena", 1.0)),
            rate_quest_reward_xp: f64::from(p.get_float("RateQuestRewardXP", 1.0)),
            rate_quest_reward_sp: f64::from(p.get_float("RateQuestRewardSP", 1.0)),
            rate_quest_reward_fp: f64::from(p.get_float("RateQuestRewardFP", 1.0)),
            drop_adena_min_level_difference: p.get_int("DropAdenaMinLevelDifference", 8),
            drop_adena_max_level_difference: p.get_int("DropAdenaMaxLevelDifference", 15),
            drop_adena_min_level_gap_chance: f64::from(p.get_float("DropAdenaMinLevelGapChance", 10.0)),
            drop_item_min_level_difference: p.get_int("DropItemMinLevelDifference", 5),
            drop_item_max_level_difference: p.get_int("DropItemMaxLevelDifference", 10),
            drop_item_min_level_gap_chance: f64::from(p.get_float("DropItemMinLevelGapChance", 10.0)),
            rate_vitality_exp_multiplier: f64::from(p.get_float(
                "RateVitalityExpMultiplier",
                d.rate_vitality_exp_multiplier.to_f32(),
            )),
            rate_vitality_gain: f64::from(p.get_float("RateVitalityGain", d.rate_vitality_gain.to_f32())),
            rate_vitality_lost: f64::from(p.get_float("RateVitalityLost", d.rate_vitality_lost.to_f32())),
            vitality_max_items_allowed: p
                .get_int("VitalityMaxItemsAllowed", d.vitality_max_items_allowed),
            player_drop_limit: p.get_int("PlayerDropLimit", d.player_drop_limit),
            player_rate_drop: p.get_int("PlayerRateDrop", d.player_rate_drop),
            player_rate_drop_item: p.get_int("PlayerRateDropItem", d.player_rate_drop_item),
            player_rate_drop_equip: p.get_int("PlayerRateDropEquip", d.player_rate_drop_equip),
            player_rate_drop_equip_weapon: p
                .get_int("PlayerRateDropEquipWeapon", d.player_rate_drop_equip_weapon),
            karma_drop_limit: p.get_int("KarmaDropLimit", d.karma_drop_limit),
            karma_rate_drop: p.get_int("KarmaRateDrop", d.karma_rate_drop),
            karma_rate_drop_item: p.get_int("KarmaRateDropItem", d.karma_rate_drop_item),
            karma_rate_drop_equip: p.get_int("KarmaRateDropEquip", d.karma_rate_drop_equip),
            karma_rate_drop_equip_weapon: p
                .get_int("KarmaRateDropEquipWeapon", d.karma_rate_drop_equip_weapon),
            karma_pk_limit: pvp.get_int("MinimumPKRequiredToDrop", d.karma_pk_limit),
            karma_nondroppable_items: sorted_ids(
                &pvp.get_string(
                    "ListOfNonDroppableItems",
                    "57,1147,425,1146,461,10,2368,7,6,2370,2369,6842,6611,6612,6613,6614,6615,6616,6617,6618,6619,6620,6621,7694,8181,5575,7694,9388,9389,9390",
                ),
            ),
            karma_nondroppable_pet_items: sorted_ids(
                &pvp.get_string(
                    "ListOfPetItems",
                    "2375,3500,3501,3502,4422,4423,4424,4425,6648,6649,6650,9882",
                ),
            ),
        }
    }
}

pub(crate) fn parse_id_multiplier_list(raw: &str) -> FxHashMap<i32, f64> {
    let mut out = FxHashMap::default();
    for entry in raw.split(';') {
        let mut it = entry.split(',');
        if let (Some(id), Some(mult)) = (it.next(), it.next())
            && let Some(id) = list_entry("a drop multiplier list", id)
            && let Ok(mult) = mult.trim().parse()
        {
            out.insert(id, mult);
        }
    }
    out
}

fn sorted_ids(raw: &str) -> Vec<i32> {
    let mut ids: Vec<i32> = raw
        .split(',')
        .filter_map(|id| list_entry("ListOfPetItems / ListOfNonDroppableItems", id))
        .collect();
    ids.sort_unstable();
    ids
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rates(rates: &str, pvp: &str) -> RatesConfig {
        RatesConfig::from_parsers(
            &PropertiesParser::from_content("Rates.ini", rates),
            &PropertiesParser::from_content("PVP.ini", pvp),
        )
    }

    #[test]
    fn a_rate_of_minus_one_falls_back_to_its_ordinary_rate() {
        const BASE: &str = "RateXp = 3\nRateSp = 4\nRatePartyXp = 5\nRatePartySp = 6\n";
        let read = |raw: &str| {
            let r = rates(
                &format!(
                    "{BASE}RateKarmaLost = {raw}\n\
                     RateInstanceXp = {raw}\nRateInstanceSp = {raw}\n\
                     RateInstancePartyXp = {raw}\nRateInstancePartySp = {raw}\n"
                ),
                "",
            );
            [
                r.rate_karma_lost,
                r.rate_instance_xp,
                r.rate_instance_sp,
                r.rate_instance_party_xp,
                r.rate_instance_party_sp,
            ]
        };
        assert_eq!(read("-1"), [3.0, 3.0, 4.0, 5.0, 6.0]);
        assert_eq!(read("2"), [2.0; 5], "any other rate is its own");
    }

    #[test]
    fn the_boss_drop_list_skips_short_entries() {
        let r = rates("BossDropList = 57,1,2,50; 5575, 3,4, 7.5;8,9;\n", "");
        assert_eq!(r.boss_drop_list, vec![(57, 1, 2, 50.0), (5575, 3, 4, 7.5)]);
    }

    #[test]
    fn the_non_droppable_lists_are_parsed_and_sorted() {
        let r = rates(
            "",
            "ListOfNonDroppableItems = 30, 10,x,20\nListOfPetItems = 5,4\n",
        );
        assert_eq!(r.karma_nondroppable_items, vec![10, 20, 30]);
        assert_eq!(r.karma_nondroppable_pet_items, vec![4, 5]);
    }
}

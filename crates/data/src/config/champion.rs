use commons::config::{IniSection, PropertiesParser, list_entry};
use commons::number::ToNumber;

pub type ItemHolder = (i32, i64);

#[derive(Debug, Clone)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "the on/off keys of ChampionMonsters.ini"
)]
pub struct ChampionConfig {
    pub enable: bool,
    pub passive: bool,
    pub frequency: i32,
    pub title: String,
    pub aura: bool,
    pub min_level: i32,
    pub max_level: i32,
    /// A divisor of incoming damage, not an HP multiplier; 0 disables it.
    pub hp: i32,
    pub hp_regen: f64,
    pub rewards_exp_sp: f64,
    pub rewards_chance: f64,
    pub rewards_amount: f64,
    /// The chance multiplier applies only when adena has a per-id drop rate.
    pub adenas_rewards_chance: f64,
    pub adenas_rewards_amount: f64,
    pub atk: f64,
    pub spd_atk: f64,
    /// Percent chances that suppress the reward item when the champion is below
    /// or above the killer's level, despite what the ini comment says.
    pub reward_lower_level_item_chance: i32,
    pub reward_higher_level_item_chance: i32,
    pub reward_items: Vec<ItemHolder>,
    pub enable_vitality: bool,
    pub enable_in_instances: bool,
}

impl Default for ChampionConfig {
    fn default() -> Self {
        Self {
            enable: false,
            passive: false,
            frequency: 0,
            title: "Champion".to_string(),
            aura: true,
            min_level: 20,
            max_level: 60,
            hp: 7,
            hp_regen: 1.0,
            rewards_exp_sp: 8.0,
            rewards_chance: 8.0,
            rewards_amount: 1.0,
            adenas_rewards_chance: 1.0,
            adenas_rewards_amount: 1.0,
            atk: 1.0,
            spd_atk: 1.0,
            reward_lower_level_item_chance: 0,
            reward_higher_level_item_chance: 0,
            reward_items: vec![(4356, 10)],
            enable_vitality: false,
            enable_in_instances: false,
        }
    }
}

impl ChampionConfig {
    #[must_use]
    pub fn uses_vitality_rate(&self, champion: bool) -> bool {
        !champion || self.enable_vitality
    }

    /// Each chance suppresses the reward when the champion is below or above
    /// the killer's level; equal levels always pay. `roll` is 0..100 and
    /// matters only in the matching case.
    #[must_use]
    pub fn suppresses_reward_items(&self, victim_level: i32, killer_level: i32, roll: i32) -> bool {
        if victim_level < killer_level {
            return roll < self.reward_lower_level_item_chance;
        }
        if victim_level > killer_level {
            return roll < self.reward_higher_level_item_chance;
        }
        false
    }
}

impl IniSection for ChampionConfig {
    const FILE: &'static str = "config/Custom/ChampionMonsters.ini";

    fn from_parser(p: &PropertiesParser) -> Self {
        let d = Self::default();
        Self {
            enable: p.get_bool("ChampionEnable", d.enable),
            passive: p.get_bool("ChampionPassive", d.passive),
            frequency: p.get_int("ChampionFrequency", d.frequency),
            title: p.get_string("ChampionTitle", &d.title),
            aura: p.get_bool("ChampionAura", d.aura),
            min_level: p.get_int("ChampionMinLevel", d.min_level),
            max_level: p.get_int("ChampionMaxLevel", d.max_level),
            hp: p.get_int("ChampionHp", d.hp),
            hp_regen: f64::from(p.get_float("ChampionHpRegen", d.hp_regen.to_f32())),
            rewards_exp_sp: f64::from(
                p.get_float("ChampionRewardsExpSp", d.rewards_exp_sp.to_f32()),
            ),
            rewards_chance: f64::from(
                p.get_float("ChampionRewardsChance", d.rewards_chance.to_f32()),
            ),
            rewards_amount: f64::from(
                p.get_float("ChampionRewardsAmount", d.rewards_amount.to_f32()),
            ),
            adenas_rewards_chance: f64::from(p.get_float(
                "ChampionAdenasRewardsChance",
                d.adenas_rewards_chance.to_f32(),
            )),
            adenas_rewards_amount: f64::from(p.get_float(
                "ChampionAdenasRewardsAmount",
                d.adenas_rewards_amount.to_f32(),
            )),
            atk: f64::from(p.get_float("ChampionAtk", d.atk.to_f32())),
            spd_atk: f64::from(p.get_float("ChampionSpdAtk", d.spd_atk.to_f32())),
            reward_lower_level_item_chance: p.get_int(
                "ChampionRewardLowerLvlItemChance",
                d.reward_lower_level_item_chance,
            ),
            reward_higher_level_item_chance: p.get_int(
                "ChampionRewardHigherLvlItemChance",
                d.reward_higher_level_item_chance,
            ),
            reward_items: parse_reward_items(&p.get_string("ChampionRewardItems", "4356,10")),
            enable_vitality: p.get_bool("ChampionEnableVitality", d.enable_vitality),
            enable_in_instances: p.get_bool("ChampionEnableInInstances", d.enable_in_instances),
        }
    }
}

fn parse_reward_items(raw: &str) -> Vec<ItemHolder> {
    raw.split(';')
        .filter(|s| !s.trim().is_empty())
        .filter_map(|s| {
            let mut parts = s.split(',');
            let id = list_entry("ChampionRewardItems", parts.next()?)?;
            let count = list_entry("ChampionRewardItems", parts.next()?)?;
            Some((id, count))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reward_items_parse_and_skip_broken_segments() {
        for (raw, expected, why) in [
            (
                "6393,1;57,5000",
                vec![(6393, 1), (57, 5000)],
                "several pairs",
            ),
            ("6393,1;", vec![(6393, 1)], "a trailing `;` costs nothing"),
            (
                "nonsense;57,10",
                vec![(57, 10)],
                "a broken segment is skipped",
            ),
            ("", vec![], "an empty list"),
        ] {
            assert_eq!(parse_reward_items(raw), expected, "{why}: {raw:?}");
        }
    }

    #[test]
    fn reward_item_suppression_keeps_javas_inverted_polarity() {
        let c = ChampionConfig {
            reward_lower_level_item_chance: 0,
            reward_higher_level_item_chance: 100,
            ..Default::default()
        };
        assert!(!c.suppresses_reward_items(30, 40, 0));
        assert!(!c.suppresses_reward_items(30, 40, 99));
        assert!(c.suppresses_reward_items(40, 30, 0));
        assert!(c.suppresses_reward_items(40, 30, 99));
        assert!(!c.suppresses_reward_items(35, 35, 0));
    }

    #[test]
    fn vitality_rate_follows_java() {
        let mut c = ChampionConfig::default();
        assert!(c.uses_vitality_rate(false), "a normal mob always consumes");
        assert!(
            !c.uses_vitality_rate(true),
            "a champion does not, with the flag off"
        );
        c.enable_vitality = true;
        assert!(c.uses_vitality_rate(true), "…and does with it on");
    }
}

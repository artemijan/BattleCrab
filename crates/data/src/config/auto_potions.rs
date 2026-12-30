//! `Custom/AutoPotions.ini` — the `.apon` / `.apoff` self-healing loop: once a
//! second, top the player up from their own potions when HP/CP/MP drops below a
//! threshold.
//!
//! **Enabled on this dist** (`AutoPotionsEnabled = True`), which is what pulls
//! it inside the scope gate. See `docs/SCOPE.md`.

use commons::config::PropertiesParser;

pub const AUTO_POTIONS_CONFIG_FILE: &str = "config/Custom/AutoPotions.ini";

/// One of the three pools the loop watches.
#[derive(Debug, Clone, Default)]
pub struct AutoPotionPool {
    pub enabled: bool,
    /// Below this percentage of the pool's maximum, drink.
    pub percentage: i32,
    /// Candidate item ids **in order**: Java takes the first one the player
    /// actually carries, so the list is a preference ranking.
    pub item_ids: Vec<i32>,
}

impl AutoPotionPool {
    fn from_parser(p: &PropertiesParser, enable_key: &str, pct_key: &str, ids_key: &str) -> Self {
        Self {
            enabled: p.get_bool(enable_key, false),
            percentage: p.get_int(pct_key, 0),
            item_ids: p
                .get_string(ids_key, "")
                .split(',')
                .filter_map(|id| id.trim().parse().ok())
                .collect(),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct AutoPotionsConfig {
    /// `AutoPotionsEnabled` — the master gate; Java registers the voiced
    /// command only when it is on.
    pub enabled: bool,
    /// `AutoPotionsInOlympiad` (**false** here) — otherwise a player in a match
    /// is dropped from the loop rather than merely skipped.
    pub in_olympiad: bool,
    /// `AutoPotionMinimumLevel` (1) — checked when the command is *typed*, not
    /// on the tick, so a lower-level character who somehow joined keeps going.
    pub minimum_level: i32,
    pub cp: AutoPotionPool,
    pub hp: AutoPotionPool,
    pub mp: AutoPotionPool,
}

impl AutoPotionsConfig {
    pub fn load_from(root: &str) -> Self {
        Self::from_parser(&PropertiesParser::load_rel(root, AUTO_POTIONS_CONFIG_FILE))
    }

    pub fn from_parser(p: &PropertiesParser) -> Self {
        Self {
            enabled: p.get_bool("AutoPotionsEnabled", false),
            in_olympiad: p.get_bool("AutoPotionsInOlympiad", false),
            minimum_level: p.get_int("AutoPotionMinimumLevel", 1),
            cp: AutoPotionPool::from_parser(
                p,
                "AutoCpEnabled",
                "AutoCpPercentage",
                "AutoCpItemIds",
            ),
            hp: AutoPotionPool::from_parser(
                p,
                "AutoHpEnabled",
                "AutoHpPercentage",
                "AutoHpItemIds",
            ),
            mp: AutoPotionPool::from_parser(
                p,
                "AutoMpEnabled",
                "AutoMpPercentage",
                "AutoMpItemIds",
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The order of the ids is a preference ranking, so it has to survive the
    /// parse, and each pool reads its own keys.
    #[test]
    fn each_pool_keeps_its_item_ids_in_file_order() {
        let cfg = AutoPotionsConfig::from_parser(&PropertiesParser::from_content(
            "AutoPotions.ini",
            "AutoHpEnabled = True\nAutoHpPercentage = 70\nAutoHpItemIds = 30, 10,x,20\n\
             AutoCpPercentage = 60\nAutoCpItemIds = 5,4\n\
             AutoMpPercentage = 50\nAutoMpItemIds = 9\n",
        ));
        assert_eq!(
            cfg.hp.item_ids,
            vec![30, 10, 20],
            "file order, junk skipped"
        );
        assert_eq!(cfg.cp.item_ids, vec![5, 4]);
        assert_eq!(cfg.mp.item_ids, vec![9]);
        assert_eq!(
            (cfg.hp.percentage, cfg.cp.percentage, cfg.mp.percentage),
            (70, 60, 50)
        );
        assert!(cfg.hp.enabled && !cfg.cp.enabled && !cfg.mp.enabled);
    }
}

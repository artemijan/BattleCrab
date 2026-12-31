use commons::config::{IniSection, PropertiesParser};

#[derive(Debug, Clone, Default)]
pub struct AutoPotionPool {
    pub enabled: bool,
    pub percentage: i32,
    /// In order of preference: the first one the player carries is used.
    pub item_ids: Vec<i32>,
}

impl AutoPotionPool {
    fn from_parser(p: &PropertiesParser, enable_key: &str, pct_key: &str, ids_key: &str) -> Self {
        Self {
            enabled: p.get_bool(enable_key, false),
            percentage: p.get_int(pct_key, 0),
            item_ids: p.get_list(ids_key, "", ','),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct AutoPotionsConfig {
    pub enabled: bool,
    pub in_olympiad: bool,
    /// Checked when the command is typed, not on the tick.
    pub minimum_level: i32,
    pub cp: AutoPotionPool,
    pub hp: AutoPotionPool,
    pub mp: AutoPotionPool,
}

impl IniSection for AutoPotionsConfig {
    const FILE: &'static str = "config/Custom/AutoPotions.ini";

    fn from_parser(p: &PropertiesParser) -> Self {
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

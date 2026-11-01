//! The auto-play block of `General.ini` (Java `GeneralConfig`), which Essence
//! moved out of Salvation's `Custom/AutoPlay.ini`.
//!
//! The loops are shared with the native auto-play panel Essence drives by
//! packets; until that front end lands (E9) they still hang off Salvation's
//! `.play` voiced command and html panel. See `PLAN_G33_AUTO_PLAY.md`.

use std::collections::HashSet;

use commons::config::PropertiesParser;

pub const AUTO_PLAY_CONFIG_FILE: &str = super::general::GENERAL_CONFIG_FILE;

#[derive(Debug, Clone)]
pub struct AutoPlayConfig {
    /// `EnableAutoPlay` (True here) — the master gate.
    pub enabled: bool,
    /// `EnableAutoPotion` / `EnableAutoSkill` / `EnableAutoItem` — which of the
    /// three sub-panels the main page offers (all True here). They gate the
    /// *buttons*, so a disabled one simply cannot be configured.
    pub potion: bool,
    pub skill: bool,
    pub item: bool,
    /// `EnableAutoPetPotion` (True here) — the pet's auto-potion slot.
    pub pet_potion: bool,
    /// `AutoPlayAttackAction` (True here) — whether the Auto Attack action
    /// starts auto play.
    pub attack_action: bool,
    /// `ResumeAutoPlay` (**False** here) — whether logging in restarts a loop
    /// that was running at logout. The settings are restored either way.
    pub resume: bool,
    /// `AssistLeader` (**False** here) — a party member targets whatever the
    /// leader targets, and follows them when the leader has no target.
    pub assist_leader: bool,
    /// `IgnoredAutoPickItems` — ground items the pickup pass never takes
    /// (`8190, 8689` here: the two cursed weapons).
    pub ignored_pickup_items: HashSet<i32>,
}

impl Default for AutoPlayConfig {
    /// **Java's** defaults, which are not all `false`: the master gate and the
    /// sub-panels default to *on* (`getBoolean("EnableAutoPlay", true)` and
    /// friends), so a derived `Default` would silently disable them wherever
    /// the ini is absent — including every test world.
    fn default() -> Self {
        Self {
            enabled: true,
            potion: true,
            skill: true,
            item: true,
            pet_potion: true,
            attack_action: true,
            resume: false,
            assist_leader: false,
            ignored_pickup_items: HashSet::new(),
        }
    }
}

impl AutoPlayConfig {
    pub fn load_from(root: &str) -> Self {
        Self::from_parser(&PropertiesParser::load_rel(root, AUTO_PLAY_CONFIG_FILE))
    }

    pub fn from_parser(p: &PropertiesParser) -> Self {
        let d = Self::default();
        let ids = |key: &str| {
            p.get_string(key, "")
                .split(',')
                .filter_map(|v| v.trim().parse().ok())
                .collect()
        };
        Self {
            enabled: p.get_bool("EnableAutoPlay", d.enabled),
            potion: p.get_bool("EnableAutoPotion", d.potion),
            skill: p.get_bool("EnableAutoSkill", d.skill),
            item: p.get_bool("EnableAutoItem", d.item),
            pet_potion: p.get_bool("EnableAutoPetPotion", d.pet_potion),
            attack_action: p.get_bool("AutoPlayAttackAction", d.attack_action),
            resume: p.get_bool("ResumeAutoPlay", d.resume),
            assist_leader: p.get_bool("AssistLeader", d.assist_leader),
            ignored_pickup_items: ids("IgnoredAutoPickItems"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dist_values_load() {
        let cfg = AutoPlayConfig::load_from(crate::data::DIST_GAME);
        assert!(cfg.enabled, "EnableAutoPlay = True");
        assert!(cfg.potion && cfg.skill && cfg.item, "all three sub-panels");
        assert!(cfg.pet_potion, "EnableAutoPetPotion = True");
        assert!(cfg.attack_action, "AutoPlayAttackAction = True");
        assert!(!cfg.resume, "a logout stops the loop");
        assert!(!cfg.assist_leader, "party assist ships off");
        assert_eq!(
            cfg.ignored_pickup_items,
            HashSet::from([8190, 8689]),
            "IgnoredAutoPickItems = 8190, 8689"
        );
    }

    /// The code defaults have to be **Java's**, not `bool::default()` — the
    /// gate and the sub-panels are `true` when the ini is missing.
    #[test]
    fn the_sub_panels_default_on() {
        let d = AutoPlayConfig::default();
        assert!(d.enabled && d.potion && d.skill && d.item && d.pet_potion);
    }
}

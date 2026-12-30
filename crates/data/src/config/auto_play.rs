//! `Custom/AutoPlay.ini` — the `.play` auto-hunt panel and its loops.
//!
//! **This dist has no Classic auto-hunt packet family** (`ExClientPackets`
//! registers no `ExAutoPlay*` opcode); the whole feature hangs off a voiced
//! command and an html panel. See `PLAN_G33_AUTO_PLAY.md`.

use rustc_hash::FxHashSet;

use commons::config::PropertiesParser;

pub const AUTO_PLAY_CONFIG_FILE: &str = "config/Custom/AutoPlay.ini";

#[derive(Debug, Clone)]
pub struct AutoPlayConfig {
    /// `EnableAutoPlay` (True here) — the master gate; Java registers the
    /// voiced command only when it is on.
    pub enabled: bool,
    /// `EnableAutoPotion` / `EnableAutoSkill` / `EnableAutoItem` — which of the
    /// three sub-panels the main page offers (all True here). They gate the
    /// *buttons*, so a disabled one simply cannot be configured.
    pub potion: bool,
    pub skill: bool,
    pub item: bool,
    /// `ResumeAutoPlay` (**False** here) — whether logging in restarts a loop
    /// that was running at logout. The settings are restored either way.
    pub resume: bool,
    /// `AssistLeader` (**False** here) — a party member targets whatever the
    /// leader targets, and follows them when the leader has no target.
    pub assist_leader: bool,
    /// `AutoPlayPremium` (True here) — restrict the feature to premium
    /// accounts.
    pub premium_only: bool,
    /// `DisabledSkillIds` / `DisabledItemIds` — both empty here.
    pub disabled_skills: FxHashSet<i32>,
    pub disabled_items: FxHashSet<i32>,
    /// `IgnoredAutoPickItems` — ground items the pickup pass never takes
    /// (`8190, 8689` here: the two cursed weapons).
    pub ignored_pickup_items: FxHashSet<i32>,
    /// `AutoPlayLoginMessage` — an announcement on login; empty here, and Java
    /// skips the packet entirely when it is.
    pub login_message: String,
}

impl Default for AutoPlayConfig {
    /// **Java's** defaults, which are not all `false`: the three sub-panels
    /// default to *on* (`getBoolean("EnableAutoPotion", true)` and friends), so
    /// a derived `Default` would silently disable them wherever the ini is
    /// absent — including every test world.
    fn default() -> Self {
        Self {
            enabled: false,
            potion: true,
            skill: true,
            item: true,
            resume: false,
            assist_leader: false,
            premium_only: false,
            disabled_skills: FxHashSet::default(),
            disabled_items: FxHashSet::default(),
            ignored_pickup_items: FxHashSet::default(),
            login_message: String::new(),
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
            resume: p.get_bool("ResumeAutoPlay", d.resume),
            assist_leader: p.get_bool("AssistLeader", d.assist_leader),
            premium_only: p.get_bool("AutoPlayPremium", d.premium_only),
            disabled_skills: ids("DisabledSkillIds"),
            disabled_items: ids("DisabledItemIds"),
            ignored_pickup_items: ids("IgnoredAutoPickItems"),
            login_message: p.get_string("AutoPlayLoginMessage", ""),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn id_lists_skip_blanks_and_junk() {
        let cfg = AutoPlayConfig::from_parser(&PropertiesParser::from_content(
            "AutoPlay.ini",
            "DisabledSkillIds = 42\nDisabledItemIds =\nIgnoredAutoPickItems = 10, x,, 20\n",
        ));
        assert_eq!(cfg.disabled_skills, FxHashSet::from_iter([42]), "one id");
        assert!(cfg.disabled_items.is_empty(), "an empty value is no id");
        assert_eq!(
            cfg.ignored_pickup_items,
            FxHashSet::from_iter([10, 20]),
            "spaces trimmed, junk and blanks skipped"
        );
    }

    /// The code defaults have to be **Java's**, not `bool::default()` — the
    /// three sub-panels are `true` when the ini is missing.
    #[test]
    fn the_sub_panels_default_on() {
        let d = AutoPlayConfig::default();
        assert!(d.potion && d.skill && d.item);
        assert!(!d.enabled, "but the feature itself is off");
    }
}

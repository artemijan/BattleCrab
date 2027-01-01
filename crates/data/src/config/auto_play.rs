use rustc_hash::FxHashSet;

use commons::config::{IniSection, PropertiesParser};

#[derive(Debug, Clone)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "the on/off keys of AutoPlay.ini"
)]
pub struct AutoPlayConfig {
    pub enabled: bool,
    pub potion: bool,
    pub skill: bool,
    pub item: bool,
    pub resume: bool,
    pub assist_leader: bool,
    pub short_range: i32,
    pub long_range: i32,
    pub premium_only: bool,
    pub disabled_skills: FxHashSet<i32>,
    pub disabled_items: FxHashSet<i32>,
    pub ignored_pickup_items: FxHashSet<i32>,
    pub login_message: String,
}

impl Default for AutoPlayConfig {
    /// Not all `false`: the three sub-panels default to on, also where the ini
    /// is absent.
    fn default() -> Self {
        Self {
            enabled: false,
            potion: true,
            skill: true,
            item: true,
            resume: false,
            assist_leader: false,
            short_range: 600,
            long_range: 1400,
            premium_only: false,
            disabled_skills: FxHashSet::default(),
            disabled_items: FxHashSet::default(),
            ignored_pickup_items: FxHashSet::default(),
            login_message: String::new(),
        }
    }
}

impl IniSection for AutoPlayConfig {
    const FILE: &'static str = "config/Custom/AutoPlay.ini";

    fn from_parser(p: &PropertiesParser) -> Self {
        let d = Self::default();
        let ids = |key: &str| p.get_list(key, "", ',');
        Self {
            enabled: p.get_bool("EnableAutoPlay", d.enabled),
            potion: p.get_bool("EnableAutoPotion", d.potion),
            skill: p.get_bool("EnableAutoSkill", d.skill),
            item: p.get_bool("EnableAutoItem", d.item),
            resume: p.get_bool("ResumeAutoPlay", d.resume),
            assist_leader: p.get_bool("AssistLeader", d.assist_leader),
            short_range: p.get_int("ShortRange", d.short_range),
            long_range: p.get_int("LongRange", d.long_range),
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

    #[test]
    fn the_sub_panels_default_on() {
        let d = AutoPlayConfig::default();
        assert!(d.potion && d.skill && d.item);
        assert!(!d.enabled, "but the feature itself is off");
    }
}

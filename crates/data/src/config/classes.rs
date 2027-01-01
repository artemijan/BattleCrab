//! Which classes the server has open.

use super::CombatConfig;
use crate::enums::Race;
use crate::model::class_names::{all_class_ids, class_level, class_race, is_support, root_class};

const AWAKENED_CLASS_LEVEL: i32 = 4;

impl CombatConfig {
    /// A character who still has one plays on and may change it once at Raina.
    #[must_use]
    pub fn is_retired_support(&self, class_id: i32) -> bool {
        !self.character.support_classes_enabled && is_support(class_id)
    }

    /// Nobody may newly take these: a retired support class, or one of a closed
    /// Kamael or Ertheia race.
    #[must_use]
    pub fn is_retired(&self, class_id: i32) -> bool {
        self.is_retired_support(class_id)
            || class_race(class_id).is_some_and(|r| {
                (r == Race::Kamael as i32 || r == Race::Ertheia as i32)
                    && !self.allowed_races.allows(r)
            })
    }

    #[must_use]
    pub fn class_open(&self, class_id: i32) -> bool {
        !self.is_retired(class_id)
            && (self.character.awakening_enabled || class_level(class_id) < AWAKENED_CLASS_LEVEL)
    }

    /// What a retired support class may be changed to at Raina.
    #[must_use]
    pub fn free_change_classes(&self, class_id: i32) -> Vec<i32> {
        if !self.is_retired_support(class_id) {
            return Vec::new();
        }
        all_class_ids()
            .filter(|&c| {
                !self.is_retired(c)
                    && root_class(c) == root_class(class_id)
                    && class_level(c) == class_level(class_id)
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::AllowedRacesConfig;
    use crate::model::class_names::class_parent;

    fn config(support: bool, awakening: bool, kamael_and_ertheia: bool) -> CombatConfig {
        let mut cfg = CombatConfig::default();
        cfg.character.support_classes_enabled = support;
        cfg.character.awakening_enabled = awakening;
        let k = kamael_and_ertheia;
        cfg.allowed_races =
            AllowedRacesConfig::with_allowed_for_test([true, true, true, true, true, k, k]);
        cfg
    }

    #[test]
    fn each_flag_opens_its_own_classes() {
        // Warcryer, Trickster, Feoh Archmage, Iss Doomcryer, Overlord.
        let open = |cfg: &CombatConfig| [52, 134, 166, 175, 51].map(|c| cfg.class_open(c));
        assert_eq!(
            open(&config(false, false, false)),
            [false, false, false, false, true]
        );
        assert_eq!(
            open(&config(true, false, false)),
            [true, false, false, false, true]
        );
        assert_eq!(
            open(&config(false, true, false)),
            [false, false, true, false, true]
        );
        assert_eq!(
            open(&config(false, false, true)),
            [false, true, false, false, true]
        );
        assert_eq!(open(&config(true, true, true)), [true; 5]);
    }

    #[test]
    fn every_retired_support_class_has_somewhere_to_go() {
        let cfg = config(false, true, false);
        for c in all_class_ids().filter(|&c| is_support(c)) {
            assert!(!cfg.free_change_classes(c).is_empty(), "class {c}");
        }
        assert_eq!(cfg.free_change_classes(15), [11], "Cleric: Wizard");
        assert_eq!(cfg.free_change_classes(21), [20, 23, 24], "Swordsinger");
        assert_eq!(cfg.free_change_classes(52), [51], "Warcryer: Earth Bender");
        assert_eq!(cfg.free_change_classes(171), [166, 167, 176], "Hierophant");
        commons::assert_empty!(cfg.free_change_classes(12), "Sorcerer is taught");
        let open = config(true, true, false);
        commons::assert_empty!(open.free_change_classes(52), "not retired");
    }

    #[test]
    fn retired_lines_are_whole() {
        let cfg = config(false, true, false);
        for c in all_class_ids().filter(|&c| !cfg.is_retired(c)) {
            let mut up = class_parent(c);
            while let Some(p) = up {
                assert!(!cfg.is_retired(p), "{c} descends from retired {p}");
                up = class_parent(p);
            }
        }
    }
}

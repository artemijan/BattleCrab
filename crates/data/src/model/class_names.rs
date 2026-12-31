//! Java `enums/ClassId` names — the spelling the datapack uses wherever it
//! names a class (`<classId>WARCRYER</classId>`), against the numeric id the
//! rest of the port carries on `Player.class_id`.

use commons::util::lookup;

/// `ClassId.valueOf(name).getId()`. The enum carries the later-chronicle
/// classes too (the skill data names them); `None` is a name it lacks.
#[must_use]
pub fn class_id_by_name(name: &str) -> Option<i32> {
    lookup(CLASS_IDS, name)
}

/// `PlayerClass.getPlayerClass(id).toString()`, the enum name.
#[must_use]
pub fn class_name(class_id: i32) -> Option<&'static str> {
    CLASS_IDS
        .iter()
        .find(|&&(_, id)| id == class_id)
        .map(|&(n, _)| n)
}

/// `PlayerClass.isMage()`, the enum's own flag (`Player.isMageClass`). It is
/// not `MAGE_GROUP`: the category also lists 143, 145 and 146, and lacks
/// 171, 174, 175 and 191.
#[must_use]
pub fn is_mage(class_id: i32) -> bool {
    MAGE_CLASS_IDS.contains(&class_id)
}

/// `PlayerClass.getRace()`: the race ordinal, -1 for the eight classes the
/// enum gives none (139–146).
#[must_use]
pub fn class_race(class_id: i32) -> Option<i32> {
    CLASS_TREE
        .iter()
        .find(|&&(id, _, _)| id == class_id)
        .map(|&(_, race, _)| race)
}

/// `Player.getRace()`: a character's race is its base class's. The classes the
/// enum gives no race (139–146) leave the one the character has.
#[must_use]
pub fn race_of_base_class(base_class_id: i32, current: i32) -> i32 {
    class_race(base_class_id)
        .filter(|&race| race >= 0)
        .unwrap_or(current)
}

/// A support class this server retired. A character who still has one plays on
/// and may change it once at Raina. Not in Java.
#[must_use]
pub fn is_retired_support(class_id: i32) -> bool {
    RETIRED_SUPPORT_CLASS_IDS.contains(&class_id)
}

/// A class nobody may newly take: a retired support class, or one of the
/// Kamael and Ertheia races, which this server no longer has. Not in Java.
#[must_use]
pub fn is_retired(class_id: i32) -> bool {
    use crate::enums::Race;
    is_retired_support(class_id)
        || class_race(class_id)
            .is_some_and(|r| r == Race::Kamael as i32 || r == Race::Ertheia as i32)
}

/// The Earth mage line this server put in place of the Overlord: Orc Mystic,
/// Earth Wizard, Earth Bender, Earth Lord, Feoh Earth Lord. Not in Java.
#[must_use]
pub fn is_earth_mage(class_id: i32) -> bool {
    matches!(class_id, 49 | 50 | 51 | 115 | 174)
}

/// What a retired support character may change to for free: the classes of the
/// same starting class and the same transfer that are still taught.
#[must_use]
pub fn free_change_classes(class_id: i32) -> Vec<i32> {
    if !is_retired_support(class_id) {
        return Vec::new();
    }
    all_class_ids()
        .filter(|&c| {
            !is_retired(c)
                && root_class(c) == root_class(class_id)
                && class_level(c) == class_level(class_id)
        })
        .collect()
}

/// `PlayerClass.getParent()`.
#[must_use]
pub fn class_parent(class_id: i32) -> Option<i32> {
    CLASS_TREE
        .iter()
        .find(|&&(id, _, _)| id == class_id)
        .and_then(|&(_, _, parent)| (parent >= 0).then_some(parent))
}

/// `PlayerClass.getRootClass()`: the starting class the line descends from.
#[must_use]
pub fn root_class(class_id: i32) -> i32 {
    let mut id = class_id;
    while let Some(parent) = class_parent(id) {
        id = parent;
    }
    id
}

/// `PlayerClass.level()`: how many parents the class has.
#[must_use]
pub fn class_level(class_id: i32) -> i32 {
    let mut level = 0;
    let mut id = class_id;
    while let Some(parent) = class_parent(id) {
        level += 1;
        id = parent;
    }
    level
}

/// `PlayerClass.equalsOrChildOf(other)`: `class_id` is `other` or descends
/// from it.
#[must_use]
pub fn equals_or_child_of(class_id: i32, other: i32) -> bool {
    let mut cur = Some(class_id);
    while let Some(c) = cur {
        if c == other {
            return true;
        }
        cur = class_parent(c);
    }
    false
}

/// Every `PlayerClass` id, in enum order (`PlayerClass.values()`).
pub fn all_class_ids() -> impl Iterator<Item = i32> {
    CLASS_TREE.iter().map(|&(id, _, _)| id)
}

/// `PlayerClass`'s `(id, race, parent)`, parent -1 for none: the enum's own
/// tree, which the skill trees' `parentClassId` does not fully cover.
const CLASS_TREE: &[(i32, i32, i32)] = &[
    (0, 0, -1),
    (1, 0, 0),
    (2, 0, 1),
    (3, 0, 1),
    (4, 0, 0),
    (5, 0, 4),
    (6, 0, 4),
    (7, 0, 0),
    (8, 0, 7),
    (9, 0, 7),
    (10, 0, -1),
    (11, 0, 10),
    (12, 0, 11),
    (13, 0, 11),
    (14, 0, 11),
    (15, 0, 10),
    (16, 0, 15),
    (17, 0, 15),
    (18, 1, -1),
    (19, 1, 18),
    (20, 1, 19),
    (21, 1, 19),
    (22, 1, 18),
    (23, 1, 22),
    (24, 1, 22),
    (25, 1, -1),
    (26, 1, 25),
    (27, 1, 26),
    (28, 1, 26),
    (29, 1, 25),
    (30, 1, 29),
    (31, 2, -1),
    (32, 2, 31),
    (33, 2, 32),
    (34, 2, 32),
    (35, 2, 31),
    (36, 2, 35),
    (37, 2, 35),
    (38, 2, -1),
    (39, 2, 38),
    (40, 2, 39),
    (41, 2, 39),
    (42, 2, 38),
    (43, 2, 42),
    (44, 3, -1),
    (45, 3, 44),
    (46, 3, 45),
    (47, 3, 44),
    (48, 3, 47),
    (49, 3, -1),
    (50, 3, 49),
    (51, 3, 50),
    (52, 3, 50),
    (53, 4, -1),
    (54, 4, 53),
    (55, 4, 54),
    (56, 4, 53),
    (57, 4, 56),
    (88, 0, 2),
    (89, 0, 3),
    (90, 0, 5),
    (91, 0, 6),
    (92, 0, 9),
    (93, 0, 8),
    (94, 0, 12),
    (95, 0, 13),
    (96, 0, 14),
    (97, 0, 16),
    (98, 0, 17),
    (99, 1, 20),
    (100, 1, 21),
    (101, 1, 23),
    (102, 1, 24),
    (103, 1, 27),
    (104, 1, 28),
    (105, 1, 30),
    (106, 2, 33),
    (107, 2, 34),
    (108, 2, 36),
    (109, 2, 37),
    (110, 2, 40),
    (111, 2, 41),
    (112, 2, 43),
    (113, 3, 46),
    (114, 3, 48),
    (115, 3, 51),
    (116, 3, 52),
    (117, 4, 55),
    (118, 4, 57),
    (123, 5, -1),
    (124, 5, -1),
    (125, 5, 123),
    (126, 5, 124),
    (127, 5, 125),
    (128, 5, 125),
    (129, 5, 126),
    (130, 5, 126),
    (131, 5, 127),
    (132, 5, 128),
    (133, 5, 129),
    (134, 5, 130),
    (135, 5, 126),
    (136, 5, 135),
    (139, -1, -1),
    (140, -1, -1),
    (141, -1, -1),
    (142, -1, -1),
    (143, -1, -1),
    (144, -1, -1),
    (145, -1, -1),
    (146, -1, -1),
    (148, 0, 90),
    (149, 0, 91),
    (150, 1, 99),
    (151, 2, 106),
    (152, 0, 88),
    (153, 0, 89),
    (154, 3, 113),
    (155, 3, 114),
    (156, 4, 118),
    (157, 5, 131),
    (158, 0, 93),
    (159, 1, 101),
    (160, 2, 108),
    (161, 4, 117),
    (162, 0, 92),
    (163, 1, 102),
    (164, 2, 109),
    (165, 5, 134),
    (166, 0, 94),
    (167, 0, 95),
    (168, 1, 103),
    (169, 2, 110),
    (170, 5, 132),
    (171, 0, 98),
    (172, 1, 100),
    (173, 2, 107),
    (174, 3, 115),
    (175, 3, 116),
    (176, 0, 96),
    (177, 1, 104),
    (178, 2, 111),
    (179, 0, 97),
    (180, 1, 105),
    (181, 2, 112),
    (182, 6, -1),
    (183, 6, -1),
    (184, 6, 182),
    (185, 6, 183),
    (186, 6, 184),
    (187, 6, 185),
    (188, 6, 186),
    (189, 6, 187),
    (190, 6, -1),
    (191, 6, -1),
];

/// The support lines this server no longer teaches, with everything that
/// descends from them: Cleric, the two Oracles, Swordsinger, Bladedancer and
/// Warcryer.
const RETIRED_SUPPORT_CLASS_IDS: &[i32] = &[
    15, 16, 17, 97, 98, 171, 179, // Cleric, Bishop, Prophet
    29, 30, 105, 180, // Elven Oracle, Elven Elder
    42, 43, 112, 181, // Shillien Oracle, Shillien Elder
    21, 100, 172, // Swordsinger
    34, 107, 173, // Bladedancer
    52, 116, 175, // Warcryer
];

const MAGE_CLASS_IDS: &[i32] = &[
    10, 11, 12, 13, 14, 15, 16, 17, 25, 26, 27, 28, 29, 30, 38, 39, 40, 41, 42, 43, 49, 50, 51, 52,
    94, 95, 96, 97, 98, 103, 104, 105, 110, 111, 112, 115, 116, 166, 167, 168, 169, 170, 171, 174,
    175, 176, 177, 178, 179, 180, 181, 183, 185, 187, 189, 191,
];

const CLASS_IDS: &[(&str, i32)] = &[
    ("FIGHTER", 0),
    ("WARRIOR", 1),
    ("GLADIATOR", 2),
    ("WARLORD", 3),
    ("KNIGHT", 4),
    ("PALADIN", 5),
    ("DARK_AVENGER", 6),
    ("ROGUE", 7),
    ("TREASURE_HUNTER", 8),
    ("HAWKEYE", 9),
    ("MAGE", 10),
    ("WIZARD", 11),
    ("SORCERER", 12),
    ("NECROMANCER", 13),
    ("WARLOCK", 14),
    ("CLERIC", 15),
    ("BISHOP", 16),
    ("PROPHET", 17),
    ("ELVEN_FIGHTER", 18),
    ("ELVEN_KNIGHT", 19),
    ("TEMPLE_KNIGHT", 20),
    ("SWORDSINGER", 21),
    ("ELVEN_SCOUT", 22),
    ("PLAINS_WALKER", 23),
    ("SILVER_RANGER", 24),
    ("ELVEN_MAGE", 25),
    ("ELVEN_WIZARD", 26),
    ("SPELLSINGER", 27),
    ("ELEMENTAL_SUMMONER", 28),
    ("ORACLE", 29),
    ("ELDER", 30),
    ("DARK_FIGHTER", 31),
    ("PALUS_KNIGHT", 32),
    ("SHILLIEN_KNIGHT", 33),
    ("BLADEDANCER", 34),
    ("ASSASSIN", 35),
    ("ABYSS_WALKER", 36),
    ("PHANTOM_RANGER", 37),
    ("DARK_MAGE", 38),
    ("DARK_WIZARD", 39),
    ("SPELLHOWLER", 40),
    ("PHANTOM_SUMMONER", 41),
    ("SHILLIEN_ORACLE", 42),
    ("SHILLIEN_ELDER", 43),
    ("ORC_FIGHTER", 44),
    ("ORC_RAIDER", 45),
    ("DESTROYER", 46),
    ("ORC_MONK", 47),
    ("TYRANT", 48),
    ("ORC_MAGE", 49),
    ("ORC_SHAMAN", 50),
    ("OVERLORD", 51),
    ("WARCRYER", 52),
    ("DWARVEN_FIGHTER", 53),
    ("SCAVENGER", 54),
    ("BOUNTY_HUNTER", 55),
    ("ARTISAN", 56),
    ("WARSMITH", 57),
    ("DUELIST", 88),
    ("DREADNOUGHT", 89),
    ("PHOENIX_KNIGHT", 90),
    ("HELL_KNIGHT", 91),
    ("SAGITTARIUS", 92),
    ("ADVENTURER", 93),
    ("ARCHMAGE", 94),
    ("SOULTAKER", 95),
    ("ARCANA_LORD", 96),
    ("CARDINAL", 97),
    ("HIEROPHANT", 98),
    ("EVA_TEMPLAR", 99),
    ("SWORD_MUSE", 100),
    ("WIND_RIDER", 101),
    ("MOONLIGHT_SENTINEL", 102),
    ("MYSTIC_MUSE", 103),
    ("ELEMENTAL_MASTER", 104),
    ("EVA_SAINT", 105),
    ("SHILLIEN_TEMPLAR", 106),
    ("SPECTRAL_DANCER", 107),
    ("GHOST_HUNTER", 108),
    ("GHOST_SENTINEL", 109),
    ("STORM_SCREAMER", 110),
    ("SPECTRAL_MASTER", 111),
    ("SHILLIEN_SAINT", 112),
    ("TITAN", 113),
    ("GRAND_KHAVATARI", 114),
    ("DOMINATOR", 115),
    ("DOOMCRYER", 116),
    ("FORTUNE_SEEKER", 117),
    ("MAESTRO", 118),
    ("MALE_SOLDIER", 123),
    ("FEMALE_SOLDIER", 124),
    ("TROOPER", 125),
    ("WARDER", 126),
    ("BERSERKER", 127),
    ("MALE_SOULBREAKER", 128),
    ("FEMALE_SOULBREAKER", 129),
    ("ARBALESTER", 130),
    ("DOOMBRINGER", 131),
    ("MALE_SOUL_HOUND", 132),
    ("FEMALE_SOUL_HOUND", 133),
    ("TRICKSTER", 134),
    ("INSPECTOR", 135),
    ("JUDICATOR", 136),
    ("SIGEL_KNIGHT", 139),
    ("TYRR_WARRIOR", 140),
    ("OTHELL_ROGUE", 141),
    ("YUL_ARCHER", 142),
    ("FEOH_WIZARD", 143),
    ("ISS_ENCHANTER", 144),
    ("WYNN_SUMMONER", 145),
    ("AEORE_HEALER", 146),
    ("SIGEL_PHOENIX_KNIGHT", 148),
    ("SIGEL_HELL_KNIGHT", 149),
    ("SIGEL_EVA_TEMPLAR", 150),
    ("SIGEL_SHILLIEN_TEMPLAR", 151),
    ("TYRR_DUELIST", 152),
    ("TYRR_DREADNOUGHT", 153),
    ("TYRR_TITAN", 154),
    ("TYRR_GRAND_KHAVATARI", 155),
    ("TYRR_MAESTRO", 156),
    ("TYRR_DOOMBRINGER", 157),
    ("OTHELL_ADVENTURER", 158),
    ("OTHELL_WIND_RIDER", 159),
    ("OTHELL_GHOST_HUNTER", 160),
    ("OTHELL_FORTUNE_SEEKER", 161),
    ("YUL_SAGITTARIUS", 162),
    ("YUL_MOONLIGHT_SENTINEL", 163),
    ("YUL_GHOST_SENTINEL", 164),
    ("YUL_TRICKSTER", 165),
    ("FEOH_ARCHMAGE", 166),
    ("FEOH_SOULTAKER", 167),
    ("FEOH_MYSTIC_MUSE", 168),
    ("FEOH_STORM_SCREAMER", 169),
    ("FEOH_SOUL_HOUND", 170),
    ("ISS_HIEROPHANT", 171),
    ("ISS_SWORD_MUSE", 172),
    ("ISS_SPECTRAL_DANCER", 173),
    ("ISS_DOMINATOR", 174),
    ("ISS_DOOMCRYER", 175),
    ("WYNN_ARCANA_LORD", 176),
    ("WYNN_ELEMENTAL_MASTER", 177),
    ("WYNN_SPECTRAL_MASTER", 178),
    ("AEORE_CARDINAL", 179),
    ("AEORE_EVA_SAINT", 180),
    ("AEORE_SHILLIEN_SAINT", 181),
    ("ERTHEIA_FIGHTER", 182),
    ("ERTHEIA_WIZARD", 183),
    ("MARAUDER", 184),
    ("CLOUD_BREAKER", 185),
    ("RIPPER", 186),
    ("STRATOMANCER", 187),
    ("EVISCERATOR", 188),
    ("SAYHA_SEER", 189),
    ("EVISCERATOR_BALTHUS", 190),
    ("SAYHA_SEER_BALTHUS", 191),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_resolve_to_java_ids() {
        assert_eq!(class_id_by_name("FIGHTER"), Some(0));
        assert_eq!(class_id_by_name("WARCRYER"), Some(52));
        assert_eq!(class_id_by_name("YUL_SAGITTARIUS"), Some(162));
        assert_eq!(class_id_by_name("NOT_A_CLASS"), None);
        assert_eq!(class_name(130), Some("ARBALESTER"));
        assert!(is_mage(11) && !is_mage(1) && is_mage(191) && !is_mage(143));
    }

    #[test]
    fn every_retired_support_class_has_somewhere_to_go() {
        for &c in RETIRED_SUPPORT_CLASS_IDS {
            assert!(!free_change_classes(c).is_empty(), "class {c}");
        }
        assert_eq!(free_change_classes(15), [11], "Cleric: Wizard");
        assert_eq!(free_change_classes(21), [20, 23, 24], "Swordsinger");
        assert_eq!(free_change_classes(52), [51], "Warcryer: Earth Bender");
        assert_eq!(free_change_classes(171), [166, 167, 176], "Hierophant");
        assert!(free_change_classes(12).is_empty(), "Sorcerer is taught");
    }

    /// A character saved with another race than its class's loads with the
    /// class's; the classes without one keep the saved race.
    #[test]
    fn race_follows_the_base_class() {
        assert_eq!(race_of_base_class(115, 0), 3, "Earth Lord saved as Human");
        assert_eq!(race_of_base_class(103, 1), 1, "Mystic Muse");
        assert_eq!(race_of_base_class(140, 4), 4, "no race of its own");
    }

    /// A line is retired as a whole: nothing taught descends from it.
    #[test]
    fn retired_lines_are_whole() {
        for c in all_class_ids().filter(|&c| !is_retired(c)) {
            let mut up = class_parent(c);
            while let Some(p) = up {
                assert!(!is_retired(p), "{c} descends from retired {p}");
                up = class_parent(p);
            }
        }
    }
}

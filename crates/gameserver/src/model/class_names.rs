//! Port of `PlayerClass`, the class enum: each class's datapack name
//! (`<classId>WARCRYER</classId>`), id, mage flag, race and parent, against
//! the numeric id the rest of the port carries on `Player.class_id`.

use crate::enums::Race;

/// `PlayerClass.valueOf(name).getId()`; `None` is a name the enum lacks.
pub fn class_id_by_name(name: &str) -> Option<i32> {
    CLASSES.iter().find(|c| c.0 == name).map(|c| c.1)
}

/// `PlayerClass.getPlayerClass(id).toString()`, the enum name.
pub fn class_name(class_id: i32) -> Option<&'static str> {
    row(class_id).map(|c| c.0)
}

/// `PlayerClass.isMage()`, the enum's own flag (`Player.isMageClass`). It is
/// not `MAGE_GROUP`: the category also lists the Samurai line, 260–263.
pub fn is_mage(class_id: i32) -> bool {
    row(class_id).is_some_and(|c| c.2)
}

/// `PlayerClass.getRace()`.
pub fn race(class_id: i32) -> Option<Race> {
    row(class_id).map(|c| c.3)
}

/// `PlayerClass.level() == 0`: a class with no parent, the one a character
/// is created as.
pub fn is_root(class_id: i32) -> bool {
    row(class_id).is_some_and(|c| c.4.is_none())
}

/// `PlayerClass.level()`: how many parents sit above the class, 0 for a
/// root. An unknown id counts as a root.
pub fn level(class_id: i32) -> i32 {
    match row(class_id).and_then(|c| c.4) {
        Some(parent) => 1 + level(parent),
        None => 0,
    }
}

/// `PlayerClass.getRootClass().getId()`. An unknown id is its own root.
pub fn root(class_id: i32) -> i32 {
    match row(class_id).and_then(|c| c.4) {
        Some(parent) => root(parent),
        None => class_id,
    }
}

/// Every class id, in enum order (`PlayerClass.values()`).
pub fn all_classes() -> impl Iterator<Item = i32> {
    CLASSES.iter().map(|c| c.1)
}

/// Every root class id, in enum order.
pub fn root_classes() -> impl Iterator<Item = i32> {
    CLASSES.iter().filter(|c| c.4.is_none()).map(|c| c.1)
}

fn row(class_id: i32) -> Option<&'static ClassRow> {
    CLASSES.iter().find(|c| c.1 == class_id)
}

/// `(name, id, isMage, race, parent id)`, in `PlayerClass` declaration order.
type ClassRow = (&'static str, i32, bool, Race, Option<i32>);

const CLASSES: &[ClassRow] = &[
    ("FIGHTER", 0, false, Race::Human, None),
    ("WARRIOR", 1, false, Race::Human, Some(0)),
    ("GLADIATOR", 2, false, Race::Human, Some(1)),
    ("WARLORD", 3, false, Race::Human, Some(1)),
    ("KNIGHT", 4, false, Race::Human, Some(0)),
    ("PALADIN", 5, false, Race::Human, Some(4)),
    ("DARK_AVENGER", 6, false, Race::Human, Some(4)),
    ("ROGUE", 7, false, Race::Human, Some(0)),
    ("TREASURE_HUNTER", 8, false, Race::Human, Some(7)),
    ("HAWKEYE", 9, false, Race::Human, Some(7)),
    ("MAGE", 10, true, Race::Human, None),
    ("WIZARD", 11, true, Race::Human, Some(10)),
    ("SORCERER", 12, true, Race::Human, Some(11)),
    ("NECROMANCER", 13, true, Race::Human, Some(11)),
    ("WARLOCK", 14, true, Race::Human, Some(11)),
    ("CLERIC", 15, true, Race::Human, Some(10)),
    ("BISHOP", 16, true, Race::Human, Some(15)),
    ("PROPHET", 17, true, Race::Human, Some(15)),
    ("ELVEN_FIGHTER", 18, false, Race::Elf, None),
    ("ELVEN_KNIGHT", 19, false, Race::Elf, Some(18)),
    ("TEMPLE_KNIGHT", 20, false, Race::Elf, Some(19)),
    ("SWORDSINGER", 21, false, Race::Elf, Some(19)),
    ("ELVEN_SCOUT", 22, false, Race::Elf, Some(18)),
    ("PLAINS_WALKER", 23, false, Race::Elf, Some(22)),
    ("SILVER_RANGER", 24, false, Race::Elf, Some(22)),
    ("ELVEN_MAGE", 25, true, Race::Elf, None),
    ("ELVEN_WIZARD", 26, true, Race::Elf, Some(25)),
    ("SPELLSINGER", 27, true, Race::Elf, Some(26)),
    ("ELEMENTAL_SUMMONER", 28, true, Race::Elf, Some(26)),
    ("ORACLE", 29, true, Race::Elf, Some(25)),
    ("ELDER", 30, true, Race::Elf, Some(29)),
    ("DARK_FIGHTER", 31, false, Race::DarkElf, None),
    ("PALUS_KNIGHT", 32, false, Race::DarkElf, Some(31)),
    ("SHILLIEN_KNIGHT", 33, false, Race::DarkElf, Some(32)),
    ("BLADEDANCER", 34, false, Race::DarkElf, Some(32)),
    ("ASSASSIN", 35, false, Race::DarkElf, Some(31)),
    ("ABYSS_WALKER", 36, false, Race::DarkElf, Some(35)),
    ("PHANTOM_RANGER", 37, false, Race::DarkElf, Some(35)),
    ("DARK_MAGE", 38, true, Race::DarkElf, None),
    ("DARK_WIZARD", 39, true, Race::DarkElf, Some(38)),
    ("SPELLHOWLER", 40, true, Race::DarkElf, Some(39)),
    ("PHANTOM_SUMMONER", 41, true, Race::DarkElf, Some(39)),
    ("SHILLIEN_ORACLE", 42, true, Race::DarkElf, Some(38)),
    ("SHILLIEN_ELDER", 43, true, Race::DarkElf, Some(42)),
    ("ORC_FIGHTER", 44, false, Race::Orc, None),
    ("ORC_RAIDER", 45, false, Race::Orc, Some(44)),
    ("DESTROYER", 46, false, Race::Orc, Some(45)),
    ("ORC_MONK", 47, false, Race::Orc, Some(44)),
    ("TYRANT", 48, false, Race::Orc, Some(47)),
    ("ORC_MAGE", 49, true, Race::Orc, None),
    ("ORC_SHAMAN", 50, true, Race::Orc, Some(49)),
    ("OVERLORD", 51, true, Race::Orc, Some(50)),
    ("WARCRYER", 52, true, Race::Orc, Some(50)),
    ("DWARVEN_FIGHTER", 53, false, Race::Dwarf, None),
    ("SCAVENGER", 54, false, Race::Dwarf, Some(53)),
    ("BOUNTY_HUNTER", 55, false, Race::Dwarf, Some(54)),
    ("ARTISAN", 56, false, Race::Dwarf, Some(53)),
    ("WARSMITH", 57, false, Race::Dwarf, Some(56)),
    ("DUELIST", 88, false, Race::Human, Some(2)),
    ("DREADNOUGHT", 89, false, Race::Human, Some(3)),
    ("PHOENIX_KNIGHT", 90, false, Race::Human, Some(5)),
    ("HELL_KNIGHT", 91, false, Race::Human, Some(6)),
    ("SAGITTARIUS", 92, false, Race::Human, Some(9)),
    ("ADVENTURER", 93, false, Race::Human, Some(8)),
    ("ARCHMAGE", 94, true, Race::Human, Some(12)),
    ("SOULTAKER", 95, true, Race::Human, Some(13)),
    ("ARCANA_LORD", 96, true, Race::Human, Some(14)),
    ("CARDINAL", 97, true, Race::Human, Some(16)),
    ("HIEROPHANT", 98, true, Race::Human, Some(17)),
    ("EVA_TEMPLAR", 99, false, Race::Elf, Some(20)),
    ("SWORD_MUSE", 100, false, Race::Elf, Some(21)),
    ("WIND_RIDER", 101, false, Race::Elf, Some(23)),
    ("MOONLIGHT_SENTINEL", 102, false, Race::Elf, Some(24)),
    ("MYSTIC_MUSE", 103, true, Race::Elf, Some(27)),
    ("ELEMENTAL_MASTER", 104, true, Race::Elf, Some(28)),
    ("EVA_SAINT", 105, true, Race::Elf, Some(30)),
    ("SHILLIEN_TEMPLAR", 106, false, Race::DarkElf, Some(33)),
    ("SPECTRAL_DANCER", 107, false, Race::DarkElf, Some(34)),
    ("GHOST_HUNTER", 108, false, Race::DarkElf, Some(36)),
    ("GHOST_SENTINEL", 109, false, Race::DarkElf, Some(37)),
    ("STORM_SCREAMER", 110, true, Race::DarkElf, Some(40)),
    ("SPECTRAL_MASTER", 111, true, Race::DarkElf, Some(41)),
    ("SHILLIEN_SAINT", 112, true, Race::DarkElf, Some(43)),
    ("TITAN", 113, false, Race::Orc, Some(46)),
    ("GRAND_KHAVATARI", 114, false, Race::Orc, Some(48)),
    ("DOMINATOR", 115, true, Race::Orc, Some(51)),
    ("DOOMCRYER", 116, true, Race::Orc, Some(52)),
    ("FORTUNE_SEEKER", 117, false, Race::Dwarf, Some(55)),
    ("MAESTRO", 118, false, Race::Dwarf, Some(57)),
    ("KAMAEL_SOLDIER", 192, false, Race::Kamael, None),
    ("TROOPER", 125, false, Race::Kamael, Some(192)),
    ("SOUL_FINDER", 193, false, Race::Kamael, Some(192)),
    ("WARDER", 126, false, Race::Kamael, Some(192)),
    ("BERSERKER", 127, false, Race::Kamael, Some(125)),
    ("SOUL_BREAKER", 194, false, Race::Kamael, Some(193)),
    ("SOUL_RANGER", 130, false, Race::Kamael, Some(126)),
    ("DOOMBRINGER", 131, false, Race::Kamael, Some(127)),
    ("SOUL_HOUND", 195, false, Race::Kamael, Some(194)),
    ("TRICKSTER", 134, false, Race::Kamael, Some(130)),
    ("DEATH_PILGRIM_HUMAN", 196, false, Race::Human, None),
    ("DEATH_BLADE_HUMAN", 197, false, Race::Human, Some(196)),
    ("DEATH_MESSENGER_HUMAN", 198, false, Race::Human, Some(197)),
    ("DEATH_KIGHT_HUMAN", 199, false, Race::Human, Some(198)),
    ("DEATH_PILGRIM_ELF", 200, false, Race::Elf, None),
    ("DEATH_BLADE_ELF", 201, false, Race::Elf, Some(200)),
    ("DEATH_MESSENGER_ELF", 202, false, Race::Elf, Some(201)),
    ("DEATH_KIGHT_ELF", 203, false, Race::Elf, Some(202)),
    ("DEATH_PILGRIM_DARK_ELF", 204, false, Race::DarkElf, None),
    ("DEATH_BLADE_DARK_ELF", 205, false, Race::DarkElf, Some(204)),
    (
        "DEATH_MESSENGER_DARK_ELF",
        206,
        false,
        Race::DarkElf,
        Some(205),
    ),
    ("DEATH_KIGHT_DARK_ELF", 207, false, Race::DarkElf, Some(206)),
    ("SYLPH_GUNNER", 208, false, Race::Sylph, None),
    ("SHARPSHOOTER", 209, false, Race::Sylph, Some(208)),
    ("WIND_SNIPER", 210, false, Race::Sylph, Some(209)),
    ("STORM_BLASTER", 211, false, Race::Sylph, Some(210)),
    ("ORC_LANCER", 217, false, Race::Orc, None),
    ("RIDER", 218, false, Race::Orc, Some(217)),
    ("DRAGOON", 219, false, Race::Orc, Some(218)),
    ("VANGUARD_RIDER", 220, false, Race::Orc, Some(219)),
    ("ASSASSIN_MALE_0", 221, false, Race::Human, None),
    ("ASSASSIN_MALE_1", 222, false, Race::Human, Some(221)),
    ("ASSASSIN_MALE_2", 223, false, Race::Human, Some(222)),
    ("ASSASSIN_MALE_3", 224, false, Race::Human, Some(223)),
    ("ASSASSIN_FEMALE_0", 225, false, Race::DarkElf, None),
    ("ASSASSIN_FEMALE_1", 226, false, Race::DarkElf, Some(225)),
    ("ASSASSIN_FEMALE_2", 227, false, Race::DarkElf, Some(226)),
    ("ASSASSIN_FEMALE_3", 228, false, Race::DarkElf, Some(227)),
    ("ELEMENT_WEAVER_0", 236, true, Race::HighElf, None),
    ("ELEMENT_WEAVER_1", 237, true, Race::HighElf, Some(236)),
    ("ELEMENT_WEAVER_2", 238, true, Race::HighElf, Some(237)),
    ("ELEMENT_WEAVER_3", 239, true, Race::HighElf, Some(238)),
    ("DIVINE_TEMPLAR_0", 240, false, Race::HighElf, None),
    ("DIVINE_TEMPLAR_1", 241, false, Race::HighElf, Some(240)),
    ("DIVINE_TEMPLAR_2", 242, false, Race::HighElf, Some(241)),
    ("DIVINE_TEMPLAR_3", 243, false, Race::HighElf, Some(242)),
    ("WARG_0", 247, false, Race::Human, None),
    ("WARG_1", 248, false, Race::Human, Some(247)),
    ("WARG_2", 249, false, Race::Human, Some(248)),
    ("WARG_3", 250, false, Race::Human, Some(249)),
    ("BLOOD_ROSE_0", 251, false, Race::DarkElf, None),
    ("BLOOD_ROSE_1", 252, false, Race::DarkElf, Some(251)),
    ("BLOOD_ROSE_2", 253, false, Race::DarkElf, Some(252)),
    ("BLOOD_ROSE_3", 254, false, Race::DarkElf, Some(253)),
    ("ASHIGARU", 260, false, Race::Kamael, None),
    ("HATAMOTO", 261, false, Race::Kamael, Some(260)),
    ("RONIN", 262, false, Race::Kamael, Some(261)),
    ("SAMURAI", 263, false, Race::Kamael, Some(262)),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_resolve_to_java_ids() {
        assert_eq!(class_id_by_name("FIGHTER"), Some(0));
        assert_eq!(class_id_by_name("WARCRYER"), Some(52));
        assert_eq!(class_id_by_name("SAMURAI"), Some(263));
        assert_eq!(
            class_id_by_name("YUL_SAGITTARIUS"),
            None,
            "no Essence class"
        );
        assert_eq!(class_id_by_name("NOT_A_CLASS"), None);
        assert_eq!(class_name(130), Some("SOUL_RANGER"));
        assert_eq!(CLASSES.len(), 147);
        assert!(is_mage(11) && !is_mage(1) && is_mage(236) && !is_mage(260));
        assert_eq!(race(208), Some(Race::Sylph));
        assert!(is_root(192) && !is_root(193));
        assert_eq!(root_classes().count(), 22);
        // DUELIST ← GLADIATOR ← WARRIOR ← FIGHTER.
        assert_eq!((level(88), root(88)), (3, 0));
        assert_eq!((level(0), root(0)), (0, 0));
        assert_eq!((level(193), root(193)), (1, 192));
    }
}

//! `AttributeSystem.ini` (Java `AttributeSystemConfig`): the chance, in
//! percent, that one attribute stone, crystal or jewel takes, by the item's
//! grade and the kind of stone.

use commons::config::PropertiesParser;

pub const ATTRIBUTE_SYSTEM_CONFIG_FILE: &str = "config/AttributeSystem.ini";

/// The grades with a row, in `ElementalAttributeData.CHANCE_TABLE` order.
pub const GRADES: [&str; 6] = ["S", "S80", "S84", "R", "R95", "R99"];

/// The columns, in `CHANCE_TABLE` order: weapon then armor for each kind.
pub const KINDS: [&str; 5] = ["Stone", "Crystal", "StoneSuper", "CrystalSuper", "Jewel"];

/// Java's defaults, row by grade, columns as [`KINDS`] (weapon, armor).
const DEFAULTS: [[i32; 10]; 6] = [
    [50, 60, 30, 50, 100, 100, 80, 100, 100, 100],
    [50, 80, 40, 70, 100, 100, 90, 100, 100, 100],
    [50, 80, 50, 80, 100, 100, 100, 100, 100, 100],
    [50, 100, 60, 80, 100, 100, 100, 100, 100, 100],
    [50, 100, 60, 100, 100, 100, 100, 100, 100, 100],
    [50, 100, 60, 100, 100, 100, 100, 100, 100, 100],
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttributeSystemConfig {
    /// `ElementalAttributeData.CHANCE_TABLE`: by grade row, then
    /// `{Weapon,Armor}{Stone,Crystal,StoneSuper,CrystalSuper,Jewel}`.
    pub chance: [[i32; 10]; 6],
}

impl Default for AttributeSystemConfig {
    fn default() -> Self {
        Self { chance: DEFAULTS }
    }
}

impl AttributeSystemConfig {
    pub fn load_from(root: &str) -> Self {
        Self::from_parser(&PropertiesParser::load_rel(
            root,
            ATTRIBUTE_SYSTEM_CONFIG_FILE,
        ))
    }

    pub fn from_parser(p: &PropertiesParser) -> Self {
        let mut chance = DEFAULTS;
        for (row, grade) in GRADES.iter().enumerate() {
            for (k, kind) in KINDS.iter().enumerate() {
                for (side, part) in ["Weapon", "Armor"].iter().enumerate() {
                    let col = k * 2 + side;
                    chance[row][col] =
                        p.get_int(&format!("{grade}{part}{kind}"), DEFAULTS[row][col]);
                }
            }
        }
        Self { chance }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_dist_file_reads_as_the_java_defaults() {
        let cfg = AttributeSystemConfig::load_from(crate::data::DIST_GAME);
        assert_eq!(cfg, AttributeSystemConfig::default());
    }
}

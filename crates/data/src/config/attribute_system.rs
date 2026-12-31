use commons::config::{IniSection, PropertiesParser};

pub const GRADES: [&str; 6] = ["S", "S80", "S84", "R", "R95", "R99"];

pub const KINDS: [&str; 5] = ["Stone", "Crystal", "StoneSuper", "CrystalSuper", "Jewel"];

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
    /// Percent by grade row, then weapon and armor for each of Stone, Crystal,
    /// `StoneSuper`, `CrystalSuper`, Jewel.
    pub chance: [[i32; 10]; 6],
}

impl Default for AttributeSystemConfig {
    fn default() -> Self {
        Self { chance: DEFAULTS }
    }
}

impl IniSection for AttributeSystemConfig {
    const FILE: &'static str = "config/AttributeSystem.ini";

    fn from_parser(p: &PropertiesParser) -> Self {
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
    fn a_key_sets_the_cell_of_its_grade_side_and_kind() {
        let cfg = AttributeSystemConfig::from_parser(&PropertiesParser::from_content(
            "AttributeSystem.ini",
            "S80ArmorCrystalSuper = 7\nR99WeaponStone = 8\n",
        ));
        let mut expected = AttributeSystemConfig::default();
        expected.chance[1][7] = 7;
        expected.chance[5][0] = 8;
        assert_eq!(cfg, expected);
    }
}

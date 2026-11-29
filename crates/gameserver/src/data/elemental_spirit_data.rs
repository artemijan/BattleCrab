//! Port of `data/xml/ElementalSpiritData` (`data/ElementalSpiritData.xml`) and
//! `ElementalSpiritTemplateHolder`: each element's spirit per stage, its
//! levels' attack, defence, critical rate and damage and the exp each level
//! fills at, what evolving it costs, the items it absorbs and the item it
//! extracts into.

use std::collections::{BTreeMap, HashMap};

use quick_xml::events::Event;
use tracing::info;

use crate::data::xml;

pub const ELEMENTAL_SPIRIT_FILE: &str = "data/ElementalSpiritData.xml";

/// `FRAGMENT_XP_CONSUME`: the exp one extracted fragment stands for.
pub const FRAGMENT_XP_CONSUME: f32 = 50000.0;
/// `TALENT_INIT_FEE`: the adena a characteristics reset costs.
pub const TALENT_INIT_FEE: i64 = 50000;
/// `EXTRACT_FEES`: the adena an extraction costs, by stage.
pub const EXTRACT_FEES: [i32; 5] = [100000, 200000, 300000, 600000, 1500000];

/// `ElementalSpiritType`'s ids: 0 is `NONE`.
pub const FIRE: i32 = 1;
pub const WATER: i32 = 2;
pub const WIND: i32 = 3;
pub const EARTH: i32 = 4;

/// `ElementalSpiritType.superior`: the element that beats `element` (fire
/// is beaten by water, water by wind, wind by earth, earth by fire).
pub fn superior(element: i32) -> i32 {
    match element {
        FIRE => WATER,
        WATER => WIND,
        WIND => EARTH,
        EARTH => FIRE,
        _ => 0,
    }
}

/// `ElementalSpiritType.getName`, the system messages' spirit name.
pub fn element_name(element: i32) -> &'static str {
    match element {
        FIRE => "Fire",
        WATER => "Water",
        WIND => "Wind",
        EARTH => "Earth",
        _ => "None",
    }
}

/// `ElementalSpiritType.valueOf`, for the npc `element` and effect `type`
/// attributes.
pub fn element_from_xml(name: &str) -> Option<i32> {
    Some(match name {
        "NONE" => 0,
        "FIRE" => FIRE,
        "WATER" => WATER,
        "WIND" => WIND,
        "EARTH" => EARTH,
        _ => return None,
    })
}

/// `ElementalSpiritTemplateHolder.SpiritLevel`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SpiritLevel {
    pub attack: i32,
    pub defense: i32,
    pub critical_rate: i32,
    pub critical_damage: i32,
    pub max_experience: i64,
}

/// `ElementalSpiritTemplateHolder`.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct SpiritTemplate {
    pub spirit_type: i32,
    pub stage: i32,
    pub npc_id: i32,
    pub extract_item: i32,
    pub max_characteristics: i32,
    pub levels: BTreeMap<i32, SpiritLevel>,
    pub items_to_evolve: Vec<(i32, i64)>,
    /// `(item id, exp)`.
    pub absorb_items: Vec<(i32, i32)>,
}

impl SpiritTemplate {
    /// `getMaxExperienceAtLevel`: 0 past the table.
    pub fn max_experience_at(&self, level: i32) -> i64 {
        self.levels.get(&level).map_or(0, |l| l.max_experience)
    }

    /// `getMaxLevel`: the number of levels listed.
    pub fn max_level(&self) -> i32 {
        self.levels.len() as i32
    }

    /// The level's row; Java unboxes a missing one and throws, zeros here.
    pub fn level(&self, level: i32) -> SpiritLevel {
        self.levels.get(&level).copied().unwrap_or_default()
    }
}

/// `getAvailableCharacteristicsPoints`: 10 a stage past the first (20 from
/// stage 4, counted from stage 2), plus one a level (two from stage 3), less
/// the points spent, never below 0.
pub fn available_characteristics_points(s: &crate::db::SpiritRow) -> i32 {
    let (stage, level) = (s.stage, s.level);
    let points = if stage > 3 {
        (stage - 2) * 20
    } else {
        (stage - 1) * 10
    } + if stage > 2 { level * 2 } else { level };
    (points - s.attack_points - s.defense_points - s.crit_damage_points - s.crit_rate_points).max(0)
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct ElementalSpiritData {
    templates: HashMap<(i32, i32), SpiritTemplate>,
}

impl ElementalSpiritData {
    pub fn load_from(file_path: &str) -> Self {
        let mut data = Self::default();
        let Ok(content) = std::fs::read_to_string(format!("{file_path}{ELEMENTAL_SPIRIT_FILE}"))
        else {
            return data;
        };
        let mut current: Option<SpiritTemplate> = None;
        for event in xml::events(&content) {
            match event {
                Event::Start(e) if e.name().as_ref() == "spirit" => {
                    current = Some(SpiritTemplate {
                        spirit_type: xml::attr_i32(&e, "type").unwrap_or(0),
                        stage: xml::attr_i32(&e, "stage").unwrap_or(0),
                        npc_id: xml::attr_i32(&e, "npcId").unwrap_or(0),
                        extract_item: xml::attr_i32(&e, "extractItem").unwrap_or(0),
                        max_characteristics: xml::attr_i32(&e, "maxCharacteristics").unwrap_or(0),
                        ..Default::default()
                    });
                }
                Event::End(e) if e.name().as_ref() == "spirit" => {
                    if let Some(t) = current.take() {
                        data.templates.insert((t.spirit_type, t.stage), t);
                    }
                }
                Event::Start(e) | Event::Empty(e) if e.name().as_ref() == "level" => {
                    if let (Some(t), Some(id)) = (current.as_mut(), xml::attr_i32(&e, "id")) {
                        let int = |key| xml::attr_i32(&e, key).unwrap_or(0);
                        t.levels.insert(
                            id,
                            SpiritLevel {
                                attack: int("atk"),
                                defense: int("def"),
                                critical_rate: int("critRate"),
                                critical_damage: int("critDam"),
                                max_experience: xml::attr_str(&e, "maxExp")
                                    .and_then(|s| s.parse().ok())
                                    .unwrap_or(0),
                            },
                        );
                    }
                }
                Event::Start(e) | Event::Empty(e) if e.name().as_ref() == "itemToEvolve" => {
                    if let (Some(t), Some(id)) = (current.as_mut(), xml::attr_i32(&e, "id")) {
                        let count = xml::attr_i32(&e, "count").unwrap_or(1);
                        t.items_to_evolve.push((id, count as i64));
                    }
                }
                Event::Start(e) | Event::Empty(e) if e.name().as_ref() == "absorbItem" => {
                    if let (Some(t), Some(id), Some(exp)) = (
                        current.as_mut(),
                        xml::attr_i32(&e, "id"),
                        xml::attr_i32(&e, "experience"),
                    ) {
                        t.absorb_items.push((id, exp));
                    }
                }
                _ => {}
            }
        }
        let types: std::collections::HashSet<i32> =
            data.templates.keys().map(|&(t, _)| t).collect();
        info!(
            "ElementalSpiritData: Loaded {} elemental spirit templates.",
            types.len()
        );
        data
    }

    /// `getSpirit(type, stage)`.
    pub fn spirit(&self, spirit_type: i32, stage: i32) -> Option<&SpiritTemplate> {
        self.templates.get(&(spirit_type, stage))
    }

    /// The live spirit's `_template`: its type's at its stage.
    pub fn template_of(&self, s: &crate::db::SpiritRow) -> Option<&SpiritTemplate> {
        self.spirit(s.spirit_type, s.stage)
    }

    /// `ElementalSpirit.getAttack`: the level's attack plus 5 a point.
    pub fn attack(&self, s: &crate::db::SpiritRow) -> i32 {
        self.template_of(s).map_or(0, |t| t.level(s.level).attack) + s.attack_points * 5
    }

    /// `getDefense`: the level's defence plus 5 a point.
    pub fn defense(&self, s: &crate::db::SpiritRow) -> i32 {
        self.template_of(s).map_or(0, |t| t.level(s.level).defense) + s.defense_points * 5
    }

    /// `getCriticalRate`: the level's rate plus 1 a point.
    pub fn critical_rate(&self, s: &crate::db::SpiritRow) -> i32 {
        self.template_of(s)
            .map_or(0, |t| t.level(s.level).critical_rate)
            + s.crit_rate_points
    }

    /// `getCriticalDamage`: the level's damage plus 1 a point.
    pub fn critical_damage(&self, s: &crate::db::SpiritRow) -> i32 {
        self.template_of(s)
            .map_or(0, |t| t.level(s.level).critical_damage)
            + s.crit_damage_points
    }

    /// `getExperienceToNextLevel`: the exp the current level fills at.
    pub fn experience_to_next_level(&self, s: &crate::db::SpiritRow) -> i64 {
        self.template_of(s)
            .map_or(0, |t| t.max_experience_at(s.level))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_dist_file_loads() {
        let d = ElementalSpiritData::load_from(crate::data::DIST_GAME);
        let seed = d.spirit(FIRE, 0).expect("Flame Spirit Seed");
        assert_eq!(
            (seed.npc_id, seed.max_level(), seed.max_experience_at(1)),
            (13565, 1, 0)
        );
        let ignis = d.spirit(FIRE, 1).expect("Ignis - Minor Flame Spirit");
        assert_eq!(
            (
                ignis.npc_id,
                ignis.extract_item,
                ignis.max_characteristics,
                ignis.max_level()
            ),
            (13566, 91040, 5, 10)
        );
        assert_eq!(
            ignis.level(2),
            SpiritLevel {
                attack: 13,
                defense: 15,
                critical_rate: 2,
                critical_damage: 2,
                max_experience: 135313
            }
        );
        assert_eq!(ignis.items_to_evolve, vec![(91032, 1), (57, 1_000_000)]);
        assert_eq!(ignis.absorb_items, vec![(91036, 9300)]);
        for t in [FIRE, WATER, WIND, EARTH] {
            for stage in 0..=5 {
                assert!(d.spirit(t, stage).is_some(), "type {t} stage {stage}");
            }
        }
    }
}

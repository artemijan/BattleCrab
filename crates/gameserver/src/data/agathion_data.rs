//! Port of `data/xml/AgathionData`: `data/AgathionData.xml`, the skills an
//! agathion item gives while it is worn, by enchant level. `mainSkill` is
//! given only from the first agathion slot, `subSkill` from any of them (see
//! [`crate::game_loop::items::agathion`]).
//!
//! Java quirks kept:
//! - An item id with no item template is skipped.
//! - A skill id/level the skill data lacks drops that whole `<agathion>` row.
//!   When the item already has an earlier row, a row whose sub skills fail
//!   still keeps its main skills, because Java filled the live map before it
//!   gave up.

use std::collections::BTreeMap;

use quick_xml::events::{BytesStart, Event};
use tracing::info;

use crate::data::item_data::ItemData;
use crate::data::skill_data::SkillData;
use crate::data::xml;

pub const AGATHION_FILE: &str = "data/AgathionData.xml";

/// `(skill id, level)` lists by enchant level.
pub type SkillsByEnchant = BTreeMap<i32, Vec<(i32, i32)>>;

/// `AgathionSkillHolder`.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct AgathionSkills {
    pub main: SkillsByEnchant,
    pub sub: SkillsByEnchant,
}

impl AgathionSkills {
    /// `getMainSkills(enchantLevel)`: empty for an enchant with no row.
    pub fn main_at(&self, enchant: i32) -> &[(i32, i32)] {
        self.main.get(&enchant).map_or(&[], Vec::as_slice)
    }

    /// `getSubSkills(enchantLevel)`.
    pub fn sub_at(&self, enchant: i32) -> &[(i32, i32)] {
        self.sub.get(&enchant).map_or(&[], Vec::as_slice)
    }
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct AgathionData {
    skills: BTreeMap<i32, AgathionSkills>,
}

impl AgathionData {
    pub fn load_from(file_path: &str, items: &ItemData, skills: &SkillData) -> Self {
        let mut data = Self::default();
        if let Ok(content) = std::fs::read_to_string(format!("{file_path}{AGATHION_FILE}")) {
            for event in xml::events(&content) {
                if let Event::Start(e) | Event::Empty(e) = event
                    && e.name().as_ref() == "agathion"
                {
                    data.row(&e, items, skills);
                }
            }
        }
        info!("AgathionData: Loaded {} agathion data.", data.skills.len());
        data
    }

    /// `getSkills(agathionId)`.
    pub fn get(&self, item_id: i32) -> Option<&AgathionSkills> {
        self.skills.get(&item_id)
    }

    pub fn len(&self) -> usize {
        self.skills.len()
    }

    pub fn is_empty(&self) -> bool {
        self.skills.is_empty()
    }

    fn row(&mut self, e: &BytesStart, items: &ItemData, skills: &SkillData) {
        let Some(id) = xml::attr_i32(e, "id") else {
            return;
        };
        if items.get(id).is_none() {
            info!("AgathionData: Could not find agathion with id {id}.");
            return;
        }
        let enchant = xml::attr_i32(e, "enchant").unwrap_or(0);
        let existing = self.skills.contains_key(&id);
        let Some(main) = skill_list(&xml::attr_str(e, "mainSkill").unwrap_or_default(), skills)
        else {
            return;
        };
        if existing {
            // Java's `mainSkills` is the live map here, so this row's main
            // skills stay even if its sub skills fail below.
            if let Some(entry) = self.skills.get_mut(&id) {
                entry.main.insert(enchant, main.clone());
            }
        }
        let Some(sub) = skill_list(&xml::attr_str(e, "subSkill").unwrap_or_default(), skills)
        else {
            return;
        };
        let entry = self.skills.entry(id).or_default();
        entry.main.insert(enchant, main);
        entry.sub.insert(enchant, sub);
    }
}

/// `"id,level;id,level"`; `None` when a skill is missing, which drops the row.
fn skill_list(text: &str, skills: &SkillData) -> Option<Vec<(i32, i32)>> {
    let mut out = Vec::new();
    for pair in text.split(';').filter(|p| !p.is_empty()) {
        let mut split = pair.split(',');
        let id: i32 = split.next()?.trim().parse().ok()?;
        let level: i32 = split.next()?.trim().parse().ok()?;
        if skills.get(id, level).is_none() {
            info!("AgathionData: Could not find agathion skill id {id}.");
            return None;
        }
        out.push((id, level));
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use crate::data::dist;

    /// The dist file against the real items and skills: every item loads, and
    /// the Aries agathion gives its four main skills at +0.
    #[test]
    fn the_dist_agathions_load() {
        let data =
            super::AgathionData::load_from(crate::data::DIST_GAME, dist::items(), dist::skills());
        // 539 rows, one per item and enchant level, over 64 items; none drops.
        assert_eq!(data.len(), 64);
        let rows: usize = data.skills.values().map(|a| a.sub.len()).sum();
        assert_eq!(rows, 539);
        let aries = data.get(90895).expect("Agathion Aries");
        assert_eq!(
            aries.main_at(0),
            [(51030, 1), (51031, 1), (51032, 1), (51033, 1)]
        );
        assert!(aries.sub_at(0).is_empty());
        assert!(aries.main_at(5).is_empty());
    }
}

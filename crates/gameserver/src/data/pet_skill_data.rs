//! Port of `data/xml/PetSkillData` — `data/PetSkillData.xml`, the skills a
//! summon (by npc id) can be ordered to use: the servitor skill buttons
//! (`ServitorSkillUse`) and the auto use's fallback after the summon's own
//! skills.
//!
//! A row whose skill does not exist (at its level, or 1 for a scaling row)
//! is dropped at load, as Java's loader does. Each npc's rows sit in Java's
//! `HashMap` keyed by the skill hash; no npc on this dist has two rows for one
//! skill, so their order never shows.

use std::collections::HashMap;

use crate::data::SkillData;
use crate::data::xml;
use quick_xml::events::Event;
use tracing::info;

pub const PET_SKILL_DATA_FILE: &str = "data/PetSkillData.xml";

#[derive(Debug, Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct PetSkillData {
    /// npc id → `(skillId, skillLevel)`; level 0 scales with the summon.
    trees: HashMap<i32, Vec<(i32, i32)>>,
}

impl PetSkillData {
    pub fn load_from(file_path: &str, skills: &SkillData) -> Self {
        let mut trees: HashMap<i32, Vec<(i32, i32)>> = HashMap::new();
        if let Ok(content) = std::fs::read_to_string(format!("{file_path}{PET_SKILL_DATA_FILE}")) {
            for event in xml::events(&content) {
                if let Event::Empty(e) | Event::Start(e) = event
                    && e.name().as_ref() == "skill"
                {
                    let int = |k: &str| xml::attr_i32(&e, k).unwrap_or(0);
                    let (npc_id, skill_id, level) =
                        (int("npcId"), int("skillId"), int("skillLevel"));
                    let tree = trees.entry(npc_id).or_default();
                    if skills.get(skill_id, level.max(1)).is_some()
                        && !tree.contains(&(skill_id, level))
                    {
                        tree.push((skill_id, level));
                    }
                }
            }
        }
        info!("PetSkillData: Loaded {} skills.", trees.len());
        Self { trees }
    }

    /// `getAvailableLevel`: the summon's level for `skill_id`, 0 when it has
    /// none. A scaling row is `level / 10` (at least 1) below 70, then
    /// `7 + (level - 70) / 5`, capped at the skill's top level, and ends the
    /// scan; a fixed row counts from summon level 1.
    pub fn available_level(
        &self,
        npc_id: i32,
        skill_id: i32,
        summon_level: i32,
        max_skill_level: i32,
    ) -> i32 {
        let mut level = 0;
        for &(id, row_level) in self.trees.get(&npc_id).into_iter().flatten() {
            if id != skill_id {
                continue;
            }
            if row_level == 0 {
                level = if summon_level < 70 {
                    (summon_level / 10).max(1)
                } else {
                    7 + (summon_level - 70) / 5
                };
                if level > max_skill_level {
                    level = max_skill_level;
                }
                break;
            } else if summon_level >= 1 && row_level > level {
                level = row_level;
            }
        }
        level
    }

    #[cfg(test)]
    pub fn insert_for_test(&mut self, npc_id: i32, skill_id: i32, level: i32) {
        self.trees
            .entry(npc_id)
            .or_default()
            .push((skill_id, level));
    }

    /// `getKnownSkill`: the first row for `skill_id`, as its level (0 for a
    /// scaling row, which names no skill).
    pub fn known_level(&self, npc_id: i32, skill_id: i32) -> Option<i32> {
        self.trees
            .get(&npc_id)?
            .iter()
            .find(|&&(id, _)| id == skill_id)
            .map(|&(_, level)| level)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_the_dist_rows() {
        let skills = SkillData::load_from_with(crate::data::DIST_GAME, false);
        let data = PetSkillData::load_from(crate::data::DIST_GAME, &skills);
        // Summon Corrupted Man 14038: Corrupted Man's Pain 4260 at level 4.
        assert_eq!(data.known_level(14038, 4260), Some(4));
        assert_eq!(data.available_level(14038, 4260, 40, 12), 4);
        // 14044 scales: level 75 → 7 + 1, capped at the skill's top.
        assert_eq!(data.known_level(14044, 4260), Some(0));
        assert_eq!(data.available_level(14044, 4260, 75, 12), 8);
        assert_eq!(data.available_level(14044, 4260, 75, 6), 6);
        assert_eq!(data.available_level(14044, 4260, 5, 12), 1);
        assert_eq!(data.available_level(14038, 1, 40, 12), 0);
    }
}

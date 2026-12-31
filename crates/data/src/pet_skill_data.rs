//! Port of `data/xml/PetSkillData` — `data/PetSkillData.xml`: which skills a
//! servitor can be ordered to use, and at which level.

use crate::xml::{self, attr_str};
use quick_xml::events::Event;
use rustc_hash::FxHashMap;
use tracing::info;

pub const PET_SKILL_FILE: &str = "data/PetSkillData.xml";

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct PetSkillData {
    /// NPC id → its `(skill, level)` rows; level 0 grows with the servitor.
    skills: FxHashMap<i32, Vec<(i32, i32)>>,
}

impl PetSkillData {
    /// A row whose skill `SkillData` does not have (at its level, level 1 for
    /// a growing row) is skipped with Java's log line.
    pub fn load_from(root: &str, skill_data: &crate::SkillData) -> Self {
        let mut skills: FxHashMap<i32, Vec<(i32, i32)>> = FxHashMap::default();
        if let Ok(content) = std::fs::read_to_string(format!("{root}{PET_SKILL_FILE}")) {
            for event in xml::events(&content) {
                let (Event::Start(e) | Event::Empty(e)) = event else {
                    continue;
                };
                if e.name().as_ref() != "skill" {
                    continue;
                }
                let int = |key: &str| attr_str(&e, key).and_then(|v| v.parse::<i32>().ok());
                if let (Some(npc), Some(skill), Some(level)) =
                    (int("npcId"), int("skillId"), int("skillLevel"))
                {
                    if skill_data.get(skill, level.max(1)).is_none() {
                        info!(
                            "PetSkillData: Could not find skill with id {skill}, level {level} for NPC {npc}."
                        );
                        continue;
                    }
                    skills.entry(npc).or_default().push((skill, level));
                }
            }
        }
        info!("PetSkillData: Loaded {} skills.", skills.len());
        Self { skills }
    }

    /// `getAvailableLevel`: the highest level listed, or for a row of level 0
    /// the one that goes with the servitor's own. 0: not one of its skills.
    #[must_use]
    pub fn available_level(
        &self,
        npc_id: i32,
        npc_level: i32,
        skill_id: i32,
        max_level: i32,
    ) -> i32 {
        let rows = self.skills.get(&npc_id).into_iter().flatten();
        let levels = rows.filter(|r| r.0 == skill_id).map(|r| r.1);
        let Some(highest) = levels.clone().max() else {
            return 0;
        };
        if levels.min() != Some(0) {
            return highest;
        }
        let grown = if npc_level < 70 {
            (npc_level / 10).max(1)
        } else {
            7 + (npc_level - 70) / 5
        };
        grown.min(max_level)
    }

    /// `getKnownSkills(pet)`: every row for the NPC as `(skill, level)`, a
    /// growing row at level 1 (`SkillHolder.getSkill` takes `max(level, 1)`;
    /// the summon's own level is not asked). File order; Java's hash order is
    /// unspecified.
    pub fn known_skills(&self, npc_id: i32) -> impl Iterator<Item = (i32, i32)> + '_ {
        self.skills
            .get(&npc_id)
            .into_iter()
            .flatten()
            .map(|&(id, level)| (id, level.max(1)))
    }

    /// `getKnownSkill(pet, skillId)`: the row's level (a growing row at 1),
    /// `None` when the NPC has no row for the skill.
    #[must_use]
    pub fn known_level(&self, npc_id: i32, skill_id: i32) -> Option<i32> {
        self.known_skills(npc_id)
            .find(|&(id, _)| id == skill_id)
            .map(|(_, level)| level)
    }

    #[doc(hidden)]
    pub fn insert_for_test(&mut self, npc_id: i32, skill_id: i32, level: i32) {
        self.skills
            .entry(npc_id)
            .or_default()
            .push((skill_id, level));
    }
}

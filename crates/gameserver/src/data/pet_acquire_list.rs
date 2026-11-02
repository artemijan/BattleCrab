//! Port of `data/xml/PetAcquireList` — `data/PetAcquireList.xml`, the skills
//! an Essence pet learns from its skill window, per pet `type`.

use std::collections::HashMap;

use crate::data::xml;
use quick_xml::events::Event;
use tracing::{info, warn};

pub const PET_ACQUIRE_LIST_FILE: &str = "data/PetAcquireList.xml";

/// Java `PetSkillAcquireHolder`.
#[derive(Debug, Default, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct PetSkillAcquire {
    pub skill_id: i32,
    pub skill_level: i32,
    pub req_level: i32,
    pub evolve: i32,
    /// `item` / `itemAmount`, `;`-separated and paired; empty when either is
    /// absent or their counts differ.
    pub items: Vec<(i32, i64)>,
}

#[derive(Debug, Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct PetAcquireList {
    skills: HashMap<i32, Vec<PetSkillAcquire>>,
}

impl PetAcquireList {
    pub fn load_from(file_path: &str) -> Self {
        let mut skills: HashMap<i32, Vec<PetSkillAcquire>> = HashMap::new();
        if let Ok(content) = std::fs::read_to_string(format!("{file_path}{PET_ACQUIRE_LIST_FILE}"))
        {
            let mut cur: Option<(i32, Vec<PetSkillAcquire>)> = None;
            for event in xml::events(&content) {
                match event {
                    Event::Start(e) if e.name().as_ref() == "pet" => {
                        cur = Some((xml::attr_i32(&e, "type").unwrap_or(0), Vec::new()));
                    }
                    Event::Empty(e) | Event::Start(e) if e.name().as_ref() == "skill" => {
                        let Some((_, list)) = cur.as_mut() else {
                            continue;
                        };
                        let skill_id = xml::attr_i32(&e, "id").unwrap_or(0);
                        let mut items = Vec::new();
                        if let (Some(ids), Some(amounts)) =
                            (xml::attr_str(&e, "item"), xml::attr_str(&e, "itemAmount"))
                        {
                            let ids: Vec<&str> = ids.split(';').collect();
                            let amounts: Vec<&str> = amounts.split(';').collect();
                            if ids.len() == amounts.len() {
                                items = ids
                                    .iter()
                                    .zip(&amounts)
                                    .filter_map(|(i, a)| {
                                        Some((i.trim().parse().ok()?, a.trim().parse().ok()?))
                                    })
                                    .collect();
                            } else {
                                warn!(
                                    "Mismatch in item and itemAmount counts for skill ID: {skill_id}"
                                );
                            }
                        }
                        list.push(PetSkillAcquire {
                            skill_id,
                            skill_level: xml::attr_i32(&e, "lvl").unwrap_or(0),
                            req_level: xml::attr_i32(&e, "reqLvl").unwrap_or(0),
                            evolve: xml::attr_i32(&e, "evolve").unwrap_or(0),
                            items,
                        });
                    }
                    Event::End(e) if e.name().as_ref() == "pet" => {
                        if let Some((pet_type, list)) = cur.take() {
                            skills.insert(pet_type, list);
                        }
                    }
                    _ => {}
                }
            }
        }
        info!("PetAcquireList: Loaded {} pet skills.", skills.len());
        Self { skills }
    }

    /// `getSkills(type)`.
    pub fn skills(&self, pet_type: i32) -> Option<&[PetSkillAcquire]> {
        self.skills.get(&pet_type).map(Vec::as_slice)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn real_dist_pet_acquire_list_loads() {
        let data = PetAcquireList::load_from(crate::data::DIST_GAME);
        let wolf = data.skills(12).unwrap();
        let steel_skin = &wolf[0];
        assert_eq!(
            (
                steel_skin.skill_id,
                steel_skin.skill_level,
                steel_skin.req_level
            ),
            (49207, 1, 40)
        );
        assert_eq!(steel_skin.items, vec![(102030, 1), (102027, 1)]);
        assert!(
            wolf.iter()
                .any(|s| s.skill_id == 49022 && s.items.is_empty())
        );
    }
}

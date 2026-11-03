//! Port of `data/xml/PetTypeData` — `data/PetTypes.xml`, the Essence pet
//! name table. Ids 11–28 carry the stat skill a first evolve grants with its
//! name prefix ("Strong", "Swift", …); ids above 100 are the given names.

use crate::data::xml;
use quick_xml::events::Event;
use tracing::info;

pub const PET_TYPES_FILE: &str = "data/PetTypes.xml";

/// One `<pet id name skillId skillLvl/>`; the skill is `(0, 0)` when absent.
#[derive(Debug, Default, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct PetType {
    pub id: i32,
    pub name: String,
    pub skill: (i32, i32),
}

#[derive(Debug, Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct PetTypeData {
    /// In Java's `HashMap<Integer, …>` iteration order.
    types: Vec<PetType>,
}

impl PetTypeData {
    pub fn load_from(file_path: &str) -> Self {
        let mut types = Vec::new();
        if let Ok(content) = std::fs::read_to_string(format!("{file_path}{PET_TYPES_FILE}")) {
            for event in xml::events(&content) {
                if let Event::Empty(e) | Event::Start(e) = event
                    && e.name().as_ref() == "pet"
                    && let Some(id) = xml::attr_i32(&e, "id")
                {
                    let t = PetType {
                        id,
                        name: xml::attr_str(&e, "name").unwrap_or_default(),
                        skill: (
                            xml::attr_i32(&e, "skillId").unwrap_or(0),
                            xml::attr_i32(&e, "skillLvl").unwrap_or(0),
                        ),
                    };
                    // `_skills.put` / `_names.put`: a repeated id replaces.
                    types.retain(|o: &PetType| o.id != id);
                    types.push(t);
                }
            }
        }
        let order = crate::data::pet_data::java_hash_order(types.iter().map(|t| t.id).collect());
        types.sort_by_key(|t| order.iter().position(|&id| id == t.id));
        info!("PetTypeData: Loaded {} pet types.", types.len());
        Self { types }
    }

    /// `getNamePrefix(id)`.
    pub fn name_prefix(&self, id: i32) -> Option<&str> {
        self.types
            .iter()
            .find(|t| t.id == id)
            .map(|t| t.name.as_str())
    }

    /// `PetDataTable.getNameByItemObjectId`'s name: the skill of the first
    /// type the name starts with (`getSkillByName`), and the id of the first
    /// the name past its first space ends with (`getIdByName`, 0 for none),
    /// as "skill id;skill level;name id"; "" when no type starts it.
    pub fn rank_name(&self, name: &str) -> String {
        let Some(t) = self.types.iter().find(|t| name.starts_with(&t.name)) else {
            return String::new();
        };
        let search = name.split_once(' ').map_or(name, |(_, rest)| rest);
        let id = self
            .types
            .iter()
            .find(|t| search.ends_with(&t.name))
            .map_or(0, |t| t.id);
        format!("{};{};{id}", t.skill.0, t.skill.1)
    }

    #[cfg(test)]
    pub fn insert_for_test(&mut self, t: PetType) {
        self.types.push(t);
    }

    /// `getRandomSkill()`: a uniform pick among the types with a skill.
    pub fn random_skill(&self) -> Option<&PetType> {
        let with_skill: Vec<&PetType> = self.types.iter().filter(|t| t.skill.0 > 0).collect();
        if with_skill.is_empty() {
            return None;
        }
        Some(with_skill[commons::util::rnd::get(with_skill.len() as i32) as usize])
    }

    /// `getRandomName()`: a uniform pick among the ids above 100.
    pub fn random_name(&self) -> Option<&str> {
        let names: Vec<&PetType> = self.types.iter().filter(|t| t.id > 100).collect();
        if names.is_empty() {
            return None;
        }
        Some(&names[commons::util::rnd::get(names.len() as i32) as usize].name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn real_dist_pet_types_load() {
        let data = PetTypeData::load_from(crate::data::DIST_GAME);
        assert_eq!(data.name_prefix(12), Some("Mighty"));
        let skill = data.random_skill().unwrap();
        assert!((11..=28).contains(&skill.id));
        assert!(skill.skill.0 >= 49201);
        assert!(data.random_name().is_some());
    }
}

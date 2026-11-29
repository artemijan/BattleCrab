//! Port of `data/xml/ClassListData` — `stats/players/classList.xml`, each
//! class id's display name (`ClassInfoHolder.getClassName`), and its
//! `parentClassId`, which `RebirthManager` reads on its own to find a class's
//! root.

use std::collections::HashMap;

use crate::data::xml;
use quick_xml::events::Event;
use tracing::info;

pub const CLASS_LIST_FILE: &str = "data/stats/players/classList.xml";

#[derive(Debug, Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct ClassListData {
    names: HashMap<i32, String>,
    /// `RebirthManager.loadRootClassIds`: every class id that is not
    /// negative → its `parentClassId`, -1 when absent or not a number.
    parents: HashMap<i32, i32>,
}

impl ClassListData {
    pub fn load_from(file_path: &str) -> Self {
        let mut data = Self::default();
        if let Ok(content) = std::fs::read_to_string(format!("{file_path}{CLASS_LIST_FILE}")) {
            for event in xml::events_trimmed(&content) {
                if let Event::Empty(e) | Event::Start(e) = event
                    && e.name().as_ref() == "class"
                {
                    let class_id = xml::attr_i32(&e, "classId");
                    if let (Some(id), Some(name)) = (class_id, xml::attr_str(&e, "name")) {
                        data.names.insert(id, name.to_string());
                    }
                    if let Some(id) = class_id.filter(|&id| id >= 0) {
                        let parent = xml::attr_i32(&e, "parentClassId").unwrap_or(-1);
                        data.parents.insert(id, parent);
                    }
                }
            }
        }
        if !data.names.is_empty() {
            info!(
                "ClassListData: Loaded {} class templates.",
                data.names.len()
            );
        }
        data
    }

    /// `getClass(id).getClassName()`.
    pub fn name(&self, class_id: i32) -> Option<&str> {
        self.names.get(&class_id).map(String::as_str)
    }

    /// `RebirthManager.resolveRootClassId`: the `parentClassId` chain walked
    /// to a class with no parent (or an unknown one); a cycle gives the class
    /// itself. `None` for a class the file does not list.
    pub fn root_class(&self, class_id: i32) -> Option<i32> {
        self.parents.get(&class_id)?;
        let mut current = class_id;
        let mut visited = std::collections::HashSet::new();
        while visited.insert(current) {
            match self.parents.get(&current) {
                Some(&parent) if parent >= 0 => current = parent,
                _ => return Some(current),
            }
        }
        Some(class_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_the_class_names() {
        let data = ClassListData::load_from(crate::data::DIST_GAME);
        assert_eq!(data.name(2), Some("Gladiator"));
        assert_eq!(data.name(0), Some("Human Fighter"));
        assert_eq!(data.root_class(2), Some(0));
        assert_eq!(data.root_class(0), Some(0));
        assert_eq!(data.root_class(-5), None);
    }
}

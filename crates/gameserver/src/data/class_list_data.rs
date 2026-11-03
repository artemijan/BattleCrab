//! Port of `data/xml/ClassListData` — `stats/players/classList.xml`, each
//! class id's display name (`ClassInfoHolder.getClassName`).

use std::collections::HashMap;

use crate::data::xml;
use quick_xml::events::Event;
use tracing::info;

pub const CLASS_LIST_FILE: &str = "data/stats/players/classList.xml";

#[derive(Debug, Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct ClassListData {
    names: HashMap<i32, String>,
}

impl ClassListData {
    pub fn load_from(file_path: &str) -> Self {
        let mut data = Self::default();
        if let Ok(content) = std::fs::read_to_string(format!("{file_path}{CLASS_LIST_FILE}")) {
            for event in xml::events_trimmed(&content) {
                if let Event::Empty(e) | Event::Start(e) = event
                    && e.name().as_ref() == "class"
                    && let (Some(id), Some(name)) =
                        (xml::attr_i32(&e, "classId"), xml::attr_str(&e, "name"))
                {
                    data.names.insert(id, name.to_string());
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
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_the_class_names() {
        let data = ClassListData::load_from(crate::data::DIST_GAME);
        assert_eq!(data.name(2), Some("Gladiator"));
        assert_eq!(data.name(0), Some("Human Fighter"));
    }
}

//! Port of `data/xml/ClassListData` — `data/stats/players/classList.xml`, the
//! display name of each class (`ClassInfo.getClassName`).

use crate::data::xml;
use rustc_hash::FxHashMap;

use quick_xml::events::Event;
use tracing::info;

pub const CLASS_LIST_FILE: &str = "data/stats/players/classList.xml";

#[derive(Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct ClassListData {
    names: FxHashMap<i32, String>,
}

impl ClassListData {
    pub fn load_from(file_path: &str) -> Self {
        let mut names = FxHashMap::default();
        if let Ok(content) = std::fs::read_to_string(format!("{file_path}{CLASS_LIST_FILE}")) {
            for event in xml::events(&content) {
                if let Event::Empty(e) | Event::Start(e) = event
                    && e.name().as_ref() == "class"
                {
                    let id = xml::attr_str(&e, "classId").and_then(|v| v.parse::<i32>().ok());
                    if let (Some(id), Some(name)) = (id, xml::attr_str(&e, "name")) {
                        names.insert(id, name);
                    }
                }
            }
        }
        info!("ClassListData: Loaded {} classes.", names.len());
        Self { names }
    }

    /// `ClassListData.getClass(id).getClassName()`.
    pub fn class_name(&self, class_id: i32) -> Option<&str> {
        self.names.get(&class_id).map(String::as_str)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_real_dist_file() {
        let data = ClassListData::load_from(crate::data::DIST_GAME);
        assert_eq!(data.names.len(), 155);
        assert_eq!(data.class_name(148), Some("Sigel Phoenix Knight"));
    }
}

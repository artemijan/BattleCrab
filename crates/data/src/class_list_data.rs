//! Port of `data/xml/ClassListData` — `data/stats/players/classList.xml`, the
//! display name of each class (`ClassInfo.getClassName`).

use crate::xml;
use crate::xml::XmlTable;
use rustc_hash::FxHashMap;

use quick_xml::events::Event;

#[derive(Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct ClassListData {
    names: FxHashMap<i32, String>,
}

impl XmlTable for ClassListData {
    const FILE: &'static str = "data/stats/players/classList.xml";
    const NAME: &'static str = "ClassListData";
    const ENTRIES: &'static str = "classes";

    fn parse(&mut self, content: &str) {
        for event in xml::events(content) {
            if let Event::Empty(e) | Event::Start(e) = event
                && e.name().as_ref() == "class"
            {
                let id = xml::attr_str(&e, "classId").and_then(|v| v.parse::<i32>().ok());
                if let (Some(id), Some(name)) = (id, xml::attr_str(&e, "name")) {
                    self.names.insert(id, name);
                }
            }
        }
    }

    fn entries(&self) -> usize {
        self.names.len()
    }
}

impl ClassListData {
    #[must_use]
    pub fn load_from(root: &str) -> Self {
        Self::read(root)
    }

    /// `ClassListData.getClass(id).getClassName()`.
    pub fn class_name(&self, class_id: i32) -> Option<&str> {
        self.names.get(&class_id).map(String::as_str)
    }
}

//! Port of `data/xml/CategoryData` — `data/CategoryData.xml`'s named
//! class-id (and occasionally npc-id) sets, backing Java's
//! `player.isInCategory(CategoryType.X)` checks (the village-master
//! class-transfer gates are the first consumer).

use crate::xml;
use crate::xml::XmlTable;
use rustc_hash::{FxHashMap, FxHashSet};

use quick_xml::events::Event;

#[derive(Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct CategoryData {
    by_name: FxHashMap<String, FxHashSet<i32>>,
}

impl XmlTable for CategoryData {
    const FILE: &'static str = "data/CategoryData.xml";
    const NAME: &'static str = "CategoryData";
    const ENTRIES: &'static str = "categories";

    fn parse(&mut self, content: &str) {
        let mut current: Option<String> = None;
        let mut in_id = false;
        for event in xml::events(content) {
            match event {
                Event::Start(e) => match e.name().as_ref() {
                    "category" => {
                        current = e
                            .attributes()
                            .flatten()
                            .find(|a| a.key.as_ref() == "name")
                            .map(|a| a.value.into_owned());
                    }
                    "id" => in_id = true,
                    _ => {}
                },
                Event::Text(t) if in_id => {
                    if let (Some(name), Ok(id)) =
                        (current.as_ref(), t.into_inner().trim().parse::<i32>())
                    {
                        self.by_name.entry(name.clone()).or_default().insert(id);
                    }
                }
                Event::End(e) => match e.name().as_ref() {
                    "category" => current = None,
                    "id" => in_id = false,
                    _ => {}
                },
                _ => {}
            }
        }
    }

    fn entries(&self) -> usize {
        self.by_name.len()
    }
}

impl CategoryData {
    #[must_use]
    pub fn load() -> Self {
        Self::load_from("")
    }

    #[must_use]
    pub fn load_from(root: &str) -> Self {
        Self::read(root)
    }

    #[doc(hidden)]
    #[must_use]
    pub fn empty() -> Self {
        Self::default()
    }

    /// Test hook.
    pub fn insert_for_test(&mut self, name: &str, ids: &[i32]) {
        self.by_name
            .insert(name.to_string(), ids.iter().copied().collect());
    }

    /// `CategoryData.isInCategory(type, id)`.
    #[must_use]
    pub fn contains(&self, category: &str, id: i32) -> bool {
        self.by_name.get(category).is_some_and(|s| s.contains(&id))
    }

    /// `CategoryData.getCategoryByType(type)` — every class id in a category.
    #[must_use]
    pub fn ids(&self, category: &str) -> Vec<i32> {
        self.by_name
            .get(category)
            .map_or_default(|s| s.iter().copied().collect())
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.by_name.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.by_name.is_empty()
    }
}

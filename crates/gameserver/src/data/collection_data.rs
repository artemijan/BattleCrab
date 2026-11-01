//! Port of `data/xml/CollectionData` — `data/CollectionData.xml`'s collections,
//! kept so far as the ids per category (Java's tab id). `ExCollectionActiveEvent`
//! lists tab 7 at every login; the collection system itself is not ported.

use std::collections::HashMap;

use quick_xml::events::Event;
use tracing::info;

use crate::data::xml;

pub const COLLECTION_FILE: &str = "data/CollectionData.xml";

#[derive(Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct CollectionData {
    by_tab: HashMap<i32, Vec<i32>>,
}

impl CollectionData {
    pub fn load_from(file_path: &str) -> Self {
        let mut by_tab: HashMap<i32, Vec<i32>> = HashMap::new();
        let mut count = 0;
        if let Ok(content) = std::fs::read_to_string(format!("{file_path}{COLLECTION_FILE}")) {
            for event in xml::events(&content) {
                if let Event::Start(e) | Event::Empty(e) = event
                    && e.name().as_ref() == "collection"
                    && let (Some(id), Some(category)) =
                        (xml::attr_i32(&e, "id"), xml::attr_i32(&e, "category"))
                {
                    by_tab.entry(category).or_default().push(id);
                    count += 1;
                }
            }
        }
        info!("CollectionData: Loaded {count} collections.");
        Self { by_tab }
    }

    /// `getCollectionsByTabId(tab)`'s ids, in file order.
    pub fn ids_in_tab(&self, tab: i32) -> &[i32] {
        self.by_tab.get(&tab).map_or(&[], Vec::as_slice)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_dist_has_seventy_four_event_collections() {
        let data = CollectionData::load_from(crate::data::DIST_GAME);
        let tab = data.ids_in_tab(7);
        assert_eq!(tab.len(), 74);
        assert!(data.ids_in_tab(8).is_empty());
    }
}

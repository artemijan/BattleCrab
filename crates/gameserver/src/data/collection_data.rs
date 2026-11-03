//! Port of `data/xml/CollectionData` — `data/CollectionData.xml`'s collections:
//! the option each completes, its category (Java's tab id) and the items that
//! fill it.
//!
//! Java quirk kept: the items' `index` attribute is ignored, so `items` holds
//! every alternative of every slot in file order, and an item whose template is
//! missing is dropped from it.

use std::collections::{BTreeMap, HashMap};

use quick_xml::events::Event;
use tracing::{info, warn};

use crate::data::item_data::ItemData;
use crate::data::xml;

pub const COLLECTION_FILE: &str = "data/CollectionData.xml";

/// `ItemEnchantHolder`: an item a collection takes.
#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
pub struct CollectionItem {
    pub id: i32,
    pub count: i64,
    pub enchant_level: i32,
}

/// `CollectionDataHolder`.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Collection {
    pub id: i32,
    pub name: String,
    pub option_id: i32,
    pub category: i32,
    pub complete_count: i32,
    pub items: Vec<CollectionItem>,
}

#[derive(Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct CollectionData {
    collections: BTreeMap<i32, Collection>,
    by_tab: HashMap<i32, Vec<i32>>,
}

impl CollectionData {
    pub fn load_from(file_path: &str, items: &ItemData) -> Self {
        let mut data = Self::default();
        let mut current: Option<Collection> = None;
        if let Ok(content) = std::fs::read_to_string(format!("{file_path}{COLLECTION_FILE}")) {
            for event in xml::events(&content) {
                match event {
                    Event::Start(e) if e.name().as_ref() == "collection" => {
                        current = collection_of(&e);
                    }
                    Event::Empty(e) if e.name().as_ref() == "collection" => {
                        if let Some(collection) = collection_of(&e) {
                            data.insert(collection);
                        }
                    }
                    Event::Start(e) | Event::Empty(e) if e.name().as_ref() == "item" => {
                        let (Some(collection), Some(id)) = (&mut current, xml::attr_i32(&e, "id"))
                        else {
                            continue;
                        };
                        if items.get(id).is_none() {
                            warn!(
                                "CollectionData: Item template null for itemId: {id} collection item: {}",
                                collection.id
                            );
                            continue;
                        }
                        collection.items.push(CollectionItem {
                            id,
                            count: xml::attr_i64(&e, "count").unwrap_or(1),
                            enchant_level: xml::attr_i32(&e, "enchantLevel").unwrap_or(0),
                        });
                    }
                    Event::End(e) if e.name().as_ref() == "collection" => {
                        if let Some(collection) = current.take() {
                            data.insert(collection);
                        }
                    }
                    _ => {}
                }
            }
        }
        info!(
            "CollectionData: Loaded {} collections.",
            data.collections.len()
        );
        data
    }

    fn insert(&mut self, collection: Collection) {
        self.by_tab
            .entry(collection.category)
            .or_default()
            .push(collection.id);
        self.collections.insert(collection.id, collection);
    }

    /// `getCollection(id)`.
    pub fn get(&self, id: i32) -> Option<&Collection> {
        self.collections.get(&id)
    }

    /// Every collection, by id.
    pub fn all(&self) -> impl Iterator<Item = &Collection> {
        self.collections.values()
    }

    /// `getCollectionsByTabId(tab)`'s ids, in file order.
    pub fn ids_in_tab(&self, tab: i32) -> &[i32] {
        self.by_tab.get(&tab).map_or(&[], Vec::as_slice)
    }
}

fn collection_of(e: &quick_xml::events::BytesStart) -> Option<Collection> {
    Some(Collection {
        id: xml::attr_i32(e, "id")?,
        name: xml::attr_str(e, "name").unwrap_or_default(),
        option_id: xml::attr_i32(e, "optionId")?,
        category: xml::attr_i32(e, "category")?,
        complete_count: xml::attr_i32(e, "completeCount")?,
        items: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_dist_collections_load_with_every_alternative() {
        let items = ItemData::load_from(crate::data::DIST_GAME);
        let data = CollectionData::load_from(crate::data::DIST_GAME, &items);
        assert_eq!(data.all().count(), 681);
        assert_eq!(data.ids_in_tab(7).len(), 74);
        assert!(data.ids_in_tab(8).is_empty());
        let bone = data.get(1).unwrap();
        assert_eq!(
            (
                bone.name.as_str(),
                bone.option_id,
                bone.category,
                bone.complete_count
            ),
            ("Bone Snatcher I", 39031, 2, 3)
        );
        let ids: Vec<i32> = bone.items.iter().map(|i| i.id).collect();
        assert_eq!(ids, [25, 103153, 32, 103153, 625, 103153]);
    }
}

//! Port of `data/xml/RaidDropAnnounceData` — `data/RaidDropAnnounceData.xml`:
//! the items whose drop from a raid boss is announced to every player
//! (`ExRaidDropItemAnnounce`). An id with no item template is dropped at load,
//! as Java's loader does.

use std::collections::HashSet;

use crate::data::ItemData;
use crate::data::xml;
use quick_xml::events::Event;
use tracing::info;

pub const RAID_DROP_ANNOUNCE_FILE: &str = "data/RaidDropAnnounceData.xml";

#[derive(Debug, Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct RaidDropAnnounceData {
    item_ids: HashSet<i32>,
}

impl RaidDropAnnounceData {
    pub fn load_from(file_path: &str, items: &ItemData) -> Self {
        let mut item_ids = HashSet::new();
        if let Ok(content) =
            std::fs::read_to_string(format!("{file_path}{RAID_DROP_ANNOUNCE_FILE}"))
        {
            for event in xml::events(&content) {
                if let Event::Empty(e) | Event::Start(e) = event
                    && e.name().as_ref() == "item"
                    && let Some(id) = xml::attr_i32(&e, "id")
                    && items.get(id).is_some()
                {
                    item_ids.insert(id);
                }
            }
        }
        if !item_ids.is_empty() {
            info!(
                "RaidDropAnnounceData: Loaded {} raid drop announce data.",
                item_ids.len()
            );
        }
        Self { item_ids }
    }

    /// `isAnnounce`.
    pub fn is_announce(&self, item_id: i32) -> bool {
        self.item_ids.contains(&item_id)
    }

    #[cfg(test)]
    pub fn insert_for_test(&mut self, item_id: i32) {
        self.item_ids.insert(item_id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_the_dist_list() {
        let items = crate::data::dist::items_owned();
        let data = RaidDropAnnounceData::load_from(crate::data::DIST_GAME, &items);
        assert!(data.is_announce(49683), "Talisman of Baium");
        assert!(!data.is_announce(57));
    }
}

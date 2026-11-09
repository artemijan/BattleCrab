//! Port of `data/xml/EnchantItemOptionsData` — `data/EnchantItemOptions.xml`:
//! the options (up to three) an item gives at each enchant level while it is
//! worn (`Item.getEnchantOptions`, `applyEnchantStats`).
//!
//! Java quirks kept, all from the loader:
//! - an item with no template is skipped;
//! - an `optionN` that is not all digits is ignored;
//! - an option id with no `OptionData` entry ends the item there: the levels
//!   already read stay, and so does the level being read, with the options
//!   set before the bad one;
//! - a level is filed only once one of its options is numeric, and a later
//!   row for the same level writes into the first row's options.

use std::collections::HashMap;

use crate::data::ItemData;
use crate::data::option_data::OptionData;
use crate::data::xml;
use quick_xml::events::Event;
use tracing::{info, warn};

pub const ENCHANT_ITEM_OPTIONS_FILE: &str = "data/EnchantItemOptions.xml";

/// `Item.DEFAULT_ENCHANT_OPTIONS`.
pub const DEFAULT_ENCHANT_OPTIONS: [i32; 3] = [0, 0, 0];

#[derive(Debug, Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct EnchantItemOptionsData {
    /// item id → enchant level → `option1..3`.
    data: HashMap<i32, HashMap<i32, [i32; 3]>>,
}

impl EnchantItemOptionsData {
    pub fn load_from(file_path: &str, items: &ItemData, options: &OptionData) -> Self {
        let mut data: HashMap<i32, HashMap<i32, [i32; 3]>> = HashMap::new();
        let mut counter = 0;
        if let Ok(content) =
            std::fs::read_to_string(format!("{file_path}{ENCHANT_ITEM_OPTIONS_FILE}"))
        {
            // The current `<item>`'s id while it is still being read.
            let mut item: Option<i32> = None;
            for event in xml::events(&content) {
                match event {
                    Event::Start(e) | Event::Empty(e)
                        if e.name().as_ref().eq_ignore_ascii_case("item") =>
                    {
                        let id = xml::attr_i32(&e, "id").unwrap_or(0);
                        item = if items.get(id).is_some() {
                            Some(id)
                        } else {
                            warn!(
                                "EnchantItemOptionsData: Could not find item template for id {id}"
                            );
                            None
                        };
                    }
                    Event::Start(e) | Event::Empty(e)
                        if e.name().as_ref().eq_ignore_ascii_case("options") =>
                    {
                        let Some(item_id) = item else {
                            continue;
                        };
                        let level = xml::attr_i32(&e, "level").unwrap_or(0);
                        for i in 0..3 {
                            let Some(raw) = xml::attr_str(&e, &format!("option{}", i + 1)) else {
                                continue;
                            };
                            if raw.is_empty() || !raw.chars().all(|c| c.is_ascii_digit()) {
                                continue;
                            }
                            let id: i32 = raw.parse().unwrap_or(0);
                            if options.get(id).is_none() {
                                warn!(
                                    "EnchantItemOptionsData: Could not find option {id} for item {item_id}"
                                );
                                item = None;
                                break;
                            }
                            data.entry(item_id)
                                .or_default()
                                .entry(level)
                                .or_insert(DEFAULT_ENCHANT_OPTIONS)[i] = id;
                        }
                        if item.is_some() {
                            counter += 1;
                        }
                    }
                    _ => {}
                }
            }
        }
        info!(
            "EnchantItemOptionsData: Loaded {} items and {counter} options.",
            data.len()
        );
        Self { data }
    }

    /// `hasOptions`.
    pub fn has_options(&self, item_id: i32) -> bool {
        self.data.contains_key(&item_id)
    }

    /// `getOptions(itemId, enchantLevel)`.
    pub fn options(&self, item_id: i32, enchant_level: i32) -> Option<[i32; 3]> {
        self.data.get(&item_id)?.get(&enchant_level).copied()
    }

    #[cfg(test)]
    pub fn insert_for_test(&mut self, item_id: i32, enchant_level: i32, options: [i32; 3]) {
        self.data
            .entry(item_id)
            .or_default()
            .insert(enchant_level, options);
    }
}

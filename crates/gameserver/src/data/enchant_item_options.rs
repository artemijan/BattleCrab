//! Port of `data/xml/EnchantItemOptionsData` — `data/EnchantItemOptions.xml`:
//! the options (`data/stats/augmentation/options`) an item carries at each
//! enchant level, applied while it is worn.
//!
//! The table lives on each [`ItemTemplate`](crate::data::item_data::template::ItemTemplate)
//! (`enchant_options`), so the item block writers, which see only the
//! template, can mark the item without the rest of the data.

use rustc_hash::FxHashMap;
use std::collections::BTreeMap;

use quick_xml::events::Event;
use tracing::{info, warn};

use crate::data::item_data::ItemData;
use crate::data::option_data::OptionData;
use crate::data::xml;

const FILE: &str = "data/EnchantItemOptions.xml";

/// Load the file and attach each item's table to its template.
pub fn attach(file_path: &str, items: &mut ItemData, options: &OptionData) {
    let content = match std::fs::read_to_string(format!("{file_path}{FILE}")) {
        Ok(c) => c,
        Err(e) => {
            warn!("EnchantItemOptionsData: cannot read {FILE}: {e}");
            return;
        }
    };
    let (tables, counter) = parse(&content, items, options);
    info!(
        "EnchantItemOptionsData: Loaded {} items and {counter} options.",
        tables.len()
    );
    for (item_id, table) in tables {
        items.set_enchant_options(item_id, table);
    }
}

/// Java's `parseDocument`, quirks kept:
/// - an `<options>` line is filed under its level by its first option that
///   exists; a second line for a level already filed changes nothing;
/// - an option id `OptionData` does not know abandons the rest of the item,
///   keeping what was already filed, including the options set so far on the
///   current line;
/// - a non-numeric option attribute is skipped;
/// - the count is of `<options>` lines, filed or not;
/// - an item id met again adds to the table it already has.
fn parse(
    content: &str,
    items: &ItemData,
    options: &OptionData,
) -> (FxHashMap<i32, BTreeMap<i32, [i32; 3]>>, usize) {
    let mut tables: FxHashMap<i32, BTreeMap<i32, [i32; 3]>> = FxHashMap::default();
    let mut counter = 0;
    // The item being read; `None` while skipping one.
    let mut item: Option<i32> = None;
    for event in xml::events(content) {
        match event {
            Event::Start(ref e) | Event::Empty(ref e) if e.name().as_ref() == "item" => {
                let id = xml::attr_i32(e, "id").unwrap_or(0);
                if items.get(id).is_none() {
                    warn!("EnchantItemOptionsData: Could not find item template for id {id}");
                    item = None;
                } else {
                    item = Some(id);
                }
            }
            Event::End(ref e) if e.name().as_ref() == "item" => item = None,
            Event::Start(ref e) | Event::Empty(ref e) if e.name().as_ref() == "options" => {
                let Some(item_id) = item else {
                    continue;
                };
                let level = xml::attr_i32(e, "level").unwrap_or(0);
                // Whether this line's options object is the one filed.
                let mut owns_level = false;
                for i in 0..3 {
                    let Some(raw) = xml::attr_str(e, &format!("option{}", i + 1)) else {
                        continue;
                    };
                    if raw.is_empty() || !raw.bytes().all(|b| b.is_ascii_digit()) {
                        continue;
                    }
                    let Ok(id) = raw.parse::<i32>() else {
                        continue;
                    };
                    if options.get(id).is_none() {
                        warn!(
                            "EnchantItemOptionsData: Could not find option {id} for item {item_id}"
                        );
                        item = None;
                        break;
                    }
                    let table = tables.entry(item_id).or_default();
                    if let std::collections::btree_map::Entry::Vacant(e) = table.entry(level) {
                        e.insert([0; 3]);
                        owns_level = true;
                    }
                    if owns_level && let Some(slots) = table.get_mut(&level) {
                        slots[i] = id;
                    }
                }
                counter += 1;
            }
            _ => {}
        }
    }
    (tables, counter)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_dist_tables_every_item() {
        let mut items = crate::data::dist::items_owned();
        let options = OptionData::load_from(crate::data::DIST_GAME);
        attach(crate::data::DIST_GAME, &mut items, &options);
        // Power Shirt (Event): one option at +0, three from +7.
        let shirt = &items.get(23085).unwrap().enchant_options;
        assert_eq!(shirt.get(&0), Some(&[24965, 0, 0]));
        assert_eq!(shirt.get(&7), Some(&[24972, 24978, 24982]));
        assert_eq!(shirt.get(&11), None);
        assert!(items.get(57).unwrap().enchant_options.is_empty());
        let tabled = items
            .all()
            .filter(|t| !t.enchant_options.is_empty())
            .count();
        // 82 `<item>` entries, 71 distinct ids: a repeated id adds to the
        // same table, as Java's `_data.get(itemId)` does.
        assert_eq!(tabled, 71);
    }
}

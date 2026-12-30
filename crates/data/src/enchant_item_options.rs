//! Port of `data/xml/EnchantItemOptionsData` — `data/EnchantItemOptions.xml`:
//! the options (`data/stats/augmentation/options`) an item carries at each
//! enchant level, applied while it is worn.
//!
//! The table lives on each [`ItemTemplate`](crate::item_data::template::ItemTemplate)
//! (`enchant_options`), so the item block writers, which see only the
//! template, can mark the item without the rest of the data.

use rustc_hash::FxHashMap;
use std::collections::BTreeMap;

use quick_xml::events::Event;
use tracing::{info, warn};

use crate::item_data::ItemData;
use crate::option_data::OptionData;
use crate::xml;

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
    use crate::item_data::template::ItemTemplate;
    use crate::option_data::OptionEntry;

    /// The quirks listed on [`parse`], one item each.
    #[test]
    fn lines_are_filed_as_java_files_them() {
        let items = ItemData::from_templates(
            (1..=3)
                .map(|item_id| ItemTemplate {
                    item_id,
                    ..ItemTemplate::for_test()
                })
                .collect(),
        );
        let mut options = OptionData::empty();
        for id in 10..=13 {
            options.insert_for_test(OptionEntry {
                id,
                ..Default::default()
            });
        }
        let (tables, counter) = parse(
            r#"<list>
            <item id="1">
                <options level="0" option1="10" />
                <options level="0" option1="11" option2="12" />
            </item>
            <item id="2">
                <options level="0" option1="10" option2="99" option3="11" />
                <options level="1" option1="10" />
            </item>
            <item id="3"><options level="4" option1="x" option2="13" /></item>
            <item id="99"><options level="0" option1="10" /></item>
            <item id="1"><options level="7" option1="11" option2="12" option3="13" /></item>
            </list>"#,
            &items,
            &options,
        );
        assert_eq!(tables.len(), 3, "99 is no item");
        // The first line of a level stands, and a repeated item adds to its table.
        assert_eq!(
            tables[&1],
            BTreeMap::from([(0, [10, 0, 0]), (7, [11, 12, 13])])
        );
        // An unknown option gives up on the rest of the item.
        assert_eq!(tables[&2], BTreeMap::from([(0, [10, 0, 0])]));
        // A value that is no number is only skipped.
        assert_eq!(tables[&3], BTreeMap::from([(4, [0, 13, 0])]));
        assert_eq!(counter, 5, "the lines read, filed or not");
    }
}

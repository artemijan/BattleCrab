//! `SchemeBufferTable`'s skill registry (`data/SchemeBufferSkills.xml`): the
//! buffs the `SchemeBuffer` NPC offers, by category, with each one's level,
//! price and description.
//!
//! Kept from Java:
//! - A skill listed in two categories is one available buff: the entry with
//!   the higher level, the first one on a tie. Its price and description are
//!   that entry's, whatever category it is cast from.
//! - Categories are matched without regard to case, and listed in file
//!   order. `MAGE_GROUP` and `FIGHTER_GROUP` are the auto-buff lists, left
//!   out of the edit page's tabs.
//! - An entry missing its `id`, `level` or `price` is skipped.

use std::collections::HashMap;

use quick_xml::Reader;
use quick_xml::events::Event;
use tracing::info;

const SCHEME_BUFFER_SKILLS_XML: &str = "data/SchemeBufferSkills.xml";

/// `BuffSkillHolder`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct BuffSkill {
    pub id: i32,
    pub level: i32,
    pub price: i32,
    pub category: String,
    pub description: String,
}

/// One `<category>`: its name as first written, its skill ids in file order
/// and its own entries.
#[derive(Debug, Default, Clone, serde::Serialize, serde::Deserialize)]
struct Category {
    name: String,
    skill_ids: Vec<i32>,
    buffs: HashMap<i32, BuffSkill>,
}

#[derive(Debug, Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct SchemeBufferData {
    /// `_availableBuffs`.
    available: HashMap<i32, BuffSkill>,
    /// `_skillTypesOrder`, with each category's lists.
    categories: Vec<Category>,
}

impl SchemeBufferData {
    pub fn load_from(file_path: &str) -> Self {
        let content = std::fs::read_to_string(format!("{file_path}{SCHEME_BUFFER_SKILLS_XML}"))
            .unwrap_or_default();
        let data = parse(&content);
        info!(
            "SchemeBufferTable: Loaded {} categories and {} available skills.",
            data.categories.len(),
            data.available.len()
        );
        data
    }

    fn category(&self, name: &str) -> Option<&Category> {
        self.categories
            .iter()
            .find(|c| c.name.eq_ignore_ascii_case(name))
    }

    /// `getAvailableBuff(skillId)`.
    pub fn available_buff(&self, skill_id: i32) -> Option<&BuffSkill> {
        self.available.get(&skill_id)
    }

    /// `getAvailableBuff(groupType, skillId)`: the category's own entry, else
    /// the available one.
    pub fn available_buff_in(&self, category: &str, skill_id: i32) -> Option<&BuffSkill> {
        self.category(category)
            .and_then(|c| c.buffs.get(&skill_id))
            .or_else(|| self.available_buff(skill_id))
    }

    /// `getSkillsIdsByType`: empty for an unknown category.
    pub fn skill_ids_of(&self, category: &str) -> &[i32] {
        self.category(category).map_or(&[], |c| &c.skill_ids)
    }

    /// `getSkillTypes`: the categories in file order, without the two
    /// auto-buff groups.
    pub fn skill_types(&self) -> Vec<&str> {
        self.categories
            .iter()
            .map(|c| c.name.as_str())
            .filter(|n| {
                !n.eq_ignore_ascii_case("MAGE_GROUP") && !n.eq_ignore_ascii_case("FIGHTER_GROUP")
            })
            .collect()
    }

    /// `_availableBuffs.containsKey`, the filter on loaded schemes.
    pub fn contains(&self, skill_id: i32) -> bool {
        self.available.contains_key(&skill_id)
    }

    #[doc(hidden)]
    pub fn insert_for_test(&mut self, category: &str, skill_id: i32, level: i32, price: i32) {
        insert(
            self,
            category,
            BuffSkill {
                id: skill_id,
                level,
                price,
                category: category.to_string(),
                description: String::new(),
            },
        );
    }
}

fn insert(data: &mut SchemeBufferData, category: &str, holder: BuffSkill) {
    let idx = match data
        .categories
        .iter()
        .position(|c| c.name.eq_ignore_ascii_case(category))
    {
        Some(i) => i,
        None => {
            data.categories.push(Category {
                name: category.to_string(),
                ..Default::default()
            });
            data.categories.len() - 1
        }
    };
    let cat = &mut data.categories[idx];
    if !cat.skill_ids.contains(&holder.id) {
        cat.skill_ids.push(holder.id);
    }
    cat.buffs.insert(holder.id, holder.clone());
    if data
        .available
        .get(&holder.id)
        .is_none_or(|e| holder.level > e.level)
    {
        data.available.insert(holder.id, holder);
    }
}

fn parse(content: &str) -> SchemeBufferData {
    let mut reader = Reader::from_str(content);
    let mut data = SchemeBufferData::default();
    let mut category: Option<String> = None;
    let mut buf = Vec::new();
    let attr = crate::data::xml::attr_str;
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) if e.name().as_ref() == "category" => {
                category = attr(&e, "type");
                if let Some(name) = &category
                    && !data
                        .categories
                        .iter()
                        .any(|c| c.name.eq_ignore_ascii_case(name))
                {
                    data.categories.push(Category {
                        name: name.clone(),
                        ..Default::default()
                    });
                }
            }
            Ok(Event::End(e)) if e.name().as_ref() == "category" => category = None,
            Ok(Event::Start(e)) | Ok(Event::Empty(e)) if e.name().as_ref() == "buff" => {
                let Some(cat) = category.clone() else {
                    continue;
                };
                let num = |n: &str| attr(&e, n).and_then(|v| v.parse::<i32>().ok());
                if let (Some(id), Some(level), Some(price)) =
                    (num("id"), num("level"), num("price"))
                {
                    let description = attr(&e, "desc").unwrap_or_default();
                    insert(
                        &mut data,
                        &cat,
                        BuffSkill {
                            id,
                            level,
                            price,
                            category: cat.clone(),
                            description,
                        },
                    );
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
        buf.clear();
    }
    data
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn categories_keep_file_order_and_the_higher_level_wins() {
        let d = parse(
            r#"<list>
            <category type="Buffs"><buff id="1" level="1" price="5" desc="a"/><buff id="2" level="2" price="0"/></category>
            <category type="Special"><buff id="1" level="3" price="9" desc="b"/><buff id="3" level="1"/></category>
            <category type="MAGE_GROUP"><buff id="2" level="1" price="0"/></category>
            </list>"#,
        );
        assert_eq!(d.skill_types(), ["Buffs", "Special"]);
        assert_eq!(d.skill_ids_of("buffs"), [1, 2]);
        assert_eq!(d.skill_ids_of("special"), [1], "no price: skipped");
        assert_eq!(d.available_buff(1).unwrap().level, 3);
        assert_eq!(d.available_buff(1).unwrap().description, "b");
        assert_eq!(d.available_buff_in("Buffs", 1).unwrap().level, 1);
        assert_eq!(d.available_buff_in("Nope", 1).unwrap().level, 3);
        assert_eq!(d.available_buff(2).unwrap().level, 2);
        assert_eq!(d.skill_ids_of("mage_group"), [2]);
    }

    #[test]
    fn loads_the_dist_file() {
        let d = SchemeBufferData::load_from(&format!(
            "{}/../../dist/game/",
            env!("CARGO_MANIFEST_DIR")
        ));
        assert_eq!(
            d.skill_types(),
            ["Buffs", "Dances", "Songs", "Chants", "Special", "Resist"]
        );
        assert_eq!(d.available_buff(1204).unwrap().level, 1, "Wind Walk");
        assert!(!d.skill_ids_of("FIGHTER_GROUP").is_empty());
    }
}

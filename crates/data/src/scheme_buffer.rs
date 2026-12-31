//! Port of `SchemeBufferTable`'s XML load (`data/SchemeBufferSkills.xml`) — the
//! `_availableBuffs` table. Maps a buff skill id → the level the buffer applies
//! it at. The community board's scheme-execute (`_bbs_buff_scheme_execute`)
//! looks up the level here (Java `getAvailableBuff(skillId).getLevel()`), since
//! a saved scheme stores only skill ids.
//!
//! The retail `SchemeBuffer` NPC also uses this table's price/category/desc
//! columns; the custom community board does not, so only `id → level` is kept.

use crate::xml::{self, XmlTable, attr_i32_trimmed as attr};
use rustc_hash::FxHashMap;

use quick_xml::events::Event;

#[derive(Debug, Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct SchemeBufferData {
    /// `_availableBuffs`: skill id → the level to cast at.
    levels: FxHashMap<i32, i32>,
}

impl XmlTable for SchemeBufferData {
    const FILE: &'static str = "data/SchemeBufferSkills.xml";
    const NAME: &'static str = "SchemeBufferData";
    const ENTRIES: &'static str = "available buffs";

    fn parse(&mut self, content: &str) {
        for event in xml::events(content) {
            let (Event::Start(e) | Event::Empty(e)) = event else {
                continue;
            };
            if e.name().as_ref() != "buff" {
                continue;
            }
            // Java skips a row missing any of `id`, `level`, `price`, and
            // keeps the highest level a skill is listed at across the
            // categories (`holder.getLevel() > existing.getLevel()`).
            if let (Some(id), Some(level), Some(_price)) =
                (attr(&e, "id"), attr(&e, "level"), attr(&e, "price"))
            {
                let kept = self.levels.entry(id).or_insert(level);
                *kept = level.max(*kept);
            }
        }
    }

    fn entries(&self) -> usize {
        self.levels.len()
    }
}

impl SchemeBufferData {
    #[must_use]
    pub fn load_from(root: &str) -> Self {
        Self::read(root)
    }

    /// Java `getAvailableBuff(skillId).getLevel()`, or `None` when the skill is
    /// not a registered buffer skill.
    #[must_use]
    pub fn level_of(&self, skill_id: i32) -> Option<i32> {
        self.levels.get(&skill_id).copied()
    }

    /// Whether the skill is a registered buffer skill (`_availableBuffs
    /// .containsKey`), used to filter saved schemes on load.
    #[must_use]
    pub fn contains(&self, skill_id: i32) -> bool {
        self.levels.contains_key(&skill_id)
    }

    #[doc(hidden)]
    pub fn insert_for_test(&mut self, skill_id: i32, level: i32) {
        self.levels.insert(skill_id, level);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A buff listed in several categories keeps its highest level, and a row
    /// missing its level or price is skipped.
    #[test]
    fn a_buff_keeps_the_highest_level_it_is_listed_at() {
        let d = xml::parsed(
            SchemeBufferData::parse,
            r#"<list>
                    <category type="Buffs">
                        <buff id="1" level="2" price="0" />
                        <buff id="2" level="1" />
                        <buff id="3" price="0" />
                    </category>
                    <category type="Special">
                        <buff id="1" level="3" price="0" />
                        <buff id="1" level="1" price="0" />
                    </category>
                </list>"#,
        );
        assert_eq!(d.level_of(1), Some(3));
        assert!(!d.contains(2), "no price");
        assert!(!d.contains(3), "no level");
    }
}

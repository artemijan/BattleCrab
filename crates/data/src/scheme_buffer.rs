//! Port of `SchemeBufferTable`'s XML load (`data/SchemeBufferSkills.xml`) — the
//! `_availableBuffs` table. Maps a buff skill id → the level the buffer applies
//! it at. The community board's scheme-execute (`_bbs_buff_scheme_execute`)
//! looks up the level here (Java `getAvailableBuff(skillId).getLevel()`), since
//! a saved scheme stores only skill ids.
//!
//! The retail `SchemeBuffer` NPC also uses this table's price/category/desc
//! columns; the custom community board does not, so only `id → level` is kept.

use crate::xml::attr_i32_trimmed as attr;
use rustc_hash::FxHashMap;

use quick_xml::Reader;
use quick_xml::events::Event;
use tracing::info;

const SCHEME_BUFFER_SKILLS_XML: &str = "data/SchemeBufferSkills.xml";

#[derive(Debug, Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct SchemeBufferData {
    /// `_availableBuffs`: skill id → the level to cast at.
    levels: FxHashMap<i32, i32>,
}

impl SchemeBufferData {
    pub fn load_from(file_path: &str) -> Self {
        let content = std::fs::read_to_string(format!("{file_path}{SCHEME_BUFFER_SKILLS_XML}"))
            .unwrap_or_default();
        let levels = parse(&content);
        info!("SchemeBufferData: Loaded {} available buffs.", levels.len());
        Self { levels }
    }

    /// Java `getAvailableBuff(skillId).getLevel()`, or `None` when the skill is
    /// not a registered buffer skill.
    pub fn level_of(&self, skill_id: i32) -> Option<i32> {
        self.levels.get(&skill_id).copied()
    }

    /// Whether the skill is a registered buffer skill (`_availableBuffs
    /// .containsKey`), used to filter saved schemes on load.
    pub fn contains(&self, skill_id: i32) -> bool {
        self.levels.contains_key(&skill_id)
    }

    #[doc(hidden)]
    pub fn insert_for_test(&mut self, skill_id: i32, level: i32) {
        self.levels.insert(skill_id, level);
    }
}

fn parse(content: &str) -> FxHashMap<i32, i32> {
    let mut reader = Reader::from_str(content);
    let mut out = FxHashMap::default();
    let mut buf = Vec::new();
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) | Ok(Event::Empty(e)) if e.name().as_ref() == "buff" => {
                // Java skips a row missing any of `id`, `level`, `price`, and
                // keeps the highest level a skill is listed at across the
                // categories (`holder.getLevel() > existing.getLevel()`).
                if let (Some(id), Some(level), Some(_price)) =
                    (attr(&e, "id"), attr(&e, "level"), attr(&e, "price"))
                {
                    let kept = out.entry(id).or_insert(level);
                    if level > *kept {
                        *kept = level;
                    }
                }
            }
            Ok(Event::Eof) => break,
            Err(_) => break,
            _ => {}
        }
        buf.clear();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A buff listed in several categories keeps its highest level, and a row
    /// missing its level or price is skipped.
    #[test]
    fn a_buff_keeps_the_highest_level_it_is_listed_at() {
        let d = SchemeBufferData {
            levels: parse(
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
            ),
        };
        assert_eq!(d.level_of(1), Some(3));
        assert!(!d.contains(2), "no price");
        assert!(!d.contains(3), "no level");
    }
}

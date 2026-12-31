//! Set skills go into the `SkillBook` while worn and are filtered out of every
//! flush. That is safe only because no armor-set skill is learnable: check that
//! before adding one to a skill tree.

use crate::model::stats::BaseStatValues;
use rustc_hash::{FxHashMap, FxHashSet};

use quick_xml::Reader;
use quick_xml::events::Event;

use super::xml::{attr_f64, attr_i32, attr_str};
use tracing::info;

pub const ARMOR_SET_DIR: &str = "data/stats/armorsets";

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ArmorSetSkill {
    pub skill_id: i32,
    pub level: i32,
    /// Defaults to the set's own `minimumPieces`, not 0.
    pub minimum_pieces: i32,
    /// The set's lowest piece must be at least this.
    pub minimum_enchant: i32,
    /// Also needs one of the set's optional items (the shield) equipped.
    pub optional: bool,
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct ArmorSet {
    pub id: i32,
    pub minimum_pieces: i32,
    /// Parsed but never read: a visual set matches by item id and visual id
    /// like any other.
    pub visual: bool,
    pub required_items: Vec<i32>,
    pub optional_items: Vec<i32>,
    pub skills: Vec<ArmorSetSkill>,
    pub stats: ArmorSetStats,
}

pub type ArmorSetStats = BaseStatValues<f64>;

fn set_stat(stats: &mut ArmorSetStats, name: &str, val: f64) {
    match name {
        "STR" => stats.str_ = val,
        "DEX" => stats.dex = val,
        "CON" => stats.con = val,
        "INT" => stats.int_ = val,
        "WIT" => stats.wit = val,
        "MEN" => stats.men = val,
        "CHA" => stats.cha = val,
        "LUC" => stats.luc = val,
        _ => {}
    }
}

#[derive(Debug, Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct ArmorSetData {
    by_id: FxHashMap<i32, ArmorSet>,
    by_item: FxHashMap<i32, Vec<i32>>,
    skill_ids: FxHashSet<i32>,
}

impl ArmorSetData {
    #[must_use]
    pub fn load() -> Self {
        Self::load_from("")
    }

    pub fn load_from(file_path: &str) -> Self {
        let mut by_id: FxHashMap<i32, ArmorSet> = FxHashMap::default();
        {
            // Sorted, because the first file to claim an id wins: readdir order
            // must not decide it.
            for path in super::xml::xml_files_in(format!("{file_path}{ARMOR_SET_DIR}")) {
                let Ok(content) = std::fs::read_to_string(&path) else {
                    continue;
                };
                for set in parse(&content) {
                    by_id.entry(set.id).or_insert(set);
                }
            }
        }
        let mut by_item: FxHashMap<i32, Vec<i32>> = FxHashMap::default();
        let mut skill_ids = FxHashSet::default();
        for set in by_id.values() {
            for &item in set.required_items.iter().chain(set.optional_items.iter()) {
                by_item.entry(item).or_default().push(set.id);
            }
            skill_ids.extend(set.skills.iter().map(|s| s.skill_id));
        }
        // Sorted so that traversal order, and with it `SkillList`, is stable
        // between runs.
        for sets in by_item.values_mut() {
            sets.sort_unstable();
        }
        info!("ArmorSetData: Loaded {} armor sets.", by_id.len());
        Self {
            by_id,
            by_item,
            skill_ids,
        }
    }

    #[must_use]
    pub fn empty() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn get(&self, set_id: i32) -> Option<&ArmorSet> {
        self.by_id.get(&set_id)
    }

    #[must_use]
    pub fn sets_for_item(&self, item_id: i32) -> &[i32] {
        self.by_item.get(&item_id).map_or(&[], |v| v.as_slice())
    }

    /// Such skills must never reach `character_skills`.
    #[must_use]
    pub fn is_armor_set_skill(&self, id: i32) -> bool {
        self.skill_ids.contains(&id)
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.by_id.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.by_id.is_empty()
    }
}

#[derive(Clone, Copy, PartialEq)]
enum ItemList {
    None,
    Required,
    Optional,
}

fn parse(content: &str) -> Vec<ArmorSet> {
    let mut reader = Reader::from_str(content);
    let mut out = Vec::new();
    let mut cur: Option<ArmorSet> = None;
    let mut list = ItemList::None;
    let mut buf = Vec::new();
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e) | Event::Empty(e)) => match e.name().as_ref() {
                "set" => {
                    let id = attr_i32(&e, "id").unwrap_or(-1);
                    cur = Some(ArmorSet {
                        id,
                        minimum_pieces: attr_i32(&e, "minimumPieces").unwrap_or(0),
                        visual: attr_str(&e, "visual").as_deref() == Some("true"),
                        ..Default::default()
                    });
                    list = ItemList::None;
                }
                "requiredItems" => list = ItemList::Required,
                "optionalItems" => list = ItemList::Optional,
                "item" => {
                    if let Some(set) = cur.as_mut()
                        && let Some(id) = attr_i32(&e, "id")
                    {
                        let target = match list {
                            ItemList::Required => Some(&mut set.required_items),
                            ItemList::Optional => Some(&mut set.optional_items),
                            ItemList::None => None,
                        };
                        if let Some(v) = target
                            && !v.contains(&id)
                        {
                            v.push(id);
                        }
                    }
                }
                "skill" => {
                    if let Some(set) = cur.as_mut()
                        && let (Some(skill_id), Some(level)) =
                            (attr_i32(&e, "id"), attr_i32(&e, "level"))
                    {
                        set.skills.push(ArmorSetSkill {
                            skill_id,
                            level,
                            minimum_pieces: attr_i32(&e, "minimumPieces")
                                .unwrap_or(set.minimum_pieces),
                            minimum_enchant: attr_i32(&e, "minimumEnchant").unwrap_or(0),
                            optional: attr_str(&e, "optional").as_deref() == Some("true"),
                        });
                    }
                }
                "stat" => {
                    if let Some(set) = cur.as_mut()
                        && let (Some(ty), Some(val)) = (attr_str(&e, "type"), attr_f64(&e, "val"))
                    {
                        set_stat(&mut set.stats, &ty, val);
                    }
                }
                _ => {}
            },
            Ok(Event::End(e)) => match e.name().as_ref() {
                "set" => {
                    if let Some(set) = cur.take()
                        && set.id >= 0
                    {
                        out.push(set);
                    }
                }
                "requiredItems" | "optionalItems" => list = ItemList::None,
                _ => {}
            },
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
        buf.clear();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn required_and_optional_items_stay_apart() {
        let xml = r#"
        <list>
          <set id="7" minimumPieces="3">
            <requiredItems><item id="58" /><item id="59" /><item id="47" /></requiredItems>
            <optionalItems><item id="628" /></optionalItems>
            <skills>
              <skill id="3006" level="1" minimumPieces="3" />
              <skill id="3543" level="1" optional="true" />
              <skill id="3612" level="1" minimumEnchant="6" />
            </skills>
            <stats><stat type="STR" val="4" /><stat type="CON" val="-1" /></stats>
          </set>
        </list>"#;
        let sets = parse(xml);
        assert_eq!(sets.len(), 1);
        let s = &sets[0];
        assert_eq!(s.required_items, vec![58, 59, 47]);
        assert_eq!(s.optional_items, vec![628]);
        assert!(!s.visual);

        let optional_skill = s.skills.iter().find(|k| k.skill_id == 3543).unwrap();
        assert_eq!(optional_skill.minimum_pieces, 3, "inherits the set's value");
        assert!(optional_skill.optional);
        assert_eq!(optional_skill.minimum_enchant, 0);

        let enchant_skill = s.skills.iter().find(|k| k.skill_id == 3612).unwrap();
        assert_eq!(enchant_skill.minimum_enchant, 6);
        assert!(!enchant_skill.optional);

        assert_eq!(s.stats.str_, 4.0);
        assert_eq!(s.stats.con, -1.0);
        assert_eq!(s.stats.dex, 0.0);
    }

    #[test]
    fn multiple_sets_in_one_file_do_not_bleed() {
        let xml = r#"
        <list>
          <set id="1" minimumPieces="2">
            <requiredItems><item id="10" /><item id="11" /></requiredItems>
            <skills><skill id="100" level="1" /></skills>
          </set>
          <set id="2" minimumPieces="3" visual="true">
            <requiredItems><item id="20" /></requiredItems>
            <skills><skill id="200" level="2" /></skills>
          </set>
        </list>"#;
        let sets = parse(xml);
        assert_eq!(sets.len(), 2);
        assert_eq!(sets[0].required_items, vec![10, 11]);
        commons::assert_empty!(sets[0].optional_items);
        assert_eq!(sets[1].required_items, vec![20], "set 2 keeps only its own");
        assert!(sets[1].visual);
        assert_eq!(sets[1].skills[0].minimum_pieces, 3);
    }
}

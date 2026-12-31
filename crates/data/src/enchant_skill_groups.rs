//! Port of `EnchantSkillGroupsData` (`data/EnchantSkillGroups.xml`) — the
//! per-enchant-level cost/chance table for **skill** enchanting (30 levels on
//! this dist; +1…+20 routes read levels 1–20, the file carries 30). The route
//! map half of Java's class lives on `SkillData` (`enchant_routes`), filled
//! during skill parse. `PLAN_G19_SKILL_ENCHANT.md`.

use crate::xml::XmlTable;
use rustc_hash::FxHashMap;

use crate::xml;
use crate::xml::attr_str;
use quick_xml::events::Event;

/// One `<enchant level=…>` row: everything keyed by the enchant **type**
/// (`NORMAL` / `BLESSED` / `CHANGE` / `IMMORTAL` — the book families).
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct EnchantSkillCost {
    pub level: i32,
    /// `enchantFailLevel` — the sub-level step a failed NORMAL enchant drops
    /// back to (0 = lose the whole route's progress).
    pub enchant_fail_level: i32,
    /// `<sps><sp amount type/>` — the SP price.
    pub sp: FxHashMap<String, i64>,
    /// `<chances><chance value type/>` — success %. Types absent here
    /// (`CHANGE`, `IMMORTAL`) never fail in Java.
    pub chance: FxHashMap<String, i32>,
    /// `<items><item id count type/>` — the required items (Giant's Codex
    /// variants + adena).
    pub items: FxHashMap<String, Vec<(i32, i64)>>,
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct EnchantSkillGroups {
    /// Keyed by enchant level (1-based).
    levels: FxHashMap<i32, EnchantSkillCost>,
}

impl XmlTable for EnchantSkillGroups {
    const FILE: &'static str = "data/EnchantSkillGroups.xml";
    const NAME: &'static str = "EnchantSkillGroups";
    const ENTRIES: &'static str = "enchant levels";

    fn parse(&mut self, content: &str) {
        let mut cur: Option<EnchantSkillCost> = None;
        for event in xml::events_trimmed(content) {
            match event {
                Event::Start(e) | Event::Empty(e) => {
                    let attr = |key: &str| attr_str(&e, key);
                    match e.name().as_ref() {
                        "enchant" => {
                            let level = attr("level").and_then(|v| v.parse().ok()).unwrap_or(0);
                            cur = Some(EnchantSkillCost {
                                level,
                                enchant_fail_level: attr("enchantFailLevel")
                                    .and_then(|v| v.parse().ok())
                                    .unwrap_or(0),
                                ..Default::default()
                            });
                        }
                        "sp" => {
                            if let (Some(c), Some(ty), Some(amount)) =
                                (cur.as_mut(), attr("type"), attr("amount"))
                            {
                                c.sp.insert(ty, amount.parse().unwrap_or(0));
                            }
                        }
                        "chance" => {
                            if let (Some(c), Some(ty), Some(value)) =
                                (cur.as_mut(), attr("type"), attr("value"))
                            {
                                c.chance.insert(ty, value.parse().unwrap_or(0));
                            }
                        }
                        "item" => {
                            if let (Some(c), Some(ty), Some(id)) =
                                (cur.as_mut(), attr("type"), attr("id"))
                            {
                                let count = attr("count").and_then(|v| v.parse().ok()).unwrap_or(0);
                                if let Ok(id) = id.parse() {
                                    c.items.entry(ty).or_default().push((id, count));
                                }
                            }
                        }
                        _ => {}
                    }
                }
                Event::End(e) if e.name().as_ref() == "enchant" => {
                    if let Some(c) = cur.take() {
                        self.levels.insert(c.level, c);
                    }
                }
                _ => {}
            }
        }
    }

    fn entries(&self) -> usize {
        self.levels.len()
    }
}

impl EnchantSkillGroups {
    #[must_use]
    pub fn load_from(root: &str) -> Self {
        Self::read(root)
    }

    #[must_use]
    pub fn empty() -> Self {
        Self::default()
    }

    /// The cost row for enchanting *to* sub-step `n` of a route (Java indexes
    /// the table by `subLevel % 1000`).
    #[must_use]
    pub fn cost_for(&self, enchant_level: i32) -> Option<&EnchantSkillCost> {
        self.levels.get(&enchant_level)
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.levels.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.levels.is_empty()
    }

    #[doc(hidden)]
    pub fn insert_for_test(&mut self, cost: EnchantSkillCost) {
        self.levels.insert(cost.level, cost);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One row per `<enchant>`, its prices and chances keyed by the book type.
    #[test]
    fn enchant_rows_are_keyed_by_level_and_book_type() {
        let groups = xml::parsed(
            EnchantSkillGroups::parse,
            r#"<list>
                <enchant level="1" enchantFailLevel="0">
                    <sps><sp amount="100" type="NORMAL"/><sp amount="400" type="BLESSED"/></sps>
                    <chances><chance value="82" type="NORMAL"/></chances>
                    <items>
                        <item id="6622" count="1" type="NORMAL"/>
                        <item id="57" count="5000" type="NORMAL"/>
                        <item id="9627" count="1" type="CHANGE"/>
                    </items>
                </enchant>
                <enchant level="11" enchantFailLevel="10"></enchant>
                <enchant level="12"><sps><sp amount="7" type="NORMAL"/></sps></enchant>
            </list>"#,
        );

        let first = groups.cost_for(1).expect("level 1");
        assert_eq!((first.level, first.enchant_fail_level), (1, 0));
        assert_eq!(first.sp["NORMAL"], 100);
        assert_eq!(first.sp["BLESSED"], 400);
        assert_eq!(first.chance["NORMAL"], 82);
        assert!(
            !first.chance.contains_key("CHANGE"),
            "a type without a chance never fails"
        );
        assert_eq!(
            first.items["NORMAL"],
            [(6622, 1), (57, 5000)],
            "every item of a type, in file order"
        );
        assert_eq!(first.items["CHANGE"], [(9627, 1)]);

        assert_eq!(groups.cost_for(11).map(|c| c.enchant_fail_level), Some(10));

        let last = groups.cost_for(12).expect("level 12");
        assert_eq!(last.sp["NORMAL"], 7);
        assert!(last.items.is_empty(), "nothing leaks from the row before");
        assert!(groups.cost_for(2).is_none(), "a level the file skips");
    }
}

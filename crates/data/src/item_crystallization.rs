//! `ItemCrystallizationData` (`data/CrystallizableItems.xml`): what
//! crystallizing an item yields beyond its crystals. Per-item lists come from
//! the file; every other crystallizable weapon and armor gets its grade's
//! template with the chances scaled by its crystal count.

use commons::number::ToNumber;
use rustc_hash::FxHashMap;

use quick_xml::events::Event;

use crate::item_data::ItemData;
use crate::item_data::kinds::{CrystalType, ItemKind};
use crate::xml;

const FILE: &str = "data/CrystallizableItems.xml";

/// Java `ItemChanceHolder`: an item id, a percent chance and a count.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ChanceItem {
    pub id: i32,
    pub chance: f64,
    pub count: i64,
}

#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct ItemCrystallizationData {
    /// Java `_items`: the per-item reward lists, read and generated.
    items: FxHashMap<i32, Vec<ChanceItem>>,
}

impl ItemCrystallizationData {
    /// # Panics
    ///
    /// When the file cannot be read.
    #[must_use]
    pub fn load_from(file_path: &str, item_data: &ItemData) -> Self {
        let full_path = format!("{file_path}{FILE}");
        let content = std::fs::read_to_string(&full_path)
            .unwrap_or_else(|e| panic!("ItemCrystallizationData: cannot read {full_path}: {e}"));
        Self::parse(&content, item_data)
    }

    fn parse(content: &str, item_data: &ItemData) -> Self {
        enum Cur {
            None,
            Template(CrystalType, bool),
            Item(i32),
        }

        // `(grade, weapon?)` → the template rewards.
        let mut templates: FxHashMap<(CrystalType, bool), Vec<ChanceItem>> = FxHashMap::default();
        let mut items: FxHashMap<i32, Vec<ChanceItem>> = FxHashMap::default();
        let mut cur = Cur::None;
        let mut list: Vec<ChanceItem> = Vec::new();
        for event in xml::events(content) {
            match event {
                Event::Start(e) | Event::Empty(e) => match e.name().as_ref() {
                    "crystallizable_template" => {
                        let grade = xml::attr_parse(&e, "crystalType").unwrap_or_default();
                        let weapon =
                            xml::attr_str(&e, "crystallizationType").as_deref() == Some("WEAPON");
                        cur = Cur::Template(grade, weapon);
                        list.clear();
                    }
                    "crystallizable_item" => {
                        cur = Cur::Item(xml::attr_i32(&e, "id").unwrap_or(0));
                        list.clear();
                    }
                    "item" => list.push(ChanceItem {
                        id: xml::attr_i32(&e, "id").unwrap_or(0),
                        count: xml::attr_i64(&e, "count").unwrap_or(0),
                        chance: xml::attr_f64(&e, "chance").unwrap_or(0.0),
                    }),
                    _ => {}
                },
                Event::End(e) => match e.name().as_ref() {
                    "crystallizable_template" => {
                        if let Cur::Template(grade, weapon) = cur {
                            templates.insert((grade, weapon), std::mem::take(&mut list));
                        }
                        cur = Cur::None;
                    }
                    "crystallizable_item" => {
                        if let Cur::Item(id) = cur {
                            items.insert(id, std::mem::take(&mut list));
                        }
                        cur = Cur::None;
                    }
                    _ => {}
                },
                _ => {}
            }
        }
        // `generateCrystallizationData`.
        for t in item_data.all() {
            let weapon = match t.kind {
                ItemKind::Weapon => true,
                ItemKind::Armor => false,
                ItemKind::Etc => continue,
            };
            if !t.is_crystallizable() || items.contains_key(&t.item_id) {
                continue;
            }
            if let Some(template) = templates.get(&(t.crystal_type, weapon)) {
                let rewards = template
                    .iter()
                    .map(|r| {
                        // `calculateCrystallizeRewards`.
                        let mut chance = r.chance * f64::from(t.crystal_count);
                        let mut count = r.count;
                        if chance > 100.0 {
                            let mul = (chance / 100.0).ceil();
                            chance /= mul;
                            count *= mul.to_i64();
                        }
                        ChanceItem {
                            id: r.id,
                            chance,
                            count,
                        }
                    })
                    .collect();
                items.insert(t.item_id, rewards);
            }
        }
        Self { items }
    }

    /// Java `getCrystallizationRewards(item)`: the grade's crystals at 100 %
    /// (`crystal_count` already counts the enchant bonus), unless the item's
    /// own list names them, then that list.
    #[must_use]
    pub fn rewards(&self, item_id: i32, crystal_item: i32, crystal_count: i64) -> Vec<ChanceItem> {
        let base = ChanceItem {
            id: crystal_item,
            chance: 100.0,
            count: crystal_count,
        };
        match self.items.get(&item_id) {
            Some(list) => {
                let mut out = Vec::with_capacity(list.len() + 1);
                if !list.iter().any(|r| r.id == crystal_item) {
                    out.push(base);
                }
                out.extend_from_slice(list);
                out
            }
            None => vec![base],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::item_data::template::ItemTemplate;

    fn item(item_id: i32, kind: ItemKind, grade: CrystalType, crystal_count: i32) -> ItemTemplate {
        ItemTemplate {
            item_id,
            kind,
            crystal_type: grade,
            crystal_count,
            ..ItemTemplate::for_test()
        }
    }

    /// A listed item keeps its own list, any other takes its grade's template
    /// scaled by its crystal count, and with neither it yields only crystals.
    #[test]
    fn listed_generated_and_bare_rewards() {
        const CRYSTAL: i32 = 1461;
        let items = ItemData::from_templates(vec![
            item(1, ItemKind::Weapon, CrystalType::A, 100),
            item(2, ItemKind::Weapon, CrystalType::A, 100),
            item(3, ItemKind::Weapon, CrystalType::A, 100),
            item(4, ItemKind::Weapon, CrystalType::A, 500),
            item(5, ItemKind::Armor, CrystalType::A, 100),
            item(6, ItemKind::Weapon, CrystalType::D, 100),
            item(7, ItemKind::Weapon, CrystalType::A, 0),
        ]);
        let cz = ItemCrystallizationData::parse(
            r#"<list>
            <crystallizable_template crystalType="A" crystallizationType="WEAPON">
                <item id="729" count="2" chance="0.5" />
            </crystallizable_template>
            <crystallizable_template crystalType="A" crystallizationType="ARMOR">
                <item id="730" count="1" chance="0.25" />
            </crystallizable_template>
            <crystallizable_item id="1"><item id="800" count="3" chance="40" /></crystallizable_item>
            <crystallizable_item id="2"><item id="1461" count="9" chance="100" /></crystallizable_item>
            </list>"#,
            &items,
        );
        let rewards = |item_id| -> Vec<(i32, f64, i64)> {
            let list = cz.rewards(item_id, CRYSTAL, 77);
            list.iter().map(|r| (r.id, r.chance, r.count)).collect()
        };
        let crystals = (CRYSTAL, 100.0, 77);
        assert_eq!(rewards(1), [crystals, (800, 40.0, 3)], "listed");
        assert_eq!(
            rewards(2),
            [(CRYSTAL, 100.0, 9)],
            "names the crystals itself"
        );
        assert_eq!(rewards(3), [crystals, (729, 50.0, 2)], "weapon template");
        // 250 % is three times the count at a third of it.
        assert_eq!(rewards(4), [crystals, (729, 250.0 / 3.0, 6)]);
        assert_eq!(rewards(5), [crystals, (730, 25.0, 1)], "armor template");
        assert_eq!(rewards(6), [crystals], "no template of its grade");
        assert_eq!(rewards(7), [crystals], "not crystallizable");
    }
}

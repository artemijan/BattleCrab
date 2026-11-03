//! Port of `data/xml/RelicCouponData`: `data/RelicCouponData.xml`'s relic
//! summon coupons, and the chances `RelicsProbList` shows for each. Loads
//! whatever `RelicSystemEnabled` says.
//!
//! A coupon names one relic (`relicId`), or rolls a grade from its
//! `chanceGroups/group` rows, or failing those a relic from its
//! `chanceRollGroups/chanceRoll` rows.
//!
//! Java quirks kept:
//! - Four of the datapack's grade coupons nest `chanceGroups` rows in
//!   `chanceGroups` where Java reads `group` ones, so they do not load.
//! - A chance-roll coupon copies an empty map into itself in place of its
//!   rolls, so its chances are empty and its summon never ends (see
//!   [`RelicCoupon::chance_rolls`]).

use std::collections::BTreeMap;

use quick_xml::events::{BytesStart, Event};
use tracing::info;

use crate::data::item_data::ItemData;
use crate::data::relic_data::{RelicData, RelicGrade};
use crate::data::xml;

pub const RELIC_COUPON_FILE: &str = "data/RelicCouponData.xml";

/// `RelicCouponHolder`.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct RelicCoupon {
    pub item_id: i32,
    /// The one relic the coupon gives; 0 for a rolling coupon.
    pub relic_id: i32,
    pub summon_count: i32,
    /// `(grade, chance)` in grade order, where Java's enum-keyed hash map
    /// has none.
    pub grades: Vec<(RelicGrade, i32)>,
    pub disabled: Vec<i32>,
    /// `(relic id, chance)`. Only its emptiness is ever read: Java rolls
    /// over an empty copy, forever.
    pub chance_rolls: Vec<(i32, i32)>,
}

#[derive(Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct RelicCouponData {
    coupons: BTreeMap<i32, RelicCoupon>,
    /// `CACHED_CHANCES`: `(relic id, chance)` by chance, highest first.
    chances: BTreeMap<i32, Vec<(i32, i64)>>,
}

/// One `coupon` element as read.
#[derive(Default)]
struct Pending {
    item_id: Option<i32>,
    relic_id: Option<i32>,
    summon_count: i32,
    groups: Vec<(RelicGrade, i32)>,
    disabled: Vec<i32>,
    chance_rolls: Vec<(i32, i32)>,
}

impl RelicCouponData {
    pub fn load_from(file_path: &str, items: &ItemData, relics: &RelicData) -> Self {
        let mut data = Self::default();
        if let Ok(content) = std::fs::read_to_string(format!("{file_path}{RELIC_COUPON_FILE}")) {
            data.parse(&content, items);
        }
        data.cache_chances(relics);
        if !data.coupons.is_empty() {
            info!(
                "RelicCouponData: Loaded {} relic coupon data.",
                data.coupons.len()
            );
        }
        data
    }

    fn parse(&mut self, content: &str, items: &ItemData) {
        let mut path: Vec<String> = Vec::new();
        let mut current: Option<Pending> = None;
        for event in xml::events(content) {
            match event {
                Event::Start(e) => {
                    self.element(&e, &path, &mut current);
                    path.push(e.name().as_ref().to_string());
                }
                Event::Empty(e) => {
                    self.element(&e, &path, &mut current);
                    if e.name().as_ref() == "coupon" {
                        self.finish(current.take(), items);
                    }
                }
                Event::End(e) => {
                    path.pop();
                    if e.name().as_ref() == "coupon" {
                        self.finish(current.take(), items);
                    }
                }
                _ => {}
            }
        }
    }

    /// Java's `forEach` reads direct children by name only.
    fn element(&self, e: &BytesStart, path: &[String], current: &mut Option<Pending>) {
        let parents: Vec<&str> = path.iter().map(String::as_str).collect();
        match (e.name().as_ref(), parents.as_slice()) {
            ("coupon", ["list"]) => {
                *current = Some(Pending {
                    item_id: xml::attr_i32(e, "itemId"),
                    relic_id: xml::attr_i32(e, "relicId"),
                    summon_count: xml::attr_i32(e, "summonCount").unwrap_or(1),
                    ..Pending::default()
                });
            }
            ("disabled", ["list", "coupon", "disabledDolls"]) => {
                if let (Some(c), Some(id)) = (current.as_mut(), xml::attr_i32(e, "id")) {
                    c.disabled.push(id);
                }
            }
            ("group", ["list", "coupon", "chanceGroups"]) => {
                let grade = xml::attr_str(e, "grade").and_then(|g| RelicGrade::parse(&g));
                if let (Some(c), Some(grade), Some(chance)) =
                    (current.as_mut(), grade, xml::attr_i32(e, "chance"))
                {
                    match c.groups.iter_mut().find(|(g, _)| *g == grade) {
                        Some(entry) => entry.1 = chance,
                        None => c.groups.push((grade, chance)),
                    }
                }
            }
            ("chanceRoll", ["list", "coupon", "chanceRollGroups"]) => {
                if let (Some(c), Some(id), Some(chance)) = (
                    current.as_mut(),
                    xml::attr_i32(e, "dollId"),
                    xml::attr_i32(e, "chance"),
                ) {
                    match c.chance_rolls.iter_mut().find(|(r, _)| *r == id) {
                        Some(entry) => entry.1 = chance,
                        None => c.chance_rolls.push((id, chance)),
                    }
                }
            }
            _ => {}
        }
    }

    fn finish(&mut self, pending: Option<Pending>, items: &ItemData) {
        let Some(mut p) = pending else {
            return;
        };
        let Some(item_id) = p.item_id else {
            return;
        };
        if items.get(item_id).is_none() {
            info!("RelicCouponData: Could not find coupon with item id {item_id}.");
            return;
        }
        let coupon = RelicCoupon {
            item_id,
            relic_id: 0,
            summon_count: p.summon_count,
            grades: Vec::new(),
            disabled: Vec::new(),
            chance_rolls: Vec::new(),
        };
        if let Some(relic_id) = p.relic_id {
            self.coupons
                .insert(item_id, RelicCoupon { relic_id, ..coupon });
        } else if !p.groups.is_empty() {
            p.groups.sort_by_key(|&(g, _)| g);
            self.coupons.insert(
                item_id,
                RelicCoupon {
                    grades: p.groups,
                    disabled: p.disabled,
                    ..coupon
                },
            );
        } else if !p.chance_rolls.is_empty() {
            self.coupons.insert(
                item_id,
                RelicCoupon {
                    chance_rolls: p.chance_rolls,
                    ..coupon
                },
            );
        }
    }

    /// `cacheChances`.
    fn cache_chances(&mut self, relics: &RelicData) {
        for coupon in self.coupons.values() {
            let mut results: BTreeMap<i32, i64> = BTreeMap::new();
            if coupon.relic_id != 0 {
                results.insert(coupon.relic_id, 10_000_000_000);
            }
            let mut temp: BTreeMap<i32, i32> = BTreeMap::new();
            for &(grade, chance) in &coupon.grades {
                for r in relics.by_grade(grade) {
                    if !coupon.disabled.contains(&r.id) {
                        temp.insert(r.id, chance);
                    }
                }
            }
            let n = temp.len() as i64;
            for (id, chance) in temp {
                results.insert(id, i64::from(chance) * 100_000_000 / n);
            }
            let mut sorted: Vec<(i32, i64)> = results.into_iter().collect();
            sorted.sort_by_key(|&(_, chance)| std::cmp::Reverse(chance));
            self.chances.insert(coupon.item_id, sorted);
        }
    }

    /// `getCouponFromCouponItemId`.
    pub fn get(&self, item_id: i32) -> Option<&RelicCoupon> {
        self.coupons.get(&item_id)
    }

    /// `getCachedChances`.
    pub fn chances(&self, item_id: i32) -> &[(i32, i64)] {
        self.chances.get(&item_id).map_or(&[], Vec::as_slice)
    }

    /// Every coupon, by item id.
    pub fn all(&self) -> impl Iterator<Item = &RelicCoupon> {
        self.coupons.values()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_dist_coupons_load_as_java_reads_them() {
        let items = ItemData::load_from(crate::data::DIST_GAME);
        let relics = RelicData::load_from(crate::data::DIST_GAME, true);
        let data = RelicCouponData::load_from(crate::data::DIST_GAME, &items, &relics);
        let molrang = data.get(101269).unwrap();
        assert_eq!((molrang.relic_id, molrang.summon_count), (1, 1));
        assert_eq!(data.chances(101269), [(1, 10_000_000_000)]);
        // A test coupon's rows are not `group` rows.
        assert!(data.get(100809).is_none());
        let gacha = data.get(100815).unwrap();
        assert_eq!(
            gacha.grades,
            [
                (RelicGrade::Common, 35),
                (RelicGrade::Enhanced, 30),
                (RelicGrade::Superior, 24),
                (RelicGrade::Rare, 11)
            ]
        );
        assert!(gacha.disabled.contains(&121));
        // A chance-roll coupon loads, with no chances.
        let weekly = data.get(101454).unwrap();
        assert_eq!(weekly.chance_rolls.len(), 8);
        assert!(data.chances(101454).is_empty());
    }

    #[test]
    fn grade_coupons_spread_their_chance() {
        let items = ItemData::load_from(crate::data::DIST_GAME);
        let relics = RelicData::load_from(crate::data::DIST_GAME, true);
        let mut data = RelicCouponData::default();
        data.parse(
            r#"<list><coupon itemId="101269"><chanceGroups>
                <group grade="MYTHIC" chance="10" />
            </chanceGroups><disabledDolls><disabled id="96" /></disabledDolls></coupon></list>"#,
            &items,
        );
        data.cache_chances(&relics);
        let c = data.get(101269).unwrap();
        assert_eq!(c.grades, [(RelicGrade::Mythic, 10)]);
        // Four mythic relics left: 10 × 1e8 / 4 each.
        let chances = data.chances(101269);
        assert_eq!(chances.len(), 4);
        assert!(
            chances
                .iter()
                .all(|&(id, ch)| id != 96 && ch == 250_000_000)
        );
    }
}

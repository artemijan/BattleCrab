//! Port of `data/xml/HennaData` + `model/item/Henna` (G16): the dye symbols from
//! `dist/game/data/stats/hennaList.xml`. The runtime flow (draw/remove windows,
//! stat application) lives in `game_loop/character/henna.rs`.
//!
//! The six base-stat bonuses are read (STR/CON/DEX/INT/MEN/WIT), the
//! adena and L-Coin fees, the `<duration time>` the draw windows show, and the
//! `<skill>` grants (336 dyes, six skill ids, none of them in a skill tree, so
//! a dye skill is never also a learned one and stays out of persistence like
//! an armor-set skill).
//!
//! Essence's `hennaList.xml` ships no `<classId>` at all, and its
//! `Henna.isAllowedClass` treats an empty list as "every class" and matches the
//! class **level** (`getPlayerClass().level()`), not the class id. Its
//! `patternLevel` belongs to the potential windows (E9).

use std::collections::{HashMap, HashSet};

use quick_xml::events::Event;
use tracing::{info, warn};

use crate::data::xml;
use crate::data::xml::attr_str;
use crate::model::stats::BaseStat;

const HENNA_FILE: &str = "data/stats/hennaList.xml";

/// Port of `model/item/Henna` — one dye symbol.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Henna {
    pub dye_id: i32,
    pub dye_item_id: i32,
    /// STR/CON/DEX/INT/MEN/WIT bonus (may be negative).
    pub str_: i32,
    pub con: i32,
    pub dex: i32,
    pub int_: i32,
    pub men: i32,
    pub wit: i32,
    /// Dyes + adena consumed to draw the symbol.
    pub wear_count: i64,
    pub wear_fee: i64,
    /// `l2coinfee`: the L-Coin alternative to `wear_fee`.
    pub l2coin_fee: i64,
    /// Dyes returned + adena consumed to remove the symbol.
    pub cancel_count: i64,
    pub cancel_fee: i64,
    /// `l2coinfee_cancel`: the L-Coin alternative to `cancel_fee`.
    pub cancel_l2coin_fee: i64,
    /// `<skill id level>` granted while the dye is worn.
    pub skills: Vec<(i32, i32)>,
    /// Class levels (0 = base class … 3 = 3rd transfer) allowed to wear this
    /// dye (`<classId>` entries); empty means every class.
    pub wear_classes: Vec<i32>,
    /// `<duration time>` in minutes; -1 (Java's default) for a permanent dye.
    pub duration: i32,
}

impl Henna {
    /// `Henna.getBaseStats(stat)`.
    pub fn base_stat(&self, stat: BaseStat) -> i32 {
        match stat {
            BaseStat::Str => self.str_,
            BaseStat::Con => self.con,
            BaseStat::Dex => self.dex,
            BaseStat::Int => self.int_,
            BaseStat::Men => self.men,
            BaseStat::Wit => self.wit,
        }
    }

    /// `Henna.isAllowedClass(player)`: `class_level` is
    /// `player.getPlayerClass().level()`.
    pub fn is_allowed_class(&self, class_level: i32) -> bool {
        self.wear_classes.is_empty() || self.wear_classes.contains(&class_level)
    }
}

/// The summed base-stat bonus of a player's worn dyes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct HennaStatSums {
    pub str_: i32,
    pub con: i32,
    pub dex: i32,
    pub int_: i32,
    pub men: i32,
    pub wit: i32,
}

impl HennaStatSums {
    /// Java `Player.getHennaValue(stat)`.
    pub fn get(&self, stat: BaseStat) -> i32 {
        match stat {
            BaseStat::Str => self.str_,
            BaseStat::Con => self.con,
            BaseStat::Dex => self.dex,
            BaseStat::Int => self.int_,
            BaseStat::Men => self.men,
            BaseStat::Wit => self.wit,
        }
    }
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct HennaData {
    hennas: HashMap<i32, Henna>,
    /// `dyeItemId` → dye id (Java `_hennaItemIdList`).
    by_item: HashMap<i32, i32>,
    /// Every skill id some dye grants.
    skill_ids: HashSet<i32>,
}

impl HennaData {
    pub fn load_from(file_path: &str) -> Self {
        let mut data = Self::default();
        let path = format!("{file_path}{HENNA_FILE}");
        match std::fs::read_to_string(&path) {
            Ok(content) => data.parse(&content),
            Err(e) => warn!("HennaData: cannot read {path}: {e}"),
        }
        info!("HennaData: Loaded {} henna data.", data.hennas.len());
        data
    }

    #[doc(hidden)]
    pub fn empty() -> Self {
        Self::default()
    }

    #[doc(hidden)]
    pub fn insert_for_test(&mut self, henna: Henna) {
        self.insert(henna);
    }

    fn insert(&mut self, henna: Henna) {
        self.by_item.insert(henna.dye_item_id, henna.dye_id);
        self.skill_ids
            .extend(henna.skills.iter().map(|&(id, _)| id));
        self.hennas.insert(henna.dye_id, henna);
    }

    /// `HennaData.getHennaByItemId(itemId)`.
    pub fn by_item_id(&self, item_id: i32) -> Option<&Henna> {
        self.get(*self.by_item.get(&item_id)?)
    }

    /// Whether a dye grants skill `id` — such a skill is session-only.
    pub fn is_henna_skill(&self, id: i32) -> bool {
        self.skill_ids.contains(&id)
    }

    /// The skills the worn dyes grant, the highest level per id (Java's
    /// `addHenna` grants a dye skill only above the level already held).
    pub fn granted_skills(&self, slots: &[Option<i32>]) -> Vec<(i32, i32)> {
        let mut best: HashMap<i32, i32> = HashMap::new();
        for h in slots.iter().filter_map(|d| self.get((*d)?)) {
            for &(id, level) in &h.skills {
                let e = best.entry(id).or_insert(level);
                *e = (*e).max(level);
            }
        }
        let mut out: Vec<(i32, i32)> = best.into_iter().collect();
        out.sort_unstable();
        out
    }

    /// `HennaData.getHenna(id)`.
    pub fn get(&self, dye_id: i32) -> Option<&Henna> {
        self.hennas.get(&dye_id)
    }

    /// `HennaData.getHennaList(player)` — the dyes a class level may draw,
    /// dye-id order (stable so the equip/remove windows list them consistently).
    pub fn list_for_class(&self, class_level: i32) -> Vec<&Henna> {
        let mut list: Vec<&Henna> = self
            .hennas
            .values()
            .filter(|h| h.is_allowed_class(class_level))
            .collect();
        list.sort_by_key(|h| h.dye_id);
        list
    }

    /// Sum the eight base-stat bonuses of the worn dyes (Java `_hennaBaseStats`,
    /// rebuilt by `recalcHennaStats`). Unknown dye ids contribute nothing.
    pub fn stat_sums(&self, slots: &[Option<i32>]) -> HennaStatSums {
        let mut s = HennaStatSums::default();
        for dye_id in slots.iter().filter_map(|d| *d) {
            if let Some(h) = self.get(dye_id) {
                s.str_ += h.str_;
                s.con += h.con;
                s.dex += h.dex;
                s.int_ += h.int_;
                s.men += h.men;
                s.wit += h.wit;
            }
        }
        s
    }

    pub fn len(&self) -> usize {
        self.hennas.len()
    }

    pub fn is_empty(&self) -> bool {
        self.hennas.is_empty()
    }

    fn parse(&mut self, content: &str) {
        let mut cur: Option<Henna> = None;
        for event in xml::events(content) {
            match event {
                Event::Start(e) | Event::Empty(e) => {
                    let attr = |key: &str| attr_str(&e, key);
                    let num = |key: &str| attr(key).and_then(|v| v.parse::<i64>().ok());
                    match e.name().as_ref() {
                        "henna" => {
                            let (Some(dye_id), Some(dye_item_id)) =
                                (num("dyeId"), num("dyeItemId"))
                            else {
                                cur = None;
                                continue;
                            };
                            cur = Some(Henna {
                                dye_id: dye_id as i32,
                                dye_item_id: dye_item_id as i32,
                                str_: 0,
                                con: 0,
                                dex: 0,
                                int_: 0,
                                men: 0,
                                wit: 0,
                                wear_count: 0,
                                wear_fee: 0,
                                l2coin_fee: 0,
                                cancel_count: 0,
                                cancel_fee: 0,
                                cancel_l2coin_fee: 0,
                                skills: Vec::new(),
                                wear_classes: Vec::new(),
                                duration: -1,
                            });
                        }
                        "stats" => {
                            if let Some(h) = cur.as_mut() {
                                h.str_ = num("str").unwrap_or(0) as i32;
                                h.con = num("con").unwrap_or(0) as i32;
                                h.dex = num("dex").unwrap_or(0) as i32;
                                h.int_ = num("int").unwrap_or(0) as i32;
                                h.men = num("men").unwrap_or(0) as i32;
                                h.wit = num("wit").unwrap_or(0) as i32;
                            }
                        }
                        "wear" => {
                            if let Some(h) = cur.as_mut() {
                                h.wear_count = num("count").unwrap_or(0);
                                h.wear_fee = num("fee").unwrap_or(0);
                                h.l2coin_fee = num("l2coinfee").unwrap_or(0);
                            }
                        }
                        "cancel" => {
                            if let Some(h) = cur.as_mut() {
                                h.cancel_count = num("count").unwrap_or(0);
                                h.cancel_fee = num("fee").unwrap_or(0);
                                h.cancel_l2coin_fee = num("l2coinfee_cancel").unwrap_or(0);
                            }
                        }
                        "duration" => {
                            if let Some(h) = cur.as_mut() {
                                h.duration = num("time").unwrap_or(-1) as i32;
                            }
                        }
                        "skill" => {
                            if let (Some(h), Some(id), Some(level)) =
                                (cur.as_mut(), num("id"), num("level"))
                            {
                                h.skills.push((id as i32, level as i32));
                            }
                        }
                        _ => {}
                    }
                }
                // `<classId>N</classId>`: the text child is an allowed class level.
                Event::Text(t) => {
                    if let Some(h) = cur.as_mut()
                        && let s = t.into_inner()
                        && let Ok(id) = s.trim().parse::<i32>()
                    {
                        h.wear_classes.push(id);
                    }
                }
                Event::End(e) if e.name().as_ref() == "henna" => {
                    if let Some(h) = cur.take() {
                        self.insert(h);
                    }
                }
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn load() -> HennaData {
        HennaData::load_from(&format!("{}/../../dist/game/", env!("CARGO_MANIFEST_DIR")))
    }

    #[test]
    fn loads_real_dist_hennas() {
        let data = load();
        assert_eq!(data.len(), 578);

        // dye 181 (Faded Best STR Pattern): STR +1, CON -3, item 49863,
        // wear 10/87000, cancel 5/17400.
        let h = data.get(181).expect("henna 181");
        assert_eq!(h.dye_item_id, 49863);
        assert_eq!(h.str_, 1);
        assert_eq!(h.con, -3);
        assert_eq!(h.dex, 0);
        assert_eq!(h.wear_count, 10);
        assert_eq!(h.wear_fee, 87000);
        assert_eq!(h.cancel_count, 5);
        assert_eq!(h.cancel_fee, 17400);
        assert_eq!(data.by_item_id(49863).map(|h| h.dye_id), Some(181));
        assert!(h.skills.is_empty());
        let with_skills = data
            .list_for_class(0)
            .iter()
            .filter(|h| !h.skills.is_empty())
            .count();
        assert_eq!(with_skills, 336);
        assert!(data.is_henna_skill(83017));

        // No `<classId>` on this dist: every class level may wear every dye.
        assert!(h.wear_classes.is_empty());
        assert!((0..=3).all(|level| h.is_allowed_class(level)));
        assert_eq!(data.list_for_class(0).len(), 578);
    }

    #[test]
    fn a_class_list_matches_the_class_level() {
        let mut data = HennaData::empty();
        let mut h = load().get(181).expect("henna 181").clone();
        h.wear_classes = vec![2, 3];
        data.insert_for_test(h);
        assert!(!data.get(181).unwrap().is_allowed_class(1));
        assert!(data.get(181).unwrap().is_allowed_class(2));
        assert!(data.list_for_class(1).is_empty());
    }
}

//! Port of `data/xml/HennaData` + `model/item/Henna` (G16): the dye symbols from
//! `dist/game/data/stats/hennaList.xml`. The runtime flow (draw/remove windows,
//! stat application) lives in `game_loop/character/henna.rs`.
//!
//! Read: the eight base-stat bonuses (STR/CON/DEX/INT/MEN/WIT/LUC/CHA), the
//! `<duration time>` in minutes, `isPremium` (the dyes the 4th slot takes) and
//! the `<skill>`s a worn dye grants.

use rustc_hash::FxHashMap;

use quick_xml::events::Event;
use tracing::{info, warn};

use crate::model::stats::BaseStat;
use crate::xml;
use crate::xml::attr_str;

const HENNA_FILE: &str = "data/stats/hennaList.xml";

/// Port of `model/item/Henna` — one dye symbol.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Henna {
    pub dye_id: i32,
    pub dye_item_id: i32,
    /// STR/CON/DEX/INT/MEN/WIT/LUC/CHA bonus (may be negative).
    pub str_: i32,
    pub con: i32,
    pub dex: i32,
    pub int_: i32,
    pub men: i32,
    pub wit: i32,
    pub luc: i32,
    pub cha: i32,
    /// Dyes + adena consumed to draw the symbol.
    pub wear_count: i64,
    pub wear_fee: i64,
    /// Dyes returned + adena consumed to remove the symbol.
    pub cancel_count: i64,
    pub cancel_fee: i64,
    /// Class ids allowed to wear this dye (`<classId>` entries).
    pub wear_classes: Vec<i32>,
    /// `<duration time>` in minutes; -1 (Java's default) for a permanent dye.
    pub duration: i32,
    /// `isPremium` — drawn only into the premium (4th) slot unless
    /// `EnableAnyHennaAtPremiumSlot`.
    #[serde(default)]
    pub is_premium: bool,
    /// `<skill id level>`s granted while worn (`addSkill(skill, false)`).
    /// Java files `SkillData.getSkill`, which is `null` for an unknown skill
    /// and then ignored by `addSkill`; here such a pair is still listed and
    /// `game_loop::character::henna` skips it.
    #[serde(default)]
    pub skills: Vec<(i32, i32)>,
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
            BaseStat::Luc => self.luc,
            BaseStat::Cha => self.cha,
        }
    }

    /// `Henna.isAllowedClass(classId)`.
    pub fn is_allowed_class(&self, class_id: i32) -> bool {
        self.wear_classes.contains(&class_id)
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
    pub luc: i32,
    pub cha: i32,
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
            BaseStat::Luc => self.luc,
            BaseStat::Cha => self.cha,
        }
    }
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct HennaData {
    hennas: FxHashMap<i32, Henna>,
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
        self.hennas.insert(henna.dye_id, henna);
    }

    /// `HennaData.getHenna(id)`.
    pub fn get(&self, dye_id: i32) -> Option<&Henna> {
        self.hennas.get(&dye_id)
    }

    /// `HennaData.getHennaList(classId)` — the dyes a class may draw, dye-id
    /// order (stable so the equip/remove windows list them consistently).
    pub fn list_for_class(&self, class_id: i32) -> Vec<&Henna> {
        let mut list: Vec<&Henna> = self
            .hennas
            .values()
            .filter(|h| h.is_allowed_class(class_id))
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
                s.luc += h.luc;
                s.cha += h.cha;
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
                                luc: 0,
                                cha: 0,
                                wit: 0,
                                wear_count: 0,
                                wear_fee: 0,
                                cancel_count: 0,
                                cancel_fee: 0,
                                wear_classes: Vec::new(),
                                duration: -1,
                                // `set.getBoolean("isPremium", false)`.
                                is_premium: attr("isPremium")
                                    .is_some_and(|v| v.eq_ignore_ascii_case("true")),
                                skills: Vec::new(),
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
                                h.luc = num("luc").unwrap_or(0) as i32;
                                h.cha = num("cha").unwrap_or(0) as i32;
                            }
                        }
                        "wear" => {
                            if let Some(h) = cur.as_mut() {
                                h.wear_count = num("count").unwrap_or(0);
                                h.wear_fee = num("fee").unwrap_or(0);
                            }
                        }
                        "cancel" => {
                            if let Some(h) = cur.as_mut() {
                                h.cancel_count = num("count").unwrap_or(0);
                                h.cancel_fee = num("fee").unwrap_or(0);
                            }
                        }
                        "duration" => {
                            if let Some(h) = cur.as_mut() {
                                h.duration = num("time").unwrap_or(-1) as i32;
                            }
                        }
                        "skill" => {
                            if let Some(h) = cur.as_mut()
                                && let (Some(id), Some(level)) = (num("id"), num("level"))
                            {
                                h.skills.push((id as i32, level as i32));
                            }
                        }
                        _ => {}
                    }
                }
                // `<classId>N</classId>`: the text child is the allowed class id.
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
                        self.hennas.insert(h.dye_id, h);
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

    fn parse(content: &str) -> HennaData {
        let mut data = HennaData::default();
        data.parse(content);
        data
    }

    #[test]
    fn a_dye_takes_its_elements_or_their_defaults() {
        let data = parse(
            r#"<list>
            <henna dyeId="5" dyeItemId="50" isPremium="true">
                <stats str="1" con="-3" luc="2" />
                <wear count="10" fee="37000" /><cancel count="5" fee="7400" />
                <duration time="60" />
                <skill id="70" level="1" /><skill id="71" level="2" />
                <classId>11</classId><classId>12</classId>
            </henna>
            <henna dyeId="1" dyeItemId="10"><stats str="4" /><classId>11</classId></henna>
            <henna dyeId="2"><classId>11</classId></henna>
            </list>"#,
        );
        assert_eq!(data.len(), 2, "a dye needs its item");
        let dye = data.get(5).unwrap();
        assert_eq!((dye.str_, dye.con, dye.dex), (1, -3, 0));
        assert_eq!(dye.base_stat(BaseStat::Luc), 2);
        assert_eq!((dye.wear_count, dye.wear_fee), (10, 37_000));
        assert_eq!((dye.cancel_count, dye.cancel_fee), (5, 7_400));
        assert_eq!(dye.skills, [(70, 1), (71, 2)]);
        assert!(dye.is_premium);
        assert_eq!(dye.duration, 60);
        let plain = data.get(1).unwrap();
        assert!(!plain.is_premium);
        assert_eq!(plain.duration, -1, "permanent");

        let dyes = |class| -> Vec<i32> {
            let list = data.list_for_class(class);
            list.iter().map(|h| h.dye_id).collect()
        };
        assert_eq!(dyes(11), [1, 5], "by dye id");
        assert_eq!(dyes(12), [5]);
        assert!(dyes(0).is_empty());

        let sums = data.stat_sums(&[Some(5), None, Some(1), Some(999)]);
        assert_eq!((sums.str_, sums.con, sums.luc), (5, -3, 2));
    }

    #[test]
    fn a_later_dye_replaces_the_earlier_one() {
        let data = parse(
            r#"<list>
            <henna dyeId="1" dyeItemId="10"><stats str="1" con="1" /><classId>11</classId></henna>
            <henna dyeId="1" dyeItemId="20"><stats str="2" /><classId>12</classId></henna>
            </list>"#,
        );
        let dye = data.get(1).unwrap();
        assert_eq!((dye.dye_item_id, dye.str_, dye.con), (20, 2, 0));
        assert_eq!(dye.wear_classes, [12]);
    }
}

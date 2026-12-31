//! Port of `data/xml/HennaData` + `model/item/Henna` (G16): the dye symbols from
//! `dist/game/data/stats/hennaList.xml`. The runtime flow (draw/remove windows,
//! stat application) lives in `game_loop/character/henna.rs`.
//!
//! Read: the eight base-stat bonuses (STR/CON/DEX/INT/MEN/WIT/LUC/CHA), the
//! `<duration time>` in minutes, `isPremium` (the dyes the 4th slot takes) and
//! the `<skill>`s a worn dye grants.

use crate::xml::XmlTable;
use rustc_hash::FxHashMap;

use quick_xml::events::Event;

use crate::model::stats::BaseStatValues;
use crate::xml;
use crate::xml::{attr_i32, attr_str};

/// Port of `model/item/Henna` — one dye symbol.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Henna {
    pub dye_id: i32,
    pub dye_item_id: i32,
    /// What it adds to each base stat (may be negative).
    pub stats: HennaStats,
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
    /// `Henna.isAllowedClass(classId)`.
    #[must_use]
    pub fn is_allowed_class(&self, class_id: i32) -> bool {
        self.wear_classes.contains(&class_id)
    }
}

/// The base-stat bonus of one dye, or summed over a player's worn dyes.
pub type HennaStats = BaseStatValues<i32>;

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct HennaData {
    hennas: FxHashMap<i32, Henna>,
}

impl XmlTable for HennaData {
    const FILE: &'static str = "data/stats/hennaList.xml";
    const NAME: &'static str = "HennaData";
    const ENTRIES: &'static str = "henna data";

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
                                (attr_i32(&e, "dyeId"), attr_i32(&e, "dyeItemId"))
                            else {
                                cur = None;
                                continue;
                            };
                            cur = Some(Henna {
                                dye_id,
                                dye_item_id,
                                stats: HennaStats::default(),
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
                                let bonus = |key| attr_i32(&e, key).unwrap_or(0);
                                h.stats = HennaStats {
                                    str_: bonus("str"),
                                    con: bonus("con"),
                                    dex: bonus("dex"),
                                    int_: bonus("int"),
                                    men: bonus("men"),
                                    wit: bonus("wit"),
                                    luc: bonus("luc"),
                                    cha: bonus("cha"),
                                };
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
                                h.duration = attr_i32(&e, "time").unwrap_or(-1);
                            }
                        }
                        "skill" => {
                            if let Some(h) = cur.as_mut()
                                && let (Some(id), Some(level)) =
                                    (attr_i32(&e, "id"), attr_i32(&e, "level"))
                            {
                                h.skills.push((id, level));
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

    fn entries(&self) -> usize {
        self.hennas.len()
    }
}

impl HennaData {
    #[must_use]
    pub fn load_from(root: &str) -> Self {
        Self::read(root)
    }

    #[doc(hidden)]
    #[must_use]
    pub fn empty() -> Self {
        Self::default()
    }

    #[doc(hidden)]
    pub fn insert_for_test(&mut self, henna: Henna) {
        self.hennas.insert(henna.dye_id, henna);
    }

    /// `HennaData.getHenna(id)`.
    #[must_use]
    pub fn get(&self, dye_id: i32) -> Option<&Henna> {
        self.hennas.get(&dye_id)
    }

    /// `HennaData.getHennaList(classId)` — the dyes a class may draw, dye-id
    /// order (stable so the equip/remove windows list them consistently).
    #[must_use]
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
    #[must_use]
    pub fn stat_sums(&self, slots: &[Option<i32>]) -> HennaStats {
        let mut s = HennaStats::default();
        for dye_id in slots.iter().filter_map(|d| *d) {
            if let Some(h) = self.get(dye_id) {
                s += h.stats;
            }
        }
        s
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.hennas.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.hennas.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(content: &str) -> HennaData {
        xml::parsed(HennaData::parse, content)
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
        assert_eq!((dye.stats.str_, dye.stats.con, dye.stats.dex), (1, -3, 0));
        assert_eq!(dye.stats.luc, 2);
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
        commons::assert_empty!(dyes(0));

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
        assert_eq!((dye.dye_item_id, dye.stats.str_, dye.stats.con), (20, 2, 0));
        assert_eq!(dye.wear_classes, [12]);
    }
}

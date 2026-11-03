//! Port of `data/xml/SubjugationData` and `data/xml/SubjugationGacha`: the
//! purge categories, their hot times and the points each monster gives
//! (`data/SubjugationData.xml`), and the key gacha's items with their rates
//! (`data/SubjugationGacha.xml`).

use std::collections::HashMap;

use quick_xml::events::Event;
use tracing::info;

use crate::data::xml;

pub const SUBJUGATION_FILE: &str = "data/SubjugationData.xml";
pub const SUBJUGATION_GACHA_FILE: &str = "data/SubjugationGacha.xml";

/// `SubjugationHolder`.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct Subjugation {
    pub category: i32,
    /// `(from hour, to hour)`, the hour of the day at or after the first and
    /// before the second.
    pub hottimes: Vec<(i32, i32)>,
    pub npcs: HashMap<i32, i32>,
}

#[derive(Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct SubjugationData {
    subjugations: Vec<Subjugation>,
    /// The gacha's `(item id, rate)` per category, in file order.
    gacha: HashMap<i32, Vec<(i32, f64)>>,
}

impl SubjugationData {
    pub fn load_from(file_path: &str) -> Self {
        let mut data = Self::default();
        if let Ok(content) = std::fs::read_to_string(format!("{file_path}{SUBJUGATION_FILE}")) {
            for event in xml::events(&content) {
                match event {
                    Event::Start(e) | Event::Empty(e) if e.name().as_ref() == "purge" => {
                        let (Some(category), Some(hottimes)) =
                            (xml::attr_i32(&e, "category"), xml::attr_str(&e, "hottimes"))
                        else {
                            continue;
                        };
                        let hottimes = hottimes
                            .split(';')
                            .filter_map(|range| {
                                let (from, to) = range.split_once('-')?;
                                Some((from.trim().parse().ok()?, to.trim().parse().ok()?))
                            })
                            .collect();
                        data.subjugations.push(Subjugation {
                            category,
                            hottimes,
                            npcs: HashMap::new(),
                        });
                    }
                    Event::Start(e) | Event::Empty(e) if e.name().as_ref() == "npc" => {
                        if let (Some(purge), Some(id), Some(points)) = (
                            data.subjugations.last_mut(),
                            xml::attr_i32(&e, "id"),
                            xml::attr_i32(&e, "points"),
                        ) {
                            purge.npcs.insert(id, points);
                        }
                    }
                    _ => {}
                }
            }
        }
        info!("SubjugationData: Loaded {} data.", data.subjugations.len());

        if let Ok(content) = std::fs::read_to_string(format!("{file_path}{SUBJUGATION_GACHA_FILE}"))
        {
            let mut category = None;
            for event in xml::events(&content) {
                match event {
                    Event::Start(e) | Event::Empty(e) if e.name().as_ref() == "purge" => {
                        category = xml::attr_i32(&e, "category");
                        if let Some(category) = category {
                            data.gacha.insert(category, Vec::new());
                        }
                    }
                    Event::Start(e) | Event::Empty(e) if e.name().as_ref() == "item" => {
                        if let (Some(category), Some(id), Some(rate)) =
                            (category, xml::attr_i32(&e, "id"), xml::attr_f64(&e, "rate"))
                            && let Some(items) = data.gacha.get_mut(&category)
                        {
                            items.push((id, rate));
                        }
                    }
                    _ => {}
                }
            }
        }
        info!("SubjugationGacha: Loaded {} data.", data.gacha.len());
        data
    }

    /// `getSubjugation(category)`: the first purge of that category.
    pub fn get(&self, category: i32) -> Option<&Subjugation> {
        self.subjugations.iter().find(|s| s.category == category)
    }

    /// The purge whose monsters include `npc_id`, first in file order.
    pub fn by_npc(&self, npc_id: i32) -> Option<&Subjugation> {
        self.subjugations
            .iter()
            .find(|s| s.npcs.contains_key(&npc_id))
    }

    /// `SubjugationGacha.getSubjugation(category)`.
    pub fn gacha(&self, category: i32) -> Option<&[(i32, f64)]> {
        self.gacha.get(&category).map(Vec::as_slice)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_dist_has_nine_purges_and_their_gachas() {
        let data = SubjugationData::load_from(crate::data::DIST_GAME);
        let cruma = data.get(1).unwrap();
        assert_eq!(cruma.hottimes, [(12, 14), (19, 23)]);
        assert_eq!(cruma.npcs.get(&22200), Some(&200));
        assert_eq!(data.by_npc(20968).map(|s| s.category), Some(2));
        assert!((1..=9).all(|c| data.get(c).is_some() && data.gacha(c).is_some()));
        assert!(data.get(10).is_none());
        assert_eq!(
            data.gacha(1).unwrap()[..3],
            [(95432, 10.0), (95433, 10.0), (95481, 20.0)]
        );
    }
}

//! Port of `data/xml/HennaCombinationData` (`data/stats/hennaCombinations.xml`):
//! what a worn dye composes into, the items and adena it costs, its chance,
//! and the dye (and item) each outcome leaves.

use quick_xml::events::Event;
use tracing::info;

use crate::data::xml;

pub const HENNA_COMBINATION_FILE: &str = "data/stats/hennaCombinations.xml";

/// `CombinationHennaReward`: the dye the slot ends with, and an item given
/// beside it (`id` -1 for none).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CombinationReward {
    pub henna_id: i32,
    pub id: i32,
    pub count: i32,
}

/// `CombinationHenna`. An item id of -1 asks for nothing.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct CombinationHenna {
    pub dye_id: i32,
    pub item_one: i32,
    pub count_one: i64,
    pub item_two: i32,
    pub count_two: i64,
    pub commission: i64,
    /// Percent; Java's `float`.
    pub chance: f32,
    pub on_success: Option<CombinationReward>,
    pub on_failure: Option<CombinationReward>,
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct HennaCombinationData {
    /// File order, which `RequestNewHennaCompose` searches in.
    pub combinations: Vec<CombinationHenna>,
}

impl HennaCombinationData {
    pub fn load_from(file_path: &str) -> Self {
        let mut data = Self::default();
        let Ok(content) = std::fs::read_to_string(format!("{file_path}{HENNA_COMBINATION_FILE}"))
        else {
            return data;
        };
        let mut current: Option<CombinationHenna> = None;
        for event in xml::events(&content) {
            let empty = matches!(event, Event::Empty(_));
            match event {
                Event::Start(e) | Event::Empty(e) if e.name().as_ref() == "henna" => {
                    let long = |key, default| {
                        xml::attr_str(&e, key)
                            .and_then(|s| s.parse().ok())
                            .unwrap_or(default)
                    };
                    let henna = CombinationHenna {
                        dye_id: xml::attr_i32(&e, "dyeId").unwrap_or(0),
                        item_one: xml::attr_i32(&e, "itemOne").unwrap_or(-1),
                        count_one: long("countOne", 1),
                        item_two: xml::attr_i32(&e, "itemTwo").unwrap_or(-1),
                        count_two: long("countTwo", 1),
                        commission: long("commission", 0),
                        chance: xml::attr_str(&e, "chance")
                            .and_then(|s| s.parse().ok())
                            .unwrap_or(33.0),
                        on_success: None,
                        on_failure: None,
                    };
                    if empty {
                        data.combinations.push(henna);
                    } else {
                        current = Some(henna);
                    }
                }
                Event::End(e) if e.name().as_ref() == "henna" => {
                    if let Some(henna) = current.take() {
                        data.combinations.push(henna);
                    }
                }
                Event::Start(e) | Event::Empty(e) if e.name().as_ref() == "reward" => {
                    let Some(henna) = current.as_mut() else {
                        continue;
                    };
                    let reward = CombinationReward {
                        henna_id: xml::attr_i32(&e, "dyeId").unwrap_or(0),
                        id: xml::attr_i32(&e, "id").unwrap_or(-1),
                        count: xml::attr_i32(&e, "count").unwrap_or(0),
                    };
                    match xml::attr_str(&e, "type").as_deref() {
                        Some("ON_SUCCESS") => henna.on_success = Some(reward),
                        Some("ON_FAILURE") => henna.on_failure = Some(reward),
                        _ => {}
                    }
                }
                _ => {}
            }
        }
        info!(
            "HennaCombinationData: Loaded {} henna combinations.",
            data.combinations.len()
        );
        data
    }

    /// The combinations of `dye_id`, file order.
    pub fn of(&self, dye_id: i32) -> impl Iterator<Item = &CombinationHenna> {
        self.combinations.iter().filter(move |c| c.dye_id == dye_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_dist_file_loads() {
        let d = HennaCombinationData::load_from(crate::data::DIST_GAME);
        let first = d.of(337).next().expect("STR Pattern <STR +1>");
        assert_eq!(
            (
                first.item_one,
                first.item_two,
                first.count_two,
                first.commission,
                first.chance
            ),
            (-1, 96623, 1, 400_000, 50.0)
        );
        assert_eq!(
            first.on_success,
            Some(CombinationReward {
                henna_id: 338,
                id: -1,
                count: 0
            })
        );
        assert_eq!(first.on_failure.map(|r| r.henna_id), Some(337));
        assert!(d.combinations.iter().all(|c| c.on_success.is_some()));
    }
}

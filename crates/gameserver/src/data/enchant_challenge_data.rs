//! Port of `data/xml/EnchantChallengePointData` (`data/EnchantChallengePoints.xml`):
//! the points a destroyed item earns its group, the cap on them, the fee of
//! each option and each group's options.

use std::collections::HashMap;

use quick_xml::events::Event;
use tracing::info;

use crate::data::item_data::ItemData;
use crate::data::xml;

pub const CHALLENGE_POINTS_FILE: &str = "data/EnchantChallengePoints.xml";

/// `OPTION_PROB_INC1`/`2`: shown as extra chance in the rate list.
pub const OPTION_PROB_INC1: i32 = 0;
pub const OPTION_PROB_INC2: i32 = 1;
/// `OPTION_OVER_UP_PROB`: a supported success may step +2.
pub const OPTION_OVER_UP_PROB: i32 = 2;
/// `OPTION_NUM_RESET_PROB`: a failure keeps the item at 0.
pub const OPTION_NUM_RESET_PROB: i32 = 3;
/// `OPTION_NUM_DOWN_PROB`: a failure keeps the item one level down.
pub const OPTION_NUM_DOWN_PROB: i32 = 4;
/// `OPTION_NUM_PROTECT_PROB`: a failure keeps the level.
pub const OPTION_NUM_PROTECT_PROB: i32 = 5;

/// `EnchantChallengePointsOptionInfo`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ChallengeOption {
    pub chance: i32,
    pub min_enchant: i32,
    pub max_enchant: i32,
}

impl ChallengeOption {
    /// Whether an item at `enchant` is within the option's range.
    pub fn covers(&self, enchant: i32) -> bool {
        enchant >= self.min_enchant && enchant <= self.max_enchant
    }
}

/// `EnchantChallengePointsItemInfo`.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct ChallengeItem {
    pub group_id: i32,
    /// The points a failure at an enchant level earns.
    pub points_by_enchant: HashMap<i32, i32>,
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct EnchantChallengeData {
    pub max_points: i32,
    pub max_ticket_charge: i32,
    fees: HashMap<i32, i32>,
    options: HashMap<i32, HashMap<i32, ChallengeOption>>,
    items: HashMap<i32, ChallengeItem>,
}

impl EnchantChallengeData {
    /// Items missing from `item_data` are skipped, as Java logs and skips
    /// them.
    pub fn load_from(file_path: &str, item_data: &ItemData) -> Self {
        let mut data = Self::default();
        let Ok(content) = std::fs::read_to_string(format!("{file_path}{CHALLENGE_POINTS_FILE}"))
        else {
            return data;
        };
        let mut text_of: Option<&'static str> = None;
        let mut group_id = 0;
        let mut item: Option<(Vec<i32>, HashMap<i32, i32>)> = None;
        for event in xml::events(&content) {
            match event {
                Event::Start(e) if e.name().as_ref() == "maxPoints" => text_of = Some("maxPoints"),
                Event::Start(e) if e.name().as_ref() == "maxTicketCharge" => {
                    text_of = Some("maxTicketCharge")
                }
                Event::Text(t) => {
                    let value = t.into_inner().trim().parse().unwrap_or(0);
                    match text_of.take() {
                        Some("maxPoints") => data.max_points = value,
                        Some("maxTicketCharge") => data.max_ticket_charge = value,
                        _ => {}
                    }
                }
                Event::Start(e) if e.name().as_ref() == "group" => {
                    group_id = xml::attr_i32(&e, "id").unwrap_or(0);
                    data.options.entry(group_id).or_default();
                }
                Event::End(e) if e.name().as_ref() == "group" => group_id = 0,
                Event::Start(e) | Event::Empty(e) if e.name().as_ref() == "option" => {
                    let (Some(index), fee) = (xml::attr_i32(&e, "index"), xml::attr_i32(&e, "fee"))
                    else {
                        continue;
                    };
                    if group_id == 0 {
                        if let Some(fee) = fee {
                            data.fees.insert(index, fee);
                        }
                    } else if let (Some(chance), Some(min_enchant), Some(max_enchant)) = (
                        xml::attr_i32(&e, "chance"),
                        xml::attr_i32(&e, "minEnchant"),
                        xml::attr_i32(&e, "maxEnchant"),
                    ) {
                        data.options.entry(group_id).or_default().insert(
                            index,
                            ChallengeOption {
                                chance,
                                min_enchant,
                                max_enchant,
                            },
                        );
                    }
                }
                Event::Start(e) if e.name().as_ref() == "item" && group_id != 0 => {
                    let ids = xml::attr_str(&e, "id")
                        .unwrap_or_default()
                        .split(';')
                        .filter_map(|s| s.trim().parse().ok())
                        .collect();
                    item = Some((ids, HashMap::new()));
                }
                Event::Start(e) | Event::Empty(e) if e.name().as_ref() == "enchant" => {
                    if let (Some((_, levels)), Some(level), Some(points)) = (
                        item.as_mut(),
                        xml::attr_i32(&e, "level"),
                        xml::attr_i32(&e, "points"),
                    ) {
                        levels.insert(level, points);
                    }
                }
                Event::End(e) if e.name().as_ref() == "item" => {
                    if let Some((ids, levels)) = item.take() {
                        for id in ids {
                            if item_data.get(id).is_some() {
                                data.items.insert(
                                    id,
                                    ChallengeItem {
                                        group_id,
                                        points_by_enchant: levels.clone(),
                                    },
                                );
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        info!(
            "EnchantChallengePointData: Loaded {} groups and {} options.",
            data.options.len(),
            data.fees.len()
        );
        data
    }

    /// `getInfoByItemId`.
    pub fn item(&self, item_id: i32) -> Option<&ChallengeItem> {
        self.items.get(&item_id)
    }

    /// `getOptionInfo`.
    pub fn option(&self, group_id: i32, index: i32) -> Option<&ChallengeOption> {
        self.options.get(&group_id)?.get(&index)
    }

    /// `getFeeForOptionIndex`.
    pub fn fee(&self, index: i32) -> Option<i32> {
        self.fees.get(&index).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_dist_file_loads() {
        let items = crate::data::item_data::ItemData::load_from(crate::data::DIST_GAME);
        let d = EnchantChallengeData::load_from(crate::data::DIST_GAME, &items);
        assert_eq!((d.max_points, d.max_ticket_charge), (150, 3));
        assert_eq!(d.fee(4), Some(100));
        assert_eq!(
            d.option(1, OPTION_NUM_PROTECT_PROB),
            Some(&ChallengeOption {
                chance: 30,
                min_enchant: 1,
                max_enchant: 3
            })
        );
        assert_eq!(d.option(1, OPTION_OVER_UP_PROB), None, "group 1 has none");
        // Ring of Core and its sealed twin share one entry.
        for id in [6662, 95329] {
            let ring = d.item(id).expect("Ring of Core");
            assert_eq!(ring.group_id, 1);
            assert_eq!(ring.points_by_enchant.get(&4), Some(&4));
        }
        assert_eq!(d.item(91862).map(|i| i.group_id), Some(3), "Dragon Belt");
    }
}

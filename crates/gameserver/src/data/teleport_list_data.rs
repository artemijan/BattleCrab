//! Port of `data/xml/TeleportListData` and `data/xml/RaidTeleportListData` —
//! `data/TeleportListData.xml` (the client's teleport window: `<teleport id
//! price special>` with its own `x y z` or `<location>` children) and
//! `data/RaidTeleportListData.xml` (the raid window: `<teleport id x y z
//! price>`, keyed by the boss's npc id).

use std::collections::HashMap;

use crate::data::xml;
use quick_xml::events::{BytesStart, Event};
use tracing::info;

pub const TELEPORT_LIST_FILE: &str = "data/TeleportListData.xml";
pub const RAID_TELEPORT_LIST_FILE: &str = "data/RaidTeleportListData.xml";

/// Java `TeleportListHolder`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct TeleportListHolder {
    pub loc_id: i32,
    pub locations: Vec<(i32, i32, i32)>,
    pub price: i32,
    pub special: bool,
}

impl TeleportListHolder {
    /// `getLocation`: one of the locations at random.
    pub fn location(&self) -> (i32, i32, i32) {
        self.locations[commons::util::rnd::get(self.locations.len() as i32) as usize]
    }
}

#[derive(Debug, Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct TeleportListData {
    teleports: HashMap<i32, TeleportListHolder>,
}

fn int(e: &BytesStart, key: &str) -> Option<i32> {
    xml::attr_str(e, key).and_then(|v| v.trim().parse().ok())
}

fn xyz(e: &BytesStart) -> (i32, i32, i32) {
    (
        int(e, "x").unwrap_or(0),
        int(e, "y").unwrap_or(0),
        int(e, "z").unwrap_or(0),
    )
}

impl TeleportListData {
    /// `TeleportListData.load`. A teleport without `<location>` children
    /// goes to its own `x y z`.
    pub fn load_from(file_path: &str) -> Self {
        let mut data = Self::default();
        if let Ok(content) = std::fs::read_to_string(format!("{file_path}{TELEPORT_LIST_FILE}")) {
            let mut current: Option<(TeleportListHolder, (i32, i32, i32))> = None;
            fn finish(
                data: &mut TeleportListData,
                (mut tp, own): (TeleportListHolder, (i32, i32, i32)),
            ) {
                if tp.locations.is_empty() {
                    tp.locations.push(own);
                }
                data.teleports.insert(tp.loc_id, tp);
            }
            for event in xml::events(&content) {
                let empty = matches!(event, Event::Empty(_));
                match event {
                    Event::Start(e) | Event::Empty(e) if e.name().as_ref() == "teleport" => {
                        let (Some(loc_id), Some(price)) = (int(&e, "id"), int(&e, "price")) else {
                            continue;
                        };
                        let special = xml::attr_str(&e, "special")
                            .is_some_and(|v| v.trim().eq_ignore_ascii_case("true"));
                        let tp = TeleportListHolder {
                            loc_id,
                            locations: Vec::new(),
                            price,
                            special,
                        };
                        if empty {
                            finish(&mut data, (tp, xyz(&e)));
                        } else {
                            current = Some((tp, xyz(&e)));
                        }
                    }
                    Event::Start(e) | Event::Empty(e) if e.name().as_ref() == "location" => {
                        if let Some((tp, _)) = current.as_mut() {
                            tp.locations.push(xyz(&e));
                        }
                    }
                    Event::End(e) if e.name().as_ref() == "teleport" => {
                        if let Some(entry) = current.take() {
                            finish(&mut data, entry);
                        }
                    }
                    _ => {}
                }
            }
        }
        info!(
            "TeleportListData: Loaded {} teleports.",
            data.teleports.len()
        );
        data
    }

    /// `RaidTeleportListData.load`: one location each, never special.
    pub fn load_raid_from(file_path: &str) -> Self {
        let mut data = Self::default();
        if let Ok(content) =
            std::fs::read_to_string(format!("{file_path}{RAID_TELEPORT_LIST_FILE}"))
        {
            for event in xml::events(&content) {
                let (Event::Empty(e) | Event::Start(e)) = event else {
                    continue;
                };
                if e.name().as_ref() != "teleport" {
                    continue;
                }
                let (Some(loc_id), Some(price)) = (int(&e, "id"), int(&e, "price")) else {
                    continue;
                };
                data.teleports.insert(
                    loc_id,
                    TeleportListHolder {
                        loc_id,
                        locations: vec![xyz(&e)],
                        price,
                        special: false,
                    },
                );
            }
        }
        info!(
            "RaidTeleportListData: Loaded {} teleports.",
            data.teleports.len()
        );
        data
    }

    /// `getTeleport(id)`.
    pub fn get(&self, id: i32) -> Option<&TeleportListHolder> {
        self.teleports.get(&id)
    }

    pub fn len(&self) -> usize {
        self.teleports.len()
    }

    pub fn is_empty(&self) -> bool {
        self.teleports.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_the_dist_teleport_lists() {
        let data = TeleportListData::load_from(crate::data::DIST_GAME);
        // 210 lines, one (545) commented out.
        assert_eq!(data.len(), 209);
        let dion = data.get(7).unwrap();
        assert_eq!(
            (dion.locations.clone(), dion.price, dion.special),
            (vec![(15689, 142953, -2696)], 1000, false)
        );
        assert_eq!(data.get(21).unwrap().locations.len(), 4);
        assert!(data.get(475).unwrap().special);

        let raid = TeleportListData::load_raid_from(crate::data::DIST_GAME);
        let kata = raid.get(25125).unwrap();
        assert_eq!(
            (kata.locations.clone(), kata.price),
            (vec![(135519, -17294, -2576)], 10)
        );
    }
}

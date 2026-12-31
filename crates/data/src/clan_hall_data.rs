//! `data/residences/clanHalls/**` — the 48 clan-hall definitions, one XML per
//! hall grouped into per-region subdirectories. Java `data/xml/ClanHallData`.

use rustc_hash::FxHashMap;

use quick_xml::events::Event;

use crate::model::clan_hall::{ClanHall, ClanHallGrade, ClanHallType};
use crate::xml;
use crate::xml::attr_str as attr;
use crate::xml::{attr_i32, attr_i64};

const CLAN_HALLS_DIR: &str = "data/residences/clanHalls";

/// Load every clan hall, keyed by id. Ownership fields default to unowned; the
/// `clanhall` table is overlaid at boot.
#[must_use]
pub fn load_clan_halls(file_path: &str) -> FxHashMap<i32, ClanHall> {
    let mut out = FxHashMap::default();
    let root = format!("{file_path}{CLAN_HALLS_DIR}");
    for path in xml_files(&root) {
        if let Ok(content) = std::fs::read_to_string(&path) {
            parse_file(&content, &mut out);
        }
    }
    out
}

/// Every `.xml` under `root`, recursing into region subdirectories.
fn xml_files(root: &str) -> Vec<std::path::PathBuf> {
    let mut files = Vec::new();
    let mut stack = vec![std::path::PathBuf::from(root)];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().is_some_and(|e| e == "xml") {
                files.push(path);
            }
        }
    }
    files
}

fn point(e: &quick_xml::events::BytesStart) -> (i32, i32, i32) {
    (
        attr_i32(e, "x").unwrap_or(0),
        attr_i32(e, "y").unwrap_or(0),
        attr_i32(e, "z").unwrap_or(0),
    )
}

fn parse_file(content: &str, out: &mut FxHashMap<i32, ClanHall>) {
    let mut current: Option<ClanHall> = None;
    for event in xml::events_trimmed(content) {
        match event {
            Event::Start(e) if e.name().as_ref() == "clanHall" => {
                current = Some(ClanHall {
                    id: attr_i32(&e, "id").unwrap_or(0),
                    // `parseString(…, "name", "None")`.
                    name: attr(&e, "name").unwrap_or_else(|| "None".to_string()),
                    grade: xml::attr_parse(&e, "grade").unwrap_or(ClanHallGrade::None),
                    // `parseEnum(…, ClanHallType.OTHER)`: a missing or unknown type
                    // is OTHER, never up for auction.
                    hall_type: xml::attr_parse(&e, "type").unwrap_or(ClanHallType::Other),
                    min_bid: 0,
                    lease: 0,
                    deposit: 0,
                    npcs: Vec::new(),
                    doors: Vec::new(),
                    owner_restart: (0, 0, 0),
                    banish: (0, 0, 0),
                    owner_id: 0,
                    paid_until: 0,
                });
            }
            Event::End(e) if e.name().as_ref() == "clanHall" => {
                if let Some(hall) = current.take() {
                    out.insert(hall.id, hall);
                }
            }
            Event::Empty(e) | Event::Start(e) => {
                let Some(hall) = current.as_mut() else {
                    continue;
                };
                match e.name().as_ref() {
                    "auction" => {
                        hall.min_bid = attr_i64(&e, "minBid").unwrap_or(0);
                        hall.lease = attr_i64(&e, "lease").unwrap_or(0);
                        hall.deposit = attr_i64(&e, "deposit").unwrap_or(0);
                    }
                    "npc" => {
                        if let Some(id) = attr_i32(&e, "id") {
                            hall.npcs.push(id);
                        }
                    }
                    "door" => {
                        if let Some(id) = attr_i32(&e, "id") {
                            hall.doors.push(id);
                        }
                    }
                    "ownerRestartPoint" => hall.owner_restart = point(&e),
                    "banishPoint" => hall.banish = point(&e),
                    _ => {}
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `parseEnum(…, ClanHallType.OTHER)`: a hall with no or an unknown type is
    /// not up for auction.
    #[test]
    fn a_clan_hall_without_a_type_is_other() {
        for (attribute, want) in [
            ("", ClanHallType::Other),
            (r#"type="PROVISIONAL""#, ClanHallType::Other),
            (r#"type="AUCTIONABLE""#, ClanHallType::Auctionable),
            (r#"type="SIEGEABLE""#, ClanHallType::Siegeable),
        ] {
            let mut halls = FxHashMap::default();
            parse_file(
                &format!(r#"<clanHall id="22" {attribute}></clanHall>"#),
                &mut halls,
            );
            assert_eq!(halls[&22].hall_type, want, "{attribute}");
        }
    }
}

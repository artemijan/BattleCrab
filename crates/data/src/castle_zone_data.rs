use rustc_hash::FxHashMap;

use crate::xml;
use crate::xml::{attr_i32, attr_str};
use quick_xml::events::Event;

const RESIDENCE_FILES: [&str; 2] = ["data/zones/castle_hall.xml", "data/zones/fortress_hall.xml"];

/// The four `<spawn>` types are separate destinations, not one pool; an absent
/// `type` means the owner list.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct CastleRespawnPoints {
    pub spawn: Vec<(i32, i32, i32)>,
    pub other: Vec<(i32, i32, i32)>,
    /// Used instead of `spawn` when the player's reputation is negative.
    pub chaotic: Vec<(i32, i32, i32)>,
    pub banish: Vec<(i32, i32, i32)>,
}

impl CastleRespawnPoints {
    #[must_use]
    pub fn pick(&self, chaotic: bool, pick: usize) -> Option<(i32, i32, i32)> {
        let list = if chaotic && !self.chaotic.is_empty() {
            &self.chaotic
        } else {
            &self.spawn
        };
        (!list.is_empty()).then(|| list[pick % list.len()])
    }
}

#[must_use]
pub fn load_residence_restart_points(file_path: &str) -> FxHashMap<i32, CastleRespawnPoints> {
    let mut out = FxHashMap::default();
    for file in RESIDENCE_FILES {
        if let Ok(content) = std::fs::read_to_string(format!("{file_path}{file}")) {
            read_restart_points(&content, &mut out);
        }
    }
    out
}

fn read_restart_points(content: &str, out: &mut FxHashMap<i32, CastleRespawnPoints>) {
    // Spawns are committed only once the zone's `castleId` is known.
    let mut castle_id = 0i32;
    let mut pts = CastleRespawnPoints::default();

    for event in xml::events(content) {
        let e = match event {
            Event::Start(e) | Event::Empty(e) => e,
            Event::End(e) => {
                if e.name().as_ref() == "zone" {
                    if castle_id > 0 {
                        let slot = out.entry(castle_id).or_default();
                        slot.spawn.append(&mut pts.spawn);
                        slot.other.append(&mut pts.other);
                        slot.chaotic.append(&mut pts.chaotic);
                        slot.banish.append(&mut pts.banish);
                    }
                    castle_id = 0;
                    pts = CastleRespawnPoints::default();
                }
                continue;
            }
            _ => continue,
        };
        match e.name().as_ref() {
            "zone" => {
                castle_id = 0;
                pts = CastleRespawnPoints::default();
            }
            "stat" if matches!(attr_str(&e, "name").as_deref(), Some("castleId" | "fortId")) => {
                castle_id = attr_i32(&e, "val").unwrap_or(0);
            }
            "spawn" => {
                let x = attr_i32(&e, "X").or_else(|| attr_i32(&e, "x")).unwrap_or(0);
                let y = attr_i32(&e, "Y").or_else(|| attr_i32(&e, "y")).unwrap_or(0);
                let z = attr_i32(&e, "Z").or_else(|| attr_i32(&e, "z")).unwrap_or(0);
                match attr_str(&e, "type").as_deref() {
                    None | Some("") => pts.spawn.push((x, y, z)),
                    Some("other") => pts.other.push((x, y, z)),
                    Some("chaotic") => pts.chaotic.push((x, y, z)),
                    Some("banish") => pts.banish.push((x, y, z)),
                    Some(_) => {}
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spawn_types_are_not_pooled() {
        let mut pts = FxHashMap::default();
        read_restart_points(
            r#"<list>
            <zone type="CastleZone"><stat name="castleId" val="1" />
                <spawn X="1" Y="2" Z="3" />
                <spawn X="4" Y="0" Z="0" type="other" />
                <spawn X="5" Y="0" Z="0" type="chaotic" />
                <spawn X="6" Y="0" Z="0" type="banish" />
                <spawn X="7" Y="0" Z="0" type="unheard_of" />
            </zone>
            <zone type="CastleZone"><spawn X="8" Y="0" Z="0" /></zone>
            <zone type="FortZone"><stat name="fortId" val="101" />
                <spawn x="9" y="0" z="0" />
            </zone>
            </list>"#,
            &mut pts,
        );
        assert_eq!(pts.len(), 2, "a zone with no residence id is dropped");
        let castle = &pts[&1];
        assert_eq!(castle.spawn, [(1, 2, 3)]);
        assert_eq!(castle.other, [(4, 0, 0)]);
        assert_eq!(castle.chaotic, [(5, 0, 0)]);
        assert_eq!(castle.banish, [(6, 0, 0)]);

        assert_eq!(castle.pick(false, 3), Some((1, 2, 3)));
        assert_eq!(castle.pick(true, 3), Some((5, 0, 0)));
        assert_eq!(pts[&101].pick(true, 0), Some((9, 0, 0)));
        assert_eq!(CastleRespawnPoints::default().pick(false, 0), None);
    }
}

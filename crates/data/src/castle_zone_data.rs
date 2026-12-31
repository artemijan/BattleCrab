//! Residence respawn points, parsed from `data/zones/castle_hall.xml` and
//! `fortress_hall.xml` (Java `CastleZone`/`FortZone` — `ResidenceZone`s). Each `<zone type="CastleZone">`
//! carries `<stat name="castleId"/>` and an `owner_restart_point_list` of
//! `<spawn X=… Y=… Z=…>` elements: where the castle's defenders respawn during
//! a siege (Java `Castle.getResidenceZone().getSpawnLoc()`), used by the
//! restart-point handler once the control towers gate falls.

use rustc_hash::FxHashMap;

use crate::xml;
use crate::xml::{attr_i32, attr_str};
use quick_xml::events::Event;

const RESIDENCE_FILES: [&str; 2] = ["data/zones/castle_hall.xml", "data/zones/fortress_hall.xml"];

/// One castle residence zone's four respawn lists (Java `ZoneRespawn`).
///
/// `parseLoc` sorts a `<spawn>` by its `type` attribute and an **absent** type
/// means the plain owner-restart list — the four are separate destinations, not
/// one pool. Reading them as one pool is how the defender restart handler used
/// to send a defender to the *enemy* town: `other`/`chaotic` outnumber the real
/// owner points roughly 30:4 in this file, so a random pick almost never landed
/// inside the castle.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct CastleRespawnPoints {
    /// `owner_restart_point_list` — `getSpawnLoc()`, where defenders respawn.
    pub spawn: Vec<(i32, i32, i32)>,
    /// `other_restart_village_list` — `getOtherSpawnLoc()`, the "far town" a
    /// siege participant is pushed to.
    pub other: Vec<(i32, i32, i32)>,
    /// `chao_restart_point_list` — `getChaoticSpawnLoc()`, used instead of
    /// `spawn` whenever the player's reputation is negative.
    pub chaotic: Vec<(i32, i32, i32)>,
    /// `getBanishSpawnLoc()` — where non-owners are ejected to.
    pub banish: Vec<(i32, i32, i32)>,
}

impl CastleRespawnPoints {
    /// `getSpawnLoc()` / `getChaoticSpawnLoc()` — Java picks at random; the
    /// caller supplies the roll so the choice stays testable. Falls back to the
    /// lawful list when a castle declares no chaotic points.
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

/// The `<spawn>` restart points per residence id, split by `type` exactly as
/// Java's `ZoneRespawn.parseLoc` splits them.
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
    // `castleId` and the `<spawn>` list both sit under the open `<zone>`, so we
    // accumulate the spawns and only commit them once the id is known.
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
                // Java warns and drops an unknown type rather than pooling it.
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

    /// The typed lists must stay apart. Pooling them (which this loader did
    /// until the G34 live-reachability pass) sent most defenders who asked for
    /// "restart at castle" to a village.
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

        // `pick` honours the reputation split, and falls back when a castle
        // declares no chaotic points.
        assert_eq!(castle.pick(false, 3), Some((1, 2, 3)));
        assert_eq!(castle.pick(true, 3), Some((5, 0, 0)));
        assert_eq!(pts[&101].pick(true, 0), Some((9, 0, 0)));
        assert_eq!(CastleRespawnPoints::default().pick(false, 0), None);
    }
}

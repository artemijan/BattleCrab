//! Port of `instancemanager/MapRegionManager` + `model/MapRegion`, scoped to
//! the death→"to village" flow: map every world position to its region and
//! hand out that region's town respawn points.
//!
//! Java `getTeleToLocation(TOWN)` resolves the region in two steps, and both
//! are ported here: an enclosing **`RespawnZone`** (`data/zones/respawn.xml`)
//! wins first (its per-race `<race point=…>` names the target region — this is
//! what pulls e.g. Elven Ruins back to Talking Island even though its coarse
//! 32768-unit map tile is shared with Giran Harbour); only outside every
//! RespawnZone does it fall back to the map-tile lookup (`getMapRegion`).
//!
//! The chaotic (`isChaotic`) points — where a player with negative reputation
//! respawns, `getNearestKarmaRespawn` — and the `<banned race= point=/>`
//! redirects are kept beside the regions, by region name. Java also reads the
//! `isOther` and `isBanish` points of a region and never uses them (the siege
//! "other" town is the residence zone's list), so they are not kept.
//!
//! Not here: castle/fort/clan-hall teleport targets, which the restart handler
//! resolves itself.

use std::collections::HashMap;

use quick_xml::events::Event;
use tracing::info;

use crate::enums::Race;

use super::spawn_data::Territory;
use crate::data::xml;
use crate::data::xml::attr_str;

pub const MAPREGION_DIR: &str = "data/mapregion";
/// `data/zones/respawn.xml` — the `RespawnZone` polygons consulted before the
/// map-tile fallback.
pub const RESPAWN_ZONE_FILE: &str = "data/zones/respawn.xml";

/// Java `MapRegionManager.DEFAULT_RESPAWN`.
const DEFAULT_RESPAWN: &str = "talking_island_town";

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct MapRegion {
    pub name: String,
    /// `locId`: the client "Current location: … (near X)" system-message id
    /// for this region (`MapRegion.getLocId`, the `/loc` user command). 0
    /// when the XML has none.
    pub loc_id: i32,
    /// `bbs`: the community-board region code (`MapRegion.getBbs`). This is
    /// what Java's `MapRegionManager.getBBs(loc)` returns, and it is the
    /// "location" a party matching room is created in and filtered by (G30).
    pub bbs: i32,
    /// Ordinary (non-chaotic, non-other) respawn points.
    pub respawn_points: Vec<(i32, i32, i32)>,
    /// `<map X= Y=/>` tile coordinates this region covers.
    pub tiles: Vec<(i32, i32)>,
}

/// Port of `zone/type/RespawnZone`: a polygon (+ z band) that overrides the
/// map-tile lookup, mapping the dying player's race to a target region name
/// (`_raceRespawnPoint`).
#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct RespawnZone {
    #[allow(dead_code)]
    pub name: String,
    pub territory: Territory,
    /// `<race name= point=/>`: race → target region name.
    pub race_points: HashMap<Race, String>,
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct MapRegionData {
    regions: Vec<MapRegion>,
    respawn_zones: Vec<RespawnZone>,
    /// `chaoticSpawnLocs` per region name: the `isChaotic` respawn points.
    chaotic_points: HashMap<String, Vec<(i32, i32, i32)>>,
    /// `bannedRaces` per region name: a race that may not respawn there, and
    /// the region it is sent to instead.
    banned_races: HashMap<String, HashMap<Race, String>>,
    /// `town` per region name (`MapRegion.getTown`, the `//zone_check` "Closest
    /// Town" line).
    #[serde(default)]
    towns: HashMap<String, String>,
}

/// Java `MapRegionData.DEFAULT_TOWN`: the closest town off the map.
const DEFAULT_TOWN: &str = "Aden Castle Town";

/// `getMapRegionX/Y`: world coordinate → 32768-unit map tile index.
fn map_tile_x(x: i32) -> i32 {
    (x >> 15) + 9 + 11
}
fn map_tile_y(y: i32) -> i32 {
    (y >> 15) + 10 + 8
}

impl MapRegionData {
    pub fn load() -> Self {
        Self::load_from("")
    }

    pub fn load_from(file_path: &str) -> Self {
        let mut regions = Vec::new();
        let mut chaotic_points = HashMap::new();
        let mut banned_races = HashMap::new();
        let mut towns = HashMap::new();
        let dir = format!("{file_path}{MAPREGION_DIR}");
        {
            for path in xml::xml_files_in(&dir) {
                parse_file(
                    &path,
                    &mut regions,
                    &mut chaotic_points,
                    &mut banned_races,
                    &mut towns,
                );
            }
        }
        let respawn_zones = parse_respawn_zones(&format!("{file_path}{RESPAWN_ZONE_FILE}"));
        info!(
            "MapRegionData: Loaded {} map regions, {} respawn zones.",
            regions.len(),
            respawn_zones.len()
        );
        Self {
            regions,
            respawn_zones,
            chaotic_points,
            banned_races,
            towns,
        }
    }

    #[doc(hidden)]
    pub fn empty() -> Self {
        Self {
            regions: Vec::new(),
            respawn_zones: Vec::new(),
            chaotic_points: HashMap::new(),
            banned_races: HashMap::new(),
            towns: HashMap::new(),
        }
    }

    /// Synthetic regions for unit tests.
    #[doc(hidden)]
    pub fn from_regions(regions: Vec<MapRegion>) -> Self {
        Self {
            regions,
            respawn_zones: Vec::new(),
            chaotic_points: HashMap::new(),
            banned_races: HashMap::new(),
            towns: HashMap::new(),
        }
    }

    /// Synthetic regions + respawn zones for unit tests.
    #[doc(hidden)]
    pub fn from_parts(regions: Vec<MapRegion>, respawn_zones: Vec<RespawnZone>) -> Self {
        Self {
            regions,
            respawn_zones,
            chaotic_points: HashMap::new(),
            banned_races: HashMap::new(),
            towns: HashMap::new(),
        }
    }

    /// `getMapRegionX(posX)` / `getMapRegionY(posY)`: the map tile indices.
    pub fn tile_of(x: i32, y: i32) -> (i32, i32) {
        (map_tile_x(x), map_tile_y(y))
    }

    /// `getClosestTownName(creature)`: the `town` of the map tile's region,
    /// `"Aden Castle Town"` off the map.
    pub fn closest_town_name(&self, x: i32, y: i32) -> &str {
        self.region_at(x, y)
            .and_then(|r| self.towns.get(&r.name))
            .map_or(DEFAULT_TOWN, String::as_str)
    }

    /// `getSpawnLocByRegionName(name)` → `MapRegion.getSpawnLoc()`: the
    /// region's ordinary respawn point, `pick` choosing among them
    /// (`RandomRespawnInTownEnabled`; the caller rolls). `None` for an unknown
    /// region or one with no points.
    pub fn spawn_loc_by_region_name(&self, name: &str, pick: usize) -> Option<(i32, i32, i32)> {
        let points = &self.region_by_name(name)?.respawn_points;
        (!points.is_empty()).then(|| points[pick % points.len()])
    }

    /// `getMapRegion(locX, locY)`.
    pub fn region_at(&self, x: i32, y: i32) -> Option<&MapRegion> {
        let tile = (map_tile_x(x), map_tile_y(y));
        self.regions.iter().find(|r| r.tiles.contains(&tile))
    }

    fn region_by_name(&self, name: &str) -> Option<&MapRegion> {
        self.regions.iter().find(|r| r.name == name)
    }

    /// `MapRegionManager.getBBs(loc)` — the community-board region code at a
    /// point, falling back to the default respawn region's code exactly like
    /// Java (`REGIONS.get(DEFAULT_RESPAWN).getBbs()`), then to 0.
    pub fn bbs_at(&self, x: i32, y: i32) -> i32 {
        self.region_at(x, y)
            .or_else(|| self.region_by_name(DEFAULT_RESPAWN))
            .map_or(0, |r| r.bbs)
    }

    /// `ZoneManager.getZone(loc, RespawnZone.class)`: the first RespawnZone
    /// whose polygon and z band contain the point.
    fn respawn_zone_at(&self, x: i32, y: i32, z: i32) -> Option<&RespawnZone> {
        self.respawn_zones.iter().find(|zn| {
            z >= zn.territory.min_z && z <= zn.territory.max_z && zn.territory.contains_2d(x, y)
        })
    }

    /// The `/loc` region id (`Loc.java`): inside a `RespawnZone`,
    /// `getRestartRegionLocId(player, <the zone's HUMAN point>)` — that
    /// region's `locId`, following its `<banned>` redirect for `race`, the
    /// default respawn region's when the name is unknown — else the map
    /// tile's (`getMapRegionLocId`), 0 off the map.
    pub fn loc_id_at(&self, x: i32, y: i32, z: i32, race: Race) -> i32 {
        let Some(zone) = self.respawn_zone_at(x, y, z) else {
            return self.region_at(x, y).map_or(0, |r| r.loc_id);
        };
        let default = || self.region_by_name(DEFAULT_RESPAWN).map_or(0, |r| r.loc_id);
        let Some(mut region) = zone
            .race_points
            .get(&Race::Human)
            .and_then(|name| self.region_by_name(name))
        else {
            return default();
        };
        // Java recurses with no end; the walk is bounded as in
        // `respawn_region`.
        for _ in 0..self.regions.len() {
            let Some(point) = self.banned_redirect(region, race) else {
                break;
            };
            match self.region_by_name(point) {
                Some(next) => region = next,
                None => return default(),
            }
        }
        region.loc_id
    }

    /// The region `race` is sent to instead of `region`, when the region bans
    /// it (`bannedRaces`).
    fn banned_redirect(&self, region: &MapRegion, race: Race) -> Option<&str> {
        self.banned_races
            .get(&region.name)
            .and_then(|banned| banned.get(&race))
            .map(String::as_str)
    }

    /// The region a player of `race` at this point respawns in — the part
    /// `getNearestTownRespawn` and `getNearestKarmaRespawn` share. Java
    /// resolves it in two steps:
    ///
    /// 1. an enclosing `RespawnZone` (`getRespawnPoint(race)` → region name,
    ///    then `getRestartRegionSpawnLoc`, which defaults to
    ///    `talking_island_town` when the name is missing/unknown and follows
    ///    the `<banned>` redirects of the regions it lands on), else
    /// 2. the map-tile region (`getMapRegion`) — its `<banned>` redirect when
    ///    the race has one and the named region exists — defaulting to
    ///    `talking_island_town` on a miss (Java's catch-all).
    fn respawn_region(&self, x: i32, y: i32, z: i32, race: Race) -> Option<&MapRegion> {
        if let Some(zone) = self.respawn_zone_at(x, y, z) {
            let mut region = zone
                .race_points
                .get(&race)
                .and_then(|name| self.region_by_name(name))
                .or_else(|| self.region_by_name(DEFAULT_RESPAWN))?;
            // Java recurses with no end; two regions banning the race to each
            // other would never return, so the walk is bounded here.
            for _ in 0..self.regions.len() {
                let Some(point) = self.banned_redirect(region, race) else {
                    break;
                };
                region = self
                    .region_by_name(point)
                    .or_else(|| self.region_by_name(DEFAULT_RESPAWN))?;
            }
            return Some(region);
        }
        let Some(region) = self.region_at(x, y) else {
            return self.region_by_name(DEFAULT_RESPAWN);
        };
        Some(
            self.banned_redirect(region, race)
                .and_then(|point| self.region_by_name(point))
                .unwrap_or(region),
        )
    }

    /// `getTeleToLocation(creature, TeleportWhereType.TOWN)` narrowed to its
    /// last step, `getNearestTownRespawn`: an ordinary spawn point of the
    /// region [`Self::respawn_region`] resolves.
    ///
    /// `pick` indexes into the chosen region's ordinary spawn points
    /// (`RandomRespawnInTownEnabled` — the caller rolls).
    pub fn town_respawn(
        &self,
        x: i32,
        y: i32,
        z: i32,
        race: Race,
        pick: usize,
    ) -> Option<(i32, i32, i32)> {
        let region = self.respawn_region(x, y, z, race)?;
        if region.respawn_points.is_empty() {
            return None;
        }
        Some(region.respawn_points[pick % region.respawn_points.len()])
    }

    /// `getNearestKarmaRespawn`: a chaotic spawn point of the same region,
    /// for a player with negative reputation. A region without chaotic points
    /// answers with an ordinary one (`getChaoticSpawnLoc`).
    pub fn chaotic_respawn(
        &self,
        x: i32,
        y: i32,
        z: i32,
        race: Race,
        pick: usize,
    ) -> Option<(i32, i32, i32)> {
        let region = self.respawn_region(x, y, z, race)?;
        let points = self
            .chaotic_points
            .get(&region.name)
            .filter(|points| !points.is_empty())
            .unwrap_or(&region.respawn_points);
        if points.is_empty() {
            return None;
        }
        Some(points[pick % points.len()])
    }
}

fn parse_file(
    path: &std::path::Path,
    out: &mut Vec<MapRegion>,
    chaotic_points: &mut HashMap<String, Vec<(i32, i32, i32)>>,
    banned_races: &mut HashMap<String, HashMap<Race, String>>,
    towns: &mut HashMap<String, String>,
) {
    let Ok(content) = std::fs::read_to_string(path) else {
        return;
    };
    let mut cur: Option<MapRegion> = None;

    for event in xml::events(&content) {
        let e = match event {
            Event::Start(e) | Event::Empty(e) => e,
            Event::End(e) => {
                if e.name().as_ref() == "region"
                    && let Some(r) = cur.take()
                {
                    out.push(r);
                }
                continue;
            }
            _ => continue,
        };
        let attr = |key: &str| attr_str(&e, key);
        match e.name().as_ref() {
            "region" => {
                if let (Some(name), Some(town)) = (attr("name"), attr("town")) {
                    towns.insert(name, town);
                }
                cur = Some(MapRegion {
                    name: attr("name").unwrap_or_default(),
                    loc_id: attr("locId").and_then(|v| v.parse().ok()).unwrap_or(0),
                    bbs: attr("bbs").and_then(|v| v.parse().ok()).unwrap_or(0),
                    respawn_points: Vec::new(),
                    tiles: Vec::new(),
                });
            }
            "respawnPoint" => {
                if let Some(r) = cur.as_mut() {
                    // Java sorts a point into one list, asking `isOther`
                    // first, then `isChaotic`, then `isBanish`. The "other"
                    // and banish lists have no reader and are dropped.
                    let flag = |k: &str| attr(k).is_some_and(|v| v == "true");
                    let other = flag("isOther");
                    let chaotic = !other && flag("isChaotic");
                    let banish = !other && !chaotic && flag("isBanish");
                    if !other
                        && !banish
                        && let (Some(x), Some(y), Some(z)) = (attr("X"), attr("Y"), attr("Z"))
                        && let (Ok(x), Ok(y), Ok(z)) = (x.parse(), y.parse(), z.parse())
                    {
                        if chaotic {
                            chaotic_points
                                .entry(r.name.clone())
                                .or_default()
                                .push((x, y, z));
                        } else {
                            r.respawn_points.push((x, y, z));
                        }
                    }
                }
            }
            "banned" => {
                if let Some(r) = cur.as_ref()
                    && let (Some(race), Some(point)) = (attr("race"), attr("point"))
                    && let Some(race) = Race::from_name(&race)
                {
                    banned_races
                        .entry(r.name.clone())
                        .or_default()
                        .insert(race, point);
                }
            }
            "map" => {
                if let Some(r) = cur.as_mut()
                    && let (Some(x), Some(y)) = (attr("X"), attr("Y"))
                    && let (Ok(x), Ok(y)) = (x.parse(), y.parse())
                {
                    r.tiles.push((x, y));
                }
            }
            _ => {}
        }
    }
}

/// Parse the `type="RespawnZone"` entries of `respawn.xml`. Same geometry rules
/// as `zone_data`/`spawn_data` (`<node X= Y=/>` + `minZ`/`maxZ`, all NPoly in
/// this dist), plus the per-race `<race name= point=/>` region map.
fn parse_respawn_zones(path: &str) -> Vec<RespawnZone> {
    let mut out = Vec::new();
    let Ok(content) = std::fs::read_to_string(path) else {
        return out;
    };

    struct Pending {
        name: String,
        is_respawn: bool,
        shape: String,
        min_z: i32,
        max_z: i32,
        rad: Option<i32>,
        xs: Vec<i32>,
        ys: Vec<i32>,
        race_points: HashMap<Race, String>,
    }
    let mut cur: Option<Pending> = None;

    for event in xml::events(&content) {
        let e = match event {
            Event::Start(e) | Event::Empty(e) => e,
            Event::End(e) => {
                if e.name().as_ref() == "zone"
                    && let Some(p) = cur.take()
                    && p.is_respawn
                    && let Some(form) =
                        super::spawn_data::build_zone_form(&p.shape, p.xs, p.ys, p.rad)
                {
                    out.push(RespawnZone {
                        name: p.name,
                        territory: Territory {
                            form,
                            min_z: p.min_z,
                            max_z: p.max_z,
                        },
                        race_points: p.race_points,
                    });
                }
                continue;
            }
            _ => continue,
        };
        let attr = |key: &str| attr_str(&e, key);
        match e.name().as_ref() {
            "zone" => {
                cur = Some(Pending {
                    name: attr("name").unwrap_or_default(),
                    is_respawn: attr("type").as_deref() == Some("RespawnZone"),
                    shape: attr("shape").unwrap_or_else(|| "NPoly".to_string()),
                    min_z: attr("minZ")
                        .and_then(|v| v.parse().ok())
                        .unwrap_or(i32::MIN),
                    max_z: attr("maxZ")
                        .and_then(|v| v.parse().ok())
                        .unwrap_or(i32::MAX),
                    rad: attr("rad").and_then(|v| v.parse().ok()),
                    xs: Vec::new(),
                    ys: Vec::new(),
                    race_points: HashMap::new(),
                });
            }
            "node" => {
                if let Some(p) = cur.as_mut() {
                    p.xs.push(
                        attr("X")
                            .or_else(|| attr("x"))
                            .and_then(|v| v.parse().ok())
                            .unwrap_or(0),
                    );
                    p.ys.push(
                        attr("Y")
                            .or_else(|| attr("y"))
                            .and_then(|v| v.parse().ok())
                            .unwrap_or(0),
                    );
                }
            }
            "race" => {
                if let Some(p) = cur.as_mut()
                    && let (Some(name), Some(point)) = (attr("name"), attr("point"))
                    && let Some(race) = Race::from_name(&name)
                {
                    p.race_points.insert(race, point);
                }
            }
            _ => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const DIST: &str = crate::data::DIST_GAME;

    #[test]
    fn loads_real_dist_and_maps_giran() {
        let data = MapRegionData::load_from(DIST);
        // Giran town center must resolve to the Giran region.
        let region = data.region_at(83000, 148000).expect("region at Giran");
        assert_eq!(region.name, "giran_castle_town");
        // Its first ordinary respawn point (hand-checked from the XML). Giran
        // town proper isn't inside any RespawnZone at this z, so this is the
        // pure map-tile path. (z picked inside the town peace-zone band.)
        assert_eq!(
            data.town_respawn(83000, 148000, -3350, Race::Human, 0),
            Some((82480, 149087, -3350))
        );
    }

    #[test]
    fn unknown_position_falls_back_to_talking_island() {
        let data = MapRegionData::load_from(DIST);
        let (x, y, _z) = data
            .town_respawn(-800_000, -800_000, -3000, Race::Human, 0)
            .expect("default respawn");
        // talking_island_town's first respawn point is on Talking Island.
        assert!(
            x > -130_000 && x < 0 && y > 200_000,
            "unexpected default respawn: {x},{y}"
        );
    }

    #[test]
    fn a_respawn_zone_beats_the_map_tile_it_sits_on() {
        let data = MapRegionData::load_from(DIST);
        // (66276, 82714) is on map tile (22,20), which oren_castle_town
        // claims, but it sits inside RespawnZone `giran_castle_town_22_20_4`
        // (z band [-3966, -2466]), which sends every race to
        // giran_castle_town.
        let (x, y, z) = data
            .town_respawn(66276, 82714, -3200, Race::Elf, 0)
            .expect("respawn");
        let giran = data.region_by_name("giran_castle_town").unwrap();
        assert!(
            giran.respawn_points.contains(&(x, y, z)),
            "the death should respawn in Giran, got {x},{y}"
        );

        // Sanity: the raw map tile really is Oren's, so without the
        // RespawnZone override this position would have gone there.
        assert_eq!(
            data.region_at(66276, 82714).map(|r| r.name.as_str()),
            Some("oren_castle_town")
        );
    }

    #[test]
    fn respawn_zone_redirects_dark_elf_out_of_elf_territory() {
        let data = MapRegionData::load_from(DIST);
        // `elf_town_21_18` maps DARK_ELF → darkelf_town (per-race redirect),
        // everyone else → elf_town. Pick a point inside that polygon/z band.
        let (ex, ey, _z) = data
            .town_respawn(40000, 31000, -3000, Race::Elf, 0)
            .expect("elf respawn");
        let (dx, dy, _z2) = data
            .town_respawn(40000, 31000, -3000, Race::DarkElf, 0)
            .expect("de respawn");
        assert!(
            data.region_by_name("elf_town")
                .unwrap()
                .respawn_points
                .contains(&(ex, ey, _z))
        );
        assert!(
            data.region_by_name("darkelf_town")
                .unwrap()
                .respawn_points
                .contains(&(dx, dy, _z2))
        );
    }
}

//! Port of `data/xml/MapRegionData`: every region of `data/mapregion` with
//! its town name, `locId`, `bbs`, map tiles, the four respawn lists and the
//! `<banned race point/>` redirects, plus the `RespawnZone`s of
//! `data/zones/respawn.xml` that override the tile lookup.
//!
//! The getters that pick a respawn point return the whole list, `None` where
//! Java returns `null`: the caller picks one, at random under
//! `RandomRespawnInTownEnabled` and the first otherwise (see
//! `game_loop::space::map_region`, which also holds `getTeleToLocation`).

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

/// Java `MapRegionData.DEFAULT_RESPAWN`.
const DEFAULT_RESPAWN: &str = "talking_island_town";
/// `FALLBACK_FLYING_RESPAWN`: a flying-mounted karma player with no region.
const FALLBACK_FLYING_RESPAWN: &str = "union_base_of_kserth";
/// `DEFAULT_TOWN`: `getClosestTownName` off every region.
const DEFAULT_TOWN: &str = "Aden Castle Town";
/// `GRID_SIZE`: tiles outside `0..32` have no region.
const GRID_SIZE: i32 = 32;

/// A respawn point.
pub type Loc = (i32, i32, i32);

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct MapRegion {
    pub name: String,
    /// `town`: the name `getClosestTownName` reports.
    pub town: String,
    /// `locId`: the client "Current location: … (near X)" system-message id
    /// for this region (`MapRegion.getLocId`, the `/loc` user command). 0
    /// when the XML has none.
    pub loc_id: i32,
    /// `bbs`: the community-board region code (`MapRegion.getBbs`). This is
    /// what Java's `MapRegionManager.getBBs(loc)` returns, and it is the
    /// "location" a party matching room is created in and filtered by (G30).
    pub bbs: i32,
    /// Ordinary respawn points (`spawnLocs`).
    pub respawn_points: Vec<Loc>,
    /// `isOther` points (`otherSpawnLocs`).
    pub other_points: Vec<Loc>,
    /// `isChaotic` points (`chaoticSpawnLocs`).
    pub chaotic_points: Vec<Loc>,
    /// `isBanish` points (`banishSpawnLocs`).
    pub banish_points: Vec<Loc>,
    /// `<banned race= point=/>`: race → the region it respawns in instead.
    pub banned: HashMap<Race, String>,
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
}

/// `getMapRegionX`: world coordinate → 32768-unit map tile index.
pub fn map_region_x(x: i32) -> i32 {
    (x >> 15) + 20
}

/// `getMapRegionY`.
pub fn map_region_y(y: i32) -> i32 {
    (y >> 15) + 18
}

/// `getSpawnLoc(region)`: `null` for a region without ordinary points.
fn spawn_locs(region: &MapRegion) -> Option<&[Loc]> {
    (!region.respawn_points.is_empty()).then_some(region.respawn_points.as_slice())
}

/// `getChaoticSpawnLoc(region)`: the chaotic points, else the ordinary ones.
fn chaotic_locs(region: &MapRegion) -> Option<&[Loc]> {
    if region.chaotic_points.is_empty() {
        spawn_locs(region)
    } else {
        Some(&region.chaotic_points)
    }
}

impl MapRegionData {
    pub fn load() -> Self {
        Self::load_from("")
    }

    pub fn load_from(file_path: &str) -> Self {
        let mut regions = Vec::new();
        let dir = format!("{file_path}{MAPREGION_DIR}");
        {
            for path in xml::xml_files_in(&dir) {
                parse_file(&path, &mut regions);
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
        }
    }

    #[doc(hidden)]
    pub fn empty() -> Self {
        Self {
            regions: Vec::new(),
            respawn_zones: Vec::new(),
        }
    }

    /// Synthetic regions for unit tests.
    #[doc(hidden)]
    pub fn from_regions(regions: Vec<MapRegion>) -> Self {
        Self {
            regions,
            respawn_zones: Vec::new(),
        }
    }

    /// Synthetic regions + respawn zones for unit tests.
    #[doc(hidden)]
    pub fn from_parts(regions: Vec<MapRegion>, respawn_zones: Vec<RespawnZone>) -> Self {
        Self {
            regions,
            respawn_zones,
        }
    }

    /// `getMapRegion(locX, locY)`: the region owning the tile, none off the
    /// 32×32 grid.
    pub fn region_at(&self, x: i32, y: i32) -> Option<&MapRegion> {
        let tile = (map_region_x(x), map_region_y(y));
        if !(0..GRID_SIZE).contains(&tile.0) || !(0..GRID_SIZE).contains(&tile.1) {
            return None;
        }
        self.regions.iter().find(|r| r.tiles.contains(&tile))
    }

    pub fn region_by_name(&self, name: &str) -> Option<&MapRegion> {
        self.regions.iter().find(|r| r.name == name)
    }

    fn default_region(&self) -> Option<&MapRegion> {
        self.region_by_name(DEFAULT_RESPAWN)
    }

    /// `getMapRegionLocId(x, y)`: 0 off every region.
    pub fn loc_id_at(&self, x: i32, y: i32) -> i32 {
        self.region_at(x, y).map_or(0, |r| r.loc_id)
    }

    /// `getClosestTownName`.
    pub fn closest_town_name(&self, x: i32, y: i32) -> &str {
        self.region_at(x, y)
            .map_or(DEFAULT_TOWN, |r| r.town.as_str())
    }

    /// `MapRegionManager.getBBs(loc)` — the community-board region code at a
    /// point, falling back to the default respawn region's code exactly like
    /// Java, then to 0.
    pub fn bbs_at(&self, x: i32, y: i32) -> i32 {
        self.region_at(x, y)
            .or_else(|| self.default_region())
            .map_or(0, |r| r.bbs)
    }

    /// `ZoneManager.getZone(loc, RespawnZone.class)`: the first RespawnZone
    /// whose polygon and z band contain the point.
    pub fn respawn_zone_at(&self, x: i32, y: i32, z: i32) -> Option<&RespawnZone> {
        self.respawn_zones.iter().find(|zn| {
            z >= zn.territory.min_z && z <= zn.territory.max_z && zn.territory.contains_2d(x, y)
        })
    }

    /// The region a `<banned>` redirect chain ends on, starting at `point`
    /// (or the default region for an unknown name), as
    /// `getRestartRegionSpawnLoc` recurses. A redirect cycle, which Java
    /// would recurse on until the stack overflows into its `catch`, ends on
    /// the default region.
    fn restart_region(&self, point: Option<&str>, race: Option<Race>) -> Option<&MapRegion> {
        let mut region = point
            .and_then(|p| self.region_by_name(p))
            .or_else(|| self.default_region())?;
        for _ in 0..self.regions.len() {
            match race.and_then(|r| region.banned.get(&r)) {
                Some(next) => {
                    region = self
                        .region_by_name(next)
                        .or_else(|| self.default_region())?;
                }
                None => return Some(region),
            }
        }
        self.default_region()
    }

    /// `getRestartRegionSpawnLoc(creature, point)`. `race` is `None` for a
    /// creature that isn't a player, which Java's `asPlayer().getRace()`
    /// throws on into the default region.
    pub fn restart_region_spawn(&self, point: Option<&str>, race: Option<Race>) -> Option<&[Loc]> {
        match race {
            Some(_) => self.restart_region(point, race).and_then(spawn_locs),
            None => self.default_region().and_then(spawn_locs),
        }
    }

    /// `getRestartRegionChaoticSpawnLoc(creature, point)`.
    pub fn restart_region_chaotic(
        &self,
        point: Option<&str>,
        race: Option<Race>,
    ) -> Option<&[Loc]> {
        match race {
            Some(_) => self.restart_region(point, race).and_then(chaotic_locs),
            None => self.default_region().and_then(chaotic_locs),
        }
    }

    /// `getRestartRegionLocId(creature, point)`: an unknown name is the
    /// default region's id without the redirect.
    pub fn restart_region_loc_id(&self, point: Option<&str>, race: Option<Race>) -> i32 {
        if point.and_then(|p| self.region_by_name(p)).is_none() {
            return self.default_region().map_or(0, |r| r.loc_id);
        }
        self.restart_region(point, race).map_or(0, |r| r.loc_id)
    }

    /// `getNearestTownRespawn(creature)`: the enclosing RespawnZone's region
    /// for the race, else the tile's region (through its `<banned>` redirect
    /// for a player), else the default region.
    pub fn nearest_town_spawn(&self, x: i32, y: i32, z: i32, race: Option<Race>) -> Option<&[Loc]> {
        if let Some(zone) = self.respawn_zone_at(x, y, z) {
            let point = race
                .and_then(|r| zone.race_points.get(&r))
                .map(String::as_str);
            return self.restart_region_spawn(point, race);
        }
        match self.region_at(x, y) {
            Some(region) => {
                if let Some(alt) = race
                    .and_then(|r| region.banned.get(&r))
                    .and_then(|name| self.region_by_name(name))
                {
                    return spawn_locs(alt);
                }
                spawn_locs(region)
            }
            None => self.default_region().and_then(spawn_locs),
        }
    }

    /// `getNearestKarmaRespawn(player)`: as [`Self::nearest_town_spawn`] on
    /// the chaotic points, with the flying-mount fallback region when the
    /// tile has none.
    pub fn nearest_karma_spawn(
        &self,
        x: i32,
        y: i32,
        z: i32,
        race: Race,
        flying_mounted: bool,
    ) -> Option<&[Loc]> {
        if let Some(zone) = self.respawn_zone_at(x, y, z) {
            let point = zone.race_points.get(&race).map(String::as_str);
            return self.restart_region_chaotic(point, Some(race));
        }
        if let Some(region) = self.region_at(x, y) {
            if let Some(alt) = region
                .banned
                .get(&race)
                .and_then(|name| self.region_by_name(name))
            {
                return chaotic_locs(alt);
            }
            return chaotic_locs(region);
        }
        if flying_mounted && let Some(r) = self.region_by_name(FALLBACK_FLYING_RESPAWN) {
            return chaotic_locs(r);
        }
        self.default_region().and_then(chaotic_locs)
    }

    /// `getSpawnLocByRegionName`.
    pub fn spawn_by_region_name(&self, name: &str) -> Option<&[Loc]> {
        self.region_by_name(name).and_then(spawn_locs)
    }

    /// `getMapRegionTown`.
    pub fn region_town(&self, name: &str) -> Option<&str> {
        self.region_by_name(name).map(|r| r.town.as_str())
    }
}

fn parse_file(path: &std::path::Path, out: &mut Vec<MapRegion>) {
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
                cur = Some(MapRegion {
                    name: attr("name").unwrap_or_default(),
                    town: attr("town").unwrap_or_default(),
                    loc_id: attr("locId").and_then(|v| v.parse().ok()).unwrap_or(0),
                    bbs: attr("bbs").and_then(|v| v.parse().ok()).unwrap_or(0),
                    respawn_points: Vec::new(),
                    other_points: Vec::new(),
                    chaotic_points: Vec::new(),
                    banish_points: Vec::new(),
                    banned: HashMap::new(),
                    tiles: Vec::new(),
                });
            }
            "respawnPoint" => {
                if let Some(r) = cur.as_mut()
                    && let (Some(x), Some(y), Some(z)) = (attr("X"), attr("Y"), attr("Z"))
                    && let (Ok(x), Ok(y), Ok(z)) = (x.parse(), y.parse(), z.parse())
                {
                    // `isOther`, then `isChaotic`, then `isBanish`, as Java
                    // tests them.
                    let flag = |k: &str| attr(k).is_some_and(|v| v == "true");
                    let list = if flag("isOther") {
                        &mut r.other_points
                    } else if flag("isChaotic") {
                        &mut r.chaotic_points
                    } else if flag("isBanish") {
                        &mut r.banish_points
                    } else {
                        &mut r.respawn_points
                    };
                    list.push((x, y, z));
                }
            }
            "banned" => {
                if let Some(r) = cur.as_mut()
                    && let (Some(race), Some(point)) = (attr("race"), attr("point"))
                    && let Some(race) = Race::from_name(&race)
                {
                    r.banned.insert(race, point);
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
                            name: None,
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
            data.nearest_town_spawn(83000, 148000, -3350, Some(Race::Human))
                .map(|l| l[0]),
            Some((82480, 149087, -3350))
        );
    }

    #[test]
    fn unknown_position_falls_back_to_talking_island() {
        let data = MapRegionData::load_from(DIST);
        let (x, y, _z) = data
            .nearest_town_spawn(-800_000, -800_000, -3000, Some(Race::Human))
            .map(|l| l[0])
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
            .nearest_town_spawn(66276, 82714, -3200, Some(Race::Elf))
            .map(|l| l[0])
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
            .nearest_town_spawn(40000, 31000, -3000, Some(Race::Elf))
            .map(|l| l[0])
            .expect("elf respawn");
        let (dx, dy, _z2) = data
            .nearest_town_spawn(40000, 31000, -3000, Some(Race::DarkElf))
            .map(|l| l[0])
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

    #[test]
    fn towns_chaotic_points_and_banned_races_load() {
        let data = MapRegionData::load_from(DIST);
        assert_eq!(data.closest_town_name(83000, 148000), "Giran Castle Town");
        assert_eq!(
            data.closest_town_name(-800_000, -800_000),
            "Aden Castle Town"
        );
        assert_eq!(data.loc_id_at(83000, 148000), 918);
        let dark = data.region_by_name("darkelf_town").unwrap();
        assert!(dark.chaotic_points.contains(&(-13632, 21872, -3620)));
        assert!(!dark.respawn_points.contains(&(-13632, 21872, -3620)));
        assert_eq!(
            dark.banned.get(&Race::Elf).map(String::as_str),
            Some("elf_town")
        );
        // An Elf sent to the dark elves' town lands in the elves' one.
        let elf = data.region_by_name("elf_town").unwrap();
        assert_eq!(
            data.restart_region_spawn(Some("darkelf_town"), Some(Race::Elf)),
            Some(elf.respawn_points.as_slice())
        );
        assert_eq!(
            data.restart_region_chaotic(Some("darkelf_town"), Some(Race::DarkElf)),
            Some(dark.chaotic_points.as_slice())
        );
        assert_eq!(
            data.restart_region_loc_id(Some("nope"), Some(Race::Human)),
            data.region_by_name("talking_island_town").unwrap().loc_id
        );
    }
}

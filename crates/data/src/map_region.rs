//! Port of `instancemanager/MapRegionManager` + `model/MapRegion`, scoped to
//! the death→"to village" flow: map every world position to its region and
//! hand out that region's town respawn points.
//!
//! Java `getTeleToLocation(TOWN)` resolves the region in two steps, and both
//! are ported here: an enclosing **`RespawnZone`** (`data/zones/respawn.xml`)
//! wins first (its per-race `<race point=…>` names the target region — this is
//! what pulls e.g. Elven Ruins back to Talking Island even though its coarse
//! 32768-unit map tile is shared with Giran Harbour); only outside every
//! `RespawnZone` does it fall back to the map-tile lookup (`getMapRegion`).
//!
//! The chaotic (`isChaotic`) points — where a player with negative reputation
//! respawns, `getNearestKarmaRespawn` — and the `<banned race= point=/>`
//! redirects are kept beside the regions, by region name. Java also reads the
//! `isOther` and `isBanish` points of a region and never uses them (the siege
//! "other" town is the residence zone's list), so they are not kept.
//!
//! Not here: castle/fort/clan-hall teleport targets, which the restart handler
//! resolves itself.

use rustc_hash::FxHashMap;

use quick_xml::events::Event;
use tracing::info;

use crate::enums::Race;

use super::spawn_data::Territory;
use crate::xml;
use crate::xml::attr_str;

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
    pub race_points: FxHashMap<Race, String>,
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct MapRegionData {
    regions: Vec<MapRegion>,
    respawn_zones: Vec<RespawnZone>,
    /// `chaoticSpawnLocs` per region name: the `isChaotic` respawn points.
    chaotic_points: FxHashMap<String, Vec<(i32, i32, i32)>>,
    /// `bannedRaces` per region name: a race that may not respawn there, and
    /// the region it is sent to instead.
    banned_races: FxHashMap<String, FxHashMap<Race, String>>,
    /// `town` per region name (`MapRegion.getTown`, the `//zone_check` "Closest
    /// Town" line).
    #[serde(default)]
    towns: FxHashMap<String, String>,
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
    #[must_use]
    pub fn load() -> Self {
        Self::load_from("")
    }

    pub fn load_from(file_path: &str) -> Self {
        let mut regions = Vec::new();
        let mut chaotic_points = FxHashMap::default();
        let mut banned_races = FxHashMap::default();
        let mut towns = FxHashMap::default();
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
        let respawn_zones = std::fs::read_to_string(format!("{file_path}{RESPAWN_ZONE_FILE}"))
            .map_or_else(|_| Vec::new(), |content| parse_respawn_zones(&content));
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
    #[must_use]
    pub fn empty() -> Self {
        Self::from_regions(Vec::new())
    }

    /// Synthetic regions for unit tests.
    #[doc(hidden)]
    #[must_use]
    pub fn from_regions(regions: Vec<MapRegion>) -> Self {
        Self {
            regions,
            respawn_zones: Vec::new(),
            chaotic_points: FxHashMap::default(),
            banned_races: FxHashMap::default(),
            towns: FxHashMap::default(),
        }
    }

    /// Synthetic regions + respawn zones for unit tests.
    #[doc(hidden)]
    #[must_use]
    pub fn from_parts(regions: Vec<MapRegion>, respawn_zones: Vec<RespawnZone>) -> Self {
        Self {
            regions,
            respawn_zones,
            chaotic_points: FxHashMap::default(),
            banned_races: FxHashMap::default(),
            towns: FxHashMap::default(),
        }
    }

    /// `getMapRegionX(posX)` / `getMapRegionY(posY)`: the map tile indices.
    #[must_use]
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
    #[must_use]
    pub fn spawn_loc_by_region_name(&self, name: &str, pick: usize) -> Option<(i32, i32, i32)> {
        let points = &self.region_by_name(name)?.respawn_points;
        (!points.is_empty()).then(|| points[pick % points.len()])
    }

    /// `getMapRegion(locX, locY)`.
    #[must_use]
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
    #[must_use]
    pub fn bbs_at(&self, x: i32, y: i32) -> i32 {
        self.region_at(x, y)
            .or_else(|| self.region_by_name(DEFAULT_RESPAWN))
            .map_or(0, |r| r.bbs)
    }

    /// `ZoneManager.getZone(loc, RespawnZone.class)`: the first `RespawnZone`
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
    #[must_use]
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
    /// region `Self::respawn_region` resolves.
    ///
    /// `pick` indexes into the chosen region's ordinary spawn points
    /// (`RandomRespawnInTownEnabled` — the caller rolls).
    #[must_use]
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
    #[must_use]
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
    chaotic_points: &mut FxHashMap<String, Vec<(i32, i32, i32)>>,
    banned_races: &mut FxHashMap<String, FxHashMap<Race, String>>,
    towns: &mut FxHashMap<String, String>,
) {
    let Ok(content) = std::fs::read_to_string(path) else {
        return;
    };
    parse_str(&content, out, chaotic_points, banned_races, towns);
}

fn parse_str(
    content: &str,
    out: &mut Vec<MapRegion>,
    chaotic_points: &mut FxHashMap<String, Vec<(i32, i32, i32)>>,
    banned_races: &mut FxHashMap<String, FxHashMap<Race, String>>,
    towns: &mut FxHashMap<String, String>,
) {
    let mut cur: Option<MapRegion> = None;

    for event in xml::events(content) {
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
                    && let Ok(race) = race.parse()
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
/// as `zone_data`/`spawn_data` (`<node X= Y=/>` + `minZ`/`maxZ`, all `NPoly` in
/// this dist), plus the per-race `<race name= point=/>` region map.
fn parse_respawn_zones(content: &str) -> Vec<RespawnZone> {
    struct Pending {
        name: String,
        is_respawn: bool,
        shape: String,
        min_z: i32,
        max_z: i32,
        rad: Option<i32>,
        xs: Vec<i32>,
        ys: Vec<i32>,
        race_points: FxHashMap<Race, String>,
    }

    let mut out = Vec::new();

    let mut cur: Option<Pending> = None;

    for event in xml::events(content) {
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
                    race_points: FxHashMap::default(),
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
                    && let Ok(race) = name.parse()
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

    /// Two map tiles side by side, `west` (20, 18) and `east` (21, 18), and the
    /// default region on none. `east` bans dark elves to `west`; a respawn zone
    /// in the west tile sends humans and dark elves east.
    fn regions() -> MapRegionData {
        let mut data = MapRegionData::empty();
        parse_str(
            r#"<list>
                <region name="talking_island_town" town="Talking Village" locId="910" bbs="1">
                    <respawnPoint X="1" Y="1" Z="1" />
                </region>
                <region name="west" town="West Town" locId="920" bbs="2">
                    <respawnPoint X="10" Y="1" Z="1" />
                    <respawnPoint X="11" Y="1" Z="1" />
                    <respawnPoint X="12" Y="1" Z="1" isChaotic="true" />
                    <respawnPoint X="13" Y="1" Z="1" isOther="true" isChaotic="true" />
                    <respawnPoint X="14" Y="1" Z="1" isBanish="true" />
                    <map X="20" Y="18" />
                </region>
                <region name="east" town="East Town" locId="930" bbs="3">
                    <respawnPoint X="20" Y="1" Z="1" />
                    <banned race="DARK_ELF" point="west" />
                    <map X="21" Y="18" />
                </region>
            </list>"#,
            &mut data.regions,
            &mut data.chaotic_points,
            &mut data.banned_races,
            &mut data.towns,
        );
        data.respawn_zones = parse_respawn_zones(
            r#"<list>
                <zone name="other" type="PeaceZone" shape="Cuboid" minZ="-100" maxZ="100">
                    <node X="5000" Y="0" /><node X="6000" Y="1000" />
                    <race name="HUMAN" point="east" />
                </zone>
                <zone name="ruins" type="RespawnZone" shape="NPoly" minZ="-100" maxZ="100">
                    <node X="0" Y="0" /><node X="1000" Y="0" />
                    <node X="1000" Y="1000" /><node X="0" Y="1000" />
                    <race name="HUMAN" point="east" />
                    <race name="DARK_ELF" point="east" />
                    <race name="ELF" point="nowhere" />
                </zone>
            </list>"#,
        );
        data
    }

    const WEST: (i32, i32, i32) = (5500, 500, 0);
    const EAST: (i32, i32, i32) = (40_000, 500, 0);
    const RUINS: (i32, i32, i32) = (500, 500, 0);
    const OFF_THE_MAP: (i32, i32, i32) = (-800_000, -800_000, 0);

    /// The x of the town point: 1 for the default region, 10 and 11 for
    /// `west`, 20 for `east`.
    fn town(data: &MapRegionData, (x, y, z): (i32, i32, i32), race: Race, pick: usize) -> i32 {
        data.town_respawn(x, y, z, race, pick)
            .expect("a respawn point")
            .0
    }

    /// Outside every respawn zone the map tile decides; `pick` walks the
    /// region's ordinary points, and off the map the default region answers.
    #[test]
    fn the_map_tile_names_the_respawn_town() {
        let d = regions();
        assert_eq!(MapRegionData::tile_of(EAST.0, EAST.1), (21, 18));
        assert_eq!(
            town(&d, WEST, Race::Human, 0),
            10,
            "a PeaceZone is not asked"
        );
        assert_eq!(town(&d, WEST, Race::Human, 1), 11);
        assert_eq!(town(&d, WEST, Race::Human, 2), 10, "two ordinary points");
        assert_eq!(town(&d, EAST, Race::Human, 0), 20);
        assert_eq!(town(&d, OFF_THE_MAP, Race::Human, 0), 1);
    }

    #[test]
    fn a_respawn_zone_beats_the_map_tile_it_sits_on() {
        let d = regions();
        assert_eq!(town(&d, RUINS, Race::Human, 0), 20);
        let above = (RUINS.0, RUINS.1, 200);
        assert_eq!(town(&d, above, Race::Human, 0), 10, "outside its z band");
        // A race it does not list, or a region that does not exist.
        assert_eq!(town(&d, RUINS, Race::Orc, 0), 1);
        assert_eq!(town(&d, RUINS, Race::Elf, 0), 1);
    }

    #[test]
    fn a_banned_race_is_sent_to_the_other_region() {
        let d = regions();
        assert_eq!(town(&d, EAST, Race::DarkElf, 0), 10, "by map tile");
        assert_eq!(town(&d, RUINS, Race::DarkElf, 0), 10, "by respawn zone");
    }

    /// `getNearestKarmaRespawn`: the region's chaotic point, or an ordinary
    /// one where it has none.
    #[test]
    fn a_chaotic_player_gets_the_chaotic_points() {
        let d = regions();
        let chaotic = |(x, y, z): (i32, i32, i32), pick| {
            d.chaotic_respawn(x, y, z, Race::Human, pick).map(|p| p.0)
        };
        assert_eq!(chaotic(WEST, 0), Some(12));
        assert_eq!(chaotic(WEST, 1), Some(12), "an isOther point is not one");
        assert_eq!(chaotic(EAST, 0), Some(20));
    }

    /// `/loc` follows the zone's HUMAN point whatever the race, then that
    /// region's ban; the board code and the town name have their own defaults
    /// off the map.
    #[test]
    fn a_position_names_its_region() {
        let d = regions();
        let loc = |(x, y, z): (i32, i32, i32), race| d.loc_id_at(x, y, z, race);
        assert_eq!(loc(WEST, Race::Human), 920);
        assert_eq!(loc(RUINS, Race::Elf), 930);
        assert_eq!(loc(RUINS, Race::DarkElf), 920);
        assert_eq!(loc(OFF_THE_MAP, Race::Human), 0);

        assert_eq!(d.bbs_at(EAST.0, EAST.1), 3);
        assert_eq!(d.bbs_at(OFF_THE_MAP.0, OFF_THE_MAP.1), 1);
        assert_eq!(d.closest_town_name(EAST.0, EAST.1), "East Town");
        assert_eq!(
            d.closest_town_name(OFF_THE_MAP.0, OFF_THE_MAP.1),
            "Aden Castle Town"
        );
    }
}

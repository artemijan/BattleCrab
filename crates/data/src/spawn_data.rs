use crate::xml;
use crate::xml::{attr_i32, attr_str};
use commons::number::ToNumber;
use quick_xml::events::{BytesStart, Event};
use std::collections::HashMap;
use tracing::info;

pub const SPAWNS_DIR: &str = "data/spawns";

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct SpawnTemplate {
    pub name: Option<String>,
    /// Relative to [`SPAWNS_DIR`], always `/`-separated.
    pub file: String,
    /// The script that owns this template's spawn lifecycle, matched by name.
    pub ai: Option<String>,
    pub parameters: rustc_hash::FxHashMap<String, String>,
    pub territories: Vec<Territory>,
    pub banned_territories: Vec<Territory>,
    pub groups: Vec<SpawnGroup>,
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct SpawnGroup {
    pub name: Option<String>,
    /// A `false` group is not placed at boot; its owning script spawns it.
    pub spawn_by_default: bool,
    pub territories: Vec<Territory>,
    pub banned_territories: Vec<Territory>,
    pub npcs: Vec<NpcSpawnDef>,
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct NpcSpawnDef {
    pub npc_id: i32,
    pub count: i32,
    pub loc: Option<FixedLoc>,
    pub respawn_secs: i32,
    pub respawn_random_secs: i32,
    /// Overrides the leash radius for this spawn line; 0 = use the global one.
    /// It never shrinks the leash below the random-walk radius.
    pub chase_range: i32,
    /// Live HP/MP and the pending respawn time survive a server restart.
    pub db_save: bool,
    /// For a line with no fixed point: one is picked by cumulative chance at
    /// each spawn.
    pub locations: Vec<ChanceLoc>,
    /// An escort added on top of the template's `Privates`.
    pub minions: Vec<SpawnMinion>,
    pub parameters: rustc_hash::FxHashMap<String, String>,
}

#[derive(Clone, Copy, serde::Serialize, serde::Deserialize)]
pub struct ChanceLoc {
    pub loc: FixedLoc,
    pub chance: f64,
}

/// `count` defaults to 1. `respawnTime` is not read: minion delays come from
/// `NpcConfig`.
#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
pub struct SpawnMinion {
    pub npc_id: i32,
    pub count: i32,
}

#[derive(Clone, Copy, serde::Serialize, serde::Deserialize)]
pub struct FixedLoc {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub heading: i32,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Territory {
    pub form: ZoneForm,
    pub min_z: i32,
    pub max_z: i32,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub enum ZoneForm {
    NPoly { xs: Vec<i32>, ys: Vec<i32> },
    Cuboid { x1: i32, x2: i32, y1: i32, y2: i32 },
    Cylinder { x: i32, y: i32, rad: i32 },
}

/// `None` for a degenerate shape. The datapack does not guarantee which cuboid
/// corner comes first.
pub(crate) fn build_zone_form(
    shape: &str,
    xs: Vec<i32>,
    ys: Vec<i32>,
    rad: Option<i32>,
) -> Option<ZoneForm> {
    match shape {
        "Cuboid" if xs.len() >= 2 && ys.len() >= 2 => Some(ZoneForm::Cuboid {
            x1: xs[0].min(xs[1]),
            x2: xs[0].max(xs[1]),
            y1: ys[0].min(ys[1]),
            y2: ys[0].max(ys[1]),
        }),
        "Cylinder" if !xs.is_empty() && !ys.is_empty() => Some(ZoneForm::Cylinder {
            x: xs[0],
            y: ys[0],
            rad: rad.unwrap_or(0),
        }),
        _ if xs.len() >= 3 => Some(ZoneForm::NPoly { xs, ys }),
        _ => None,
    }
}

/// Edge rules matter: the bounding box keeps its left and top edges and drops
/// the right and bottom ones, and each polygon edge is half-open in y.
fn polygon_contains(xs: &[i32], ys: &[i32], px: i32, py: i32) -> bool {
    let n = xs.len().min(ys.len());
    if n <= 2 {
        return false;
    }
    let (x, y) = (f64::from(px), f64::from(py));
    let (min_x, max_x) = (xs.iter().min(), xs.iter().max());
    let (min_y, max_y) = (ys.iter().min(), ys.iter().max());
    let (Some(&min_x), Some(&max_x), Some(&min_y), Some(&max_y)) = (min_x, max_x, min_y, max_y)
    else {
        return false;
    };
    if !(x >= f64::from(min_x)
        && y >= f64::from(min_y)
        && x < f64::from(max_x)
        && y < f64::from(max_y))
    {
        return false;
    }
    let mut hits = 0u32;
    let (mut lastx, mut previous_y) = (xs[n - 1], ys[n - 1]);
    for i in 0..n {
        let (curx, y_here) = (xs[i], ys[i]);
        let hit = (|| {
            if y_here == previous_y {
                return false;
            }
            let leftx = if curx < lastx {
                if x >= f64::from(lastx) {
                    return false;
                }
                curx
            } else {
                if x >= f64::from(curx) {
                    return false;
                }
                lastx
            };
            let (startx, from_y, endy) = if y_here < previous_y {
                (curx, y_here, previous_y)
            } else {
                (lastx, previous_y, y_here)
            };
            if y < f64::from(from_y) || y >= f64::from(endy) {
                return false;
            }
            if x < f64::from(leftx) {
                return true;
            }
            let (test1, test2) = (x - f64::from(startx), y - f64::from(from_y));
            test1 < test2 / f64::from(previous_y - y_here) * f64::from(lastx - curx)
        })();
        if hit {
            hits += 1;
        }
        (lastx, previous_y) = (curx, y_here);
    }
    hits & 1 != 0
}

impl Territory {
    #[must_use]
    pub fn bounds(&self) -> (i32, i32, i32, i32) {
        match &self.form {
            ZoneForm::NPoly { xs, ys } => (
                xs.iter().copied().min().unwrap_or(0),
                xs.iter().copied().max().unwrap_or(0),
                ys.iter().copied().min().unwrap_or(0),
                ys.iter().copied().max().unwrap_or(0),
            ),
            ZoneForm::Cuboid { x1, x2, y1, y2 } => (*x1, *x2, *y1, *y2),
            ZoneForm::Cylinder { x, y, rad } => (x - rad, x + rad, y - rad, y + rad),
        }
    }

    #[must_use]
    pub fn contains_2d(&self, px: i32, py: i32) -> bool {
        match &self.form {
            ZoneForm::NPoly { xs, ys } => polygon_contains(xs, ys, px, py),
            // The far edges are outside.
            ZoneForm::Cuboid { x1, x2, y1, y2 } => px >= *x1 && px < *x2 && py >= *y1 && py < *y2,
            ZoneForm::Cylinder { x, y, rad } => {
                let (dx, dy) = (i64::from(px - x), i64::from(py - y));
                dx * dx + dy * dy <= i64::from(*rad) * i64::from(*rad)
            }
        }
    }

    #[must_use]
    pub fn mid_z(&self) -> i32 {
        i32::midpoint(self.min_z, self.max_z)
    }

    /// The area centroid (vertex mean for a zero-area polygon); the products
    /// need 64 bits or they overflow.
    #[must_use]
    pub fn center_point(&self) -> (i32, i32, i32) {
        let (x, y) = match &self.form {
            ZoneForm::NPoly { xs, ys } => {
                let n = xs.len();
                let (mut area, mut cx, mut cy) = (0.0f64, 0.0f64, 0.0f64);
                for i in 0..n {
                    let j = (i + 1) % n;
                    let cross = (i64::from(xs[i]) * i64::from(ys[j])
                        - i64::from(xs[j]) * i64::from(ys[i]))
                    .to_f64();
                    area += cross;
                    cx += f64::from(xs[i] + xs[j]) * cross;
                    cy += f64::from(ys[i] + ys[j]) * cross;
                }
                area /= 2.0;
                if area == 0.0 {
                    let mean =
                        |v: &[i32]| v.iter().map(|&c| f64::from(c)).sum::<f64>() / n.to_f64();
                    (mean(xs).to_i32(), mean(ys).to_i32())
                } else {
                    ((cx / (6.0 * area)).to_i32(), (cy / (6.0 * area)).to_i32())
                }
            }
            ZoneForm::Cuboid { x1, x2, y1, y2 } => ((x1 + x2) / 2, (y1 + y2) / 2),
            ZoneForm::Cylinder { x, y, .. } => (*x, *y),
        };
        (x, y, self.mid_z())
    }

    /// 2D and deliberately crude: for a polygon or cuboid it is the distance to
    /// the nearest corner, not the nearest edge.
    pub fn distance_to_zone_2d(&self, px: i32, py: i32) -> f64 {
        let corner_dist = |cx: i32, cy: i32| {
            let (dx, dy) = (f64::from(cx - px), f64::from(cy - py));
            dx * dx + dy * dy
        };
        match &self.form {
            ZoneForm::NPoly { xs, ys } => xs
                .iter()
                .zip(ys)
                .map(|(&x, &y)| corner_dist(x, y))
                .fold(f64::INFINITY, f64::min)
                .sqrt(),
            ZoneForm::Cuboid { x1, x2, y1, y2 } => [
                corner_dist(*x1, *y1),
                corner_dist(*x1, *y2),
                corner_dist(*x2, *y1),
                corner_dist(*x2, *y2),
            ]
            .into_iter()
            .fold(f64::INFINITY, f64::min)
            .sqrt(),
            ZoneForm::Cylinder { x, y, rad } => {
                f64::from(x - px).hypot(f64::from(y - py)) - f64::from(*rad)
            }
        }
    }
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct SpawnData {
    pub spawns: Vec<SpawnTemplate>,
}

impl SpawnData {
    /// `(template, group, line)` of every spawn line for the npc.
    #[must_use]
    pub fn lines_of(&self, npc_id: i32) -> Vec<(usize, usize, usize)> {
        let mut lines = Vec::new();
        for (t, template) in self.spawns.iter().enumerate() {
            for (g, group) in template.groups.iter().enumerate() {
                for (n, npc) in group.npcs.iter().enumerate() {
                    if npc.npc_id == npc_id {
                        lines.push((t, g, n));
                    }
                }
            }
        }
        lines
    }

    #[must_use]
    pub fn load() -> Self {
        Self::load_from("")
    }

    pub fn load_from(file_path: &str) -> Self {
        let mut spawns = Vec::new();
        let dir = std::path::PathBuf::from(format!("{file_path}{SPAWNS_DIR}"));
        for path in &xml::xml_files_under(&dir) {
            if let Ok(content) = std::fs::read_to_string(path) {
                parse_str(&content, &relative_spawn_path(&dir, path), &mut spawns);
            }
        }
        info!(
            "SpawnData: Loaded {} spawns.",
            spawns.iter().map(Self::template_spawn_count).sum::<usize>()
        );
        Self { spawns }
    }

    fn template_spawn_count(t: &SpawnTemplate) -> usize {
        t.groups.iter().map(|g| g.npcs.len()).sum()
    }

    pub fn npc_line_count(&self) -> usize {
        self.spawns.iter().map(Self::template_spawn_count).sum()
    }

    #[doc(hidden)]
    #[must_use]
    pub fn empty() -> Self {
        Self { spawns: Vec::new() }
    }
}

fn relative_spawn_path(dir: &std::path::Path, path: &std::path::Path) -> String {
    path.strip_prefix(dir)
        .unwrap_or(path)
        .components()
        .map(|c| c.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

#[must_use]
pub fn parse_duration_secs(s: &str) -> Option<i32> {
    i32::try_from(commons::util::parse_duration_ms(s)? / 1000).ok()
}

fn parse_str(content: &str, rel_path: &str, out: &mut Vec<SpawnTemplate>) {
    let mut cur_spawn: Option<SpawnTemplate> = None;
    let mut cur_group: Option<SpawnGroup> = None;
    let mut default_group: Option<SpawnGroup> = None;
    let mut in_group = false;
    let mut cur_territory: Option<PendingTerritory> = None;
    let mut in_npc = false;

    for event in xml::events(content) {
        let (e, self_closing) = match event {
            Event::Start(e) => (e, false),
            Event::Empty(e) => (e, true),
            Event::End(e) => {
                match e.name().as_ref() {
                    "spawn" => {
                        if let Some(mut s) = cur_spawn.take() {
                            if let Some(g) = default_group.take() {
                                s.groups.push(g);
                            }
                            out.push(s);
                        }
                    }
                    "group" => {
                        in_group = false;
                        if let (Some(s), Some(g)) = (cur_spawn.as_mut(), cur_group.take()) {
                            s.groups.push(g);
                        }
                    }
                    "territory" | "banned_territory" => finish_territory(
                        &mut cur_territory,
                        &mut cur_spawn,
                        &mut cur_group,
                        in_group,
                    ),
                    "npc" => in_npc = false,
                    _ => {}
                }
                continue;
            }
            _ => continue,
        };

        match e.name().as_ref() {
            "spawn" => {
                cur_spawn = Some(SpawnTemplate {
                    name: attr_str(&e, "name"),
                    file: rel_path.to_string(),
                    ai: attr_str(&e, "ai"),
                    parameters: rustc_hash::FxHashMap::default(),
                    territories: Vec::new(),
                    banned_territories: Vec::new(),
                    groups: Vec::new(),
                });
            }
            "group" => {
                in_group = true;
                cur_group = Some(SpawnGroup {
                    name: attr_str(&e, "name"),
                    spawn_by_default: attr_str(&e, "spawnByDefault").is_none_or(|v| v != "false"),
                    territories: Vec::new(),
                    banned_territories: Vec::new(),
                    npcs: Vec::new(),
                });
            }
            "territory" | "banned_territory" => {
                cur_territory = Some(PendingTerritory::open(&e));
                if self_closing {
                    finish_territory(&mut cur_territory, &mut cur_spawn, &mut cur_group, in_group);
                }
            }
            "param" if in_npc => {
                if let (Some(def), Some(name), Some(value)) = (
                    last_npc(&mut cur_group, &mut default_group, in_group),
                    attr_str(&e, "name"),
                    attr_str(&e, "value"),
                ) {
                    def.parameters.insert(name, value);
                }
            }
            "param" => {
                if let (Some(sp), Some(name), Some(value)) = (
                    cur_spawn.as_mut(),
                    attr_str(&e, "name"),
                    attr_str(&e, "value"),
                ) {
                    sp.parameters.insert(name, value);
                }
            }
            "node" => {
                if let Some(t) = cur_territory.as_mut() {
                    t.add_node(&e);
                }
            }
            "location" if in_npc => {
                let (Some(x), Some(y), Some(z)) =
                    (attr_i32(&e, "x"), attr_i32(&e, "y"), attr_i32(&e, "z"))
                else {
                    continue;
                };
                let chance = attr_str(&e, "chance")
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(0.0);
                if let Some(def) = last_npc(&mut cur_group, &mut default_group, in_group) {
                    def.locations.push(ChanceLoc {
                        loc: FixedLoc {
                            x,
                            y,
                            z,
                            heading: attr_i32(&e, "heading").unwrap_or(0),
                        },
                        chance,
                    });
                }
            }
            "minion" if in_npc => {
                let Some(npc_id) = attr_i32(&e, "id") else {
                    continue;
                };
                if let Some(def) = last_npc(&mut cur_group, &mut default_group, in_group) {
                    def.minions.push(SpawnMinion {
                        npc_id,
                        count: attr_i32(&e, "count").unwrap_or(1),
                    });
                }
            }
            "npc" => {
                let Some(npc_id) = attr_i32(&e, "id") else {
                    continue;
                };
                in_npc = !self_closing;
                let (x, y, z) = (attr_i32(&e, "x"), attr_i32(&e, "y"), attr_i32(&e, "z"));
                let loc = match (x, y, z) {
                    (Some(x), Some(y), Some(z)) => Some(FixedLoc {
                        x,
                        y,
                        z,
                        heading: attr_i32(&e, "heading").unwrap_or(0),
                    }),
                    _ => None,
                };
                let def = NpcSpawnDef {
                    npc_id,
                    count: attr_i32(&e, "count").unwrap_or(1),
                    loc,
                    respawn_secs: attr_str(&e, "respawnTime")
                        .as_deref()
                        .and_then(parse_duration_secs)
                        .unwrap_or(0),
                    respawn_random_secs: attr_str(&e, "respawnRandom")
                        .as_deref()
                        .and_then(parse_duration_secs)
                        .unwrap_or(0),
                    chase_range: attr_i32(&e, "chaseRange").unwrap_or(0),
                    db_save: attr_str(&e, "dbSave").as_deref() == Some("true"),
                    locations: Vec::new(),
                    minions: Vec::new(),
                    parameters: HashMap::default(),
                };
                if in_group {
                    if let Some(g) = cur_group.as_mut() {
                        g.npcs.push(def);
                    }
                } else {
                    default_group
                        .get_or_insert_with(|| SpawnGroup {
                            name: None,
                            spawn_by_default: true,
                            territories: Vec::new(),
                            banned_territories: Vec::new(),
                            npcs: Vec::new(),
                        })
                        .npcs
                        .push(def);
                }
            }
            _ => {}
        }
    }
}

fn last_npc<'a>(
    group: &'a mut Option<SpawnGroup>,
    default_group: &'a mut Option<SpawnGroup>,
    in_group: bool,
) -> Option<&'a mut NpcSpawnDef> {
    let g = if in_group { group } else { default_group };
    g.as_mut()?.npcs.last_mut()
}

pub(crate) struct PendingTerritory {
    banned: bool,
    shape: String,
    min_z: i32,
    max_z: i32,
    rad: Option<i32>,
    xs: Vec<i32>,
    ys: Vec<i32>,
}

impl PendingTerritory {
    pub(crate) fn open(e: &BytesStart) -> Self {
        Self {
            banned: e.name().as_ref() == "banned_territory",
            shape: attr_str(e, "shape").unwrap_or_else(|| "NPoly".to_string()),
            min_z: attr_i32(e, "minZ").unwrap_or(0),
            max_z: attr_i32(e, "maxZ").unwrap_or(0),
            rad: attr_i32(e, "rad"),
            xs: Vec::new(),
            ys: Vec::new(),
        }
    }

    pub(crate) fn add_node(&mut self, e: &BytesStart) {
        self.xs.push(attr_i32(e, "x").unwrap_or(0));
        self.ys.push(attr_i32(e, "y").unwrap_or(0));
    }

    /// (banned, territory); `None` for a degenerate shape.
    pub(crate) fn finish(self) -> Option<(bool, Territory)> {
        let form = build_zone_form(&self.shape, self.xs, self.ys, self.rad)?;
        let territory = Territory {
            form,
            min_z: self.min_z,
            max_z: self.max_z,
        };
        Some((self.banned, territory))
    }
}

fn finish_territory(
    cur: &mut Option<PendingTerritory>,
    spawn: &mut Option<SpawnTemplate>,
    group: &mut Option<SpawnGroup>,
    in_group: bool,
) {
    let Some((banned, territory)) = cur.take().and_then(PendingTerritory::finish) else {
        return;
    };
    let lists = if in_group {
        group
            .as_mut()
            .map(|g| (&mut g.territories, &mut g.banned_territories))
    } else {
        spawn
            .as_mut()
            .map(|s| (&mut s.territories, &mut s.banned_territories))
    };
    if let Some((allowed, forbidden)) = lists {
        let list = if banned { forbidden } else { allowed };
        list.push(territory);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_durations() {
        for (text, seconds) in [
            ("60sec", Some(60)),
            ("9min", Some(540)),
            ("1hour", Some(3600)),
            ("2hours", Some(7200)),
            ("bogus", None),
        ] {
            assert_eq!(parse_duration_secs(text), seconds, "{text}");
        }
    }

    fn parsed(xml: &str) -> SpawnTemplate {
        let mut out = Vec::new();
        parse_str(xml, "Town/Camp.xml", &mut out);
        assert_eq!(out.len(), 1);
        out.remove(0)
    }

    #[test]
    fn a_territory_belongs_to_the_open_group_or_the_spawn() {
        let spawn = parsed(
            r#"<spawn name="Camp">
                <territories>
                    <territory shape="Cuboid" minZ="-20" maxZ="10">
                        <node x="100" y="100" /><node x="0" y="0" />
                    </territory>
                    <banned_territory shape="Cylinder" minZ="0" maxZ="0" rad="5">
                        <node x="50" y="50" />
                    </banned_territory>
                    <territory><node x="0" y="0" /><node x="1" y="1" /></territory>
                </territories>
                <group>
                    <territories><territory>
                        <node x="200" y="0" /><node x="300" y="0" /><node x="200" y="100" />
                    </territory></territories>
                    <npc id="1" />
                </group>
            </spawn>"#,
        );
        let [cuboid] = spawn.territories.as_slice() else {
            panic!("the two-node polygon is dropped: {:?}", spawn.territories);
        };
        assert_eq!(cuboid.bounds(), (0, 100, 0, 100), "corners in any order");
        assert_eq!(cuboid.mid_z(), -5);
        let [banned] = spawn.banned_territories.as_slice() else {
            panic!("one banned: {:?}", spawn.banned_territories);
        };
        assert!(banned.contains_2d(55, 50) && !banned.contains_2d(56, 50));

        let group = &spawn.groups[0];
        assert!(group.banned_territories.is_empty());
        let [polygon] = group.territories.as_slice() else {
            panic!("one of its own: {:?}", group.territories);
        };
        assert!(polygon.contains_2d(210, 10) && !polygon.contains_2d(290, 90));
    }

    #[test]
    fn npc_lines_are_grouped_and_get_their_defaults() {
        let spawn = parsed(
            r#"<spawn name="Camp" ai="DayNightSpawns">
                <parameters><param name="disableRandomWalk" value="true" /></parameters>
                <npc id="2" x="10" y="20" z="-30" heading="40" respawnTime="60sec"
                     chaseRange="900" dbSave="true" />
                <group name="nightTime" spawnByDefault="false">
                    <npc id="1" count="3" respawnTime="2min" respawnRandom="30sec" />
                </group>
                <npc id="3" x="10" y="20" />
                <npc count="5" />
            </spawn>"#,
        );
        assert_eq!(spawn.file, "Town/Camp.xml");
        assert_eq!(spawn.ai.as_deref(), Some("DayNightSpawns"));
        assert_eq!(spawn.parameters["disableRandomWalk"], "true");

        let [night, default] = spawn.groups.as_slice() else {
            panic!("two groups, got {}", spawn.groups.len());
        };
        assert_eq!(night.name.as_deref(), Some("nightTime"));
        assert!(!night.spawn_by_default);
        let line = &night.npcs[0];
        assert_eq!((line.npc_id, line.count), (1, 3));
        assert_eq!((line.respawn_secs, line.respawn_random_secs), (120, 30));
        assert!(line.loc.is_none() && !line.db_save);

        assert!(default.name.is_none() && default.spawn_by_default);
        let ids: Vec<i32> = default.npcs.iter().map(|n| n.npc_id).collect();
        assert_eq!(ids, [2, 3], "a line without an id is skipped");
        let fixed = &default.npcs[0];
        let loc = fixed.loc.expect("a fixed point");
        assert_eq!((loc.x, loc.y, loc.z, loc.heading), (10, 20, -30, 40));
        assert_eq!((fixed.count, fixed.chase_range), (1, 900));
        assert!(fixed.db_save);
        assert!(default.npcs[1].loc.is_none(), "a point needs its z");
    }

    #[test]
    fn an_npc_lines_children_stay_with_it() {
        let spawn = parsed(
            r#"<spawn>
                <npc id="1" />
                <npc id="2">
                    <parameters><param name="caveId" value="7" /></parameters>
                    <locations>
                        <location x="1" y="2" z="3" heading="4" chance="30" />
                        <location x="5" y="6" z="7" chance="70" />
                        <location x="8" chance="1" />
                    </locations>
                    <minions><minion id="9" count="2" /><minion id="10" /></minions>
                </npc>
            </spawn>"#,
        );
        let [plain, line] = spawn.groups[0].npcs.as_slice() else {
            panic!("two lines");
        };
        assert!(plain.locations.is_empty() && plain.minions.is_empty());
        assert!(plain.parameters.is_empty() && spawn.parameters.is_empty());

        assert_eq!(line.parameters["caveId"], "7");
        let locations: Vec<_> = line
            .locations
            .iter()
            .map(|c| (c.loc.x, c.loc.y, c.loc.z, c.loc.heading, c.chance))
            .collect();
        assert_eq!(locations, [(1, 2, 3, 4, 30.0), (5, 6, 7, 0, 70.0)]);
        let minions: Vec<_> = line.minions.iter().map(|m| (m.npc_id, m.count)).collect();
        assert_eq!(minions, [(9, 2), (10, 1)]);
    }

    #[test]
    fn a_spawn_file_is_named_below_the_spawns_folder() {
        use std::path::Path;
        let dir = Path::new("game").join(SPAWNS_DIR);
        let file = dir.join("Giran").join("Town.xml");
        assert_eq!(relative_spawn_path(&dir, &file), "Giran/Town.xml");
    }

    #[test]
    fn npoly_containment() {
        let t = Territory {
            form: ZoneForm::NPoly {
                xs: vec![0, 100, 100, 0],
                ys: vec![0, 0, 100, 100],
            },
            min_z: -100,
            max_z: 100,
        };
        assert!(t.contains_2d(50, 50));
        assert!(!t.contains_2d(150, 50));
        assert!(!t.contains_2d(-1, 50));
        assert_eq!(t.bounds(), (0, 100, 0, 100));
        assert_eq!(t.mid_z(), 0);
        assert_eq!(t.center_point(), (50, 50, 0));
    }

    #[test]
    fn npoly_center_is_the_area_centroid() {
        let (bx, by) = (146_000, 112_000);
        let t = Territory {
            form: ZoneForm::NPoly {
                xs: [0, 200, 200, 100, 100, 0].map(|x| bx + x).to_vec(),
                ys: [0, 0, 100, 100, 200, 200].map(|y| by + y).to_vec(),
            },
            min_z: -3800,
            max_z: -3600,
        };
        // Three equal squares, so the centroid is the mean of their centres.
        assert_eq!(t.center_point(), (bx + 83, by + 83, -3700));
    }
}

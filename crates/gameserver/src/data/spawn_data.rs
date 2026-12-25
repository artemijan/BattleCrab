//! Port of `data/xml/SpawnData` + `model/spawns/*` (SpawnTemplate /
//! SpawnGroup / NpcSpawnTemplate) + the `ZoneForm` shapes territory spawns
//! randomize inside, scoped to what this dist's `data/spawns/**` actually
//! uses: fixed-location spawns, `count`, `respawnTime`/`respawnRandom`
//! (sec/min/hour), `chaseRange`, `<territories>` and `<banned_territory>` on
//! the spawn or group, and an `<npc>`'s `<locations>` (chance-weighted spawn
//! points, 2 lines), `<minions>` (1 line) and `<parameters>` (on the template
//! and on an `<npc>` line, read by scripts). Unused-by-data features are not
//! ported: `zone=`/`respawnPattern` (0 occurrences each). `dbSave` raid persistence
//! (`DBSpawnManager`) is ported — see [`crate::game_loop::npc::bosses::boss_respawn`].

use crate::data::xml;
use crate::data::xml::{attr_i32, attr_str};
use quick_xml::events::{BytesStart, Event};
use tracing::info;

pub const SPAWNS_DIR: &str = "data/spawns";

/// One `<spawn>` element (Java `SpawnTemplate`).
#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct SpawnTemplate {
    pub name: Option<String>,
    /// Source file, relative to [`SPAWNS_DIR`] and always `/`-separated —
    /// Java's `SpawnTemplate.getFile()`, which `NpcActionShift` prints as
    /// `%spawnfile%` after stripping the datapack root and `data/spawns/`.
    pub file: String,
    /// `ai="…"` — the script that owns this template's lifecycle
    /// (`DayNightSpawns`, `NoRandomActivity`, `ClassMaster`). Java resolves it
    /// through `SpawnData`'s script map; here the consumers match on the name.
    pub ai: Option<String>,
    /// `<parameters><param name value/>` on the template (Java
    /// `SpawnTemplate.getParameters()`) — only `NoRandomActivity`'s
    /// `disableRandomWalk` / `disableRandomAnimation` are used on this dist.
    pub parameters: rustc_hash::FxHashMap<String, String>,
    pub territories: Vec<Territory>,
    /// `<banned_territory>` (Java `BannedSpawnTerritory`): a random point
    /// inside one of these is re-rolled. Consulted with [`Self::territories`].
    pub banned_territories: Vec<Territory>,
    pub groups: Vec<SpawnGroup>,
}

/// One `<group>` (or the implicit default group for bare `<npc>` children).
#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct SpawnGroup {
    /// `<group name="…">` — `dayTime`/`nightTime` for the day/night templates,
    /// absent for the rest.
    pub name: Option<String>,
    /// `spawnByDefault` (Java `SpawnGroup.isSpawningByDefault`, default true):
    /// a `false` group is **not** placed by the boot pass — its owning script
    /// spawns it (the day/night halves). 95 groups on this dist.
    pub spawn_by_default: bool,
    pub territories: Vec<Territory>,
    /// The group's own `<banned_territory>` list, consulted with its
    /// [`Self::territories`].
    pub banned_territories: Vec<Territory>,
    pub npcs: Vec<NpcSpawnDef>,
}

/// One `<npc>` line (Java `NpcSpawnTemplate`, minus the unused features
/// listed in the module docs).
#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct NpcSpawnDef {
    pub npc_id: i32,
    pub count: i32,
    /// Fixed spawn point (`x`/`y`/`z` all present). `heading` defaults to 0
    /// like Java; territory spawns get a random heading instead.
    pub loc: Option<FixedLoc>,
    pub respawn_secs: i32,
    pub respawn_random_secs: i32,
    /// `chaseRange="…"` (Java `Spawn.getChaseRange()`) — a per-spawn-line
    /// override of the `AggroDistanceCheckRange` leash radius, used where the
    /// designers want a mob to follow further than the global default (Silent
    /// Valley and Tower of Insolence on this dist). `0` = unset, use the global.
    /// Java takes `max(MaxDriftRange, chaseRange)` so the override can never
    /// shrink the leash below the mob's own random-walk radius.
    pub chase_range: i32,
    /// `dbSave="true"` (Java `NpcSpawnTemplate.hasDBSave`) — this NPC's live
    /// HP/MP and pending respawn time survive a server restart, via the
    /// `npc_respawns` table and `DBSpawnManager`. 251 spawns on this dist, all
    /// raid bosses in `RaidbossSpawns.xml`.
    pub db_save: bool,
    /// `<locations><location x y z heading chance/>` — Java's `ChanceLocation`
    /// list for a line with no fixed point: one is picked by cumulative
    /// chance each spawn (Uruka 25527, Eilhalder von Hellmann 25328).
    pub locations: Vec<ChanceLoc>,
    /// `<minions><minion id count/>` (Java `NpcSpawnTemplate._minions`) — an
    /// escort the spawn line adds on top of the template's `Privates`.
    pub minions: Vec<SpawnMinion>,
    /// The line's own `<parameters><param name value/>` (Java
    /// `NpcSpawnTemplate.getParameters()`): Kiku's caves' `caveId`.
    pub parameters: rustc_hash::FxHashMap<String, String>,
}

/// Java `ChanceLocation`.
#[derive(Clone, Copy, serde::Serialize, serde::Deserialize)]
pub struct ChanceLoc {
    pub loc: FixedLoc,
    pub chance: f64,
}

/// Java `MinionHolder(StatSet)` as a spawn line declares it: `id`, `count`
/// (default 1). Its `respawnTime` is not read — the minion respawn path here
/// resolves delays from `NpcConfig`, as it does for template escorts.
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

/// Java `SpawnTerritory` wrapping a `ZoneForm`.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Territory {
    pub form: ZoneForm,
    pub min_z: i32,
    pub max_z: i32,
}

/// The three `ZoneForm` shapes (`ZoneNPoly`/`ZoneCuboid`/`ZoneCylinder`).
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub enum ZoneForm {
    NPoly { xs: Vec<i32>, ys: Vec<i32> },
    Cuboid { x1: i32, x2: i32, y1: i32, y2: i32 },
    Cylinder { x: i32, y: i32, rad: i32 },
}

/// Build a [`ZoneForm`] from the raw `<node>` coordinates a datapack zone
/// element carries — the one rule set shared by `spawns.xml`, `zones/*.xml` and
/// `mapregion/*.xml`, all three of which describe zones the same way.
///
/// `None` for a degenerate shape: a Cuboid or Cylinder missing its points, or a
/// polygon with fewer than three. Callers drop the territory rather than store
/// something nothing can be randomized inside.
///
/// The Cuboid arm normalizes the corners (`min`/`max`) because the datapack
/// does not guarantee which corner comes first.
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

/// `java.awt.Polygon.contains(double, double)`, step for step, so a point
/// exactly on an edge or a vertex lands on the same side as in Java: the
/// bounding box keeps its left and top edges and drops its right and bottom
/// ones (`Rectangle2D.contains`), and the crossing count treats each edge as
/// half-open in y and the points on it as outside on its right.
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
    let (mut lastx, mut lasty) = (xs[n - 1], ys[n - 1]);
    for i in 0..n {
        let (curx, cury) = (xs[i], ys[i]);
        let hit = (|| {
            if cury == lasty {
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
            let (test1, test2) = if cury < lasty {
                if y < f64::from(cury) || y >= f64::from(lasty) {
                    return false;
                }
                if x < f64::from(leftx) {
                    return true;
                }
                (x - f64::from(curx), y - f64::from(cury))
            } else {
                if y < f64::from(lasty) || y >= f64::from(cury) {
                    return false;
                }
                if x < f64::from(leftx) {
                    return true;
                }
                (x - f64::from(lastx), y - f64::from(lasty))
            };
            test1 < test2 / f64::from(lasty - cury) * f64::from(lastx - curx)
        })();
        if hit {
            hits += 1;
        }
        (lastx, lasty) = (curx, cury);
    }
    hits & 1 != 0
}

impl Territory {
    /// Bounding box (`Polygon.getBounds()` / the cuboid / the circle box).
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

    /// 2D containment (`ZoneForm.isInsideZone` minus the z band, which the
    /// caller checks — random points use `(min_z+max_z)/2` anyway).
    pub fn contains_2d(&self, px: i32, py: i32) -> bool {
        match &self.form {
            ZoneForm::NPoly { xs, ys } => polygon_contains(xs, ys, px, py),
            // `java.awt.Rectangle.contains`: the far edges are outside.
            ZoneForm::Cuboid { x1, x2, y1, y2 } => px >= *x1 && px < *x2 && py >= *y1 && py < *y2,
            ZoneForm::Cylinder { x, y, rad } => {
                let (dx, dy) = ((px - x) as i64, (py - y) as i64);
                dx * dx + dy * dy <= (*rad as i64) * (*rad as i64)
            }
        }
    }

    /// The z the random-point helpers hand to `GeoEngine.getHeight`.
    pub fn mid_z(&self) -> i32 {
        (self.min_z + self.max_z) / 2
    }

    /// `ZoneForm.getCenterPoint()`: the polygon's area centroid (the vertex
    /// mean for a zero-area one), the cuboid's middle, the cylinder's centre;
    /// z is [`Self::mid_z`]. `NpcSpawnTemplate.getSpawnLocation` wants a
    /// random point to see it.
    ///
    /// Java's `ZoneNPoly` multiplies the vertex coordinates as `int`, which
    /// overflows for nearly every territory on the map and scatters the
    /// "centre" far off; this is the centroid it means (64-bit products).
    pub fn center_point(&self) -> (i32, i32, i32) {
        let (x, y) = match &self.form {
            ZoneForm::NPoly { xs, ys } => {
                let n = xs.len();
                let (mut area, mut cx, mut cy) = (0.0f64, 0.0f64, 0.0f64);
                for i in 0..n {
                    let j = (i + 1) % n;
                    let cross = (i64::from(xs[i]) * i64::from(ys[j])
                        - i64::from(xs[j]) * i64::from(ys[i]))
                        as f64;
                    area += cross;
                    cx += f64::from(xs[i] + xs[j]) * cross;
                    cy += f64::from(ys[i] + ys[j]) * cross;
                }
                area /= 2.0;
                if area == 0.0 {
                    let mean = |v: &[i32]| v.iter().map(|&c| f64::from(c)).sum::<f64>() / n as f64;
                    (mean(xs) as i32, mean(ys) as i32)
                } else {
                    ((cx / (6.0 * area)) as i32, (cy / (6.0 * area)) as i32)
                }
            }
            ZoneForm::Cuboid { x1, x2, y1, y2 } => ((x1 + x2) / 2, (y1 + y2) / 2),
            ZoneForm::Cylinder { x, y, .. } => (*x, *y),
        };
        (x, y, self.mid_z())
    }

    /// `ZoneForm.getDistanceToZone(x, y)` — 2D only, and deliberately as crude
    /// as Java: for a polygon/cuboid it is the distance to the *nearest
    /// corner*, not to the nearest edge (a point just outside a long wall
    /// therefore measures far). `findNearestCastle` compares these, so the
    /// approximation has to be reproduced, not improved.
    pub fn distance_to_zone_2d(&self, px: i32, py: i32) -> f64 {
        let corner_dist = |cx: i32, cy: i32| {
            let (dx, dy) = ((cx - px) as f64, (cy - py) as f64);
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
                ((x - px) as f64).hypot((y - py) as f64) - *rad as f64
            }
        }
    }
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct SpawnData {
    pub spawns: Vec<SpawnTemplate>,
}

impl SpawnData {
    pub fn load() -> Self {
        Self::load_from("")
    }

    pub fn load_from(file_path: &str) -> Self {
        let mut spawns = Vec::new();
        let dir = std::path::PathBuf::from(format!("{file_path}{SPAWNS_DIR}"));
        for path in &xml::xml_files_under(&dir) {
            parse_file(path, &relative_spawn_path(&dir, path), &mut spawns);
        }
        info!(
            "SpawnData: Loaded {} spawns.",
            spawns.iter().map(Self::template_spawn_count).sum::<usize>()
        );
        Self { spawns }
    }

    /// Number of `<npc>` lines under a template (the count Java's load log
    /// reports — one line can still place `count > 1` NPCs).
    fn template_spawn_count(t: &SpawnTemplate) -> usize {
        t.groups.iter().map(|g| g.npcs.len()).sum()
    }

    pub fn npc_line_count(&self) -> usize {
        self.spawns.iter().map(Self::template_spawn_count).sum()
    }

    #[doc(hidden)]
    pub fn empty() -> Self {
        Self { spawns: Vec::new() }
    }
}

/// The path a spawn file is known by inside the server: relative to
/// `data/spawns/`, `/`-separated on every platform. Java derives the same
/// string by trimming the datapack root off the absolute path and swapping
/// `\` for `/`. A file that somehow sits outside the spawns dir keeps its full
/// path rather than being dropped.
fn relative_spawn_path(dir: &std::path::Path, path: &std::path::Path) -> String {
    path.strip_prefix(dir)
        .unwrap_or(path)
        .components()
        .map(|c| c.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

/// `StatSet.getDuration` → `TimeUtil.parseDuration`, in seconds.
pub fn parse_duration_secs(s: &str) -> Option<i32> {
    i32::try_from(commons::util::parse_duration_ms(s)? / 1000).ok()
}

fn parse_file(path: &std::path::Path, rel_path: &str, out: &mut Vec<SpawnTemplate>) {
    let Ok(content) = std::fs::read_to_string(path) else {
        return;
    };

    let mut cur_spawn: Option<SpawnTemplate> = None;
    // The group being filled: an explicit `<group>` while inside one, else the
    // implicit default group Java creates for bare `<npc>` children.
    let mut cur_group: Option<SpawnGroup> = None;
    let mut default_group: Option<SpawnGroup> = None;
    let mut in_group = false;
    // <territories> scope: attach finished territories to the group when it's
    // open, else to the spawn template.
    let mut cur_territory: Option<PendingTerritory> = None;
    // Inside a non-empty `<npc>`: its `<location>`/`<minion>` children belong
    // to the line just pushed.
    let mut in_npc = false;

    for event in xml::events(&content) {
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
                    spawn_by_default: attr_str(&e, "spawnByDefault")
                        .map(|v| v != "false")
                        .unwrap_or(true),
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
            // `<parameters><param name value/>` inside an `<npc>` line.
            "param" if in_npc => {
                if let (Some(def), Some(name), Some(value)) = (
                    last_npc(&mut cur_group, &mut default_group, in_group),
                    attr_str(&e, "name"),
                    attr_str(&e, "value"),
                ) {
                    def.parameters.insert(name, value);
                }
            }
            // … and on the template.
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
            // `<npc><locations><location …/>` — `parseLocations`. (A
            // `<parameters><location name=…>` is a script parameter and is
            // never inside an `<npc>` spawn line here.)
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
                    parameters: Default::default(),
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

/// The `<npc>` line most recently pushed — the one a `<locations>`,
/// `<minions>` or `<parameters>` child belongs to.
fn last_npc<'a>(
    group: &'a mut Option<SpawnGroup>,
    default_group: &'a mut Option<SpawnGroup>,
    in_group: bool,
) -> Option<&'a mut NpcSpawnDef> {
    let g = if in_group { group } else { default_group };
    g.as_mut()?.npcs.last_mut()
}

/// A `<territory>` (or `<banned_territory>`) mid-parse, before its `<node>`
/// children are complete.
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

    /// The territory, and whether it is a banned one. `None` for a
    /// degenerate shape: nothing sane to randomize inside, so it is dropped.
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
    if in_group {
        if let Some(g) = group.as_mut() {
            if banned {
                g.banned_territories.push(territory);
            } else {
                g.territories.push(territory);
            }
        }
    } else if let Some(s) = spawn.as_mut() {
        if banned {
            s.banned_territories.push(territory);
        } else {
            s.territories.push(territory);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::dist;

    #[test]
    fn parses_durations() {
        assert_eq!(parse_duration_secs("60sec"), Some(60));
        assert_eq!(parse_duration_secs("9min"), Some(540));
        assert_eq!(parse_duration_secs("1hour"), Some(3600));
        assert_eq!(parse_duration_secs("2hours"), Some(7200));
        assert_eq!(parse_duration_secs("bogus"), None);
    }

    #[test]
    fn loads_real_dist_files() {
        let data = dist::spawns();
        // Java startup: "SpawnData: Loaded 27155 spawns" (npc lines).
        let lines = data.npc_line_count();
        assert!(lines > 25_000, "expected >25k spawn lines, got {lines}");

        // Giran/TownOfGiran.xml is a plain fixed-location file: first line is
        // <npc id="30080" x="83396" y="147904" z="-3384" heading="16384" respawnTime="60sec"/>.
        let giran = data
            .spawns
            .iter()
            .find(|s| s.name.as_deref() == Some("TownOfGiran"))
            .expect("TownOfGiran spawn template");
        // `NpcActionShift`'s %spawnfile%: the path below `data/spawns/`, with
        // the subdirectory kept.
        assert_eq!(giran.file, "Giran/TownOfGiran.xml");
        let first = &giran.groups[0].npcs[0];
        assert_eq!(first.npc_id, 30080);
        let loc = first.loc.expect("fixed loc");
        assert_eq!(
            (loc.x, loc.y, loc.z, loc.heading),
            (83396, 147904, -3384, 16384)
        );
        assert_eq!(first.respawn_secs, 60);

        let line = |npc_id: i32| {
            data.spawns
                .iter()
                .flat_map(|s| s.groups.iter().flat_map(|g| g.npcs.iter()))
                .find(|d| d.npc_id == npc_id)
                .unwrap_or_else(|| panic!("a spawn line for {npc_id}"))
        };
        // Uruka 25527 (RaidbossSpawns.xml): no fixed point, three
        // `<locations>` at 30/30/40.
        let uruka = line(25527);
        assert!(uruka.loc.is_none());
        let chances: Vec<f64> = uruka.locations.iter().map(|c| c.chance).collect();
        assert_eq!(chances, vec![30.0, 30.0, 40.0]);
        assert_eq!(
            (uruka.locations[0].loc.x, uruka.locations[0].loc.y),
            (3075, -10966)
        );
        // Andreas Van Halter's line declares four `<minion>` rows.
        let with_minions: Vec<&NpcSpawnDef> = data
            .spawns
            .iter()
            .flat_map(|s| s.groups.iter().flat_map(|g| g.npcs.iter()))
            .filter(|d| !d.minions.is_empty())
            .collect();
        assert_eq!(with_minions.len(), 1);
        let ids: Vec<i32> = with_minions[0].minions.iter().map(|m| m.npc_id).collect();
        assert_eq!(ids, vec![29063, 29063, 29063, 29064]);
        assert!(with_minions[0].minions.iter().all(|m| m.count == 1));
        // Four `<banned_territory>`s, all at template level.
        let banned: usize = data.spawns.iter().map(|s| s.banned_territories.len()).sum();
        let group_banned: usize = data
            .spawns
            .iter()
            .flat_map(|s| s.groups.iter())
            .map(|g| g.banned_territories.len())
            .sum();
        assert_eq!((banned, group_banned), (4, 0));

        // At least one template carries territories with a polygon.
        assert!(
            data.spawns.iter().any(|s| {
                let terr = s
                    .territories
                    .iter()
                    .chain(s.groups.iter().flat_map(|g| g.territories.iter()));
                terr.clone().count() > 0
            }),
            "no territories parsed"
        );
    }

    #[test]
    fn npoly_containment() {
        // A 100×100 square as an NPoly.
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

    /// `ZoneNPoly`'s centroid at real map coordinates, where Java's `int`
    /// products overflow: an L-shape whose centroid is not the box middle.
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
        // Two 100×100 squares at (50, 50) and (150, 50), one at (50, 150):
        // the centroid is their mean, (250/3, 250/3).
        assert_eq!(t.center_point(), (bx + 83, by + 83, -3700));
    }
}

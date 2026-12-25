//! Port of `data/xml/InstanceData` — the `data/instances/**/*.xml` templates
//! (Java `InstanceManager.load` + `InstanceTemplate`). A template describes a
//! private world: its doors, spawn groups, the enter/exit locations, and the
//! activity / empty-destroy timers.

use rustc_hash::FxHashMap;

use crate::spawn_data::{PendingTerritory, SpawnMinion, Territory, parse_duration_secs};
use crate::xml;
use crate::xml::{attr_i32_trimmed as attr_i32, attr_str};
use quick_xml::events::{BytesStart, Event};
use tracing::{info, warn};

const INSTANCE_DIR: &str = "data/instances";
const INSTANCE_NAMES_FILE: &str = "data/InstanceNames.xml";

/// One NPC placement in a spawn group (`<npc id x y z heading/>`).
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct TemplateSpawn {
    pub npc_id: i32,
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub heading: i32,
    /// How many of them the line places (`count`, 1 by default).
    pub count: i32,
    /// `respawnTime`, in seconds (0 = no respawn), for each of them.
    pub respawn_secs: i32,
    /// `respawnRandom`: up to so many seconds sooner or later.
    pub respawn_random_secs: i32,
    /// No coordinates: each one stands at random in the group's territories.
    pub in_territory: bool,
    /// The line's own `<parameters>`.
    pub parameters: FxHashMap<String, String>,
    /// The line's own `<minions>`.
    pub minions: Vec<SpawnMinion>,
    /// `spawnAnimation`: each one appears as summoned
    /// (`Spawn.doSpawn(true)` → `setShowSummonAnimation`).
    #[serde(default)]
    pub spawn_animation: bool,
}

/// A named spawn group (`<group>`); `spawn_by_default` groups populate on
/// creation, others are triggered by the instance's script.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct SpawnGroup {
    pub name: String,
    pub spawn_by_default: bool,
    pub territories: Vec<Territory>,
    pub banned_territories: Vec<Territory>,
    pub npcs: Vec<TemplateSpawn>,
}

/// Where a party is sent on leaving (`<exit>`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ExitType {
    /// Back to where each member entered from (`type="ORIGIN"`).
    Origin,
    /// A fixed location.
    Fixed(i32, i32, i32),
}

/// `InstanceTeleportType` of the `<enter>` block.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum EnterType {
    /// No enter location (Java warns and leaves the player where they are).
    #[default]
    None,
    /// The first `<location>`.
    Fixed,
    /// A random `<location>`.
    Random,
}

/// One `<conditions>/<condition>` (Java `instancezone.conditions.Condition`).
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct EnterCondition {
    /// The `type` attribute (`Level`, `GroupMax`, …).
    pub kind: String,
    pub only_leader: bool,
    pub show_message_and_html: bool,
    /// The `<param name value/>` children.
    pub params: FxHashMap<String, String>,
}

impl EnterCondition {
    pub fn int_param(&self, name: &str) -> Option<i32> {
        self.params.get(name).and_then(|v| v.trim().parse().ok())
    }
}

/// One `<reenter>/<reset>` (Java `InstanceReenterTimeHolder`): a fixed
/// delay, or the next `day` (any day when absent) at `hour`:`minute`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ReenterReset {
    /// `time` minutes, kept in milliseconds.
    After(i64),
    /// `day` as `Mon=0..Sun=6`.
    At {
        day: Option<u32>,
        hour: u32,
        minute: u32,
    },
}

/// `InstanceReenterType`: when the re-entry penalty is set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum ReenterType {
    /// Only by a script's `setReenterTime()`.
    #[default]
    None,
    /// As the group goes in.
    OnEnter,
    /// By `Instance.finishInstance`.
    OnFinish,
}

/// A door in the template's `<doorlist>`, with its `<openStatus default>`
/// override (Java merges the instance node over the door template).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct TemplateDoor {
    pub id: i32,
    pub open_by_default: Option<bool>,
}

/// One entry of a template's `<parameters>` (`Instance.getTemplateParameters`).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum TemplateParam {
    /// `<param name value/>`.
    Value(String),
    /// `<skill name id level/>`.
    Skill(i32, i32),
    /// `<location name x y z heading/>`.
    Location(i32, i32, i32, i32),
}

/// A parsed instance template (Java `InstanceTemplate`).
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct InstanceTemplate {
    pub id: i32,
    /// The `name` attribute, or `None` when absent (Java's field defaults to
    /// "UnknownInstance"); cosmetic, shown only in the GM instance panel.
    pub name: Option<String>,
    /// `maxWorlds` — concurrent copies allowed, or -1 for unlimited.
    pub max_worlds: i32,
    /// `<time duration>` — how long the instance stays up, in minutes. Java's
    /// default is -1, never ending; only a positive value is taken.
    pub duration_min: i32,
    /// `<time empty>` — how many minutes an emptied instance lingers before
    /// teardown (Java `TimeUnit.MINUTES`). -1 (the default) never destroys it
    /// for being empty.
    pub empty_destroy_min: i32,
    /// `<enter type>` and its `<location x y z heading>`s (`parseLocation`,
    /// heading 0 when absent).
    pub enter_type: EnterType,
    pub enter_locations: Vec<(i32, i32, i32, i32)>,
    pub exit: ExitType,
    pub doors: Vec<TemplateDoor>,
    pub groups: Vec<SpawnGroup>,
    pub conditions: Vec<EnterCondition>,
    /// `<reenter><reset …/>` (Java `_reenterData`).
    pub reenter: Vec<ReenterReset>,
    /// `<reenter apply>`.
    pub reenter_type: ReenterType,
    /// `<removeBuffs type="ALL">`, the only type this dist has: a player
    /// coming in loses their buffs.
    pub remove_buffs: bool,
    /// `<misc isPvP>`: inside, every place is a PvP zone and none a peace
    /// zone (`Creature.isInsideZone`).
    pub is_pvp: bool,
    /// `<parameters>`, read by the instance's script.
    pub params: FxHashMap<String, TemplateParam>,
}

impl InstanceTemplate {
    /// `InstanceTemplate.calculateReenterTime`: the penalty's end, or -1
    /// with no `<reset>`. A fixed delay wins at once; otherwise the
    /// earliest of the weekly or daily times strictly after `now_ms`.
    ///
    /// The weekly and daily times are UTC, as the siege schedule's are:
    /// Rust's std has no time zone, so they differ from Java's server-local
    /// `Calendar` by the deployment's UTC offset.
    pub fn calculate_reenter_time(&self, now_ms: i64) -> i64 {
        const DAY: i64 = 86_400_000;
        let mut time = -1;
        for reset in &self.reenter {
            match *reset {
                ReenterReset::After(ms) => return now_ms + ms,
                ReenterReset::At { day, hour, minute } => {
                    let today = now_ms.div_euclid(DAY);
                    let offset = hour as i64 * 3_600_000 + minute as i64 * 60_000;
                    let mut candidate = today * DAY + offset;
                    if candidate <= now_ms {
                        candidate += DAY;
                    }
                    if let Some(day) = day {
                        // 1970-01-01 was a Thursday (3 with Monday 0).
                        let at = (candidate.div_euclid(DAY) + 3).rem_euclid(7);
                        candidate += (day as i64 - at).rem_euclid(7) * DAY;
                        if candidate <= now_ms {
                            candidate += 7 * DAY;
                        }
                    }
                    if time == -1 || candidate < time {
                        time = candidate;
                    }
                }
            }
        }
        time
    }

    /// `InstanceTemplate.getEnterLocation`: the first location, or a random
    /// one (`roll(n)` picks the index).
    pub fn enter_location(&self, roll: impl FnOnce(i32) -> i32) -> Option<(i32, i32, i32, i32)> {
        match self.enter_type {
            EnterType::None => None,
            EnterType::Fixed => self.enter_locations.first().copied(),
            EnterType::Random if self.enter_locations.is_empty() => None,
            EnterType::Random => {
                let i = roll(self.enter_locations.len() as i32);
                self.enter_locations.get(i as usize).copied()
            }
        }
    }
}

/// Every instance template, by id (Java `InstanceManager._instanceTemplates`).
#[derive(Debug, Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct InstanceData {
    by_id: FxHashMap<i32, InstanceTemplate>,
    /// `data/InstanceNames.xml` (Java `InstanceManager._instanceNames`).
    names: FxHashMap<i32, String>,
    /// The same file as a list, in file order with repeats kept (Java
    /// `_instanceTemplateNames`, read by `//instancezones`).
    #[serde(default)]
    name_list: Vec<(i32, String)>,
}

impl InstanceData {
    pub fn load() -> Self {
        Self::load_from("")
    }

    pub fn load_from(root: &str) -> Self {
        let mut templates = Vec::new();
        for path in crate::xml::xml_files_under(format!("{root}{INSTANCE_DIR}")) {
            if let Ok(content) = std::fs::read_to_string(&path)
                && let Some(mut t) = parse(&content)
            {
                correct_tauti(&mut t);
                templates.push(t);
            }
        }
        // Java reads `InstanceNames.xml` first: a template without a `name`
        // takes its entry there, and a repeated id keeps the first template.
        let mut names = FxHashMap::default();
        let mut name_list = Vec::new();
        if let Ok(content) = std::fs::read_to_string(format!("{root}{INSTANCE_NAMES_FILE}")) {
            for event in xml::events(&content) {
                if let Event::Start(e) | Event::Empty(e) = event
                    && e.name().as_ref() == "instance"
                    && let (Some(id), Some(name)) = (attr_i32(&e, "id"), attr_str(&e, "name"))
                {
                    name_list.push((id, name.clone()));
                    names.insert(id, name);
                }
            }
        }
        let mut by_id = FxHashMap::default();
        for mut t in templates {
            if by_id.contains_key(&t.id) {
                warn!(
                    "InstanceData: Instance template with ID {} already exists",
                    t.id
                );
                continue;
            }
            if t.name.is_none() {
                t.name = names.get(&t.id).filter(|n| !n.is_empty()).cloned();
            }
            by_id.insert(t.id, t);
        }
        info!("InstanceData: Loaded {} instance templates.", by_id.len());
        Self {
            by_id,
            names,
            name_list,
        }
    }

    /// `InstanceManager.getInstanceTemplateNames()`: (id, name) in file order.
    pub fn template_names(&self) -> &[(i32, String)] {
        &self.name_list
    }

    /// `InstanceManager.getInstanceName(templateId)`.
    pub fn instance_name(&self, template_id: i32) -> Option<&str> {
        self.names.get(&template_id).map(String::as_str)
    }

    pub fn empty() -> Self {
        Self::default()
    }

    pub fn get(&self, id: i32) -> Option<&InstanceTemplate> {
        self.by_id.get(&id)
    }

    /// Every template (unordered) — the GM instance panel sorts/filters these.
    pub fn iter(&self) -> impl Iterator<Item = &InstanceTemplate> {
        self.by_id.values()
    }

    pub fn len(&self) -> usize {
        self.by_id.len()
    }

    pub fn is_empty(&self) -> bool {
        self.by_id.is_empty()
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn insert_for_test(&mut self, t: InstanceTemplate) {
        self.by_id.insert(t.id, t);
    }
}

/// What the templates of the Temple of Tauti (218, 219) lack (F226). The pages
/// and the items' own texts say the Mark of the Resistance is needed to enter
/// and, for the extreme temple, Aku's Mark, but no condition asks for them; and
/// each of the two names the other's page for a low level.
fn correct_tauti(template: &mut InstanceTemplate) {
    let (mark, page) = match template.id {
        218 => ("34909", "condNoLevelCommon.html"),
        219 => ("34910", "condNoLevelExtreme.html"),
        _ => return,
    };
    for c in &mut template.conditions {
        if c.kind == "Level" {
            c.params.insert("html".into(), page.into());
        }
    }
    let params = [("id", mark), ("count", "1"), ("take", "true")];
    template.conditions.push(EnterCondition {
        kind: "Item".into(),
        params: params
            .map(|(k, v)| (k.into(), v.into()))
            .into_iter()
            .collect(),
        ..Default::default()
    });
}

fn parse(content: &str) -> Option<InstanceTemplate> {
    let mut id = None;
    let mut name = None;
    let mut max_worlds = -1;
    let mut duration_min = -1;
    let mut empty_destroy_min = -1;
    let mut enter_type = EnterType::None;
    let mut enter_locations = Vec::new();
    let mut exit = ExitType::Origin;
    let mut doors = Vec::new();
    let mut groups = Vec::new();
    let mut group: Option<SpawnGroup> = None;
    let mut conditions: Vec<EnterCondition> = Vec::new();
    let mut reenter: Vec<ReenterReset> = Vec::new();
    let mut reenter_type = ReenterType::None;
    let mut remove_buffs = false;
    let mut is_pvp = false;
    let mut params = FxHashMap::default();
    let mut in_params = false;
    let mut in_enter = false;
    let mut in_exit = false;
    let mut in_condition = false;
    let mut in_npc = false;
    let mut territory = None;

    for event in xml::events(content) {
        let open_npc = matches!(&event, Event::Start(e) if e.name().as_ref() == "npc");
        match event {
            Event::Start(e) | Event::Empty(e) => {
                in_npc |= open_npc;
                handle_open(
                    &e,
                    &mut Parsed {
                        id: &mut id,
                        name: &mut name,
                        max_worlds: &mut max_worlds,
                        duration_min: &mut duration_min,
                        empty_destroy_min: &mut empty_destroy_min,
                        enter_type: &mut enter_type,
                        enter_locations: &mut enter_locations,
                        exit: &mut exit,
                        doors: &mut doors,
                        group: &mut group,
                        conditions: &mut conditions,
                        reenter: &mut reenter,
                        reenter_type: &mut reenter_type,
                        remove_buffs: &mut remove_buffs,
                        is_pvp: &mut is_pvp,
                        params: &mut params,
                        in_params: &mut in_params,
                        in_enter: &mut in_enter,
                        in_exit: &mut in_exit,
                        in_condition: &mut in_condition,
                        in_npc,
                        territory: &mut territory,
                    },
                );
            }
            Event::End(e) => match e.name().as_ref() {
                "condition" => in_condition = false,
                "npc" => in_npc = false,
                "territory" | "banned_territory" => {
                    if let (Some(g), Some((banned, territory))) = (
                        group.as_mut(),
                        territory.take().and_then(PendingTerritory::finish),
                    ) {
                        if banned {
                            g.banned_territories.push(territory);
                        } else {
                            g.territories.push(territory);
                        }
                    }
                }
                "parameters" => in_params = false,
                "enter" => in_enter = false,
                "exit" => in_exit = false,
                "group" => {
                    if let Some(g) = group.take() {
                        groups.push(g);
                    }
                }
                _ => {}
            },
            _ => {}
        }
    }
    Some(InstanceTemplate {
        id: id?,
        name,
        max_worlds,
        duration_min,
        empty_destroy_min,
        enter_type,
        enter_locations,
        exit,
        doors,
        groups,
        conditions,
        reenter,
        reenter_type,
        remove_buffs,
        is_pvp,
        params,
    })
}

/// The parse state `handle_open` writes into.
struct Parsed<'a> {
    id: &'a mut Option<i32>,
    name: &'a mut Option<String>,
    max_worlds: &'a mut i32,
    duration_min: &'a mut i32,
    empty_destroy_min: &'a mut i32,
    enter_type: &'a mut EnterType,
    enter_locations: &'a mut Vec<(i32, i32, i32, i32)>,
    exit: &'a mut ExitType,
    doors: &'a mut Vec<TemplateDoor>,
    group: &'a mut Option<SpawnGroup>,
    conditions: &'a mut Vec<EnterCondition>,
    reenter: &'a mut Vec<ReenterReset>,
    reenter_type: &'a mut ReenterType,
    remove_buffs: &'a mut bool,
    is_pvp: &'a mut bool,
    params: &'a mut FxHashMap<String, TemplateParam>,
    in_params: &'a mut bool,
    in_enter: &'a mut bool,
    in_exit: &'a mut bool,
    in_condition: &'a mut bool,
    in_npc: bool,
    territory: &'a mut Option<PendingTerritory>,
}

fn handle_open(e: &BytesStart, p: &mut Parsed) {
    match e.name().as_ref() {
        "instance" => {
            *p.id = attr_i32(e, "id");
            *p.name = attr_str(e, "name").filter(|s| !s.is_empty());
            *p.max_worlds = attr_i32(e, "maxWorlds").unwrap_or(-1);
        }
        "time" => {
            // `setDuration` ignores anything but a positive value, so a
            // `duration="0"` never ends rather than ending at once (round 15).
            *p.duration_min = attr_i32(e, "duration").filter(|&v| v > 0).unwrap_or(-1);
            // `setEmptyDestroyTime` ignores a negative value.
            if let Some(empty) = attr_i32(e, "empty").filter(|&v| v >= 0) {
                *p.empty_destroy_min = empty;
            }
        }
        "misc" => {
            *p.is_pvp = attr_str(e, "isPvP").as_deref() == Some("true");
        }
        "removeBuffs" => {
            *p.remove_buffs = attr_str(e, "type").as_deref() == Some("ALL");
        }
        "reenter" => {
            *p.reenter_type = match attr_str(e, "apply").as_deref() {
                Some("ON_ENTER") => ReenterType::OnEnter,
                Some("ON_FINISH") => ReenterType::OnFinish,
                _ => ReenterType::None,
            };
        }
        "reset" => {
            if let Some(time) = attr_i32(e, "time").filter(|&t| t > 0) {
                p.reenter.push(ReenterReset::After(time as i64 * 60_000));
            } else {
                let day = attr_str(e, "day").and_then(|d| {
                    [
                        "MONDAY",
                        "TUESDAY",
                        "WEDNESDAY",
                        "THURSDAY",
                        "FRIDAY",
                        "SATURDAY",
                        "SUNDAY",
                    ]
                    .iter()
                    .position(|&n| n == d)
                    .map(|i| i as u32)
                });
                p.reenter.push(ReenterReset::At {
                    day,
                    hour: attr_i32(e, "hour").unwrap_or(0).max(0) as u32,
                    minute: attr_i32(e, "minute").unwrap_or(0).max(0) as u32,
                });
            }
        }
        "enter" => {
            *p.in_enter = true;
            *p.enter_type = match attr_str(e, "type").as_deref() {
                Some("FIXED") => EnterType::Fixed,
                Some("RANDOM") => EnterType::Random,
                _ => EnterType::None,
            };
        }
        "exit" => {
            *p.in_exit = true;
            // A self-closing `<exit type="ORIGIN"/>` has no location child.
            if attr_str(e, "type").as_deref() == Some("ORIGIN") {
                *p.exit = ExitType::Origin;
            }
        }
        "parameters" => *p.in_params = true,
        "param" if *p.in_params && p.in_npc => {
            if let (Some(line), Some(name), Some(value)) = (
                p.group.as_mut().and_then(|g| g.npcs.last_mut()),
                attr_str(e, "name"),
                attr_str(e, "value"),
            ) {
                line.parameters.insert(name, value);
            }
        }
        "territory" | "banned_territory" => *p.territory = Some(PendingTerritory::open(e)),
        "node" => {
            if let Some(t) = p.territory.as_mut() {
                t.add_node(e);
            }
        }
        "param" | "skill" | "location" if *p.in_params => {
            let int = |key| attr_i32(e, key).unwrap_or(0);
            let value = match e.name().as_ref() {
                "skill" => TemplateParam::Skill(int("id"), int("level")),
                "location" => TemplateParam::Location(int("x"), int("y"), int("z"), int("heading")),
                _ => TemplateParam::Value(attr_str(e, "value").unwrap_or_default()),
            };
            if let Some(name) = attr_str(e, "name") {
                p.params.insert(name, value);
            }
        }
        "location" => {
            if let (Some(x), Some(y), Some(z)) =
                (attr_i32(e, "x"), attr_i32(e, "y"), attr_i32(e, "z"))
            {
                if *p.in_enter {
                    p.enter_locations
                        .push((x, y, z, attr_i32(e, "heading").unwrap_or(0)));
                } else if *p.in_exit && !matches!(*p.exit, ExitType::Fixed(..)) {
                    *p.exit = ExitType::Fixed(x, y, z);
                }
            }
        }
        "door" => {
            if let Some(id) = attr_i32(e, "id") {
                p.doors.push(TemplateDoor {
                    id,
                    open_by_default: None,
                });
            }
        }
        "openStatus" => {
            if let Some(door) = p.doors.last_mut() {
                door.open_by_default = attr_str(e, "default").map(|v| v == "open");
            }
        }
        "condition" => {
            *p.in_condition = true;
            p.conditions.push(EnterCondition {
                kind: attr_str(e, "type").unwrap_or_default(),
                only_leader: attr_str(e, "onlyLeader").as_deref() == Some("true"),
                show_message_and_html: attr_str(e, "showMessageAndHtml").as_deref() == Some("true"),
                params: FxHashMap::default(),
            });
        }
        "param" if *p.in_condition => {
            if let (Some(c), Some(name), Some(value)) = (
                p.conditions.last_mut(),
                attr_str(e, "name"),
                attr_str(e, "value"),
            ) {
                c.params.insert(name, value);
            }
        }
        "group" => {
            *p.group = Some(SpawnGroup {
                name: attr_str(e, "name").unwrap_or_default(),
                // Java defaults `spawnByDefault` to true.
                spawn_by_default: attr_str(e, "spawnByDefault").as_deref() != Some("false"),
                territories: Vec::new(),
                banned_territories: Vec::new(),
                npcs: Vec::new(),
            });
        }
        "npc" => {
            if let (Some(g), Some(npc_id)) = (p.group.as_mut(), attr_i32(e, "id")) {
                g.npcs.push(TemplateSpawn {
                    npc_id,
                    x: attr_i32(e, "x").unwrap_or(0),
                    y: attr_i32(e, "y").unwrap_or(0),
                    z: attr_i32(e, "z").unwrap_or(0),
                    heading: attr_i32(e, "heading").unwrap_or(0),
                    count: attr_i32(e, "count").unwrap_or(1),
                    respawn_secs: attr_str(e, "respawnTime")
                        .and_then(|v| parse_duration_secs(&v))
                        .unwrap_or(0),
                    respawn_random_secs: attr_str(e, "respawnRandom")
                        .and_then(|v| parse_duration_secs(&v))
                        .unwrap_or(0),
                    in_territory: attr_i32(e, "x").is_none(),
                    parameters: FxHashMap::default(),
                    minions: Vec::new(),
                    spawn_animation: attr_str(e, "spawnAnimation").as_deref() == Some("true"),
                });
            }
        }
        "minion" if p.in_npc => {
            if let (Some(line), Some(npc_id)) = (
                p.group.as_mut().and_then(|g| g.npcs.last_mut()),
                attr_i32(e, "id"),
            ) {
                line.minions.push(SpawnMinion {
                    npc_id,
                    count: attr_i32(e, "count").unwrap_or(1),
                });
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROOT: &str = crate::DIST_GAME;

    #[test]
    fn loads_the_real_instance_templates() {
        let data = InstanceData::load_from(ROOT);
        assert!(data.len() >= 5, "the Olympiad arenas + tomb load");

        // The Grassy Arena (147): two doors, one default group of two NPCs.
        let grassy = data.get(147).expect("grassy arena");
        assert_eq!(
            grassy.doors.iter().map(|d| d.id).collect::<Vec<_>>(),
            [17100001, 17100002]
        );
        assert_eq!(grassy.groups.len(), 1);
        assert!(grassy.groups[0].spawn_by_default, "default group");
        assert_eq!(grassy.groups[0].npcs.len(), 2);
        assert_eq!(grassy.groups[0].npcs[0].npc_id, 36402);
        assert_eq!(grassy.groups[0].npcs[0].x, -89400);

        // Frintezza's Last Imperial Tomb (136): a fixed enter location, an
        // ORIGIN exit, a duration, and its 22-door list.
        let tomb = data.get(136).expect("last imperial tomb");
        assert_eq!(tomb.max_worlds, 5);
        assert_eq!(tomb.enter_type, EnterType::Fixed);
        assert_eq!(tomb.enter_locations, [(-88015, -141153, -9168, 0)]);
        assert_eq!(tomb.exit, ExitType::Origin);
        assert_eq!(tomb.duration_min, 120);
        assert_eq!(tomb.doors.len(), 22);
        // A non-default group is present (spawnByDefault="false").
        assert!(tomb.groups.iter().any(|g| !g.spawn_by_default));

        // Labyrinth of Belis (178): a Level condition, one door forced open,
        // and the Handymen's 15-second respawn.
        let belis = data.get(178).expect("labyrinth of belis");
        assert_eq!(belis.duration_min, 60);
        assert_eq!(belis.empty_destroy_min, 0);
        assert_eq!(belis.conditions.len(), 1);
        assert_eq!(belis.conditions[0].kind, "Level");
        assert_eq!(belis.conditions[0].int_param("min"), Some(18));
        assert_eq!(
            belis.doors[0],
            TemplateDoor {
                id: 16240001,
                open_by_default: Some(true)
            }
        );
        assert_eq!(belis.doors[1].open_by_default, None);
        let handyman = belis.groups[0]
            .npcs
            .iter()
            .find(|n| n.npc_id == 22997)
            .expect("handyman");
        assert_eq!(handyman.respawn_secs, 15);
        assert_eq!(handyman.count, 1);

        // The Monastery of Silence (151): one line of the trap, four monsters.
        let monastery = data.get(151).expect("monastery of silence");
        let trap = monastery
            .groups
            .iter()
            .find(|g| g.name == "solina_trap")
            .expect("the trap");
        assert_eq!(trap.npcs.iter().map(|n| n.count).sum::<i32>(), 28);

        // Kimerian (161): territories, a random respawn, and a parameter of
        // one NPC that is not the template's.
        let kimerian = data.get(161).expect("kimerian");
        let group = |name: &str| kimerian.groups.iter().find(|g| g.name == name).unwrap();
        let fairies = group("2620_fairy_id_1m1");
        assert_eq!(fairies.territories.len(), 1);
        assert!(fairies.npcs.iter().all(|n| n.in_territory));
        let wisp = &group("2620_indun1_wisp1m1").npcs[0];
        assert_eq!((wisp.respawn_secs, wisp.respawn_random_secs), (90, 60));
        let trap = &group("2620_indun1_kimerian_trap2m1").npcs[0];
        assert!(!trap.in_territory);
        assert_eq!(trap.parameters["trap"], "2");
        assert!(kimerian.params.is_empty());
    }
}

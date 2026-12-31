//! Port of `data/xml/InstanceData` — the `data/instances/**/*.xml` templates
//! (Java `InstanceManager.load` + `InstanceTemplate`). A template describes a
//! private world: its doors, spawn groups, the enter/exit locations, and the
//! activity / empty-destroy timers.

use commons::number::ToNumber;
use rustc_hash::FxHashMap;

use crate::spawn_data::{PendingTerritory, SpawnMinion, Territory, parse_duration_secs};
use crate::xml;
use crate::xml::{attr_i32_trimmed as attr_i32, attr_parse, attr_str};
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
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Default,
    serde::Serialize,
    serde::Deserialize,
    strum::EnumString,
)]
#[strum(serialize_all = "SCREAMING_SNAKE_CASE")]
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
    #[must_use]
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
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Default,
    serde::Serialize,
    serde::Deserialize,
    strum::EnumString,
)]
#[strum(serialize_all = "SCREAMING_SNAKE_CASE")]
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
    /// "`UnknownInstance`"); cosmetic, shown only in the GM instance panel.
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
    /// `<misc isPvP>`: inside, every place is a `PvP` zone and none a peace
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
    #[must_use]
    pub fn calculate_reenter_time(&self, now_ms: i64) -> i64 {
        const DAY: i64 = 86_400_000;
        let mut time = -1;
        for reset in &self.reenter {
            match *reset {
                ReenterReset::After(ms) => return now_ms + ms,
                ReenterReset::At { day, hour, minute } => {
                    let today = now_ms.div_euclid(DAY);
                    let offset = i64::from(hour) * 3_600_000 + i64::from(minute) * 60_000;
                    let mut candidate = today * DAY + offset;
                    if candidate <= now_ms {
                        candidate += DAY;
                    }
                    if let Some(day) = day {
                        // 1970-01-01 was a Thursday (3 with Monday 0).
                        let at = (candidate.div_euclid(DAY) + 3).rem_euclid(7);
                        candidate += (i64::from(day) - at).rem_euclid(7) * DAY;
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
                let i = roll(self.enter_locations.len().to_i32());
                self.enter_locations.get(i.to_usize()).copied()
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
    #[must_use]
    pub fn load() -> Self {
        Self::load_from("")
    }

    pub fn load_from(root: &str) -> Self {
        let mut templates = Vec::new();
        for path in xml::xml_files_under(format!("{root}{INSTANCE_DIR}")) {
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
    #[must_use]
    pub fn template_names(&self) -> &[(i32, String)] {
        &self.name_list
    }

    /// `InstanceManager.getInstanceName(templateId)`.
    pub fn instance_name(&self, template_id: i32) -> Option<&str> {
        self.names.get(&template_id).map(String::as_str)
    }

    #[must_use]
    pub fn empty() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn get(&self, id: i32) -> Option<&InstanceTemplate> {
        self.by_id.get(&id)
    }

    /// Every template (unordered) — the GM instance panel sorts/filters these.
    pub fn iter(&self) -> impl Iterator<Item = &InstanceTemplate> {
        self.by_id.values()
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.by_id.len()
    }

    #[must_use]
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
            *p.reenter_type = attr_parse(e, "apply").unwrap_or_default();
        }
        "reset" => {
            if let Some(time) = attr_i32(e, "time").filter(|&t| t > 0) {
                p.reenter
                    .push(ReenterReset::After(i64::from(time) * 60_000));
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
                    .map(ToNumber::to_u32)
                });
                p.reenter.push(ReenterReset::At {
                    day,
                    hour: attr_i32(e, "hour").unwrap_or(0).to_u32(),
                    minute: attr_i32(e, "minute").unwrap_or(0).to_u32(),
                });
            }
        }
        "enter" => {
            *p.in_enter = true;
            *p.enter_type = attr_parse(e, "type").unwrap_or_default();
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

    #[test]
    fn a_template_takes_every_element_it_names() {
        let t = parse(
            r#"<instance id="7" name="Tomb" maxWorlds="5">
            <time duration="120" empty="0" />
            <misc isPvP="true" />
            <removeBuffs type="ALL" />
            <reenter apply="ON_FINISH">
                <reset time="30" /><reset day="TUESDAY" hour="6" minute="30" /><reset hour="8" />
            </reenter>
            <locations>
                <enter type="RANDOM">
                    <location x="1" y="2" z="3" heading="4" /><location x="5" y="6" z="7" />
                </enter>
                <exit type="FIXED"><location x="8" y="9" z="10" /><location x="0" y="0" z="0" /></exit>
            </locations>
            <conditions>
                <condition type="Level" onlyLeader="true">
                    <param name="min" value=" 18 " />
                </condition>
                <condition type="Party" />
            </conditions>
            <parameters>
                <param name="mode" value="hard" />
                <skill name="curse" id="70" level="2" />
                <location name="throne" x="1" y="1" z="1" heading="9" />
            </parameters>
            <doorlist>
                <door id="100"><openStatus default="open" /></door>
                <door id="101" />
            </doorlist>
            </instance>"#,
        )
        .unwrap();
        assert_eq!((t.id, t.name.as_deref()), (7, Some("Tomb")));
        assert_eq!(t.max_worlds, 5);
        assert_eq!((t.duration_min, t.empty_destroy_min), (120, 0));
        assert!(t.is_pvp && t.remove_buffs);
        assert_eq!(t.reenter_type, ReenterType::OnFinish);
        let at = |day, hour, minute| ReenterReset::At { day, hour, minute };
        assert_eq!(
            t.reenter,
            [
                ReenterReset::After(1_800_000),
                at(Some(1), 6, 30),
                at(None, 8, 0)
            ]
        );
        assert_eq!(t.enter_type, EnterType::Random);
        assert_eq!(t.enter_locations, [(1, 2, 3, 4), (5, 6, 7, 0)]);
        assert_eq!(t.exit, ExitType::Fixed(8, 9, 10), "the first of two");
        assert_eq!(t.conditions.len(), 2);
        assert_eq!(t.conditions[0].kind, "Level");
        assert!(t.conditions[0].only_leader && !t.conditions[1].only_leader);
        assert_eq!(t.conditions[0].int_param("min"), Some(18));
        assert_eq!(t.params.len(), 3);
        assert_eq!(t.params["mode"], TemplateParam::Value("hard".into()));
        assert_eq!(t.params["curse"], TemplateParam::Skill(70, 2));
        assert_eq!(t.params["throne"], TemplateParam::Location(1, 1, 1, 9));
        let door = |id, open_by_default| TemplateDoor {
            id,
            open_by_default,
        };
        assert_eq!(t.doors, [door(100, Some(true)), door(101, None)]);
    }

    #[test]
    fn a_bare_template_never_ends_and_sends_everyone_back() {
        let t = parse(r#"<instance id="7" name=""><time duration="0" empty="-5" /></instance>"#)
            .unwrap();
        assert_eq!(t.name, None);
        assert_eq!(t.max_worlds, -1);
        assert_eq!((t.duration_min, t.empty_destroy_min), (-1, -1));
        assert_eq!(t.enter_type, EnterType::None);
        assert_eq!(t.exit, ExitType::Origin);
        assert_eq!(t.reenter_type, ReenterType::None);
        assert!(!t.is_pvp && !t.remove_buffs);
        assert!(parse(r#"<instance name="Nameless" />"#).is_none(), "no id");
    }

    /// An `<npc>` line's parameters and minions are its own, and one with no
    /// coordinates stands in the group's territories.
    #[test]
    fn a_group_keeps_its_territories_and_its_lines_their_own_children() {
        let t = parse(
            r#"<instance id="7"><spawnlist>
            <group>
                <territories>
                    <territory shape="Cuboid" minZ="0" maxZ="9"><node x="0" y="0" /><node x="5" y="5" /></territory>
                    <banned_territory shape="Cuboid"><node x="1" y="1" /><node x="2" y="2" /></banned_territory>
                    <territory shape="NPoly"><node x="0" y="0" /></territory>
                </territories>
                <npc id="1" count="4" respawnTime="90sec" respawnRandom="1min" />
                <npc id="2" x="5" y="6" z="7">
                    <parameters><param name="trap" value="2" /></parameters>
                    <minions><minion id="3" count="2" /><minion id="4" /></minions>
                </npc>
                <npc id="5" x="1" y="1" z="1" spawnAnimation="true" />
            </group>
            <group name="later" spawnByDefault="false"><npc id="6" x="1" y="1" z="1" /></group>
            </spawnlist></instance>"#,
        )
        .unwrap();
        assert!(t.groups[0].spawn_by_default);
        assert!(!t.groups[1].spawn_by_default);
        assert_eq!(
            (t.groups[1].name.as_str(), t.groups[1].npcs.len()),
            ("later", 1)
        );

        let group = &t.groups[0];
        assert_eq!(group.territories.len(), 1, "one node is no shape");
        assert_eq!(group.territories[0].max_z, 9);
        assert_eq!(group.banned_territories.len(), 1);
        let [roaming, trapped, summoned] = group.npcs.as_slice() else {
            panic!("three lines, got {}", group.npcs.len());
        };
        assert!(roaming.in_territory && !trapped.in_territory);
        assert_eq!((roaming.count, trapped.count), (4, 1));
        assert_eq!(
            (roaming.respawn_secs, roaming.respawn_random_secs),
            (90, 60)
        );
        assert_eq!(trapped.respawn_secs, 0, "stays dead");
        assert_eq!(trapped.parameters["trap"], "2");
        let minions: Vec<_> = trapped
            .minions
            .iter()
            .map(|m| (m.npc_id, m.count))
            .collect();
        assert_eq!(minions, [(3, 2), (4, 1)]);
        assert!(summoned.parameters.is_empty() && summoned.minions.is_empty());
        assert!(summoned.spawn_animation && !trapped.spawn_animation);
        assert!(t.params.is_empty(), "the line's, not the template's");
    }
}

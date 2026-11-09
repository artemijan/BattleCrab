//! Port of `data/xml/InstanceData` — the `data/instances/**/*.xml` templates
//! (Java `InstanceManager.load` + `InstanceTemplate`). A template describes a
//! private world: its doors, spawn groups, the enter/exit locations, and the
//! activity / empty-destroy timers.

use std::collections::HashMap;

use crate::data::xml;
use crate::data::xml::{attr_f64, attr_i32_trimmed as attr_i32, attr_str};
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
    /// `respawnTime`, in seconds (0 = no respawn).
    pub respawn_secs: i32,
    /// `count`: how many NPCs the line spawns, each its own spawn.
    pub count: i32,
    /// Whether the line has its own `x`/`y`/`z`; without them it spawns at
    /// a random point of the group's territories.
    pub located: bool,
}

/// A named spawn group (`<group>`); `spawn_by_default` groups populate on
/// creation, others are triggered by the instance's script.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct SpawnGroup {
    pub name: String,
    pub spawn_by_default: bool,
    pub npcs: Vec<TemplateSpawn>,
    /// The group's `<territories>`, where its unlocated lines spawn.
    pub territories: Vec<crate::data::spawn_data::Territory>,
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
    pub params: HashMap<String, String>,
}

impl EnterCondition {
    pub fn int_param(&self, name: &str) -> Option<i32> {
        self.params.get(name).and_then(|v| v.trim().parse().ok())
    }
}

/// A door in the template's `<doorlist>`, with its `<openStatus default>`
/// override (Java merges the instance node over the door template).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct TemplateDoor {
    pub id: i32,
    pub open_by_default: Option<bool>,
}

/// `InstanceReenterType`: when the re-entry penalty is stamped.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum ReenterType {
    #[default]
    None,
    OnEnter,
    OnFinish,
}

/// One `<reenter>/<reset>` (Java `InstanceReenterTimeHolder`): a fixed delay,
/// or a time of day on an optional weekday (Monday = 1 … Sunday = 7).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ReenterReset {
    After {
        millis: i64,
    },
    At {
        day: Option<i32>,
        hour: i32,
        minute: i32,
    },
}

/// The `<reenter>` block.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct Reenter {
    pub apply: ReenterType,
    pub resets: Vec<ReenterReset>,
}

impl Reenter {
    /// `InstanceTemplate.calculateReenterTime`, in UTC: the first fixed
    /// delay, else the earliest reset still ahead. -1 without any reset.
    pub fn calculate(&self, now: i64) -> i64 {
        use crate::game_loop::time::MILLIS_PER_DAY;
        let mut time = -1;
        for reset in &self.resets {
            let (day, hour, minute) = match *reset {
                ReenterReset::After { millis } => return now + millis,
                ReenterReset::At { day, hour, minute } => (day, hour, minute),
            };
            let today = now.div_euclid(MILLIS_PER_DAY);
            let at = i64::from(hour) * 3_600_000 + i64::from(minute) * 60_000;
            let mut t = today * MILLIS_PER_DAY + at;
            if t <= now {
                t += MILLIS_PER_DAY;
            }
            if let Some(day) = day {
                // `Calendar.set(DAY_OF_WEEK)` stays in the Sunday-first week
                // of the date so far, then a week is added if that is past.
                let date = t.div_euclid(MILLIS_PER_DAY);
                let since_sunday = (date + 4).rem_euclid(7);
                let target = i64::from(day % 7); // Sunday 7 → 0
                t += (target - since_sunday) * MILLIS_PER_DAY;
                if t <= now {
                    t += 7 * MILLIS_PER_DAY;
                }
            }
            if time == -1 || t < time {
                time = t;
            }
        }
        time
    }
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
    /// default is -1, never ending, and `setDuration` keeps it for anything
    /// not positive.
    pub duration_min: i32,
    /// `<time empty>` — how many minutes an emptied instance lingers before
    /// teardown (Java `TimeUnit.MINUTES`). -1 (the default) never destroys it
    /// for being empty.
    pub empty_destroy_min: i32,
    /// `<time eject>` — minutes a corpse may lie inside before it is expelled;
    /// `None` (absent or negative) is `EjectDeadPlayerTime`.
    pub eject_min: Option<i32>,
    /// `<removeBuffs>`, applied as a player enters.
    pub remove_buff: RemoveBuffType,
    /// `<enter type>` and its `<location>`s.
    pub enter_type: EnterType,
    pub enter_locations: Vec<(i32, i32, i32)>,
    pub exit: ExitType,
    pub doors: Vec<TemplateDoor>,
    pub groups: Vec<SpawnGroup>,
    pub conditions: Vec<EnterCondition>,
    pub reenter: Reenter,
    /// `<rates exp sp partyExp partySp>`: each absent one is the matching
    /// `RateInstance*` config, read when used.
    pub rates: InstanceRates,
    /// `<misc allowPlayerSummon>` (default false): may a player be summoned
    /// into a world of this template (`CallPc`, `TeleportToPlayer`)? No
    /// template on the dist sets it, so every instance refuses.
    pub allow_player_summon: bool,
    /// `<misc isPvP>` (default false): the world is a PvP zone throughout
    /// (`Creature.isInsideZone` answers PVP yes and PEACE no inside it).
    /// The coliseum, the CTF event and the Pagan Temple hunting zone.
    pub is_pvp: bool,
}

/// The template's own exp/sp rates (Java `InstanceTemplate._expRate` and
/// kin), `None` standing for the `RateInstance*` default.
#[derive(Debug, Clone, Copy, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct InstanceRates {
    pub exp: Option<f64>,
    pub sp: Option<f64>,
    pub party_exp: Option<f64>,
    pub party_sp: Option<f64>,
}

/// `InstanceRemoveBuffType` with its `<skill id>` exceptions.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum RemoveBuffType {
    #[default]
    None,
    All,
    Whitelist(Vec<i32>),
    Blacklist(Vec<i32>),
}

impl InstanceTemplate {
    /// `getEjectTime`: the template's, else `EjectDeadPlayerTime`.
    pub fn eject_time(&self, default_min: i32) -> i32 {
        self.eject_min.unwrap_or(default_min)
    }

    /// `InstanceTemplate.getEnterLocation`: the first location, or a random
    /// one (`roll(n)` picks the index).
    pub fn enter_location(&self, roll: impl FnOnce(i32) -> i32) -> Option<(i32, i32, i32)> {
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
    by_id: HashMap<i32, InstanceTemplate>,
    /// `data/InstanceNames.xml` (Java `InstanceManager._instanceNames`).
    names: HashMap<i32, String>,
    /// `_instanceTemplateNames`: every `InstanceNames.xml` entry in file
    /// order, repeats included, listed by `//instancezones`.
    template_names: Vec<(i32, String)>,
}

impl InstanceData {
    pub fn load() -> Self {
        Self::load_from("")
    }

    pub fn load_from(root: &str) -> Self {
        let mut templates = Vec::new();
        for path in crate::data::xml::xml_files_under(format!("{root}{INSTANCE_DIR}")) {
            if let Ok(content) = std::fs::read_to_string(&path)
                && let Some(t) = parse(&content)
            {
                templates.push(t);
            }
        }
        // Java reads `InstanceNames.xml` first: a template without a `name`
        // takes its entry there, and a repeated id keeps the first template.
        let mut names = HashMap::new();
        let mut template_names = Vec::new();
        if let Ok(content) = std::fs::read_to_string(format!("{root}{INSTANCE_NAMES_FILE}")) {
            for event in xml::events(&content) {
                if let Event::Start(e) | Event::Empty(e) = event
                    && e.name().as_ref() == "instance"
                    && let (Some(id), Some(name)) = (attr_i32(&e, "id"), attr_str(&e, "name"))
                {
                    template_names.push((id, name.clone()));
                    names.insert(id, name);
                }
            }
        }
        let mut by_id = HashMap::new();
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
            template_names,
        }
    }

    /// `InstanceManager.getInstanceName(templateId)`.
    pub fn instance_name(&self, template_id: i32) -> Option<&str> {
        self.names.get(&template_id).map(String::as_str)
    }

    /// `InstanceManager.getInstanceTemplateNames()`.
    pub fn template_names(&self) -> &[(i32, String)] {
        &self.template_names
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

    #[cfg(test)]
    pub fn insert_for_test(&mut self, t: InstanceTemplate) {
        self.by_id.insert(t.id, t);
    }
}

fn parse(content: &str) -> Option<InstanceTemplate> {
    let mut id = None;
    let mut name = None;
    let mut max_worlds = -1;
    let mut duration_min = -1;
    let mut empty_destroy_min = -1;
    let mut eject_min = None;
    let mut remove_buff = RemoveBuffType::None;
    let mut in_remove_buffs = false;
    let mut enter_type = EnterType::None;
    let mut enter_locations = Vec::new();
    let mut exit = ExitType::Origin;
    let mut doors = Vec::new();
    let mut groups = Vec::new();
    let mut group: Option<SpawnGroup> = None;
    let mut conditions: Vec<EnterCondition> = Vec::new();
    let mut reenter = Reenter::default();
    let mut rates = InstanceRates::default();
    let mut misc = (false, false);
    let mut in_enter = false;
    let mut in_exit = false;
    let mut in_condition = false;
    let mut territory = None;

    for event in xml::events(content) {
        match event {
            Event::Start(e) | Event::Empty(e) => {
                handle_open(
                    &e,
                    &mut Parsed {
                        id: &mut id,
                        name: &mut name,
                        max_worlds: &mut max_worlds,
                        duration_min: &mut duration_min,
                        empty_destroy_min: &mut empty_destroy_min,
                        eject_min: &mut eject_min,
                        remove_buff: &mut remove_buff,
                        in_remove_buffs: &mut in_remove_buffs,
                        enter_type: &mut enter_type,
                        enter_locations: &mut enter_locations,
                        exit: &mut exit,
                        doors: &mut doors,
                        group: &mut group,
                        conditions: &mut conditions,
                        reenter: &mut reenter,
                        rates: &mut rates,
                        misc: &mut misc,
                        in_enter: &mut in_enter,
                        in_exit: &mut in_exit,
                        in_condition: &mut in_condition,
                        territory: &mut territory,
                    },
                );
            }
            Event::End(e) => match e.name().as_ref() {
                "condition" => in_condition = false,
                "removeBuffs" => in_remove_buffs = false,
                "enter" => in_enter = false,
                "exit" => in_exit = false,
                "territory" => finish_territory(&mut territory, &mut group),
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
        eject_min,
        remove_buff,
        enter_type,
        enter_locations,
        exit,
        doors,
        groups,
        conditions,
        reenter,
        rates,
        allow_player_summon: misc.0,
        is_pvp: misc.1,
    })
}

/// The parse state `handle_open` writes into.
struct Parsed<'a> {
    id: &'a mut Option<i32>,
    name: &'a mut Option<String>,
    max_worlds: &'a mut i32,
    duration_min: &'a mut i32,
    empty_destroy_min: &'a mut i32,
    eject_min: &'a mut Option<i32>,
    remove_buff: &'a mut RemoveBuffType,
    in_remove_buffs: &'a mut bool,
    enter_type: &'a mut EnterType,
    enter_locations: &'a mut Vec<(i32, i32, i32)>,
    exit: &'a mut ExitType,
    doors: &'a mut Vec<TemplateDoor>,
    group: &'a mut Option<SpawnGroup>,
    conditions: &'a mut Vec<EnterCondition>,
    reenter: &'a mut Reenter,
    rates: &'a mut InstanceRates,
    /// `(allowPlayerSummon, isPvP)`.
    misc: &'a mut (bool, bool),
    in_enter: &'a mut bool,
    in_exit: &'a mut bool,
    in_condition: &'a mut bool,
    territory: &'a mut Option<PendingTerritory>,
}

fn handle_open(e: &BytesStart, p: &mut Parsed) {
    match e.name().as_ref() {
        "instance" => {
            *p.id = attr_i32(e, "id");
            *p.name = attr_str(e, "name").filter(|s| !s.is_empty());
            *p.max_worlds = attr_i32(e, "maxWorlds").unwrap_or(-1);
        }
        "misc" => {
            let flag = |key| attr_str(e, key).is_some_and(|v| v.eq_ignore_ascii_case("true"));
            *p.misc = (flag("allowPlayerSummon"), flag("isPvP"));
        }
        "rates" => {
            *p.rates = InstanceRates {
                exp: attr_f64(e, "exp"),
                sp: attr_f64(e, "sp"),
                party_exp: attr_f64(e, "partyExp"),
                party_sp: attr_f64(e, "partySp"),
            };
        }
        "time" => {
            // `setDuration` keeps only a positive value, `setEmptyDestroyTime`
            // and `setEjectTime` anything not negative.
            if let Some(duration) = attr_i32(e, "duration").filter(|&v| v > 0) {
                *p.duration_min = duration;
            }
            if let Some(empty) = attr_i32(e, "empty").filter(|&v| v >= 0) {
                *p.empty_destroy_min = empty;
            }
            if let Some(eject) = attr_i32(e, "eject").filter(|&v| v >= 0) {
                *p.eject_min = Some(eject);
            }
        }
        "removeBuffs" => {
            *p.in_remove_buffs = true;
            *p.remove_buff = match attr_str(e, "type").as_deref() {
                Some("ALL") => RemoveBuffType::All,
                Some("WHITELIST") => RemoveBuffType::Whitelist(Vec::new()),
                Some("BLACKLIST") => RemoveBuffType::Blacklist(Vec::new()),
                _ => RemoveBuffType::None,
            };
        }
        "skill" if *p.in_remove_buffs => {
            if let (Some(id), RemoveBuffType::Whitelist(ids) | RemoveBuffType::Blacklist(ids)) =
                (attr_i32(e, "id"), &mut *p.remove_buff)
            {
                ids.push(id);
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
        "location" => {
            if let (Some(x), Some(y), Some(z)) =
                (attr_i32(e, "x"), attr_i32(e, "y"), attr_i32(e, "z"))
            {
                if *p.in_enter {
                    p.enter_locations.push((x, y, z));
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
                params: HashMap::new(),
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
        "reenter" => {
            p.reenter.apply = match attr_str(e, "apply").as_deref() {
                Some("ON_ENTER") => ReenterType::OnEnter,
                Some("ON_FINISH") => ReenterType::OnFinish,
                _ => ReenterType::None,
            };
        }
        "reset" => {
            let time = attr_i32(e, "time").unwrap_or(-1);
            p.reenter.resets.push(if time > 0 {
                ReenterReset::After {
                    millis: i64::from(time) * 60_000,
                }
            } else {
                ReenterReset::At {
                    day: attr_str(e, "day").and_then(|d| {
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
                        .position(|n| *n == d)
                        .map(|i| i as i32 + 1)
                    }),
                    hour: attr_i32(e, "hour").unwrap_or(-1),
                    minute: attr_i32(e, "minute").unwrap_or(-1),
                }
            });
        }
        "group" => {
            *p.group = Some(SpawnGroup {
                name: attr_str(e, "name").unwrap_or_default(),
                // Java defaults `spawnByDefault` to true.
                spawn_by_default: attr_str(e, "spawnByDefault").as_deref() != Some("false"),
                npcs: Vec::new(),
                territories: Vec::new(),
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
                    respawn_secs: attr_str(e, "respawnTime")
                        .and_then(|v| crate::data::spawn_data::parse_duration_secs(&v))
                        .unwrap_or(0),
                    count: attr_i32(e, "count").unwrap_or(1),
                    located: attr_i32(e, "x").is_some(),
                });
            }
        }
        "territory" => {
            *p.territory = Some(PendingTerritory {
                shape: attr_str(e, "shape").unwrap_or_else(|| "NPoly".to_string()),
                min_z: attr_i32(e, "minZ").unwrap_or(0),
                max_z: attr_i32(e, "maxZ").unwrap_or(0),
                rad: attr_i32(e, "rad"),
                xs: Vec::new(),
                ys: Vec::new(),
            });
        }
        "node" => {
            if let (Some(t), Some(x), Some(y)) =
                (p.territory.as_mut(), attr_i32(e, "x"), attr_i32(e, "y"))
            {
                t.xs.push(x);
                t.ys.push(y);
            }
        }
        _ => {}
    }
}

/// A `<territory>` whose `<node>`s are still being read.
struct PendingTerritory {
    shape: String,
    min_z: i32,
    max_z: i32,
    rad: Option<i32>,
    xs: Vec<i32>,
    ys: Vec<i32>,
}

/// `</territory>`: the shape into the open group, dropped when degenerate.
fn finish_territory(pending: &mut Option<PendingTerritory>, group: &mut Option<SpawnGroup>) {
    let Some(t) = pending.take() else {
        return;
    };
    let Some(form) = crate::data::spawn_data::build_zone_form(&t.shape, t.xs, t.ys, t.rad) else {
        return;
    };
    if let Some(g) = group.as_mut() {
        g.territories.push(crate::data::spawn_data::Territory {
            name: None,
            form,
            min_z: t.min_z,
            max_z: t.max_z,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROOT: &str = crate::data::DIST_GAME;

    #[test]
    fn the_training_zone_resets_every_morning() {
        let data = InstanceData::load_from(ROOT);
        let tz = data.get(228).expect("training zone");
        assert_eq!(tz.reenter.apply, ReenterType::OnFinish);
        assert_eq!(tz.reenter.resets.len(), 7);
        let kinds: Vec<&str> = tz.conditions.iter().map(|c| c.kind.as_str()).collect();
        assert_eq!(kinds, ["NoParty", "Level", "Reenter"]);
        assert_eq!(data.instance_name(228), Some("Training Zone"));
        assert_eq!(data.instance_name(1032), Some("Ironheart Fortress"));
        assert_eq!(data.instance_name(9999), None);

        // Monday 2026-11-02 06:00 UTC: today's 06:30, then Tuesday's.
        let monday_6 = 1_793_599_200_000;
        assert_eq!(tz.reenter.calculate(monday_6), monday_6 + 1_800_000);
        assert_eq!(
            tz.reenter.calculate(monday_6 + 3_600_000),
            monday_6 + 88_200_000
        );
    }

    /// Dwelling of Spirits has no `name` and takes `InstanceNames.xml`'s; it
    /// strips every buff on entry. Valakas' Temple ejects a corpse after 5
    /// minutes; the Training Zone keeps `EjectDeadPlayerTime`.
    #[test]
    fn names_eject_times_and_buff_removal_load() {
        let data = InstanceData::load_from(ROOT);
        let dwelling = data.get(214).expect("dwelling of spirits");
        assert_eq!(dwelling.name.as_deref(), Some("Dwelling of Spirits"));
        assert_eq!(dwelling.remove_buff, RemoveBuffType::All);
        assert_eq!(data.get(230).expect("valakas temple").eject_time(1), 5);
        let tz = data.get(228).expect("training zone");
        assert_eq!(tz.eject_time(1), 1);
        assert_eq!(tz.remove_buff, RemoveBuffType::None);
    }

    #[test]
    fn a_weekly_reset_lands_on_its_day() {
        let monday_only = Reenter {
            apply: ReenterType::OnFinish,
            resets: vec![ReenterReset::At {
                day: Some(1),
                hour: 6,
                minute: 30,
            }],
        };
        let monday_6 = 1_793_599_200_000;
        let day = 86_400_000;
        // Saturday noon → the coming Monday; Monday 07:00 → a week on.
        assert_eq!(
            monday_only.calculate(monday_6 - 2 * day + 6 * 3_600_000),
            monday_6 + 1_800_000
        );
        assert_eq!(
            monday_only.calculate(monday_6 + 3_600_000),
            monday_6 + 7 * day + 1_800_000
        );
        let none = Reenter::default();
        assert_eq!(none.calculate(monday_6), -1);
        let after = Reenter {
            apply: ReenterType::OnEnter,
            resets: vec![ReenterReset::After { millis: 60_000 }],
        };
        assert_eq!(after.calculate(monday_6), monday_6 + 60_000);
    }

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

        // Frintezza's Last Imperial Tomb (205): a fixed enter location, an
        // ORIGIN exit, a duration, and its 22-door list.
        let tomb = data.get(205).expect("last imperial tomb");
        assert_eq!(tomb.max_worlds, 80);
        assert_eq!(tomb.enter_type, EnterType::Fixed);
        assert_eq!(tomb.enter_locations, [(-88015, -141153, -9168)]);
        assert_eq!(tomb.exit, ExitType::Origin);
        assert_eq!(tomb.duration_min, 30);
        assert_eq!(tomb.doors.len(), 22);
        // A non-default group is present (spawnByDefault="false").
        assert!(tomb.groups.iter().any(|g| !g.spawn_by_default));

        // A bare `<door id/>` carries no forced state.
        assert_eq!(tomb.doors[0].id, 17130045);
        assert_eq!(tomb.doors[0].open_by_default, None);

        // Benedict's Monastery (222): four conditions with a Level band, and
        // both doors forced closed (no Essence instance forces one open).
        let benedict = data.get(222).expect("benedict's monastery");
        assert_eq!(benedict.duration_min, 60);
        assert_eq!(benedict.empty_destroy_min, 60);
        let kinds: Vec<&str> = benedict
            .conditions
            .iter()
            .map(|c| c.kind.as_str())
            .collect();
        assert_eq!(kinds, ["GroupMin", "GroupMax", "Level", "Reenter"]);
        assert_eq!(benedict.conditions[2].int_param("min"), Some(76));
        assert_eq!(
            benedict.doors[0],
            TemplateDoor {
                id: 23150003,
                open_by_default: Some(false)
            }
        );

        // Training Zone (228): the trainers' 30-second respawn.
        let zone = data.get(228).expect("training zone");
        let grown = zone
            .groups
            .iter()
            .flat_map(|g| &g.npcs)
            .find(|n| n.npc_id == 34307)
            .expect("Grown");
        assert_eq!(grown.respawn_secs, 30);
    }
}

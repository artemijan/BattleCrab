//! `LongTimeEvent`, the seasonal events between two dates, with the two
//! managers it drives: `EventDropManager` and `EventShrineManager`.
//!
//! Every `events/<Name>/config.xml` loads at boot. An event inside its
//! `active` period starts at once, one still to come is scheduled, and one
//! already over only destroys its `destroyItemsOnEnd` items. While one is on,
//! its NPCs stand, its drops fall, its `onEnter` line greets whoever logs in
//! and, if it has them, the shrines of the towns are lit.
//!
//! The dates are midnight UTC: the port keeps no time zone. `respawnTime` is
//! not read: no config sets one.
//!
//! F262: the drops depended on the hour the event began, so a drop period that
//! opened later never did, and one that closed early never ended; and the end
//! of one event put out the shrines of another.

use quick_xml::events::Event;
use tracing::{info, warn};

use crate::data::xml;
use crate::db::DbCommand;
use crate::game_loop::character::inventory;
use crate::game_loop::helpers::{announce_to_all_online, send_to_client};
use crate::game_loop::time::{MILLIS_PER_DAY, schedule_in_ms};
use crate::scheduler::ScheduledTask;
use crate::world::World;

/// The scripts of the `events` folder that are a `LongTimeEvent`, by class.
pub(crate) const EVENT_SCRIPTS: &[&str] = &[
    "BirthOfDraco",
    "DandysDragonWeapons",
    "EveTheFortuneTeller",
    "FreyaCelebration",
    "GiftOfVitality",
    "Halloween",
    "HappyHours",
    "HeavyMedal",
    "HungryHorse",
    "HuntForSanta",
    "LetterCollector",
    "LoveYourGatekeeper",
    "LoversJubilee",
    "MasterOfEnchanting",
    "RedLibra",
    "RudolphsBlessing",
    "SavingSanta",
    "ThePowerOfLove",
];

/// One `<droplist><add>` (Java `EventDropHolder`).
#[derive(Debug, Clone, PartialEq)]
pub struct EventDrop {
    pub item_id: i32,
    pub min: i64,
    pub max: i64,
    /// Percent, `0..=100`.
    pub chance: f64,
    pub min_level: i32,
    pub max_level: i32,
    /// Empty: every monster.
    pub monster_ids: Vec<i32>,
}

/// One `<spawnlist><add>`.
#[derive(Debug, Clone, PartialEq)]
pub struct EventSpawn {
    pub npc_id: i32,
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub heading: i32,
}

/// One script's `LongTimeEvent` state.
#[derive(Debug, Clone, Default)]
pub struct LongTimeEvent {
    /// The script (directory) name, Java `getName()`.
    pub script: &'static str,
    /// The config's `name` attribute.
    pub name: String,
    /// Epoch millis; `None` when the config had no readable period.
    pub start: Option<i64>,
    pub end: Option<i64>,
    pub drop_start: Option<i64>,
    pub drop_end: Option<i64>,
    pub active: bool,
    pub enable_shrines: bool,
    pub on_enter_msg: String,
    pub end_msg: String,
    pub spawns: Vec<EventSpawn>,
    pub drops: Vec<EventDrop>,
    pub destroy_items_on_end: Vec<i32>,
}

#[derive(Debug, Default)]
pub struct LongTimeEvents {
    pub events: Vec<LongTimeEvent>,
}

impl LongTimeEvents {
    pub(crate) fn get(&self, script: &str) -> Option<&LongTimeEvent> {
        self.events.iter().find(|e| e.script == script)
    }

    /// `isEventPeriod()` for a script; `false` when it never loaded.
    pub(crate) fn is_event_period(&self, script: &str) -> bool {
        self.get(script).is_some_and(|e| e.active)
    }

    /// `EventShrineManager.areShrinesEnabled()`.
    pub(crate) fn shrines_enabled(&self) -> bool {
        self.events.iter().any(|e| e.active && e.enable_shrines)
    }
}

/// `dd MM yyyy` at midnight UTC. `None` for anything else (Java logs
/// `Invalid Date Format`). `SimpleDateFormat` is lenient: a day or month past
/// its end rolls over into the next (`31 02` is the 3rd of March, `00 05` the
/// last of April, month `13` January of the next year) (round 15).
fn parse_date(s: &str) -> Option<i64> {
    let parts: Vec<&str> = s.trim().split(' ').collect();
    let [d, m, y] = parts.as_slice() else {
        return None;
    };
    if d.len() != 2 || m.len() != 2 || y.len() != 4 {
        return None;
    }
    let digits = |v: &str| v.bytes().all(|b| b.is_ascii_digit());
    if !(digits(d) && digits(m) && digits(y)) {
        return None;
    }
    let (d, m, y): (i64, i64, i64) = (d.parse().ok()?, m.parse().ok()?, y.parse().ok()?);
    let months = y * 12 + m - 1;
    let first = commons::util::days_from_civil(months.div_euclid(12), months.rem_euclid(12) + 1, 1);
    Some((first + d - 1) * MILLIS_PER_DAY)
}

/// `parseDateRange`, after the length check picked the format: an 11-char
/// `dd MM-dd MM` gets the current year on both ends.
fn parse_period(period: &str, current_year: i64) -> Option<(i64, i64)> {
    let full = match period.len() {
        21 => period.to_string(),
        11 => {
            let (a, b) = period.split_once('-')?;
            format!("{a} {current_year}-{b} {current_year}")
        }
        _ => return None,
    };
    let dates: Vec<&str> = full.split('-').collect();
    let [a, b] = dates.as_slice() else {
        return None;
    };
    match (parse_date(a), parse_date(b)) {
        (Some(a), Some(b)) => Some((a, b)),
        _ => {
            warn!("Invalid Date Format: {full}");
            None
        }
    }
}

fn within(now: i64, start: i64, end: i64) -> bool {
    now >= start && now <= end
}

/// `loadConfig`'s `parseDocument`. `item_known`/`npc_known` stand in for the
/// `ItemData`/`NpcData` template checks.
pub(crate) fn parse_config(
    script: &'static str,
    content: &str,
    now: i64,
    item_known: &dyn Fn(i32) -> bool,
    npc_known: &dyn Fn(i32) -> bool,
) -> LongTimeEvent {
    let mut ev = LongTimeEvent {
        script,
        ..Default::default()
    };
    let current_year = commons::util::civil_from_millis(now).0;
    let mut root_seen = false;
    let mut in_lists = false;
    let mut section = String::new();
    let mut lists_allowed = false;
    for event in xml::events(content) {
        let e = match &event {
            Event::Start(e) | Event::Empty(e) => e,
            Event::End(e) => {
                if e.name().as_ref() == section {
                    section.clear();
                }
                continue;
            }
            _ => continue,
        };
        let tag = e.name().as_ref().to_string();
        if !root_seen {
            root_seen = true;
            if !tag.eq_ignore_ascii_case("event") {
                warn!("WARNING!!! {script} event: bad config file!");
                return ev;
            }
            ev.name = xml::attr_str(e, "name").unwrap_or_default();
            let period = xml::attr_str(e, "active").unwrap_or_default();
            let mut drop_period = xml::attr_str(e, "dropPeriod").unwrap_or_default();
            ev.enable_shrines =
                xml::attr_str(e, "enableShrines").is_some_and(|v| v.eq_ignore_ascii_case("true"));
            if drop_period.is_empty() {
                drop_period = period.clone();
            }
            if let Some((s, t)) = parse_period(&period, current_year) {
                ev.start = Some(s);
                ev.end = Some(t);
            }
            if let Some((s, t)) = parse_period(&drop_period, current_year) {
                ev.drop_start = Some(s);
                ev.drop_end = Some(t);
            }
            // The drop period must sit inside the active one.
            let early = matches!((ev.drop_start, ev.start), (Some(d), Some(s)) if d < s);
            let late = matches!((ev.drop_end, ev.end), (Some(d), Some(e)) if d > e);
            if early || late {
                warn!("WARNING!!! {script} event: drop period must be within the active period");
                return ev;
            }
            let (Some(start), Some(end)) = (ev.start, ev.end) else {
                warn!("WARNING!!! {script} event: illegal event period");
                return ev;
            };
            if start >= end {
                warn!("WARNING!!! {script} event: illegal event period");
                return ev;
            }
            lists_allowed = start > now || within(now, start, end);
            in_lists = true;
            continue;
        }
        if !in_lists {
            continue;
        }
        match tag.as_str() {
            "droplist" | "spawnlist" | "messages" | "destroyItemsOnEnd" => {
                section = tag;
                continue;
            }
            _ => {}
        }
        match (section.as_str(), tag.as_str()) {
            ("droplist", "add") if lists_allowed => {
                let (Some(item_id), Some(min), Some(max)) = (
                    xml::attr_i32(e, "item"),
                    xml::attr_i32(e, "min"),
                    xml::attr_i32(e, "max"),
                ) else {
                    warn!("Wrong number format in config.xml droplist block for {script} event");
                    continue;
                };
                let chance = xml::attr_str(e, "chance").unwrap_or_default();
                let chance = match chance.strip_suffix('%') {
                    Some(v) if !chance.is_empty() => match v.parse::<f64>() {
                        Ok(v) => v,
                        Err(_) => {
                            warn!(
                                "Wrong number format in config.xml droplist block for {script} event"
                            );
                            continue;
                        }
                    },
                    _ => 0.0,
                };
                let monster_ids = xml::attr_str(e, "monsterIds")
                    .map(|v| v.split(',').filter_map(|id| id.parse().ok()).collect())
                    .unwrap_or_default();
                if !item_known(item_id) {
                    warn!(
                        "{script} event: {item_id} is wrong item id, item was not added in droplist"
                    );
                    continue;
                }
                if min > max {
                    warn!(
                        "{script} event: item {item_id} - min greater than max, item was not added in droplist"
                    );
                    continue;
                }
                if !(0.0..=100.0).contains(&chance) {
                    warn!(
                        "{script} event: item {item_id} - incorrect drop chance, item was not added in droplist"
                    );
                    continue;
                }
                ev.drops.push(EventDrop {
                    item_id,
                    min: i64::from(min),
                    max: i64::from(max),
                    chance,
                    min_level: xml::attr_i32(e, "minLevel").unwrap_or(1),
                    max_level: xml::attr_i32(e, "maxLevel").unwrap_or(i32::MAX),
                    monster_ids,
                });
            }
            ("spawnlist", "add") if lists_allowed => {
                let Some(npc_id) = xml::attr_i32(e, "npc") else {
                    warn!("Wrong number format in config.xml spawnlist block for {script} event");
                    continue;
                };
                if !npc_known(npc_id) {
                    warn!(
                        "{script} event: {npc_id} is wrong NPC id, NPC was not added in spawnlist"
                    );
                    continue;
                }
                let (Some(x), Some(y), Some(z)) = (
                    xml::attr_i32(e, "x"),
                    xml::attr_i32(e, "y"),
                    xml::attr_i32(e, "z"),
                ) else {
                    warn!("Wrong number format in config.xml spawnlist block for {script} event");
                    continue;
                };
                ev.spawns.push(EventSpawn {
                    npc_id,
                    x,
                    y,
                    z,
                    heading: xml::attr_i32(e, "heading").unwrap_or(0),
                });
            }
            ("messages", "add") if lists_allowed => {
                let kind = xml::attr_str(e, "type").unwrap_or_default();
                let text = xml::attr_str(e, "text").unwrap_or_default();
                if kind.eq_ignore_ascii_case("onEnd") {
                    ev.end_msg = text;
                } else if kind.eq_ignore_ascii_case("onEnter") {
                    ev.on_enter_msg = text;
                }
            }
            ("destroyItemsOnEnd", "item") => {
                let Some(id) = xml::attr_i32(e, "id") else {
                    warn!(
                        "Wrong number format in config.xml destroyItemsOnEnd block for {script} event"
                    );
                    continue;
                };
                if !item_known(id) {
                    warn!("{script} event: Item {id} does not exist.");
                    continue;
                }
                ev.destroy_items_on_end.push(id);
            }
            _ => {}
        }
    }
    ev
}

/// Every script's constructor: read the config, then start, schedule or
/// retire the event.
pub(crate) fn init_all(world: &mut World, now: i64) {
    for script in EVENT_SCRIPTS {
        let path = format!("{}data/scripts/events/{script}/config.xml", world.data.root);
        let content = match std::fs::read_to_string(&path) {
            Ok(c) => c,
            Err(e) => {
                warn!("{script} event: cannot read {path}: {e}");
                continue;
            }
        };
        let ev = parse_config(
            script,
            &content,
            now,
            &|id| world.data.item_data.get(id).is_some(),
            &|id| world.data.npc_data.get(id).is_some(),
        );
        init_one(world, ev, now);
    }
}

/// The `LongTimeEvent` constructor after `loadConfig`.
pub(crate) fn init_one(world: &mut World, ev: LongTimeEvent, now: i64) -> usize {
    let idx = world.long_time_events.events.len();
    let (start, end) = (ev.start, ev.end);
    let name = ev.name.clone();
    world.long_time_events.events.push(ev);
    if let (Some(start), Some(end)) = (start, end) {
        if within(now, start, end) {
            start_event(world, idx, now);
            info!("Event {name} active till {end}");
        } else if start > now {
            schedule_in_ms(
                world,
                start - now,
                ScheduledTask::LongTimeEventStart { idx },
            );
            info!("Event {name} will be started at {start}");
        } else {
            destroy_items_on_end(world, idx);
            info!("Event {name} has passed... Ignored ");
        }
    }
    idx
}

/// `startEvent`, with what the scripts add to it.
pub(crate) fn start_event(world: &mut World, idx: usize, now: i64) {
    let Some(ev) = world.long_time_events.events.get_mut(idx) else {
        return;
    };
    let Some(end) = ev.end else {
        return;
    };
    ev.active = true;
    let script = ev.script;
    let spawns = ev.spawns.clone();
    let enter = ev.on_enter_msg.clone();
    for s in spawns {
        let Some(oid) =
            crate::game_loop::npc::spawn_npc_at(world, s.npc_id, s.x, s.y, s.z, s.heading)
        else {
            continue;
        };
        crate::game_loop::npc::introduce_npc(world, oid);
        schedule_in_ms(world, end - now, ScheduledTask::DespawnNpc { npc_oid: oid });
    }
    if !enter.is_empty() {
        announce_to_all_online(world, &enter);
    }
    schedule_in_ms(world, end - now, ScheduledTask::LongTimeEventEnd { idx });
    match script {
        "HappyHours" => crate::scripts::seasonal_events::start_happy_hours(world),
        "SavingSanta" => crate::scripts::saving_santa::start(world),
        _ => {}
    }
}

/// `stopEvent`.
pub(crate) fn stop_event(world: &mut World, idx: usize) {
    let Some(ev) = world.long_time_events.events.get_mut(idx) else {
        return;
    };
    ev.active = false;
    let end_msg = ev.end_msg.clone();
    destroy_items_on_end(world, idx);
    if !end_msg.is_empty() {
        announce_to_all_online(world, &end_msg);
    }
}

/// `destroyItemsOnEnd`: whoever is online loses them all, then the rows go.
///
/// J, fixed: Java calls `destroyItemByItemId(…, -1, …, sendMessage = true)`
/// on every online player, so each one who holds none is told
/// `INCORRECT_ITEM_COUNT_2`. Only the holders are touched here.
fn destroy_items_on_end(world: &mut World, idx: usize) {
    let ids = world.long_time_events.events[idx]
        .destroy_items_on_end
        .clone();
    let online: Vec<i32> = world.in_game_player_oids().collect();
    for item_id in ids {
        for &oid in &online {
            let held = inventory::count_of(world, oid, item_id);
            if held > 0 {
                inventory::destroy_item_by_item_id(world, oid, item_id, held);
            }
        }
        let _ = world.db.send(DbCommand::DeleteItemsByItemId { item_id });
    }
}

/// What falls now.
pub(crate) fn live_drops(world: &World, now: i64) -> Vec<EventDrop> {
    world
        .long_time_events
        .events
        .iter()
        .filter(|e| e.active)
        .filter(|e| {
            e.drop_start
                .zip(e.drop_end)
                .is_some_and(|(start, end)| within(now, start, end))
        })
        .flat_map(|e| e.drops.iter().cloned())
        .collect()
}

/// `AnnouncementsTable.showAnnouncements`, of the events': the player's name
/// is the speaker.
pub(crate) fn greet(world: &World, client_id: u32, name: &str) {
    for ev in &world.long_time_events.events {
        if ev.active && !ev.on_enter_msg.is_empty() {
            let line = crate::network::server_packets::creature_say(
                0,
                crate::enums::ChatType::Announcement,
                name,
                &ev.on_enter_msg,
                None,
            );
            send_to_client(world, client_id, line.clone());
            if let Some(oid) = world.player_oid(client_id) {
                crate::game_loop::social::chat::mirror_say(world, oid, &line);
            }
        }
    }
}

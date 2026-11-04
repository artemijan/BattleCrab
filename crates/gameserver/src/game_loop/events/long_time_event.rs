//! Port of `LongTimeEvent`, the date-ranged event base class, and the
//! managers it drives: `EventDropManager`, `EventShrineManager`,
//! `ItemDeletionInfoManager` and the `EventAnnouncement`s of
//! `AnnouncementsTable`.
//!
//! Every `events/<Name>/config.xml` loads at boot, in [`init_all`], as each
//! script's constructor does in Java. An event inside its `active` period
//! starts at once. One still to come is scheduled. One already over only
//! destroys its `destroyItemsOnEnd` items. Starting registers the drop list
//! (when inside the drop period), spawns the NPCs until the end date, sets
//! the shrine flag, broadcasts the `onEnter` message and keeps it as a login
//! announcement, then schedules the end. Ending undoes these and destroys the
//! listed items, online and in the database.
//!
//! The dates are midnight UTC: Java reads them at the server's local midnight,
//! and the port keeps no time zone (as the siege schedule).
//!
//! Java quirks kept:
//! - The drop, spawn and message lists load only when the event is current or
//!   still to come; `destroyItemsOnEnd` always loads.
//! - A config whose drop period leaves the active period, or whose period is
//!   illegal, stops loading after the dates: the dates stay, the lists stay
//!   empty, and the event still starts and ends on them.
//! - A chance without a `%` suffix reads as 0.
//! - Drops register at start only when the start falls inside the drop
//!   period; a drop period opening later never registers.
//! - The item-deletion dates are kept when the end is still ahead, whether or
//!   not the event ever starts.
//! - A day past the month's end resolves to the month's last day, as
//!   `ResolverStyle.SMART` does.
//!
//! Not kept:
//! - `TimelineManager` registration: it feeds Java's timeline web server,
//!   which the port does not have.
//! - `respawnTime`: no dist config sets one, so every event NPC spawns once
//!   and leaves at the end date.
//! - The event drop goes to the killer, not the leader of the party that did
//!   the most damage: the port keeps no per-party damage.
//! - The item-deletion dates go out by item id; Java's `HashMap` order has no
//!   port.

use std::collections::BTreeMap;

use quick_xml::events::Event;
use tracing::{info, warn};

use crate::data::xml;
use crate::db::DbCommand;
use crate::game_loop::time::MILLIS_PER_DAY;
use crate::scheduler::ScheduledTask;
use crate::world::World;

/// Java's `scripts.xml` load order for the `events` folder: one entry per
/// `LongTimeEvent` script, by directory (the Java class) name.
pub(crate) const EVENT_SCRIPTS: &[&str] = &[
    "BalthusFestival",
    "BattleWithKeber",
    "BlackCoupon",
    "BlossomFestival",
    "ChefMonkeyEvent",
    "ContinuedRaid",
    "CrossEvent",
    "DefeatTheQueen",
    "EveTheFortuneTeller",
    "FortuneHunters",
    "GoldenWheel",
    "HolidayOutOfSchedule",
    "LegendOfTheWaterTemple",
    "LeonasDungeonEvent",
    "LetterCollector",
    "MerrySquashmas",
    "SecretShop",
    "SquashEvent",
    "UniqueGacha",
    "WatermelonNinja",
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

impl LongTimeEvent {
    /// `isEventPeriod()`.
    pub(crate) fn is_event_period(&self) -> bool {
        self.active
    }
}

/// A login announcement (Java `EventAnnouncement`): shown while its period
/// holds.
#[derive(Debug, Clone, PartialEq)]
pub struct EventAnnouncement {
    /// The owning event's index in [`LongTimeEvents::events`].
    pub event: usize,
    pub start: i64,
    pub end: i64,
    pub content: String,
}

/// Every event plus the managers they share.
#[derive(Debug, Default)]
pub struct LongTimeEvents {
    pub events: Vec<LongTimeEvent>,
    /// `EventDropManager.EVENT_DROPS`: the events whose drops are live.
    pub drops_live: Vec<usize>,
    /// `EventShrineManager.ENABLE_SHRINES`. Nothing reads it in Java either.
    pub shrines_enabled: bool,
    /// `ItemDeletionInfoManager`: item id → deletion time, epoch seconds.
    pub item_deletion_dates: BTreeMap<i32, i32>,
    /// `AnnouncementsTable`'s event entries.
    pub announcements: Vec<EventAnnouncement>,
}

impl LongTimeEvents {
    /// The event a script owns, if it loaded.
    pub(crate) fn get(&self, script: &str) -> Option<&LongTimeEvent> {
        self.events.iter().find(|e| e.script == script)
    }

    /// `isEventPeriod()` for a script; `false` when it never loaded.
    pub(crate) fn is_event_period(&self, script: &str) -> bool {
        self.get(script).is_some_and(LongTimeEvent::is_event_period)
    }
}

/// `dd MM yyyy` at midnight UTC, with SMART's day clamp. `None` for anything
/// else (Java logs `Invalid Date Format`).
fn parse_date(s: &str) -> Option<i64> {
    let parts: Vec<&str> = s.trim().split(' ').collect();
    let [d, m, y] = parts.as_slice() else {
        return None;
    };
    if d.len() != 2 || m.len() != 2 || y.len() != 4 {
        return None;
    }
    let (d, m, y): (i64, i64, i64) = (d.parse().ok()?, m.parse().ok()?, y.parse().ok()?);
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    let first = commons::util::days_from_civil(y, m, 1);
    let next = if m == 12 {
        commons::util::days_from_civil(y + 1, 1, 1)
    } else {
        commons::util::days_from_civil(y, m + 1, 1)
    };
    let day = first + d.min(next - first) - 1;
    Some(day * MILLIS_PER_DAY)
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

/// Every script's constructor, in load order: read the config, then start,
/// schedule or retire the event.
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
        let ev = {
            let items = &world.data.item_data;
            let npcs = &world.data.npc_data;
            parse_config(
                script,
                &content,
                now,
                &|id| items.get(id).is_some(),
                &|id| npcs.get(id).is_some(),
            )
        };
        init_one(world, ev, now);
    }
}

/// The `LongTimeEvent` constructor after `loadConfig`.
pub(crate) fn init_one(world: &mut World, ev: LongTimeEvent, now: i64) -> usize {
    let idx = world.long_time_events.events.len();
    // `ItemDeletionInfoManager.addItemDate`, done while parsing in Java.
    if let Some(end) = ev.end
        && end > now
    {
        for &id in &ev.destroy_items_on_end {
            world
                .long_time_events
                .item_deletion_dates
                .insert(id, (end / 1000) as i32);
        }
    }
    let (start, end) = (ev.start, ev.end);
    let name = ev.name.clone();
    world.long_time_events.events.push(ev);
    if let (Some(start), Some(end)) = (start, end) {
        if within(now, start, end) {
            start_event(world, idx, now, false);
            info!("Event {name} active till {end}");
        } else if start > now {
            crate::game_loop::time::schedule_in_ms(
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

/// `startEvent`. `initialized` is Java's `_initialized`: the constructor's
/// own start spawns once the server has started (here: at once, before
/// anyone is online), a scheduled one spawns and shows the NPCs.
pub(crate) fn start_event(world: &mut World, idx: usize, now: i64, initialized: bool) {
    let Some(ev) = world.long_time_events.events.get_mut(idx) else {
        return;
    };
    ev.active = true;
    let (Some(start), Some(end)) = (ev.start, ev.end) else {
        return;
    };
    let drops_now = matches!((ev.drop_start, ev.drop_end),
        (Some(s), Some(e)) if within(now, s, e));
    let spawns = ev.spawns.clone();
    let shrines = ev.enable_shrines;
    let enter = ev.on_enter_msg.clone();
    let lte = &mut world.long_time_events;
    if drops_now && !lte.drops_live.contains(&idx) {
        lte.drops_live.push(idx);
    }
    for s in spawns {
        let Some(oid) =
            crate::game_loop::npc::spawn_npc_at(world, s.npc_id, s.x, s.y, s.z, s.heading)
        else {
            continue;
        };
        if initialized {
            crate::game_loop::npc::introduce_npc(world, oid);
        }
        crate::game_loop::time::schedule_in_ms(
            world,
            end - now,
            ScheduledTask::DespawnNpc { npc_oid: oid },
        );
    }
    if shrines {
        world.long_time_events.shrines_enabled = true;
    }
    if !enter.is_empty() {
        crate::game_loop::helpers::announce_to_all_online(world, &enter);
        world
            .long_time_events
            .announcements
            .push(EventAnnouncement {
                event: idx,
                start,
                end,
                content: enter,
            });
    }
    crate::game_loop::time::schedule_in_ms(
        world,
        end - now,
        ScheduledTask::LongTimeEventEnd { idx },
    );
    // The scripts that override `startEvent`.
    if world.long_time_events.events[idx].script == "SecretShop" {
        crate::game_loop::events::secret_shop::on_event_start(world, now);
    }
}

/// `ScheduleStart`.
pub(crate) fn handle_start(world: &mut World, idx: usize) {
    start_event(world, idx, commons::util::now_millis(), true);
}

/// `stopEvent`.
pub(crate) fn stop_event(world: &mut World, idx: usize) {
    let Some(ev) = world.long_time_events.events.get_mut(idx) else {
        return;
    };
    ev.active = false;
    let shrines = ev.enable_shrines;
    let end_msg = ev.end_msg.clone();
    let lte = &mut world.long_time_events;
    lte.drops_live.retain(|&i| i != idx);
    if shrines {
        lte.shrines_enabled = false;
    }
    destroy_items_on_end(world, idx);
    if !end_msg.is_empty() {
        crate::game_loop::helpers::announce_to_all_online(world, &end_msg);
    }
    world
        .long_time_events
        .announcements
        .retain(|a| a.event != idx);
    // The scripts that override `stopEvent`.
    if world.long_time_events.events[idx].script == "SecretShop" {
        crate::game_loop::events::secret_shop::on_event_stop(world);
    }
}

/// `destroyItemsOnEnd`: every online holder loses the whole stack, then the
/// `items` rows go.
pub(crate) fn destroy_items_on_end(world: &mut World, idx: usize) {
    let Some(ev) = world.long_time_events.events.get(idx) else {
        return;
    };
    let ids = ev.destroy_items_on_end.clone();
    for item_id in ids {
        let online: Vec<(u32, i32)> = world
            .clients
            .iter()
            .filter_map(|(&cid, cs)| match cs {
                crate::session::ClientSession::InGame(s) => Some((cid, s.player_object_id())),
                _ => None,
            })
            .collect();
        for (client_id, oid) in online {
            crate::game_loop::character::inventory::destroy_item_by_item_id(
                world, client_id, oid, item_id, -1, true,
            );
        }
        let _ = world.db.send(DbCommand::DeleteItemsByItemId { item_id });
    }
}

/// `AnnouncementsTable.showAnnouncements`' event pass for one login: each
/// valid entry as an announcement line under the player's own name.
pub(crate) fn login_announcements(world: &World, player_name: &str, now: i64) -> Vec<Vec<u8>> {
    world
        .long_time_events
        .announcements
        .iter()
        .filter(|a| within(now, a.start, a.end))
        .map(|a| {
            crate::network::server_packets::creature_say(
                0,
                crate::enums::ChatType::Announcement,
                player_name,
                &a.content,
                None,
                None,
            )
        })
        .collect()
}

/// The live drop lists, in registration order.
pub(crate) fn live_drops(world: &World) -> Vec<EventDrop> {
    let lte = &world.long_time_events;
    lte.drops_live
        .iter()
        .filter_map(|&i| lte.events.get(i))
        .flat_map(|e| e.drops.iter().cloned())
        .collect()
}

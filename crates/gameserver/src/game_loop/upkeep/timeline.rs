//! `TimelineManager`: the upcoming server events the timeline page shows.
//! Boss respawns, sieges and the Olympiad are read live; scripts register
//! their own one-time or daily events.
//!
//! Differences: Java's `Calendar` works in the server's zone; the port's
//! clock is UTC, so days and hours here are UTC ones.

use crate::game_loop::time::{MILLIS_PER_DAY, MILLIS_PER_HOUR};
use crate::network::web::timeline::{TimelinePage, TimelineRequest};
use crate::world::World;

pub(crate) const CATEGORY_EPIC_BOSS: &str = "Epic Boss";
pub(crate) const CATEGORY_RAID_BOSS: &str = "Raid Boss";
pub(crate) const CATEGORY_SIEGE: &str = "Siege";
pub(crate) const CATEGORY_OLYMPIAD: &str = "Olympiad";
pub(crate) const CATEGORY_EVENT: &str = "Event";

const MILLIS_PER_MINUTE: i64 = 60_000;

/// `TimelineManager.TimelineEvent`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TimelineEvent {
    pub name: String,
    pub category: String,
    pub start: i64,
    pub end: i64,
}

impl TimelineEvent {
    pub(crate) fn is_instant(&self) -> bool {
        self.start == self.end
    }

    pub(crate) fn overlaps(&self, from: i64, to: i64) -> bool {
        if self.is_instant() {
            self.start >= from && self.start < to
        } else {
            self.start < to && self.end > from
        }
    }
}

/// `TimelineManager.DailyEvent`.
#[derive(Debug, Clone)]
struct DailyEvent {
    name: String,
    category: String,
    hour: i32,
    minute: i32,
    duration_minutes: i32,
}

/// The registered events (Java's `_events` and `_dailyEvents`).
#[derive(Debug, Default)]
pub struct TimelineState {
    events: Vec<TimelineEvent>,
    daily: Vec<DailyEvent>,
}

/// `registerEvent`: replaces an event of the same name and category.
pub(crate) fn register_event(world: &mut World, name: &str, category: &str, start: i64, end: i64) {
    let t = &mut world.timeline;
    t.events
        .retain(|e| !(e.name == name && e.category == category));
    t.events.push(TimelineEvent {
        name: name.to_string(),
        category: category.to_string(),
        start,
        end: start.max(end),
    });
}

/// `registerDailyEvent`: replaces an event of the same name and category.
pub(crate) fn register_daily_event(
    world: &mut World,
    name: &str,
    category: &str,
    hour: i32,
    minute: i32,
    duration_minutes: i32,
) {
    let t = &mut world.timeline;
    t.daily
        .retain(|e| !(e.name == name && e.category == category));
    t.daily.push(DailyEvent {
        name: name.to_string(),
        category: category.to_string(),
        hour,
        minute,
        duration_minutes: duration_minutes.max(0),
    });
}

/// `getTimelineStart`: the start of the current day.
pub(crate) fn timeline_start(now: i64) -> i64 {
    now.div_euclid(MILLIS_PER_DAY) * MILLIS_PER_DAY
}

/// `getTimelineEnd`: the end of the last shown day.
pub(crate) fn timeline_end(world: &World, now: i64) -> i64 {
    timeline_start(now) + i64::from(world.cfg.timeline.days) * MILLIS_PER_DAY
}

/// `getEvents`: every event overlapping `[from, to)`, by start then name.
pub(crate) fn events(world: &World, from: i64, to: i64) -> Vec<TimelineEvent> {
    let mut result: Vec<TimelineEvent> = world
        .timeline
        .events
        .iter()
        .filter(|e| e.overlaps(from, to))
        .cloned()
        .collect();
    add_daily_events(world, &mut result, from, to);
    add_grand_bosses(world, &mut result, from, to);
    if world.cfg.timeline.show_raid_bosses {
        add_raid_bosses(world, &mut result, from, to);
    }
    add_sieges(world, &mut result, from, to);
    add_olympiad(world, &mut result, from, to);
    result.sort_by(|a, b| a.start.cmp(&b.start).then_with(|| a.name.cmp(&b.name)));
    result
}

/// `getAliveGrandBosses`: the grand bosses with no pending respawn, by name.
pub(crate) fn alive_grand_bosses(world: &World, now: i64) -> Vec<String> {
    let mut result: Vec<String> = world
        .grand_bosses
        .iter()
        .filter(|(_, b)| b.respawn_time <= now)
        .map(|(&id, _)| npc_name(world, id))
        .collect();
    result.sort();
    result
}

/// `hour:minute` on the UTC day of `at` (`Calendar.set` with second and
/// millisecond 0).
fn day_at(at: i64, hour: i32, minute: i32) -> i64 {
    timeline_start(at) + i64::from(hour) * MILLIS_PER_HOUR + i64::from(minute) * MILLIS_PER_MINUTE
}

fn add_daily_events(world: &World, result: &mut Vec<TimelineEvent>, from: i64, to: i64) {
    for daily in &world.timeline.daily {
        // A day earlier, for occurrences running past midnight.
        let mut start = day_at(from - MILLIS_PER_DAY, daily.hour, daily.minute);
        while start < to {
            let event = TimelineEvent {
                name: daily.name.clone(),
                category: daily.category.clone(),
                start,
                end: start + i64::from(daily.duration_minutes) * MILLIS_PER_MINUTE,
            };
            if event.overlaps(from, to) {
                result.push(event);
            }
            start += MILLIS_PER_DAY;
        }
    }
}

fn add_grand_bosses(world: &World, result: &mut Vec<TimelineEvent>, from: i64, to: i64) {
    for (&id, boss) in &world.grand_bosses {
        let at = boss.respawn_time;
        if at >= from && at < to {
            result.push(instant(npc_name(world, id), CATEGORY_EPIC_BOSS, at));
        }
    }
}

fn add_raid_bosses(world: &World, result: &mut Vec<TimelineEvent>, from: i64, to: i64) {
    for (&id, &at) in &world.boss_respawn_times {
        if at >= from && at < to {
            result.push(instant(npc_name(world, id), CATEGORY_RAID_BOSS, at));
        }
    }
}

fn add_sieges(world: &World, result: &mut Vec<TimelineEvent>, from: i64, to: i64) {
    let length = i64::from(world.cfg.siege.siege_length) * MILLIS_PER_MINUTE;
    for castle in &world.castles {
        if !world.sieges.contains_key(&castle.id) {
            continue;
        }
        let start = castle.siege_date;
        let event = TimelineEvent {
            name: format!("Siege of {}", castle.name),
            category: CATEGORY_SIEGE.to_string(),
            start,
            end: start + length,
        };
        if start > 0 && event.overlaps(from, to) {
            result.push(event);
        }
    }
}

fn add_olympiad(world: &World, result: &mut Vec<TimelineEvent>, from: i64, to: i64) {
    let cfg = &world.cfg.olympiad;
    if !cfg.enabled {
        return;
    }
    // A day earlier, for competitions running past midnight.
    let mut start = day_at(
        from - MILLIS_PER_DAY,
        cfg.start_hour as i32,
        cfg.start_minute as i32,
    );
    while start < to {
        // `Calendar.DAY_OF_WEEK`, Sunday-first like `competition_days`;
        // the epoch's Thursday is 4.
        let weekday = (start.div_euclid(MILLIS_PER_DAY) + 4).rem_euclid(7);
        if cfg.competition_days.contains(&weekday) {
            let event = TimelineEvent {
                name: "Olympiad competition".to_string(),
                category: CATEGORY_OLYMPIAD.to_string(),
                start,
                end: start + cfg.comp_period_ms,
            };
            if event.overlaps(from, to) {
                result.push(event);
            }
        }
        start += MILLIS_PER_DAY;
    }
}

fn instant(name: String, category: &str, at: i64) -> TimelineEvent {
    TimelineEvent {
        name,
        category: category.to_string(),
        start: at,
        end: at,
    }
}

/// `getNpcName`: the template's name, else the id.
fn npc_name(world: &World, npc_id: i32) -> String {
    world
        .data
        .npc_data
        .get(npc_id)
        .map_or_else(|| npc_id.to_string(), |t| t.name.clone())
}

/// Build the requested page from the live state and send it back.
pub(crate) fn answer(world: &World, request: TimelineRequest) {
    let now = commons::util::now_millis();
    let body = match request.page {
        TimelinePage::Json => {
            let (from, to) = (timeline_start(now), timeline_end(world, now));
            crate::network::web::timeline::render_json(
                now,
                from,
                to,
                &alive_grand_bosses(world, now),
                &events(world, from, to),
            )
        }
        TimelinePage::Html => {
            let half = i64::from(world.cfg.timeline.window_hours) * MILLIS_PER_HOUR / 2;
            let (from, to) = (now - half, now + half);
            crate::network::web::timeline::render_html(now, from, to, events(world, from, to))
        }
    };
    let _ = request.reply.send(body);
}

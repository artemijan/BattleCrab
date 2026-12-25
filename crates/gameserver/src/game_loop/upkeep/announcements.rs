//! Java `AnnouncementsTable`, `Announcement` and `AutoAnnouncement`: the
//! `announcements` table, shown to each player who enters the world and, for
//! the auto kinds, said to everybody on a timer. `AdminAnnouncements`'
//! `//announces` pages are in `admin::announcements`.
//!
//! Java takes the id of a new row from the database's counter; here the game
//! thread hands out the next one itself, so the row needs no answer back.

use std::collections::BTreeMap;

use crate::game_loop::helpers::send_to_client;
use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::world::World;
use data::enums::ChatType;
use data::model::ticks::ms_to_ticks;
use db::DbCommand;
use network::server_packets;

/// `AnnouncementType`, by its ordinal (the `type` column).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Normal = 0,
    Critical = 1,
    Event = 2,
    AutoNormal = 3,
    AutoCritical = 4,
}

impl Kind {
    /// `findById`: an unknown id is NORMAL.
    pub(crate) fn from_id(id: i32) -> Self {
        match id {
            1 => Self::Critical,
            2 => Self::Event,
            3 => Self::AutoNormal,
            4 => Self::AutoCritical,
            _ => Self::Normal,
        }
    }

    /// `findByName`, case ignored: an unknown name is NORMAL.
    pub(crate) fn from_name(name: &str) -> Self {
        [
            Self::Normal,
            Self::Critical,
            Self::Event,
            Self::AutoNormal,
            Self::AutoCritical,
        ]
        .into_iter()
        .find(|k| k.name().eq_ignore_ascii_case(name))
        .unwrap_or(Self::Normal)
    }

    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Normal => "NORMAL",
            Self::Critical => "CRITICAL",
            Self::Event => "EVENT",
            Self::AutoNormal => "AUTO_NORMAL",
            Self::AutoCritical => "AUTO_CRITICAL",
        }
    }

    pub(crate) fn is_auto(self) -> bool {
        matches!(self, Self::AutoNormal | Self::AutoCritical)
    }

    fn chat(self) -> ChatType {
        if matches!(self, Self::Critical | Self::AutoCritical) {
            ChatType::CriticalAnnounce
        } else {
            ChatType::Announcement
        }
    }
}

/// One row. `initial` and `delay` are milliseconds, as stored.
#[derive(Debug, Clone)]
pub(crate) struct Announcement {
    pub id: i32,
    pub kind: Kind,
    pub content: String,
    pub author: String,
    pub initial: i64,
    pub delay: i64,
    /// How many times an auto announcement is said; -1 is without end.
    pub repeat: i32,
    /// `_currentState`: how many are left.
    left: i32,
    /// Bumped by each restart, so the timer of the one before does nothing.
    run: u32,
}

#[derive(Debug, Default)]
pub(crate) struct Announcements {
    pub by_id: BTreeMap<i32, Announcement>,
}

/// `AnnouncementsTable.load()`, from the boot rows `(id, type, initial,
/// delay, repeat, author, content)`. Java's `default: continue` drops the
/// EVENT rows: those belong to the long-time events.
pub(crate) fn load(world: &mut World, rows: Vec<(i32, i32, i64, i64, i32, String, String)>) {
    world.announcements.by_id.clear();
    for (id, kind, initial, delay, repeat, author, content) in rows {
        let kind = Kind::from_id(kind);
        if kind == Kind::Event {
            continue;
        }
        world.announcements.by_id.insert(
            id,
            Announcement {
                id,
                kind,
                content,
                author,
                initial,
                delay,
                repeat,
                left: repeat,
                run: 0,
            },
        );
        if kind.is_auto() {
            restart(world, id);
        }
    }
}

/// `showAnnouncements`: the normal ones, the critical ones, then the
/// events', each with the player's own name as the speaker.
pub(crate) fn show(world: &World, client_id: u32, player_oid: i32) {
    let name = crate::game_loop::helpers::player_name_or_empty(world, player_oid);
    for kind in [Kind::Normal, Kind::Critical, Kind::Event] {
        for a in world
            .announcements
            .by_id
            .values()
            .filter(|a| a.kind == kind)
        {
            let say = server_packets::creature_say(0, kind.chat(), &name, &a.content, None);
            send_to_client(world, client_id, say.clone());
            if let Some(oid) = world.player_oid(client_id) {
                crate::game_loop::social::chat::snoop::mirror_say(world, oid, &say);
            }
        }
    }
    crate::game_loop::events::long_time_event::greet(world, client_id, &name);
}

/// `addAnnouncement`: stored, then kept; an auto one starts its timer.
pub(crate) fn add(
    world: &mut World,
    kind: Kind,
    content: String,
    author: String,
    initial: i64,
    delay: i64,
    repeat: i32,
) -> i32 {
    let id = world
        .announcements
        .by_id
        .keys()
        .next_back()
        .map_or(1, |k| k + 1);
    let a = Announcement {
        id,
        kind,
        content,
        author,
        initial,
        delay,
        repeat,
        left: repeat,
        run: 0,
    };
    store(world, &a);
    world.announcements.by_id.insert(id, a);
    if kind.is_auto() {
        restart(world, id);
    }
    id
}

/// `updateMe`: the row is written again. A running timer goes on as it was.
pub(crate) fn update(world: &mut World, id: i32) {
    if let Some(a) = world.announcements.by_id.get(&id).cloned() {
        store(world, &a);
    }
}

/// `deleteAnnouncement`.
pub(crate) fn delete(world: &mut World, id: i32) -> bool {
    if world.announcements.by_id.remove(&id).is_none() {
        return false;
    }
    let _ = world.db.send(DbCommand::DeleteAnnouncement { id });
    true
}

/// `restartMe`: the count starts again and the first is said after
/// `initial`.
pub(crate) fn restart(world: &mut World, id: i32) {
    let Some(a) = world.announcements.by_id.get_mut(&id) else {
        return;
    };
    a.left = a.repeat;
    a.run = a.run.wrapping_add(1);
    let (run, initial) = (a.run, a.initial);
    let at = world.tick + ms_to_ticks(initial.max(0));
    world
        .scheduler
        .schedule(at, ScheduledTask::AutoAnnounce { id, run });
}

/// `AutoAnnouncement.run`: each line said to everybody, then again after
/// `delay` while any are left.
pub(crate) fn handle_auto(world: &mut World, id: i32, run: u32) {
    let Some(a) = world.announcements.by_id.get_mut(&id) else {
        return;
    };
    if a.run != run || !(a.left == -1 || a.left > 0) {
        return;
    }
    if a.left != -1 {
        a.left -= 1;
    }
    let (kind, content, delay) = (a.kind, a.content.clone(), a.delay);
    for line in content.split('\n') {
        let say = server_packets::creature_say(0, kind.chat(), "", line, None);
        world.broadcast_to_all_online(&say);
        crate::game_loop::social::chat::snoop::mirror_say_to_all_online(world, &say);
    }
    let at = world.tick + ms_to_ticks(delay.max(0));
    world
        .scheduler
        .schedule(at, ScheduledTask::AutoAnnounce { id, run });
}

fn store(world: &World, a: &Announcement) {
    let _ = world.db.send(DbCommand::SaveAnnouncement {
        id: a.id,
        kind: a.kind as i32,
        initial: a.initial,
        delay: a.delay,
        repeat: a.repeat,
        author: a.author.clone(),
        content: a.content.clone(),
    });
}

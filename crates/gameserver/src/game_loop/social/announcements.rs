//! `AnnouncementsTable` and the three announcement kinds
//! (`mechanics/announce`), with `AdminAnnouncements`' `//announces`.
//!
//! The table holds the stored `announcements` rows and the long-time
//! events' enter lines, keyed by id in one sorted map (Java's
//! `ConcurrentSkipListMap`). An event line takes an object id (Java's
//! `IdManager`), so it sorts after the stored rows.
//!
//! - `NORMAL` and `CRITICAL` rows, and event lines while their period holds,
//!   are sent to a player entering the world: the normal ones, then the
//!   critical, then the event lines, each as an announcement under the
//!   player's own name.
//! - `AUTO_NORMAL` and `AUTO_CRITICAL` rows run on a timer from boot: after
//!   `initial` ms, then every `delay` ms, `repeat` times (`-1` for ever),
//!   each line of the text to everyone online.
//!
//! Kept from Java:
//! - A stored row with `repeat` 0 never fires (the command turns 0 into
//!   `-1`; a row written by hand does not get that).
//! - A stored `EVENT` row is skipped on load, and an unknown type loads as
//!   `NORMAL`.
//! - Editing an auto announcement does not restart its timer: the running
//!   one goes on, with the new delay, text and type, and its count left as
//!   it was. `//announces restart` restarts them.
//! - `add` multiplies the seconds by 1000 in `int`, wrapping as Java does,
//!   and checks the 10 s minimum after that.
//! - Editing an event line with parameters stops at Java's `setType`, which
//!   throws `UnsupportedOperationException` for one: nothing changes, and the
//!   handler answers its exception line.
//! - A number that passes `isNumeric` but not `parseInt` (past `int`) throws
//!   the same way, in every subcommand and in `list`'s page; a missing or
//!   non-numeric one is the syntax line.
//! - Every line to the GM is `sendSysMessage`.
//! - An event's stop removes only the last line it added.
//!
//! The ids of new rows count up from the highest one loaded (the table's
//! auto increment).

use std::collections::BTreeMap;

use commons::util::{is_numeric, java_split};

use crate::db::{AnnouncementRow, DbCommand};
use crate::enums::ChatType;
use crate::game_loop::helpers::{self, send_sys_message};
use crate::network::server_packets;
use crate::scheduler::{ScheduledTask, ms_to_ticks};
use crate::world::World;

/// `AnnouncementType`, in ordinal order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnnouncementType {
    Normal,
    Critical,
    Event,
    AutoNormal,
    AutoCritical,
}

impl AnnouncementType {
    const ALL: [Self; 5] = [
        Self::Normal,
        Self::Critical,
        Self::Event,
        Self::AutoNormal,
        Self::AutoCritical,
    ];

    /// `ordinal()`.
    pub fn id(self) -> i32 {
        self as i32
    }

    /// `name()`.
    pub fn name(self) -> &'static str {
        match self {
            Self::Normal => "NORMAL",
            Self::Critical => "CRITICAL",
            Self::Event => "EVENT",
            Self::AutoNormal => "AUTO_NORMAL",
            Self::AutoCritical => "AUTO_CRITICAL",
        }
    }

    /// `findById`: `NORMAL` for an unknown id.
    pub fn find_by_id(id: i32) -> Self {
        Self::ALL.get(id as usize).copied().unwrap_or_else(|| {
            tracing::warn!("AnnouncementType: Unexistent id specified: {id}!");
            Self::Normal
        })
    }

    /// `findByName`, case-insensitive: `NORMAL` for an unknown name.
    pub fn find_by_name(name: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|t| t.name().eq_ignore_ascii_case(name))
            .unwrap_or_else(|| {
                tracing::warn!("AnnouncementType: Unexistent name specified: {name}!");
                Self::Normal
            })
    }

    fn is_auto(self) -> bool {
        matches!(self, Self::AutoNormal | Self::AutoCritical)
    }
}

/// `AutoAnnouncement`'s own fields.
#[derive(Debug, Clone, PartialEq)]
pub struct AutoState {
    pub initial: i64,
    pub delay: i64,
    pub repeat: i32,
    /// `_currentState`: the runs left, `-1` for ever.
    pub current_state: i32,
    /// Bumped by `restartMe` and the removal: a task of an older generation
    /// is the cancelled `_task`.
    pub generation: u32,
}

/// One entry: `Announcement`, `AutoAnnouncement` (with `auto`) or
/// `EventAnnouncement` (with `event`).
#[derive(Debug, Clone, PartialEq)]
pub struct Announcement {
    pub id: i32,
    pub kind: AnnouncementType,
    pub content: String,
    pub author: String,
    pub auto: Option<AutoState>,
    /// `EventAnnouncement`'s `[start, end]`, epoch ms.
    pub event: Option<(i64, i64)>,
}

impl Announcement {
    /// `isValid`.
    fn is_valid(&self, now: i64) -> bool {
        match self.event {
            Some((start, end)) => now >= start && now <= end,
            None => true,
        }
    }

    fn row(&self) -> AnnouncementRow {
        let auto = self.auto.as_ref();
        AnnouncementRow {
            id: self.id,
            kind: self.kind.id(),
            initial: auto.map_or(0, |a| a.initial),
            delay: auto.map_or(0, |a| a.delay),
            repeat: auto.map_or(0, |a| a.repeat),
            author: self.author.clone(),
            content: self.content.clone(),
        }
    }
}

/// `AnnouncementsTable._announcements`, and the next stored row's id.
#[derive(Debug, Default)]
pub struct Announcements {
    pub entries: BTreeMap<i32, Announcement>,
    pub next_id: i32,
}

/// `AnnouncementsTable.load`, from the boot read.
pub(crate) fn load(world: &mut World, rows: Vec<AnnouncementRow>) {
    world.announcements.entries.retain(|_, a| a.event.is_some());
    world.announcements.next_id = rows.iter().map(|r| r.id).max().unwrap_or(0) + 1;
    let mut autos = Vec::new();
    for r in rows {
        let kind = AnnouncementType::find_by_id(r.kind);
        let auto = match kind {
            AnnouncementType::Normal | AnnouncementType::Critical => None,
            AnnouncementType::AutoNormal | AnnouncementType::AutoCritical => {
                autos.push(r.id);
                Some(AutoState {
                    initial: r.initial,
                    delay: r.delay,
                    repeat: r.repeat,
                    current_state: r.repeat,
                    generation: 0,
                })
            }
            AnnouncementType::Event => continue,
        };
        world.announcements.entries.insert(
            r.id,
            Announcement {
                id: r.id,
                kind,
                content: r.content,
                author: r.author,
                auto,
                event: None,
            },
        );
    }
    // `AutoAnnouncement(ResultSet)` calls `restartMe`.
    for id in autos {
        restart(world, id);
    }
}

/// `showAnnouncements`: what a player entering the world is sent.
pub(crate) fn login_packets(world: &World, player_name: &str, now: i64) -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    for kind in [
        AnnouncementType::Normal,
        AnnouncementType::Critical,
        AnnouncementType::Event,
    ] {
        let chat = if kind == AnnouncementType::Critical {
            ChatType::CriticalAnnounce
        } else {
            ChatType::Announcement
        };
        for a in world.announcements.entries.values() {
            if a.kind == kind && a.is_valid(now) {
                out.push(server_packets::creature_say(
                    0,
                    chat,
                    player_name,
                    &a.content,
                    None,
                    None,
                ));
            }
        }
    }
    out
}

/// `new EventAnnouncement(start, end, content)` and `addAnnouncement`: the
/// entry's id, `None` when no object id was left.
pub(crate) fn add_event(world: &mut World, start: i64, end: i64, content: &str) -> Option<i32> {
    let id = world.alloc_object_id()?;
    world.announcements.entries.insert(
        id,
        Announcement {
            id,
            kind: AnnouncementType::Event,
            content: content.to_string(),
            author: "N/A".to_string(),
            auto: None,
            event: Some((start, end)),
        },
    );
    Some(id)
}

/// `deleteAnnouncement`: whether it existed.
pub(crate) fn delete(world: &mut World, id: i32) -> bool {
    let Some(a) = world.announcements.entries.remove(&id) else {
        return false;
    };
    // An event line only gives its id back (`IdManager.releaseId`); the
    // object id pool here does not take ids back.
    if a.event.is_none() {
        let _ = world.db.send(DbCommand::DeleteAnnouncement { id });
    }
    true
}

/// `AutoAnnouncement.restartMe`.
fn restart(world: &mut World, id: i32) {
    let Some(auto) = world
        .announcements
        .entries
        .get_mut(&id)
        .and_then(|a| a.auto.as_mut())
    else {
        return;
    };
    auto.generation = auto.generation.wrapping_add(1);
    auto.current_state = auto.repeat;
    let (generation, initial) = (auto.generation, auto.initial);
    schedule(world, id, generation, initial);
}

fn schedule(world: &mut World, id: i32, generation: u32, delay_ms: i64) {
    let at = world.tick + ms_to_ticks(delay_ms.max(0));
    world
        .scheduler
        .schedule(at, ScheduledTask::AutoAnnouncement { id, generation });
}

/// `AutoAnnouncement.run`.
pub(crate) fn run_auto(world: &mut World, id: i32, generation: u32) {
    let Some(a) = world.announcements.entries.get_mut(&id) else {
        return;
    };
    let critical = a.kind == AnnouncementType::AutoCritical;
    let content = a.content.clone();
    let Some(auto) = a.auto.as_mut().filter(|s| s.generation == generation) else {
        return;
    };
    if auto.current_state != -1 && auto.current_state <= 0 {
        return;
    }
    if auto.current_state != -1 {
        auto.current_state -= 1;
    }
    let delay = auto.delay;
    // `split(System.lineSeparator())`, `\n` on the server's system.
    for line in java_split(&content, "\n") {
        let chat = if critical {
            ChatType::CriticalAnnounce
        } else {
            ChatType::Announcement
        };
        world.broadcast_to_all_online(&server_packets::creature_say(0, chat, "", line, None, None));
    }
    schedule(world, id, generation, delay);
}

/// `HtmCache.getHtm(activeChar, "data/html/admin/{file}")`, empty when
/// missing.
fn admin_html(world: &World, client_id: u32, file: &str) -> String {
    crate::data::htm_cache::read_htm_for_client(
        world,
        client_id,
        format!("{}data/html/admin/{file}", world.data.root),
    )
    .unwrap_or_default()
}

/// The `show` and `edit` pages' fields.
fn fill_page(html: String, a: &Announcement) -> String {
    let (initial, delay, repeat) = a.auto.as_ref().map_or_else(
        || ("0".to_string(), "0".to_string(), "0".to_string()),
        |s| {
            (
                (s.initial / 1000).to_string(),
                (s.delay / 1000).to_string(),
                s.repeat.to_string(),
            )
        },
    );
    html.replace("%id%", &a.id.to_string())
        .replace("%type%", a.kind.name())
        .replace("%initial%", &initial)
        .replace("%delay%", &delay)
        .replace("%repeat%", &repeat)
        .replace("%author%", &a.author)
        .replace("%content%", &a.content)
}

const ADD_SYNTAX: &str = "Syntax: //announces add <type> <delay> <repeat> <text>";

/// The next token, as a number when `StringUtil.isNumeric` holds and
/// `Integer.parseInt` takes it; `Err` holds the token `parseInt` threw on, or
/// `None` for the syntax line (missing or not numeric).
fn number<'a>(token: Option<&&'a str>) -> Result<i32, Option<&'a str>> {
    match token {
        Some(t) if is_numeric(t) => t.parse().map_err(|_| Some(*t)),
        _ => Err(None),
    }
}

/// What a `number` failure says: the syntax line, or `AdminCommandHandler`'s
/// exception line for a `NumberFormatException` that left the handler.
fn number_failed(world: &World, client_id: u32, full: &str, syntax: &str, err: Option<&str>) {
    match err {
        None => send_sys_message(world, client_id, syntax),
        Some(t) => crate::game_loop::admin::handler_exception(
            world,
            client_id,
            full,
            &format!("java.lang.NumberFormatException: For input string: \"{t}\""),
        ),
    }
}

/// `AdminAnnouncements`' `//announces <add|edit|remove|restart|show|list>`.
pub(crate) fn admin_announces(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    full: &str,
    args: &[&str],
) {
    let gm_name = helpers::player_name_or_empty(world, object_id);
    let mut st = args.iter();
    match st.next().copied().unwrap_or("") {
        "add" => {
            let Some(type_token) = st.next() else {
                let html = admin_html(world, client_id, "announces-add.htm");
                crate::game_loop::community_board::send_cb_html(world, client_id, &html);
                return;
            };
            let kind = AnnouncementType::find_by_name(type_token);
            let syntax =
                |world: &World, err| number_failed(world, client_id, full, ADD_SYNTAX, err);
            let init_delay = match number(st.next()) {
                Ok(v) => v.wrapping_mul(1000),
                Err(err) => return syntax(world, err),
            };
            let delay = match number(st.next()) {
                Ok(v) => v.wrapping_mul(1000),
                Err(err) => return syntax(world, err),
            };
            if delay < 10 * 1000 && kind.is_auto() {
                send_sys_message(world, client_id, "Delay cannot be less then 10 seconds!");
                return;
            }
            let mut repeat = match number(st.next()) {
                Ok(v) => v,
                Err(err) => return syntax(world, err),
            };
            if repeat == 0 {
                repeat = -1;
            }
            let words: Vec<&str> = st.copied().collect();
            if words.is_empty() {
                return syntax(world, None);
            }
            let id = world.announcements.next_id;
            world.announcements.next_id += 1;
            let auto = kind.is_auto().then_some(AutoState {
                initial: i64::from(init_delay),
                delay: i64::from(delay),
                repeat,
                current_state: repeat,
                generation: 0,
            });
            let a = Announcement {
                id,
                kind,
                content: words.join(" "),
                author: gm_name,
                auto,
                event: None,
            };
            let _ = world.db.send(DbCommand::InsertAnnouncement {
                auto: a.auto.is_some(),
                row: a.row(),
            });
            world.announcements.entries.insert(id, a);
            restart(world, id);
            send_sys_message(
                world,
                client_id,
                "Announcement has been successfully added!",
            );
            list(world, client_id, full, None);
        }
        "edit" => edit(world, client_id, full, gm_name, st.as_slice()),
        "remove" => {
            let id = match number(st.next()) {
                Ok(id) => id,
                Err(err) => {
                    return number_failed(
                        world,
                        client_id,
                        full,
                        "Syntax: //announces remove <announcement id>",
                        err,
                    );
                }
            };
            let text = if delete(world, id) {
                "Announcement has been successfully removed!"
            } else {
                "Announcement does not exist!"
            };
            send_sys_message(world, client_id, text);
            list(world, client_id, full, None);
        }
        "restart" => {
            let Some(token) = st.next() else {
                let autos: Vec<i32> = world
                    .announcements
                    .entries
                    .values()
                    .filter(|a| a.auto.is_some())
                    .map(|a| a.id)
                    .collect();
                for id in autos {
                    restart(world, id);
                }
                send_sys_message(
                    world,
                    client_id,
                    "Auto announcements has been successfully restarted.",
                );
                return;
            };
            let id = match number(Some(token)) {
                Ok(id) => id,
                Err(err) => {
                    return number_failed(
                        world,
                        client_id,
                        full,
                        "Syntax: //announces show <announcement id>",
                        err,
                    );
                }
            };
            let text = match world.announcements.entries.get(&id) {
                Some(a) if a.auto.is_some() => {
                    restart(world, id);
                    "Auto announcement has been successfully restarted."
                }
                Some(_) => "This option has effect only on auto announcements!",
                None => "Announcement does not exist!",
            };
            send_sys_message(world, client_id, text);
        }
        "show" => {
            let id = match number(st.next()) {
                Ok(id) => id,
                Err(err) => {
                    return number_failed(
                        world,
                        client_id,
                        full,
                        "Syntax: //announces show <announcement id>",
                        err,
                    );
                }
            };
            if let Some(a) = world.announcements.entries.get(&id) {
                let html = fill_page(admin_html(world, client_id, "announces-show.htm"), a);
                crate::game_loop::community_board::send_cb_html(world, client_id, &html);
                return;
            }
            send_sys_message(world, client_id, "Announcement does not exist!");
            list(world, client_id, full, None);
        }
        "list" => list(world, client_id, full, st.next().copied()),
        _ => {}
    }
}

/// `//announces edit <id> [<type> <initial> <delay> <repeat> [text]]`.
fn edit(world: &mut World, client_id: u32, full: &str, gm_name: String, args: &[&str]) {
    let mut st = args.iter();
    let id = match number(st.next()) {
        Ok(id) => id,
        Err(err) => {
            return number_failed(world, client_id, full, "Syntax: //announces edit <id>", err);
        }
    };
    let Some(current) = world.announcements.entries.get(&id).map(|a| a.kind) else {
        send_sys_message(world, client_id, "Announcement does not exist!");
        return;
    };
    let Some(type_token) = st.next() else {
        let a = &world.announcements.entries[&id];
        let html = fill_page(admin_html(world, client_id, "announces-edit.htm"), a);
        crate::game_loop::community_board::send_cb_html(world, client_id, &html);
        return;
    };
    let kind = AnnouncementType::find_by_name(type_token);
    match current {
        AnnouncementType::AutoNormal | AnnouncementType::AutoCritical if !kind.is_auto() => {
            send_sys_message(
                world,
                client_id,
                "Announce type can be changed only to AUTO_NORMAL or AUTO_CRITICAL!",
            );
            return;
        }
        AnnouncementType::Normal | AnnouncementType::Critical
            if !matches!(kind, AnnouncementType::Normal | AnnouncementType::Critical) =>
        {
            send_sys_message(
                world,
                client_id,
                "Announce type can be changed only to NORMAL or CRITICAL!",
            );
            return;
        }
        _ => {}
    }
    let syntax = |world: &World, err| number_failed(world, client_id, full, ADD_SYNTAX, err);
    let init_delay = match number(st.next()) {
        Ok(v) => v,
        Err(err) => return syntax(world, err),
    };
    let delay = match number(st.next()) {
        Ok(v) => v,
        Err(err) => return syntax(world, err),
    };
    if delay < 10 && kind.is_auto() {
        send_sys_message(world, client_id, "Delay cannot be less then 10 seconds!");
        return;
    }
    let mut repeat = match number(st.next()) {
        Ok(v) => v,
        Err(err) => return syntax(world, err),
    };
    if repeat == 0 {
        repeat = -1;
    }
    let words: Vec<&str> = st.copied().collect();
    let a = world
        .announcements
        .entries
        .get_mut(&id)
        .expect("checked above");
    if a.event.is_some() {
        // `EventAnnouncement.setType` throws, out of the handler.
        crate::game_loop::admin::handler_exception(
            world,
            client_id,
            full,
            "java.lang.UnsupportedOperationException",
        );
        return;
    }
    if !words.is_empty() {
        a.content = words.join(" ");
    }
    a.kind = kind;
    a.author = gm_name;
    if let Some(auto) = a.auto.as_mut() {
        auto.initial = i64::from(init_delay.wrapping_mul(1000));
        auto.delay = i64::from(delay.wrapping_mul(1000));
        auto.repeat = repeat;
    }
    let cmd = DbCommand::UpdateAnnouncement {
        auto: a.auto.is_some(),
        row: a.row(),
    };
    let _ = world.db.send(cmd);
    send_sys_message(
        world,
        client_id,
        "Announcement has been successfully edited!",
    );
    list(world, client_id, full, None);
}

/// `//announces list [page=<n>]`: eight to a page.
fn list(world: &World, client_id: u32, full: &str, page_token: Option<&str>) {
    const PER_PAGE: usize = 8;
    const BYPASS: &str = "bypass admin_announces list";
    let mut page = 0;
    if let Some(token) = page_token.map(|t| t.replace("page=", ""))
        && is_numeric(&token)
    {
        match token.parse::<i32>() {
            Ok(p) => page = p,
            Err(_) => {
                return number_failed(world, client_id, full, "", Some(&token));
            }
        }
    }
    let all: Vec<&Announcement> = world.announcements.entries.values().collect();
    let pages = all.len().div_ceil(PER_PAGE) as i32;
    // `PageBuilder`: the page floored at 0, clamped past the end only after
    // the strip is drawn.
    let page = page.max(0);
    let pager = if pages > 1 {
        crate::game_loop::admin::spawn::next_prev_pager(BYPASS, page, pages - 1)
    } else {
        String::new()
    };
    let current = if page > pages { pages - 1 } else { page };
    let start = (PER_PAGE as i32 * current).max(0) as usize;
    let button = |action: &str, value: &str| {
        format!(
            "<td width=60><button action=\"{action}\" value=\"{value}\" width=\"60\" height=\"21\" back=\"L2UI_CT1.Button_DF_Down\" fore=\"L2UI_CT1.Button_DF\"></td>"
        )
    };
    let mut body = String::new();
    for a in all.iter().skip(start).take(PER_PAGE) {
        body.push_str("<tr><td width=5></td>");
        body.push_str(&format!("<td width=80>{}</td>", a.id));
        body.push_str(&format!("<td width=100>{}</td>", a.kind.name()));
        body.push_str(&format!("<td width=100>{}</td>", a.author));
        if a.kind.is_auto() {
            body.push_str(&button(
                &format!("bypass -h admin_announces restart {}", a.id),
                "Restart",
            ));
        } else {
            body.push_str(&button("", ""));
        }
        body.push_str(&button(
            &format!("bypass -h admin_announces show {}", a.id),
            "Show",
        ));
        if a.kind == AnnouncementType::Event {
            body.push_str("<td width=60></td>");
        } else {
            body.push_str(&button(
                &format!("bypass -h admin_announces edit {}", a.id),
                "Edit",
            ));
        }
        body.push_str(&button(
            &format!("bypass -h admin_announces remove {}", a.id),
            "Remove",
        ));
        body.push_str("<td width=5></td></tr>");
    }
    let html = admin_html(world, client_id, "announces-list.htm")
        .replace("%pages%", &pager)
        .replace("%announcements%", &body);
    crate::game_loop::community_board::send_cb_html(world, client_id, &html);
}

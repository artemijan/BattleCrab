//! `AdminAnnouncements`: `//announce`, `//announce_crit`, `//announce_screen`
//! and the `//announces` pages over the announcements table
//! ([`crate::game_loop::upkeep::announcements`]).

use super::menu::show_admin_html;
use crate::game_loop::community_board::send_cb_html;
use crate::game_loop::helpers::send_message;
use crate::game_loop::upkeep::announcements::{self as table, Kind};
use crate::game_loop::world::World;
use commons::number::ToNumber;
use network::server_packets;
use std::fmt::Write as _;

const ADD_SYNTAX: &str = "Syntax: //announces add <type> <delay> <repeat> <text>";
const PER_PAGE: usize = 8;

/// `//announce`, `//announce_crit` and `//announce_screen <text>`: to every
/// player, then the GM menu again.
pub(super) fn announce(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    args: &[&str],
    cmd: &str,
) {
    if args.is_empty() {
        send_message(
            world,
            client_id,
            "Syntax: //announce <text to announce here>",
        );
        return;
    }
    let text = args.join(" ");
    if cmd == "admin_announce_screen" {
        let packet = server_packets::ex_show_screen_message(&text, 2, 10_000);
        world.broadcast_to_all_online(&packet);
    } else {
        let text = super::gm_util::with_announcer_name(world, object_id, text);
        let chat = if cmd == "admin_announce_crit" {
            data::enums::ChatType::CriticalAnnounce
        } else {
            data::enums::ChatType::Announcement
        };
        let say = server_packets::creature_say(0, chat, "", &text, None);
        world.broadcast_to_all_online(&say);
        crate::game_loop::social::chat::snoop::mirror_say_to_all_online(world, &say);
    }
    show_admin_html(world, client_id, "gm_menu.htm");
}

/// `StringUtil.isNumeric`: digits only.
fn numeric(token: Option<&&str>) -> Option<i64> {
    let t = token?;
    if t.is_empty() || !t.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    t.parse().ok()
}

/// `//announces <add|edit|remove|restart|show|list> ...`.
pub(super) fn announces(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    let rest = args.get(1..).unwrap_or(&[]);
    match args.first().copied() {
        Some("add") => add(world, client_id, object_id, rest),
        Some("edit") => edit(world, client_id, object_id, rest),
        Some("remove") => {
            let Some(id) = numeric(rest.first()) else {
                send_message(
                    world,
                    client_id,
                    "Syntax: //announces remove <announcement id>",
                );
                return;
            };
            let done = i32::try_from(id).is_ok_and(|id| table::delete(world, id));
            send_message(
                world,
                client_id,
                if done {
                    "Announcement has been successfully removed!"
                } else {
                    "Announcement does not exist!"
                },
            );
            list(world, client_id, &[]);
        }
        Some("restart") => restart(world, client_id, rest),
        Some("show") => show(world, client_id, rest),
        Some("list") => list(world, client_id, rest),
        _ => {}
    }
}

/// The type, initial delay, delay and repeat of an add or an edit, the
/// delays given in seconds and kept in milliseconds; `None` once a message
/// has been sent.
fn timing(world: &World, client_id: u32, args: &[&str]) -> Option<(Kind, i64, i64, i32)> {
    let kind = Kind::from_name(args.first()?);
    let syntax = || send_message(world, client_id, ADD_SYNTAX);
    // In milliseconds, and refused when that is past an i64.
    let millis = |at: usize| numeric(args.get(at)).and_then(|secs| secs.checked_mul(1000));
    let Some(initial) = millis(1) else {
        syntax();
        return None;
    };
    let Some(delay) = millis(2) else {
        syntax();
        return None;
    };
    if delay < 10_000 && kind.is_auto() {
        send_message(world, client_id, "Delay cannot be less then 10 seconds!");
        return None;
    }
    let Some(repeat) = numeric(args.get(3)).and_then(|r| i32::try_from(r).ok()) else {
        syntax();
        return None;
    };
    let repeat = if repeat == 0 { -1 } else { repeat };
    Some((kind, initial, delay, repeat))
}

fn add(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    if args.is_empty() {
        send_page(world, client_id, "announces-add.htm", None);
        return;
    }
    let Some((kind, initial, delay, repeat)) = timing(world, client_id, args) else {
        return;
    };
    if args.len() < 5 {
        send_message(world, client_id, ADD_SYNTAX);
        return;
    }
    let content = args[4..].join(" ");
    let author = crate::game_loop::helpers::player_name_or_empty(world, object_id);
    let (initial, delay, repeat) = if kind.is_auto() {
        (initial, delay, repeat)
    } else {
        (0, 0, 0)
    };
    table::add(world, kind, content, author, initial, delay, repeat);
    send_message(
        world,
        client_id,
        "Announcement has been successfully added!",
    );
    list(world, client_id, &[]);
}

fn edit(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    let Some(id) = numeric(args.first()).and_then(|i| i32::try_from(i).ok()) else {
        send_message(world, client_id, "Syntax: //announces edit <id>");
        return;
    };
    let Some(old) = world.announcements.by_id.get(&id).map(|a| a.kind) else {
        send_message(world, client_id, "Announcement does not exist!");
        return;
    };
    if args.len() == 1 {
        send_page(world, client_id, "announces-edit.htm", Some(id));
        return;
    }
    let kind = Kind::from_name(args[1]);
    if old.is_auto() && !kind.is_auto() {
        send_message(
            world,
            client_id,
            "Announce type can be changed only to AUTO_NORMAL or AUTO_CRITICAL!",
        );
        return;
    }
    if matches!(old, Kind::Normal | Kind::Critical)
        && !matches!(kind, Kind::Normal | Kind::Critical)
    {
        send_message(
            world,
            client_id,
            "Announce type can be changed only to NORMAL or CRITICAL!",
        );
        return;
    }
    let Some((kind, initial, delay, repeat)) = timing(world, client_id, &args[1..]) else {
        return;
    };
    let content = args.get(5..).map_or_default(|c| c.join(" "));
    let author = crate::game_loop::helpers::player_name_or_empty(world, object_id);
    let Some(a) = world.announcements.by_id.get_mut(&id) else {
        return;
    };
    a.kind = kind;
    if !content.is_empty() {
        a.content = content;
    }
    a.author = author;
    if kind.is_auto() {
        a.initial = initial;
        a.delay = delay;
        a.repeat = repeat;
    }
    table::update(world, id);
    send_message(
        world,
        client_id,
        "Announcement has been successfully edited!",
    );
    list(world, client_id, &[]);
}

/// The announcement id a subcommand names; the usage line without one.
fn announcement_id(world: &World, client_id: u32, args: &[&str]) -> Option<i32> {
    let id = numeric(args.first()).and_then(|i| i32::try_from(i).ok());
    if id.is_none() {
        send_message(
            world,
            client_id,
            "Syntax: //announces show <announcement id>",
        );
    }
    id
}

fn restart(world: &mut World, client_id: u32, args: &[&str]) {
    if args.is_empty() {
        let autos: Vec<i32> = world
            .announcements
            .by_id
            .values()
            .filter(|a| a.kind.is_auto())
            .map(|a| a.id)
            .collect();
        for id in autos {
            table::restart(world, id);
        }
        send_message(
            world,
            client_id,
            "Auto announcements has been successfully restarted.",
        );
        return;
    }
    let Some(id) = announcement_id(world, client_id, args) else {
        return;
    };
    match world.announcements.by_id.get(&id).map(|a| a.kind.is_auto()) {
        Some(true) => {
            table::restart(world, id);
            send_message(
                world,
                client_id,
                "Auto announcement has been successfully restarted.",
            );
        }
        Some(false) => send_message(
            world,
            client_id,
            "This option has effect only on auto announcements!",
        ),
        None => send_message(world, client_id, "Announcement does not exist!"),
    }
}

fn show(world: &mut World, client_id: u32, args: &[&str]) {
    let Some(id) = announcement_id(world, client_id, args) else {
        return;
    };
    if world.announcements.by_id.contains_key(&id) {
        send_page(world, client_id, "announces-show.htm", Some(id));
        return;
    }
    send_message(world, client_id, "Announcement does not exist!");
    list(world, client_id, &[]);
}

/// The add, edit and show pages, filled in as Java does. F272: the show
/// page's Restart button reads `%id` without its closing `%`; it is filled
/// in too, so the button restarts the announcement shown.
fn send_page(world: &World, client_id: u32, page: &str, id: Option<i32>) {
    let path = format!("{}data/html/admin/{page}", world.data.root);
    let Some(mut html) = crate::game_loop::helpers::read_htm_for_client(world, client_id, &path)
    else {
        return;
    };
    if let Some(a) = id.and_then(|id| world.announcements.by_id.get(&id)) {
        let (initial, delay, repeat) = if a.kind.is_auto() {
            (
                (a.initial / 1000).to_string(),
                (a.delay / 1000).to_string(),
                a.repeat.to_string(),
            )
        } else {
            ("0".into(), "0".into(), "0".into())
        };
        html = html
            .replace("%id%", &a.id.to_string())
            .replace("%id\"", &format!("{}\"", a.id))
            .replace("%type%", a.kind.name())
            .replace("%initial%", &initial)
            .replace("%delay%", &delay)
            .replace("%repeat%", &repeat)
            .replace("%author%", &a.author)
            .replace("%content%", &a.content);
    }
    send_cb_html(world, client_id, &html);
}

/// `//announces list [page=]<n>`: eight to a page on the community board.
fn list(world: &mut World, client_id: u32, args: &[&str]) {
    let page = args
        .first()
        .map(|t| t.replace("page=", ""))
        .and_then(|t| numeric(Some(&t.as_str())))
        .unwrap_or(0)
        .to_usize();
    let path = format!("{}data/html/admin/announces-list.htm", world.data.root);
    let Some(html) = crate::game_loop::helpers::read_htm_for_client(world, client_id, &path) else {
        return;
    };
    let all: Vec<_> = world.announcements.by_id.values().collect();
    let pages = all.len().div_ceil(PER_PAGE).max(1);
    let page = page.min(pages - 1);
    let button = |action: String, label: &str| {
        format!(
            "<td width=60><button action=\"{action}\" value=\"{label}\" width=\"60\" height=\"21\" back=\"L2UI_CT1.Button_DF_Down\" fore=\"L2UI_CT1.Button_DF\"></td>"
        )
    };
    let mut body = String::new();
    for a in all.iter().skip(page * PER_PAGE).take(PER_PAGE) {
        body.push_str("<tr><td width=5></td>");
        let _ = write!(
            body,
            "<td width=80>{}</td><td width=100>{}</td><td width=100>{}</td>",
            a.id,
            a.kind.name(),
            a.author
        );
        if a.kind.is_auto() {
            body.push_str(&button(
                format!("bypass -h admin_announces restart {}", a.id),
                "Restart",
            ));
        } else {
            body.push_str(&button(String::new(), ""));
        }
        body.push_str(&button(
            format!("bypass -h admin_announces show {}", a.id),
            "Show",
        ));
        if a.kind == Kind::Event {
            body.push_str("<td width=60></td>");
        } else {
            body.push_str(&button(
                format!("bypass -h admin_announces edit {}", a.id),
                "Edit",
            ));
        }
        body.push_str(&button(
            format!("bypass -h admin_announces remove {}", a.id),
            "Remove",
        ));
        body.push_str("<td width=5></td></tr>");
    }
    let page_links = super::spawn::next_prev_pager(
        "bypass admin_announces list",
        page.to_i32(),
        pages.to_i32(),
        " page=",
    );
    let html = html
        .replace("%pages%", &page_links)
        .replace("%announcements%", &body);
    send_cb_html(world, client_id, &html);
}

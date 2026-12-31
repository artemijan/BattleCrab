//! The online character list and the find-by-name and find-by-account
//! searches.

use crate::game_loop::admin::lookup::find_online_player;
use crate::game_loop::helpers;
use crate::game_loop::helpers::send_message;
use commons::number::ToNumber;

use data::model::Player;

use crate::game_loop::world::World;

/// Java `World.getPlayers()`: every player object, offline shops included,
/// name-sorted for a stable listing. (Java sorts by `getUptime`; the port
/// keeps no login stamp, so the order is by name.)
pub(in crate::game_loop::admin) fn online_players(world: &World) -> Vec<i32> {
    let mut ids: Vec<i32> = world
        .in_game_player_oids()
        .chain(world.offline_traders.keys().copied())
        .collect();
    ids.sort_by_key(|oid| {
        world
            .objects
            .get_component::<Player>(oid)
            .map_or_default(|p| p.name.clone())
    });
    ids.dedup();
    ids
}

/// `ClassListData.getClass(id).getClassName()`, the id itself if the table
/// lacks it.
pub(in crate::game_loop::admin) fn class_name(world: &World, class_id: i32) -> String {
    world
        .data
        .class_list
        .class_name(class_id)
        .map_or_else(|| class_id.to_string(), str::to_string)
}

/// One `charlist`/`charfind`/`ipfind` table row: a name link to
/// `admin_character_info` (greyed for an offline shop), class name, level.
pub(in crate::game_loop::admin) fn char_row(world: &World, p: &Player) -> String {
    let shown = if crate::game_loop::commerce::offline_trade::is_offline_trader(world, p.object_id)
    {
        format!("<font color=\"808080\">{}</font>", p.name)
    } else {
        p.name.clone()
    };
    format!(
        "<tr><td width=80><a action=\"bypass -h admin_character_info {}\">{shown}</a></td><td width=110>{}</td><td width=40>{}</td></tr>",
        p.name,
        class_name(world, p.class_id),
        p.level
    )
}

/// `//character_list` and `//show_characters <page>` (`substring(22)`, a
/// `page=` prefix stripped): the paginated roster on `charlist.htm`, 20 a
/// page (Java `listCharacters`). `//show_characters` without a page is the
/// usage line; a page that is not a number is Java's uncaught
/// `NumberFormatException` — nothing.
pub(in crate::game_loop::admin) fn admin_show_characters(
    world: &mut World,
    client_id: u32,
    full: &str,
) {
    let Some(val) = full.get(22..) else {
        send_message(world, client_id, "Usage: //show_characters <page_number>");
        return;
    };
    let Ok(page) = val.replace("page=", "").parse::<i32>() else {
        return;
    };
    admin_character_list(world, client_id, page);
}

/// Java `listCharacters(activeChar, page)`, through `PageBuilder`: a page past
/// the end shows the last one, and the pager only appears past one page.
pub(in crate::game_loop::admin) fn admin_character_list(
    world: &mut World,
    client_id: u32,
    page: i32,
) {
    const PER_PAGE: usize = 20;
    let ids = online_players(world);
    let pages = ids.len().div_ceil(PER_PAGE).to_i32();
    let page = page.clamp(0, (pages - 1).max(0)).to_usize();
    let players: String = ids
        .iter()
        .skip(page * PER_PAGE)
        .take(PER_PAGE)
        .filter_map(|oid| world.objects.get_component::<Player>(oid))
        .map(|p| char_row(world, p))
        .collect();
    let pages_block = if pages > 1 {
        format!(
            "<table width=280 cellspacing=0><tr>{}</tr></table>",
            crate::game_loop::admin::spawn::next_prev_pager(
                "bypass -h admin_show_characters",
                page.to_i32(),
                pages,
                " page="
            )
        )
    } else {
        String::new()
    };
    crate::game_loop::admin::menu::show_admin_html_replace(
        world,
        client_id,
        "charlist.htm",
        &[("players", players), ("pages", pages_block)],
    );
}

/// `//find_character <name>` (`substring(21)`) — case-insensitive substring
/// match on `charfind.htm`, at most 21 rows (Java `findCharacter`).
///
/// The main menu's "Find" button is `admin_find_character $qbox`, so an empty
/// quick box arrives with no argument and [`crate::game_loop::admin::quick_box_player_name`]
/// stands the targeted player in for the missing name. With nothing targeted
/// this keeps Java's usage line + full character list.
pub(in crate::game_loop::admin) fn admin_find_character(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    full: &str,
) {
    let typed: Vec<&str> = full.get(21..).map_or(Vec::new(), |s| vec![s]);
    let Some(needle) =
        crate::game_loop::admin::lookup::quick_box_player_name(world, object_id, &typed)
    else {
        send_message(world, client_id, "Usage: //find_character <character_name>");
        admin_character_list(world, client_id, 0);
        return;
    };
    let mut rows = String::new();
    let mut found = 0;
    for oid in online_players(world) {
        let Some(p) = world.objects.get_component::<Player>(&oid) else {
            continue;
        };
        if p.name.to_lowercase().contains(&needle) {
            rows.push_str(&char_row(world, p));
            found += 1;
        }
        if found > 20 {
            break;
        }
    }
    let (number, end) = match found {
        0 => ("0".to_string(), "s. Please try again."),
        n if n > 20 => (
            " more than 20".to_string(),
            "s.<br>Please refine your search to see all of the results.",
        ),
        1 => ("1".to_string(), "."),
        n => (n.to_string(), "s."),
    };
    crate::game_loop::admin::menu::show_admin_html_replace(
        world,
        client_id,
        "charfind.htm",
        &[
            ("results", rows),
            ("number", number),
            ("end", end.to_string()),
        ],
    );
}

/// `//find_account <name>` (`substring(19)`) — the named online player's
/// account and every character on it (`getAccountChars`, offline ones
/// included) on `accountinfo.htm`. An unknown name is Java's caught
/// exception: the usage line and the character list.
pub(in crate::game_loop::admin) fn admin_find_account(
    world: &mut World,
    client_id: u32,
    full: &str,
) {
    let Some((name, target)) = full
        .get(19..)
        .and_then(|name| find_online_player(world, name).map(|t| (name, t)))
    else {
        send_message(world, client_id, "Usage: //find_account <player_name>");
        admin_character_list(world, client_id, 0);
        return;
    };
    let Some(account) = world
        .objects
        .get_component::<Player>(&target)
        .map(|p| p.account.clone())
    else {
        return;
    };
    // `Player.getAccountChars()`: the account's other characters, as the
    // session read them at login.
    let mut chars: Vec<(i32, String)> = helpers::client_for_player(world, target)
        .and_then(|cid| match world.clients.get(&cid) {
            Some(crate::game_loop::session::ClientSession::InGame(s)) => {
                Some(s.account_chars().to_vec())
            }
            _ => None,
        })
        .unwrap_or_default();
    chars.sort();
    let characters = chars
        .into_iter()
        .map(|(_, n)| n)
        .collect::<Vec<_>>()
        .join("<br1>");
    crate::game_loop::admin::menu::show_admin_html_replace(
        world,
        client_id,
        "accountinfo.htm",
        &[
            ("account", helpers::html_text(&account)),
            ("player", name.to_string()),
            ("characters", characters),
        ],
    );
}

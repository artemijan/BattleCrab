//! `AdminAdmin` — the `//admin` GM menu. Port of `AdminAdmin.showMainPage`:
//! `admin_admin` / `admin_admin1..7` open the admin HTML panels. The panels'
//! buttons fire `bypass admin_…`, which the `admin_` bypass path routes back
//! through [`use_admin_command`](super::use_admin_command) into the ordinary
//! handlers — so the menu drives the same commands the `//` bar does.

use crate::game_loop::helpers::send_to_client;
use crate::game_loop::world::World;
use commons::number::ToNumber;
use network::server_packets;

/// `AdminAdmin.showMainPage`: `mode = parseInt(command.substring(11))` (the
/// digit after `admin_admin`), switch 1..7 → menu page, default `main`.
#[expect(
    clippy::match_same_arms,
    reason = "one row per case of the Java switch, whose default is page 1 too"
)]
pub(super) fn admin_admin(world: &mut World, client_id: u32, command: &str) {
    // `command.substring(11)` — "admin_admin" is exactly 11 chars, so this is
    // the trailing digit ("" for the bare `admin_admin`, which falls through to
    // `main`, matching Java's parseInt-throws → mode 0 default).
    let filename = match command.get(11..).and_then(|s| s.trim().parse::<i32>().ok()) {
        Some(1) => "main",
        Some(2) => "game",
        Some(3) => "effects",
        Some(4) => "server",
        Some(5) => "mods",
        Some(6) => "char",
        Some(7) => "gm",
        _ => "main",
    };
    show_admin_html(world, client_id, &format!("{filename}_menu.htm"));
}

/// Java `AdminHtml.showAdminHtml`: serve `data/html/admin/<path>` through a
/// `NpcHtmlMessage(0, 1)` (not NPC-scoped; item id 1 keeps the window open
/// when its bypass buttons are clicked, so the GM menu stays up across
/// commands that send no html back). A missing file shows the retail "text is
/// missing" placeholder rather than nothing.
pub(super) fn show_admin_html(world: &World, client_id: u32, path: &str) {
    show_admin_html_replace(world, client_id, path, &[]);
}

/// A list page: `rows` fills its own token and `page_links` the `%pages%` one,
/// empty when the list has no strip.
pub(super) fn show_paged_list(
    world: &World,
    client_id: u32,
    path: &str,
    rows: (&str, String),
    page_links: Option<String>,
) {
    let pages = ("pages", page_links.unwrap_or_default());
    show_admin_html_replace(world, client_id, path, &[rows, pages]);
}

/// As [`show_admin_html`] but substitutes `%token%` placeholders first (Java
/// `NpcHtmlMessage.replace`). Each `(token, value)` replaces every `%token%`.
pub(crate) fn show_admin_html_replace(
    world: &World,
    client_id: u32,
    path: &str,
    replacements: &[(&str, String)],
) {
    let full = format!("{}data/html/admin/{path}", world.data.root);
    let mut content = crate::game_loop::helpers::read_htm_for_client(world, client_id, &full)
        .unwrap_or_else(|| {
            format!("<html><body>My text is missing:<br>data/html/admin/{path}</body></html>")
        });
    if path.starts_with("setclass/") {
        content = without_hidden_classes(world, &content);
    }
    for (token, value) in replacements {
        content = content.replace(&format!("%{token}%"), value);
    }
    send_to_client(
        world,
        client_id,
        server_packets::npc_html_message_item(0, 1, &content),
    );
}

/// `PlayerClass.level()` of an awakened class.
const AWAKENED_CLASS_LEVEL: i32 = 4;

/// Whether the panel's class menus list `class_id`: not a retired class, and
/// an awakened one only while awakening is open. The typed `//setclass <id>`
/// still takes every class. Not in Java.
pub(crate) fn lists_class(world: &World, class_id: i32) -> bool {
    use data::model::class_names::{class_level, is_retired};
    !is_retired(class_id)
        && (world.cfg.character.awakening_enabled || class_level(class_id) < AWAKENED_CLASS_LEVEL)
}

/// A `setclass/` page without the tables that offer only classes the menus
/// don't list. The pages keep each tier in a table of its own.
fn without_hidden_classes(world: &World, page: &str) -> String {
    const OFFER: &str = "admin_setclass ";
    page.split_inclusive("</table>")
        .filter(|table| {
            let mut offers = table
                .match_indices(OFFER)
                .filter_map(|(at, _)| {
                    let id = &table[at + OFFER.len()..];
                    id.split('"').next()?.parse().ok()
                })
                .peekable();
            offers.peek().is_none() || offers.any(|class_id| lists_class(world, class_id))
        })
        .collect()
}

/// Send fully-built admin HTML through the same `NpcHtmlMessage(0, 1)` channel
/// as [`show_admin_html`], for the dynamically-generated listings (spawn-by-level,
/// npc-by-letter) that Java assembles in a `StringBuilder` rather than a file.
pub(super) fn send_admin_html_content(world: &World, client_id: u32, html: &str) {
    send_to_client(
        world,
        client_id,
        server_packets::npc_html_message_item(0, 1, html),
    );
}

/// `AdminHelp`'s paged lists share Java's `PageBuilder` shape: `per_page`
/// rows, a pager only past one page, a page past the end clamped to the last.
///
/// **F159:** Java parses a missing `page=` as page `1`, which is `PageBuilder`'s
/// *second* page (it counts from 0), so a plain `//commands` skips the first
/// five commands. Here no page means the first.
fn help_page(
    world: &World,
    client_id: u32,
    file: &str,
    bypass: &str,
    args: &[&str],
    rows: &[String],
    per_page: usize,
) {
    let page = args
        .first()
        .and_then(|a| a.trim_start_matches("page=").parse::<i32>().ok())
        .unwrap_or(0);
    let pages = rows.len().div_ceil(per_page).to_i32();
    let current = page.clamp(0, (pages - 1).max(0));
    let list: String = rows
        .iter()
        .skip(current.to_usize() * per_page)
        .take(per_page)
        .map(String::as_str)
        .collect();
    let page_links = if pages > 1 {
        format!(
            "<table width=280 cellspacing=0><tr>{}</tr></table>",
            super::spawn::next_prev_pager(bypass, current, pages, " page=")
        )
    } else {
        String::new()
    };
    show_admin_html_replace(
        world,
        client_id,
        file,
        &[("pages", page_links), ("list", list)],
    );
}

/// `//commands [page=N]`: every command of `AdminCommands.xml` in file order,
/// five a page, with its description.
pub(super) fn admin_commands(world: &World, client_id: u32, args: &[&str]) {
    let rows: Vec<String> = world
        .data
        .admin
        .command_rights_in_order()
        .map(|r| {
            format!(
                "<tr><td height=40 width=400><font color=\"LEVEL\">//{}</font></td>\
                 <td height=40 width=400>{}</td></tr>",
                r.command.strip_prefix("admin_").unwrap_or(&r.command),
                r.description
            )
        })
        .collect();
    help_page(
        world,
        client_id,
        "help/commands.htm",
        "bypass -h admin_commands",
        args,
        &rows,
        5,
    );
}

/// `//instancezones [page=N]`: the instance template names of
/// `InstanceNames.xml`, ten a page.
pub(super) fn admin_instancezones(world: &World, client_id: u32, args: &[&str]) {
    let rows: Vec<String> = world
        .data
        .instance_templates
        .template_names()
        .iter()
        .map(|(id, name)| {
            format!("<tr><td width=30 align=left>{id}</td><td width=200>{name}</td></tr>")
        })
        .collect();
    help_page(
        world,
        client_id,
        "help/instancezones.htm",
        "bypass -h admin_instancezones",
        args,
        &rows,
        10,
    );
}

// ---------------------------------------------------------------------------
// `AdminMenu` — the character-management panel (`charmanage.htm`) and the
// buttons on it. Round 18: parsing (`command.substring(n)`), gates, replies and
// the page each command ends on are Java's.
// ---------------------------------------------------------------------------

/// `AdminMenu.showMainPage`.
fn show_char_manage(world: &World, client_id: u32) {
    show_admin_html(world, client_id, "charmanage.htm");
}

/// `AdminMenu.teleportCharacter`: tell the player, teleport him with Java's
/// random offset, and put the panel back up. A null player only redraws.
fn menu_teleport_character(
    world: &mut World,
    client_id: u32,
    player: Option<i32>,
    (x, y, z): (i32, i32, i32),
    message: &str,
) {
    if let Some(player) = player {
        if let Some(cid) = crate::game_loop::helpers::client_for_player(world, player) {
            crate::game_loop::helpers::send_message(world, cid, message);
        }
        crate::game_loop::combat::death::teleport_player_scattered(world, player, x, y, z);
    }
    show_char_manage(world, client_id);
}

fn gm_spot(world: &World, object_id: i32) -> Option<(i32, i32, i32)> {
    crate::game_loop::space::position::maybe_position(world, object_id).map(|p| (p.x, p.y, p.z))
}

/// `//char_manage` — the panel itself.
pub(super) fn admin_char_manage(world: &World, client_id: u32) {
    show_char_manage(world, client_id);
}

/// `//teleport_character_to_menu <name> <x> <y> <z>` — exactly five parts, or
/// only the panel. A coordinate that is not a number throws out of Java's
/// handler before the panel is drawn: nothing.
pub(super) fn admin_teleport_character_to_menu(world: &mut World, client_id: u32, full: &str) {
    let data: Vec<&str> = full.split(' ').collect();
    if data.len() == 5 {
        let player = super::lookup::find_online_player(world, data[1]);
        let (Ok(x), Ok(y), Ok(z)) = (data[2].parse(), data[3].parse(), data[4].parse()) else {
            return;
        };
        if !crate::game_loop::space::position::reported::in_world((x, y, z)) {
            return;
        }
        if player.is_some() {
            menu_teleport_character(
                world,
                client_id,
                player,
                (x, y, z),
                "Admin is teleporting you.",
            );
        }
    }
    show_char_manage(world, client_id);
}

/// `//recall_char_menu <name>` (`substring(23)`) — bring the player to the GM,
/// then clear the GM's target.
pub(super) fn admin_recall_char_menu(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    full: &str,
) {
    let Some(name) = full.get(23..) else {
        return;
    };
    let player = super::lookup::find_online_player(world, name);
    let Some(spot) = gm_spot(world, object_id) else {
        return;
    };
    menu_teleport_character(world, client_id, player, spot, "Admin is teleporting you.");
    super::target::set_target(world, client_id, object_id, None);
}

/// The online player a group recall names, from byte `name_at` of the command
/// on, and the GM's own spot. A command with no name gets the usage line, an
/// unknown name `INVALID_TARGET`.
fn recalled_player(
    world: &World,
    client_id: u32,
    object_id: i32,
    full: &str,
    name_at: usize,
    usage: &str,
) -> Option<(i32, (i32, i32, i32))> {
    if full.len() < name_at {
        crate::game_loop::helpers::send_message(world, client_id, usage);
        return None;
    }
    let Some(player) = full
        .get(name_at..)
        .and_then(|name| super::lookup::find_online_player(world, name))
    else {
        crate::game_loop::helpers::send_sm_bare_to_client(
            world,
            client_id,
            network::server_packets::sm_ids::INVALID_TARGET,
        );
        return None;
    };
    Some((player, gm_spot(world, object_id)?))
}

/// `//recall_party_menu <name>` (`substring(24)`) — the player's whole party
/// to the GM; a partyless player comes alone.
pub(super) fn admin_recall_party_menu(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    full: &str,
) {
    use crate::game_loop::helpers::send_message;
    let usage = "Usage: //recall_party_menu <playerName>";
    let Some((player, spot)) = recalled_player(world, client_id, object_id, full, 24, usage) else {
        return;
    };
    let party = crate::game_loop::party::party_members(world, player);
    let Some(members) = party else {
        send_message(world, client_id, "Player is not in party.");
        menu_teleport_character(
            world,
            client_id,
            Some(player),
            spot,
            "Admin is teleporting you.",
        );
        return;
    };
    for &member in &members {
        menu_teleport_character(
            world,
            client_id,
            Some(member),
            spot,
            "Your party is being teleported by an Admin.",
        );
    }
    let leader = members
        .first()
        .map_or_default(|&l| crate::game_loop::helpers::player_name_or_empty(world, l));
    send_message(
        world,
        client_id,
        &format!(
            "You have teleported the party of {leader} ({} members).",
            members.len()
        ),
    );
}

/// `//recall_clan_menu <name>` (`substring(23)`) — the player's online clan
/// members to the GM; a clanless player comes alone.
pub(super) fn admin_recall_clan_menu(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    full: &str,
) {
    use crate::game_loop::helpers::send_message;
    let usage = "Usage: //recall_clan_menu <playerName>";
    let Some((player, spot)) = recalled_player(world, client_id, object_id, full, 23, usage) else {
        return;
    };
    let Some(clan_id) = super::clans::clan_of(world, player) else {
        send_message(world, client_id, "Player is not in a clan.");
        menu_teleport_character(
            world,
            client_id,
            Some(player),
            spot,
            "Admin is teleporting you.",
        );
        return;
    };
    let members = crate::game_loop::clans::clan_skills::online_members(world, clan_id);
    for &member in &members {
        menu_teleport_character(
            world,
            client_id,
            Some(member),
            spot,
            "Your clan is being teleported by an Admin.",
        );
    }
    let clan_name = world.clans.get(&clan_id).map_or_default(|c| c.name.clone());
    send_message(
        world,
        client_id,
        &format!(
            "You have teleported the clan \"{clan_name}\" ({} members).",
            members.len()
        ),
    );
}

/// `//goto_char_menu <name>` (`substring(21)`) — the GM to the named player
/// (Java `teleportToCharacter`): not online is `THAT_PLAYER_IS_NOT_CURRENTLY_
/// ONLINE` with no page; yourself is `YOU_CANNOT_USE_THIS_ON_YOURSELF`.
pub(super) fn admin_goto_char_menu(world: &mut World, client_id: u32, object_id: i32, full: &str) {
    use network::server_packets::sm_ids;
    let Some(name) = full.get(21..) else {
        return;
    };
    let Some(player) = super::lookup::find_online_player(world, name) else {
        crate::game_loop::helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::THAT_PLAYER_IS_NOT_CURRENTLY_ONLINE,
        );
        return;
    };
    if player == object_id {
        crate::game_loop::helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::YOU_CANNOT_USE_THIS_ON_YOURSELF,
        );
    } else if let Some((x, y, z)) = gm_spot(world, player) {
        crate::game_loop::combat::death::teleport_player_scattered(world, object_id, x, y, z);
        let target_name = crate::game_loop::helpers::player_name_or_empty(world, player);
        crate::game_loop::helpers::send_message(
            world,
            client_id,
            &format!("You're teleporting yourself to character {target_name}"),
        );
    }
    show_char_manage(world, client_id);
}

/// `//kill_menu` (the bare command only — `command.equals`) — kill the
/// target: `charmanage.htm` after a player, `main_menu.htm` otherwise. No
/// target at all throws in Java (nothing); a non-creature is
/// `INVALID_TARGET`.
pub(super) fn admin_kill_menu(world: &mut World, client_id: u32, object_id: i32, full: &str) {
    if !full.trim().eq_ignore_ascii_case("admin_kill_menu") {
        return;
    }
    let Some(target) = super::target::current(world, object_id) else {
        return;
    };
    let creature = world
        .objects
        .has_component::<data::model::components::stats::Vitals>(&target);
    let mut file = "main_menu.htm";
    if creature {
        if world.objects.has_component::<data::model::Player>(&target) {
            file = "charmanage.htm";
        }
        super::vitals::kill_creature(world, target, object_id, false);
    } else {
        crate::game_loop::helpers::send_sm_bare_to_client(
            world,
            client_id,
            network::server_packets::sm_ids::INVALID_TARGET,
        );
    }
    show_admin_html(world, client_id, file);
}

/// `//kick_menu <name>` — log the named player out, tell the GM either way,
/// and put the panel back up.
pub(super) fn admin_kick_menu(world: &mut World, client_id: u32, args: &[&str]) {
    if let Some(name) = args.first() {
        let text = match super::lookup::find_online_player(world, name) {
            Some(player) => {
                let shown = crate::game_loop::helpers::player_name_or_empty(world, player);
                crate::game_loop::helpers::disconnect_player(world, player);
                format!("You kicked {shown} from the game.")
            }
            None => format!("Player {name} was not found in the game."),
        };
        crate::game_loop::helpers::send_message(world, client_id, &text);
    }
    show_char_manage(world, client_id);
}

/// `//ban_menu <name…>` / `//unban_menu <name…>` — re-issue the rest of the
/// line as `admin_ban_char` / `admin_unban_char` through the full command path
/// (access check and confirm dialog included, Java's `onCommand(…, true)`),
/// then the panel.
pub(super) fn admin_ban_menu(world: &mut World, client_id: u32, full: &str, unban: bool) {
    let (prefix_len, sub) = if unban {
        (16, "admin_unban_char")
    } else {
        (14, "admin_ban_char")
    };
    if full.split_whitespace().count() > 1
        && let Some(rest) = full.get(prefix_len..)
    {
        super::use_admin_command(world, client_id, &format!("{sub}{rest}"), true);
    }
    show_char_manage(world, client_id);
}

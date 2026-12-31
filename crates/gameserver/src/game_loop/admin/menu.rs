use crate::game_loop::helpers::send_to_client;
use crate::game_loop::world::World;
use commons::number::ToNumber;
use network::server_packets;

#[expect(
    clippy::match_same_arms,
    reason = "one row per case of the Java switch, whose default is page 1 too"
)]
pub(super) fn admin_admin(world: &mut World, client_id: u32, command: &str) {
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

/// Item id 1 keeps the window open when its bypass buttons are clicked.
pub(super) fn show_admin_html(world: &World, client_id: u32, path: &str) {
    show_admin_html_replace(world, client_id, path, &[]);
}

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

const AWAKENED_CLASS_LEVEL: i32 = 4;

pub(crate) fn lists_class(world: &World, class_id: i32) -> bool {
    use data::model::class_names::{class_level, is_retired};
    !is_retired(class_id)
        && (world.cfg.character.awakening_enabled || class_level(class_id) < AWAKENED_CLASS_LEVEL)
}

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

pub(super) fn send_admin_html_content(world: &World, client_id: u32, html: &str) {
    send_to_client(
        world,
        client_id,
        server_packets::npc_html_message_item(0, 1, html),
    );
}

/// Pages count from 0 and no `page=` means the first.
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

fn show_char_manage(world: &World, client_id: u32) {
    show_admin_html(world, client_id, "charmanage.htm");
}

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

pub(super) fn admin_char_manage(world: &World, client_id: u32) {
    show_char_manage(world, client_id);
}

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

/// Re-issued through the full command path, so the access check and confirm
/// dialog apply.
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

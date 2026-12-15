//! `AdminAdmin` — the `//admin` GM menu. Port of `AdminAdmin.showMainPage`:
//! `admin_admin` / `admin_admin1..7` open the admin HTML panels. The panels'
//! buttons fire `bypass admin_…`, which the `admin_` bypass path routes back
//! through [`use_admin_command`](super::use_admin_command) into the ordinary
//! handlers — so the menu drives the same commands the `//` bar does.

use crate::game_loop::helpers::send_to_client;
use crate::network::server_packets;
use crate::world::World;

/// `AdminAdmin.showMainPage`: `mode = parseInt(command.substring(11))` (the
/// digit after `admin_admin`), switch 1..7 → menu page, default `main`.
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

/// As [`show_admin_html`] but substitutes `%token%` placeholders first (Java
/// `NpcHtmlMessage.replace`). Each `(token, value)` replaces every `%token%`.
pub(super) fn show_admin_html_replace(
    world: &World,
    client_id: u32,
    path: &str,
    replacements: &[(&str, String)],
) {
    let full = format!("{}data/html/admin/{path}", world.data.root);
    let mut content = crate::data::htm_cache::read_htm_for_client(world, client_id, &full)
        .unwrap_or_else(|| {
            format!("<html><body>My text is missing:<br>data/html/admin/{path}</body></html>")
        });
    for (token, value) in replacements {
        content = content.replace(&format!("%{token}%"), value);
    }
    send_to_client(
        world,
        client_id,
        server_packets::npc_html_message_item(0, 1, &content),
    );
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
    let pages = rows.len().div_ceil(per_page) as i32;
    let current = page.clamp(0, (pages - 1).max(0));
    let list: String = rows
        .iter()
        .skip(current as usize * per_page)
        .take(per_page)
        .map(String::as_str)
        .collect();
    let pager = if pages > 1 {
        format!(
            "<table width=280 cellspacing=0><tr>{}</tr></table>",
            super::spawn::next_prev_pager(bypass, current, pages, " page=")
        )
    } else {
        String::new()
    };
    show_admin_html_replace(world, client_id, file, &[("pages", pager), ("list", list)]);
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

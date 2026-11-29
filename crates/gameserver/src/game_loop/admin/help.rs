//! `AdminHelp` — `//help`, `//commands` and `//instancezones`.
//!
//! Java quirks kept:
//! - `//help` is an `equals`: anything after it does nothing.
//! - The page is `Integer.parseInt` of what follows the command's length + 1
//!   with `page=` cut, only when the command contains `page` anywhere; a bad
//!   number is the uncaught `NumberFormatException`.
//! - With no `page`, the page is `1`: the first view is the *second* page
//!   (`PageBuilder` pages count from 0).
//! - `PageBuilder` clamps only a page past `pages`, after the pager is drawn.

use super::spawn::next_prev_pager;
use crate::world::World;

pub(super) fn admin_help(world: &mut World, client_id: u32, full: &str) {
    if full == "admin_help" {
        super::menu::show_admin_html(world, client_id, "help.htm");
    }
}

pub(super) fn admin_commands(world: &mut World, client_id: u32, full: &str) {
    let Some(page) = parse_page(world, client_id, full, 15) else {
        return;
    };
    let rows: Vec<String> = world
        .data
        .admin
        .command_rights()
        .map(|a| {
            format!(
                "<tr><td height=40 width=400><font color=\"LEVEL\">//{}</font></td><td height=40 width=400>{}</td></tr>",
                a.command.get(6..).unwrap_or_default(),
                a.description
            )
        })
        .collect();
    show_paged(
        world,
        client_id,
        &rows,
        5,
        page,
        "bypass -h admin_commands",
        "help/commands.htm",
    );
}

pub(super) fn admin_instancezones(world: &mut World, client_id: u32, full: &str) {
    let Some(page) = parse_page(world, client_id, full, 20) else {
        return;
    };
    let rows: Vec<String> = world
        .data
        .instance_templates
        .template_names()
        .iter()
        .map(|(id, name)| {
            format!("<tr><td width=30 align=left>{id}</td><td width=200>{name}</td></tr>")
        })
        .collect();
    show_paged(
        world,
        client_id,
        &rows,
        10,
        page,
        "bypass -h admin_instancezones",
        "help/instancezones.htm",
    );
}

/// `parseInt(command.contains("page") ? command.substring(n).replace("page=", "") : "1")`.
fn parse_page(world: &World, client_id: u32, full: &str, n: usize) -> Option<i32> {
    if !full.contains("page") {
        return Some(1);
    }
    let token = full.get(n..).unwrap_or_default().replace("page=", "");
    match token.parse::<i32>() {
        Ok(page) => Some(page),
        Err(_) => {
            super::handler_nfe(world, client_id, full, &token);
            None
        }
    }
}

/// `PageBuilder` with `NextPrevPageHandler`, then `%pages%` and `%list%`.
fn show_paged(
    world: &World,
    client_id: u32,
    rows: &[String],
    per_page: usize,
    page: i32,
    bypass: &str,
    file: &str,
) {
    let count = rows.len() as i32;
    let per = per_page as i32;
    let pages = count / per + i32::from(count % per > 0);
    let mut current = page;
    let pager = if pages > 1 {
        next_prev_pager(bypass, current, pages - 1)
    } else {
        String::new()
    };
    if current > pages {
        current = pages - 1;
    }
    let start = (per * current).max(0) as usize;
    let list: String = rows.iter().skip(start).take(per_page).cloned().collect();
    let pages_html = if pages > 1 {
        format!("<table width=280 cellspacing=0><tr>{pager}</tr></table>")
    } else {
        String::new()
    };
    super::menu::show_admin_html_replace(
        world,
        client_id,
        file,
        &[("pages", pages_html), ("list", list)],
    );
}

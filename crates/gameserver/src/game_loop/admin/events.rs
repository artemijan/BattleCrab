//! `AdminEvents`: `//event_menu`, `//event_start <name>`,
//! `//event_stop <name>`, their `_menu` twins and `//event_bypass`, over the
//! event engine's registry ([`events`]). Java looks the name up with
//! `ScriptManager.getScript`, so an unknown or missing name does nothing.

use super::send_message;
use crate::game_loop::events;
use crate::game_loop::world::World;
use std::fmt::Write as _;

/// `AdminEvents.onCommand`.
pub(super) fn admin_events(world: &mut World, client_id: u32, command: &str, args: &[&str]) {
    let name = args.first().copied().unwrap_or("");
    // `if (command.contains("_menu")) showMenu(activeChar);` runs first, and
    // the start/stop below still follow for the `_menu` twins.
    if command.contains("_menu") {
        show_menu(world, client_id);
    }
    let Some(event) = events::EVENTS.iter().find(|e| e.name == name) else {
        return;
    };
    let text = if command.starts_with("admin_event_start") {
        if (event.start)(world) {
            format!("Event {name} started.")
        } else {
            format!("There is problem starting {name} event.")
        }
    } else if command.starts_with("admin_event_stop") {
        if (event.stop)(world) {
            format!("Event {name} stopped.")
        } else {
            format!("There is problem with stoping {name} event.")
        }
    } else {
        // `admin_event_bypass`: `event.eventBypass(player, bypass)`. The one
        // registered event, TvT, answers it with a bare `return false`.
        return;
    };
    send_message(world, client_id, &text);
}

/// `AdminEvents.showMenu`: `gm_events.htm` with a Start/Stop row per event.
fn show_menu(world: &World, client_id: u32) {
    let mut list = String::new();
    for events::Event { name, .. } in events::EVENTS {
        let _ = write!(
            list,
            "<tr><td><font color=\"LEVEL\">{name}:</font></td><br>\
             <td><button value=\"Start\" action=\"bypass -h admin_event_start_menu {name}\" \
             width=80 height=21 back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"></td>\
             <td><button value=\"Stop\" action=\"bypass -h admin_event_stop_menu {name}\" \
             width=80 height=21 back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"></td></tr>"
        );
    }
    super::menu::show_admin_html_replace(world, client_id, "gm_events.htm", &[("LIST", list)]);
}

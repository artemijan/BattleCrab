//! Java `AdminEvents`: `//event_menu`, `//event_start <name>`,
//! `//event_stop <name>` (and their `_menu` forms, which show the menu first)
//! and `//event_bypass <name> <bypass>`, over every event script (a
//! `QuestScript` with `is_event`).

use super::send_sys_message;
use crate::game_loop::quests::dispatch::{EventCall, notify_event};
use crate::world::World;

/// `AdminEvents.onCommand`. An unknown or missing event name does nothing.
pub(super) fn admin_event(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    command: &str,
    args: &[&str],
) {
    let name = args.first().copied().unwrap_or("");
    let bypass = args.get(1).copied().unwrap_or("");
    if command.contains("_menu") {
        show_menu(world, client_id);
    }
    if command.starts_with("admin_event_start") {
        match notify_event(world, client_id, object_id, name, EventCall::Start) {
            Some(true) => send_sys_message(world, client_id, &format!("Event {name} started.")),
            Some(false) => send_sys_message(
                world,
                client_id,
                &format!("There is problem starting {name} event."),
            ),
            None => {}
        }
    } else if command.starts_with("admin_event_stop") {
        match notify_event(world, client_id, object_id, name, EventCall::Stop) {
            Some(true) => send_sys_message(world, client_id, &format!("Event {name} stopped.")),
            Some(false) => send_sys_message(
                world,
                client_id,
                &format!("There is problem with stoping {name} event."),
            ),
            None => {}
        }
    } else if command.starts_with("admin_event_bypass") {
        notify_event(world, client_id, object_id, name, EventCall::Bypass(bypass));
    }
}

/// `AdminEvents.showMenu`: `gm_events.htm` with a Start/Stop row per event.
fn show_menu(world: &World, client_id: u32) {
    let mut list = String::new();
    for script in world.quests.all() {
        if !script.is_event() {
            continue;
        }
        let name = script.name();
        list.push_str(&format!(
            "<tr><td><font color=\"LEVEL\">{name}:</font></td><br><td><button value=\"Start\" \
             action=\"bypass -h admin_event_start_menu {name}\" width=80 height=21 \
             back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"></td><td><button \
             value=\"Stop\" action=\"bypass -h admin_event_stop_menu {name}\" width=80 \
             height=21 back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"></td></tr>"
        ));
    }
    super::menu::show_admin_html_replace(world, client_id, "gm_events.htm", &[("LIST", list)]);
}

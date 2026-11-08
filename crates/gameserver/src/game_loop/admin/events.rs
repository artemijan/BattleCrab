//! Java `AdminEvents`: `//event_menu`, `//event_start <name>`,
//! `//event_stop <name>` (and their `_menu` forms, which show the menu first)
//! and `//event_bypass <name> <bypass>`, over every event script (a
//! `QuestScript` with `is_event`).
//!
//! Java tests `command.contains("_menu")` and `startsWith` on the **whole**
//! line, so `//event_start Foo_menu` shows the menu too. A name that finds a
//! script which is not an `Event` (a quest, an AI script) fails the `(Event)`
//! cast; the `ClassCastException` lands in the arm's catch and prints its
//! usage line, and the stop arm's line reads `//event_start` — Java's
//! copy-paste, kept.
//!
//! Gap: the menu lists events in the port's registry order. Java walks
//! `ScriptManager._scripts`, a `ConcurrentHashMap<String, Quest>` over every
//! loaded script, so its order hangs on the table size that the whole script
//! count grows it to, which the port's script set does not reproduce.

use super::send_sys_message;
use crate::game_loop::quests::dispatch::{EventCall, notify_event};
use crate::world::World;

/// `AdminEvents.onCommand`. An unknown or missing event name does nothing.
pub(super) fn admin_event(world: &mut World, client_id: u32, object_id: i32, full: &str) {
    let mut st = full.split(' ').filter(|t| !t.is_empty()).skip(1);
    let name = st.next().unwrap_or("");
    let bypass = st.next().unwrap_or("");
    if full.contains("_menu") {
        show_menu(world, client_id);
    }
    // `(Event) getScript(name)` on a non-event script: the cast throws.
    if world.quests.by_name(name).is_some_and(|s| !s.is_event()) {
        let usage = if full.starts_with("admin_event_bypass") {
            "Usage: //event_bypass <eventname> <bypass>"
        } else if full.starts_with("admin_event_start") || full.starts_with("admin_event_stop") {
            "Usage: //event_start <eventname>"
        } else {
            return;
        };
        send_sys_message(world, client_id, usage);
        return;
    }
    if full.starts_with("admin_event_start") {
        match notify_event(world, client_id, object_id, name, EventCall::Start) {
            Some(true) => send_sys_message(world, client_id, &format!("Event {name} started.")),
            Some(false) => send_sys_message(
                world,
                client_id,
                &format!("There is problem starting {name} event."),
            ),
            None => {}
        }
    } else if full.starts_with("admin_event_stop") {
        match notify_event(world, client_id, object_id, name, EventCall::Stop) {
            Some(true) => send_sys_message(world, client_id, &format!("Event {name} stopped.")),
            Some(false) => send_sys_message(
                world,
                client_id,
                &format!("There is problem with stoping {name} event."),
            ),
            None => {}
        }
    } else if full.starts_with("admin_event_bypass") {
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

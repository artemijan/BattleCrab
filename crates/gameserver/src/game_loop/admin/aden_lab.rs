//! `AdminAdenLab` — the Aden laboratory's GM controls over the progress kept
//! by [`crate::game_loop::character::aden_lab`].
//!
//! Java matches the three plain commands with `equalsIgnoreCase` on the
//! **whole** line, so `//adenlab_reset 5` (anything after the name) does
//! nothing; only `//adenlab_setmax` is a `startsWith`. `//adenlab` itself is
//! a `TODO` upstream — it does nothing, and so does this.
//!
//! - `//adenlab_reload` reloads `AdenLaboratoryData.xml` whatever
//!   `AdenLabEnabled` says (Java's `reload()` is an ungated `load()`).
//! - `//adenlab_reset` needs a player target, wipes every boss's progress and
//!   kicks the player as an illegal action.
//! - `//adenlab_setmax <boss>` splits on single spaces and wants exactly two
//!   parts; the boss is `Byte.parseByte`, whose failure escapes to the
//!   handler's exception line.

use super::send_message;
use crate::game_loop::character::aden_lab;
use crate::game_loop::combat::target;
use crate::world::World;

pub(super) fn admin_adenlab(world: &mut World, client_id: u32, gm: i32, full: &str) {
    if full.eq_ignore_ascii_case("admin_adenlab") {
        // `// TODO: Create and handle main menu in HTML.`
    } else if full.eq_ignore_ascii_case("admin_adenlab_reload") {
        send_message(world, client_id, "Reloading Aden Laboratory data...");
        world.data.aden_lab =
            crate::data::aden_lab_data::AdenLabData::load_from(&world.data.root, true);
        let name = crate::game_loop::helpers::player_name_or_empty(world, gm);
        super::reload::broadcast_message_to_gms(
            world,
            &format!("{name}: Reloaded Aden Laboratory data."),
        );
    } else if full.eq_ignore_ascii_case("admin_adenlab_reset") {
        let Some(t) = target::current_player(world, gm) else {
            send_message(world, client_id, "You need to have selected a player.");
            return;
        };
        aden_lab::admin_reset(world, t);
    } else if full.starts_with("admin_adenlab_setmax") {
        let Some(t) = target::current_player(world, gm) else {
            send_message(world, client_id, "You need to have selected a player.");
            return;
        };
        let parts: Vec<&str> = java_split_space(full);
        if parts.len() != 2 {
            send_message(
                world,
                client_id,
                "Aden Lab `setMax` admin command usage: //adenlab_setmax [BOSS_ID]",
            );
            send_message(world, client_id, " Example: //adenlab_setmax 1");
            return;
        }
        let boss_id = match parts[1].parse::<i8>() {
            Ok(b) => i32::from(b),
            Err(_) => {
                let exc = if parts[1].parse::<i64>().is_ok() {
                    format!(
                        "java.lang.NumberFormatException: Value out of range. Value:\"{}\" Radix:10",
                        parts[1]
                    )
                } else {
                    format!(
                        "java.lang.NumberFormatException: For input string: \"{}\"",
                        parts[1]
                    )
                };
                super::handler_exception(world, client_id, full, &exc);
                return;
            }
        };
        if !aden_lab::admin_set_max(world, t, boss_id) {
            send_message(
                world,
                client_id,
                "Your target's Aden Lab progression is already maxed out.",
            );
        }
    }
}

/// `String.split(" ")`: empty strings between doubled spaces kept, trailing
/// ones dropped.
fn java_split_space(s: &str) -> Vec<&str> {
    let mut parts: Vec<&str> = s.split(' ').collect();
    while parts.last().is_some_and(|p| p.is_empty()) {
        parts.pop();
    }
    parts
}

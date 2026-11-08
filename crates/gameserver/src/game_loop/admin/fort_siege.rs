//! `AdminFortSiege` — the fortress menu: `//fortsiege` lists the fortresses,
//! `//fortsiege <id>` and every action with an id show the fortress page.
//!
//! Java quirks kept:
//! - The id is `Integer.parseInt`, uncaught; a missing, 0 or unknown id is
//!   the fortress list, whatever the command, and the action is skipped.
//! - `//add_fortattacker` registers without the adena and same-day checks;
//!   the target player is told "registered" even when the row already
//!   existed and nothing was added, and is the one told when it failed.
//! - `//list_fortsiege_clans` is "Not implemented yet.".
//! - `//spawn_fortdoors` (`resetDoors`) ends with every door open.
//! - Each action falls through to the fortress page.

use super::send_sys_message;
use crate::game_loop::siege::{fort_capture, orc_fortress};
use crate::network::server_packets::{self as sp, SmParam, sm_ids};
use crate::world::World;

pub(super) fn admin_fortsiege(world: &mut World, client_id: u32, gm: i32, full: &str) {
    let mut st = full.split(' ').filter(|t| !t.is_empty());
    let command = st.next().unwrap_or_default();
    let mut fort_id = 0;
    if let Some(token) = st.next() {
        let Ok(n) = token.parse::<i32>() else {
            super::handler_nfe(world, client_id, full, token);
            return;
        };
        fort_id = n;
    }
    let fort = world.orc_fortress.as_ref().filter(|f| f.id == fort_id);
    let Some((name, id)) = fort
        .map(|f| (f.name.clone(), f.id))
        .filter(|_| fort_id != 0)
    else {
        show_fort_select_page(world, client_id);
        return;
    };

    let player = crate::game_loop::combat::target::current_player(world, gm);
    let now = commons::util::now_millis();
    let sm = |world: &World, oid: i32, id: i16, params: &[SmParam]| {
        crate::game_loop::helpers::send_to_player(world, oid, sp::system_message_with(id, params));
    };
    match command.to_ascii_lowercase().as_str() {
        "admin_add_fortattacker" => match player {
            None => sm(world, gm, sm_ids::THAT_IS_AN_INCORRECT_TARGET, &[]),
            Some(p) => {
                let clan_id = crate::game_loop::clans::clan_of_or_zero(world, p);
                if orc_fortress::add_attacker(world, clan_id, now) == 4 {
                    sm(
                        world,
                        p,
                        sm_ids::YOUR_CLAN_HAS_BEEN_REGISTERED_TO_S1_S_FORTRESS_BATTLE,
                        &[SmParam::CastleName(id)],
                    );
                } else if let Some(c) = crate::game_loop::helpers::client_for_player(world, p) {
                    super::send_message(world, c, "During registering error occurred!");
                }
            }
        },
        "admin_clear_fortsiege_list" => orc_fortress::clear_siege_clan(world, now),
        "admin_endfortsiege" => orc_fortress::end_siege(world, now),
        "admin_list_fortsiege_clans" => send_sys_message(world, client_id, "Not implemented yet."),
        "admin_setfort" => {
            let clan_id = player.map_or(0, |p| crate::game_loop::clans::clan_of_or_zero(world, p));
            if clan_id == 0 {
                sm(world, gm, sm_ids::THAT_IS_AN_INCORRECT_TARGET, &[]);
            } else {
                // `endOfSiege(clan)` → `setOwner(clan, true)`.
                fort_capture::set_owner(world, clan_id, true, now);
            }
        }
        "admin_removefort" => {
            if orc_fortress::owner_clan_id(world) != 0 {
                fort_capture::remove_owner(world);
            } else {
                send_sys_message(world, client_id, "Unable to remove fort");
            }
        }
        "admin_spawn_fortdoors" => orc_fortress::reset_doors(world),
        "admin_startfortsiege" => orc_fortress::start_siege(world, now),
        _ => {}
    }
    super::menu::show_admin_html_replace(
        world,
        client_id,
        "fort.htm",
        &[("fortName", name), ("fortId", id.to_string())],
    );
}

/// `showFortSelectPage`: three fortresses a row.
fn show_fort_select_page(world: &World, client_id: u32) {
    let mut list = String::new();
    let mut i = 0;
    if let Some(f) = world.orc_fortress.as_ref() {
        list.push_str(&format!(
            "<td fixwidth=90><a action=\"bypass -h admin_fortsiege {}\">{} id: {}</a></td>",
            f.id, f.name, f.id
        ));
        i += 1;
        if i > 2 {
            list.push_str("</tr><tr>");
        }
    }
    super::menu::show_admin_html_replace(world, client_id, "forts.htm", &[("forts", list)]);
}

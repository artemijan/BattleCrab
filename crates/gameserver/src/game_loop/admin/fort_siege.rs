//! `AdminFortSiege` — the fortress pages and their buttons. "List Clans" is
//! not implemented in Java either. Java's `Integer.parseInt` on the fort token
//! throws on a non-number (no page at all); the port shows the fort list, as
//! for an unknown id (J, fixed).

use crate::game_loop::clans::clan_of_or_zero;
use crate::game_loop::combat::target;
use crate::game_loop::fort::{self, Registration};
use crate::game_loop::helpers;
use crate::game_loop::world::World;
use network::server_packets::{SmParam, sm_ids};
use std::fmt::Write as _;

pub(super) fn admin_fort_siege(
    world: &mut World,
    client_id: u32,
    gm_oid: i32,
    command: &str,
    args: &[&str],
) {
    let fort = args
        .first()
        .and_then(|a| a.parse::<i32>().ok())
        .and_then(|id| world.forts.get(&id))
        .map(|f| (f.id, f.name.clone(), f.owner_id));
    let Some((fort_id, name, owner)) = fort else {
        show_forts(world, client_id);
        return;
    };
    let player = target::current_player(world, gm_oid);
    match command {
        "admin_add_fortattacker" => match player {
            None => helpers::send_sm_bare_to_client(
                world,
                client_id,
                sm_ids::THAT_IS_AN_INCORRECT_TARGET,
            ),
            Some(player) => {
                if fort::register(world, player, fort_id, false) == Registration::Done {
                    helpers::send_sm_to_player(
                        world,
                        player,
                        sm_ids::YOUR_CLAN_HAS_BEEN_REGISTERED_TO_S1_S_FORTRESS_BATTLE,
                        &[SmParam::CastleName(fort_id)],
                    );
                } else if let Some(client) = helpers::client_for_player(world, player) {
                    helpers::send_message(world, client, "During registering error occurred!");
                }
            }
        },
        "admin_clear_fortsiege_list" => fort::clear_siege_clans(world, fort_id),
        "admin_endfortsiege" => fort::end_siege(world, fort_id),
        "admin_list_fortsiege_clans" => {
            helpers::send_message(world, client_id, "Not implemented yet.");
        }
        "admin_setfort" => {
            let clan = player.map_or(0, |p| clan_of_or_zero(world, p));
            if clan == 0 {
                helpers::send_sm_bare_to_client(
                    world,
                    client_id,
                    sm_ids::THAT_IS_AN_INCORRECT_TARGET,
                );
            } else {
                fort::set_owner(world, fort_id, clan, true);
            }
        }
        "admin_removefort" => {
            if owner == 0 {
                helpers::send_message(world, client_id, "Unable to remove fort");
            } else {
                fort::remove_owner(world, fort_id);
            }
        }
        "admin_spawn_fortdoors" => fort::reset_doors(world, fort_id),
        "admin_startfortsiege" => fort::start_siege(world, fort_id),
        _ => {}
    }
    super::menu::show_admin_html_replace(
        world,
        client_id,
        "fort.htm",
        &[("fortName", name), ("fortId", fort_id.to_string())],
    );
}

/// `showFortSelectPage`: three to a row, Java's row break written after
/// every third cell (so a multiple of three ends on an empty `<tr>`).
fn show_forts(world: &mut World, client_id: u32) {
    let mut cells = String::new();
    for (i, fort) in world.forts.values().enumerate() {
        let _ = write!(
            cells,
            "<td fixwidth=90><a action=\"bypass -h admin_fortsiege {0}\">{1} id: {0}</a></td>",
            fort.id, fort.name
        );
        if (i + 1) % 3 == 0 {
            cells.push_str("</tr><tr>");
        }
    }
    super::menu::show_admin_html_replace(world, client_id, "forts.htm", &[("forts", cells)]);
}

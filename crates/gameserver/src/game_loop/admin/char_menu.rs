//! `AdminMenu`, ported against Java: one if-chain over the raw command
//! ([`admin_menu`]) behind the character panel's buttons.
//!
//! Java's quirks, kept as written:
//!
//! - **The name buttons take the rest of the command** (`substring`), so a
//!   name the client padded or left blank finds nobody. The GM's selection is
//!   never a fallback.
//! - **`//recall_char_menu` shows the panel and clears the GM's target**
//!   whether or not the name was found.
//! - **Every recalled member reopens the panel**: `teleportCharacter` ends in
//!   `showMainPage`, once per member, and `//teleport_character_to_menu`
//!   shows it a second time after its own teleport.
//! - **A recalled party or clan lands where the GM is at that moment**, read
//!   per member, so a GM in the recalled party is scattered too and the
//!   members after them follow.
//! - **`//kill_menu` with nothing selected is a `NullPointerException`**, and
//!   unlike `//kill` it strips no effects. It opens `charmanage.htm` after a
//!   player and `main_menu.htm` otherwise.
//! - **`//goto_char_menu` for an offline name answers
//!   `THAT_PLAYER_IS_NOT_CURRENTLY_ONLINE`** and no panel; on yourself it is
//!   `YOU_CANNOT_USE_THIS_ON_YOURSELF`, then the panel.

use crate::game_loop::combat::target;
use crate::game_loop::helpers::{client_for_player, player_name_or_empty, send_sm_bare_to_client};
use crate::game_loop::space::position;
use crate::game_loop::{clans, npc};
use crate::model::Player;
use crate::model::components::social::PartyRef;
use crate::network::server_packets::sm_ids;
use crate::world::World;

use super::{find_online_player, send_message, send_sys_message};

fn show_main_page(world: &World, client_id: u32) {
    super::menu::show_admin_html(world, client_id, "charmanage.htm");
}

/// `AdminMenu.onCommand`.
pub(super) fn admin_menu(world: &mut World, client_id: u32, gm: i32, full: &str) {
    if full == "admin_char_manage" {
        show_main_page(world, client_id);
    } else if full.starts_with("admin_teleport_character_to_menu") {
        let data = commons::util::java_split(full, " ");
        if data.len() == 5
            && let Some(player) = find_online_player(world, data[1])
        {
            let mut loc = [0; 3];
            for (slot, token) in loc.iter_mut().zip(&data[2..5]) {
                match token.parse::<i32>() {
                    Ok(v) => *slot = v,
                    Err(_) => {
                        super::handler_exception(
                            world,
                            client_id,
                            full,
                            &format!(
                                "java.lang.NumberFormatException: For input string: \"{token}\""
                            ),
                        );
                        return;
                    }
                }
            }
            teleport_character(
                world,
                client_id,
                Some(player),
                (loc[0], loc[1], loc[2]),
                "Admin is teleporting you.",
            );
        }
        show_main_page(world, client_id);
    } else if full.starts_with("admin_recall_char_menu") {
        let Some(name) = full.get(23..) else {
            return;
        };
        let player = find_online_player(world, name);
        let loc = gm_loc(world, gm);
        teleport_character(world, client_id, player, loc, "Admin is teleporting you.");
        target::set_target(world, client_id, gm, None);
    } else if full.starts_with("admin_recall_party_menu") {
        if full.len() <= 23 {
            send_sys_message(world, client_id, "Usage: //recall_party_menu <playerName>");
            return;
        }
        let Some(player) = full.get(24..).and_then(|n| find_online_player(world, n)) else {
            send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
            return;
        };
        let Some(PartyRef(pid)) = world.objects.get_component::<PartyRef>(&player).copied() else {
            send_sys_message(world, client_id, "Player is not in party.");
            let loc = gm_loc(world, gm);
            teleport_character(
                world,
                client_id,
                Some(player),
                loc,
                "Admin is teleporting you.",
            );
            return;
        };
        let Some(party) = world.parties.get(&pid) else {
            return;
        };
        let members = party.members.clone();
        let leader = party.leader();
        for &member in &members {
            let loc = gm_loc(world, gm);
            teleport_character(
                world,
                client_id,
                Some(member),
                loc,
                "Your party is being teleported by an Admin.",
            );
        }
        let count = world.parties.get(&pid).map_or(0, |p| p.members.len());
        let leader = player_name_or_empty(world, leader);
        send_sys_message(
            world,
            client_id,
            &format!("You have teleported the party of {leader} ({count} members)."),
        );
    } else if full.starts_with("admin_recall_clan_menu") {
        if full.len() <= 22 {
            send_sys_message(world, client_id, "Usage: //recall_clan_menu <playerName>");
            return;
        }
        let Some(player) = full.get(23..).and_then(|n| find_online_player(world, n)) else {
            send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
            return;
        };
        let Some(clan_id) = clans::clan_of(world, player) else {
            send_sys_message(world, client_id, "Player is not in a clan.");
            let loc = gm_loc(world, gm);
            teleport_character(
                world,
                client_id,
                Some(player),
                loc,
                "Admin is teleporting you.",
            );
            return;
        };
        for member in clans::online_members(world, clan_id) {
            let loc = gm_loc(world, gm);
            teleport_character(
                world,
                client_id,
                Some(member),
                loc,
                "Your clan is being teleported by an Admin.",
            );
        }
        let name = clans::clan_name_or_empty(world, clan_id);
        let count = clans::online_members(world, clan_id).len();
        send_sys_message(
            world,
            client_id,
            &format!("You have teleported the clan \"{name}\" ({count} members)."),
        );
    } else if full.starts_with("admin_goto_char_menu") {
        let Some(name) = full.get(21..) else {
            return;
        };
        let player = find_online_player(world, name);
        teleport_to_character(world, client_id, gm, player);
    } else if full == "admin_kill_menu" {
        handle_kill(world, client_id, gm, full);
    } else if full.starts_with("admin_kick_menu") {
        super::moderation::admin_kick_menu(world, client_id, full);
    } else if full.starts_with("admin_ban_menu") {
        super::moderation::admin_ban_menu(world, client_id, full, false);
    } else if full.starts_with("admin_unban_menu") {
        super::moderation::admin_ban_menu(world, client_id, full, true);
    }
}

/// `activeChar.getLocation()`.
fn gm_loc(world: &World, gm: i32) -> (i32, i32, i32) {
    position::maybe_position(world, gm).map_or((0, 0, 0), |p| (p.x, p.y, p.z))
}

/// `AdminMenu.teleportCharacter`: the line to the player, a scattered
/// teleport within their own instance, then the panel.
fn teleport_character(
    world: &mut World,
    client_id: u32,
    player: Option<i32>,
    loc: (i32, i32, i32),
    message: &str,
) {
    if let Some(player) = player {
        if let Some(cid) = client_for_player(world, player) {
            send_message(world, cid, message);
        }
        crate::game_loop::combat::death::teleport_player_scattered(
            world, player, loc.0, loc.1, loc.2,
        );
    }
    show_main_page(world, client_id);
}

/// `AdminMenu.teleportToCharacter`.
fn teleport_to_character(world: &mut World, client_id: u32, gm: i32, player: Option<i32>) {
    let Some(player) = player else {
        send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::THAT_PLAYER_IS_NOT_CURRENTLY_ONLINE,
        );
        return;
    };
    if player == gm {
        send_sm_bare_to_client(world, client_id, sm_ids::YOU_CANNOT_USE_THIS_ON_YOURSELF);
    } else {
        let loc = gm_loc(world, player);
        let instance = crate::game_loop::helpers::instance_of(world, player);
        super::teleport::tele_to(world, gm, loc, true, instance);
        let name = player_name_or_empty(world, player);
        send_sys_message(
            world,
            client_id,
            &format!("You're teleporting yourself to character {name}"),
        );
    }
    show_main_page(world, client_id);
}

/// `AdminMenu.handleKill(activeChar, null)`.
fn handle_kill(world: &mut World, client_id: u32, gm: i32, full: &str) {
    let Some(obj) = target::current(world, gm) else {
        super::handler_exception(
            world,
            client_id,
            full,
            "java.lang.NullPointerException: Cannot invoke \"org.l2jmobius.gameserver.entity.WorldObject.asCreature()\" because \"obj\" is null",
        );
        return;
    };
    let mut filename = "main_menu.htm";
    if npc::is_creature(world, obj) {
        if world.objects.has_component::<Player>(&obj) {
            filename = "charmanage.htm";
        }
        super::vitals::kill_creature(world, obj, gm, false);
    } else {
        send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
    }
    super::menu::show_admin_html(world, client_id, filename);
}

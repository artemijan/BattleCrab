//! `AdminClan`, ported against Java: one switch over the command's first
//! token ([`admin_clan`]).
//!
//! Java's quirks, kept as written:
//!
//! - **The subject is a token or the selection**: a number is an online
//!   object id (`THAT_PLAYER_IS_NOT_ONLINE`), anything else a name
//!   (`INCORRECT_NAME_PLEASE_TRY_AGAIN`); with no token, the selected player
//!   (`INVALID_TARGET`). An object id past `int` throws.
//! - **`//clan_changeleader` says nothing to the GM**: an academy member gets
//!   `THAT_PRIVILEGE_CANNOT_BE_GRANTED_TO_A_CLAN_ACADEMY_MEMBER` themself, and
//!   handing the clan to its own leader runs `setNewLeader` all the same.
//! - **`//clan_show_pending` names the nominee from the name table**, so one
//!   who has left the clan still shows; `//clan_force_pending` skips them.
//! - **`//clan_force_pending` is silent** on a missing or bad id, an unknown
//!   clan or a nominee no longer in it; an id past `int` throws.

use crate::game_loop::clans;
use crate::game_loop::combat::target;
use crate::game_loop::helpers::{player_name_or_empty, send_sm_bare_to_client, send_sm_to_player};
use crate::model::Player;
use crate::network::server_packets::sm_ids;
use crate::world::World;

use super::{find_online_player, send_sys_message};

/// `AdminClan.onCommand`.
pub(super) fn admin_clan(world: &mut World, client_id: u32, gm: i32, full: &str) {
    let mut st = full.split_whitespace();
    let cmd = st.next().unwrap_or("");
    match cmd {
        "admin_clan_info" => {
            let Some(player) = get_player(world, client_id, gm, full, st.next()) else {
                return;
            };
            let Some(clan_id) = clans::clan_of(world, player) else {
                send_sm_bare_to_client(world, client_id, sm_ids::THE_TARGET_MUST_BE_A_CLAN_MEMBER);
                return;
            };
            clan_info(world, client_id, player, clan_id);
        }
        "admin_clan_changeleader" => {
            let Some(player) = get_player(world, client_id, gm, full, st.next()) else {
                return;
            };
            let Some(clan_id) = clans::clan_of(world, player) else {
                send_sm_bare_to_client(world, client_id, sm_ids::THE_TARGET_MUST_BE_A_CLAN_MEMBER);
                return;
            };
            if !world
                .clans
                .get(&clan_id)
                .is_some_and(|c| c.member(player).is_some())
            {
                return;
            }
            if clans::academy::is_academy_member(world, player) {
                send_sm_to_player(
                    world,
                    player,
                    sm_ids::THAT_PRIVILEGE_CANNOT_BE_GRANTED_TO_A_CLAN_ACADEMY_MEMBER,
                    &[],
                );
            } else {
                clans::set_new_leader(world, clan_id, player);
            }
        }
        "admin_clan_show_pending" => show_pending(world, client_id),
        "admin_clan_force_pending" => {
            let Some(token) = st.next() else {
                return;
            };
            if !commons::util::is_numeric(token) {
                return;
            }
            let Ok(clan_id) = token.parse::<i32>() else {
                super::handler_exception(world, client_id, full, &nfe(token));
                return;
            };
            let Some(nominee) = world
                .clans
                .get(&clan_id)
                .filter(|c| c.member(c.new_leader_id).is_some())
                .map(|c| c.new_leader_id)
            else {
                return;
            };
            clans::set_new_leader(world, clan_id, nominee);
            send_sys_message(world, client_id, "Task have been forcely executed.");
        }
        _ => {}
    }
}

fn nfe(token: &str) -> String {
    format!("java.lang.NumberFormatException: For input string: \"{token}\"")
}

/// `AdminClan.getPlayer`.
fn get_player(
    world: &mut World,
    client_id: u32,
    gm: i32,
    full: &str,
    token: Option<&str>,
) -> Option<i32> {
    let Some(val) = token else {
        let player =
            target::current(world, gm).filter(|o| world.objects.has_component::<Player>(o));
        if player.is_none() {
            send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
        }
        return player;
    };
    if commons::util::is_numeric(val) {
        let Ok(oid) = val.parse::<i32>() else {
            super::handler_exception(world, client_id, full, &nfe(val));
            return None;
        };
        let player = Some(oid).filter(|o| world.objects.has_component::<Player>(o));
        if player.is_none() {
            send_sm_bare_to_client(world, client_id, sm_ids::THAT_PLAYER_IS_NOT_ONLINE);
        }
        player
    } else {
        let player = find_online_player(world, val);
        if player.is_none() {
            send_sm_bare_to_client(world, client_id, sm_ids::INCORRECT_NAME_PLEASE_TRY_AGAIN);
        }
        player
    }
}

/// `admin_clan_info`'s `claninfo.htm`.
fn clan_info(world: &mut World, client_id: u32, player: i32, clan_id: i32) {
    let hideout = clans::hideout_of(world, clan_id);
    let fort = crate::game_loop::siege::orc_fortress::fort_id_of_clan(world, clan_id);
    let Some(clan) = world.clans.get(&clan_id) else {
        return;
    };
    let castle = if clan.castle_id > 0 {
        world
            .castles
            .iter()
            .find(|c| c.id == clan.castle_id)
            .map(|c| c.name.clone())
            .unwrap_or_default()
    } else {
        "No".into()
    };
    let clan_hall = if hideout > 0 {
        world
            .clan_halls
            .get(&hideout)
            .map(|h| h.name.clone())
            .unwrap_or_default()
    } else {
        "No".into()
    };
    let fortress = if fort > 0 {
        world
            .orc_fortress
            .as_ref()
            .map(|f| f.name.clone())
            .unwrap_or_default()
    } else {
        "No".into()
    };
    let ally = if clan.ally_id > 0 {
        clan.ally_name.clone()
    } else {
        "Not in ally".into()
    };
    let r: Vec<(&str, String)> = vec![
        ("clan_name", clan.name.clone()),
        ("clan_leader", clan.leader_name().to_string()),
        ("clan_level", clan.level.to_string()),
        ("clan_has_castle", castle),
        ("clan_has_clanhall", clan_hall),
        ("clan_has_fortress", fortress),
        ("clan_points", clan.reputation_score.to_string()),
        ("clan_players_count", clan.members.len().to_string()),
        ("clan_ally", ally),
        ("current_player_objectId", player.to_string()),
        ("current_player_name", player_name_or_empty(world, player)),
    ];
    super::menu::show_admin_html_replace(world, client_id, "claninfo.htm", &r);
}

/// `admin_clan_show_pending`'s `clanchanges.htm`, in `ClanTable` order.
fn show_pending(world: &mut World, client_id: u32) {
    let mut pending: Vec<(i32, String, i32)> = world
        .clans
        .values()
        .filter(|c| c.new_leader_id != 0)
        .map(|c| (c.id, c.name.clone(), c.new_leader_id))
        .collect();
    pending.sort_by_key(|&(id, ..)| id);
    let mut data = String::new();
    for (id, name, nominee) in pending {
        // `CharInfoTable.getNameById`.
        let nominee = crate::game_loop::mail::char_name_by_id(world, nominee);
        data.push_str(&format!(
            "<tr><td>{name}</td><td>{nominee}</td><td><a action=\"bypass -h admin_clan_force_pending {id}\">Force</a></td></tr>"
        ));
    }
    super::menu::show_admin_html_replace(world, client_id, "clanchanges.htm", &[("data", data)]);
}

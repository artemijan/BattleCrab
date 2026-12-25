//! `AdminPledge` (`//pledge`, the Game panel's "Clan Related" buttons) and
//! `AdminClan` (`//clan_info`, `//clan_changeleader`, `//clan_show_pending`,
//! `//clan_force_pending`), plus `AdminSkill`'s `//add_clan_skill`.

use super::guard::{self, Guard, OrReject, Reject};
use crate::game_loop::clans::clan_name_or_empty;
use crate::game_loop::helpers::nth_arg;
use crate::game_loop::helpers::send_to_client;
use crate::game_loop::world::World;
use crate::game_loop::{clans, helpers};
use data::model::Player;
use network::server_packets::{self, SmParam, sm_ids};

use super::send_message;
use crate::game_loop::combat::target;

/// Re-show the Game panel (`game_menu.htm`) — Java `AdminPledge.showMainPage`.
fn show_main_page(world: &World, client_id: u32) {
    super::menu::show_admin_html(world, client_id, "game_menu.htm");
}

const PLEDGE_USAGE: &str = "Usage: //pledge <setlevel|rep> <number>";

/// Java `AdminPledge.REP_POINTS_REWARD_LEVEL`.
const REP_POINTS_REWARD_LEVEL: i32 = 5;

/// `//pledge <create|info|dismiss|setlevel|rep> [parameter]` on the targeted
/// player, or on the GM when the target is not a player (Java's fallback).
/// Every action but `create` needs that player to lead a clan. The Game panel
/// comes back after the refusals and after `rep`; a done `create`, `dismiss`,
/// `info` or `setlevel` leaves it closed, as in Java.
pub(super) fn admin_pledge(world: &mut World, client_id: u32, gm_object_id: i32, args: &[&str]) {
    let player = target::current_player(world, gm_object_id).unwrap_or(gm_object_id);
    let name = helpers::player_name_or_empty(world, player);
    let Some(&action) = args.first() else {
        send_message(world, client_id, "Not allowed Action on Clan");
        show_main_page(world, client_id);
        return;
    };
    let clan_id = clans::clan_of_or_zero(world, player);
    let leader = world
        .clans
        .get(&clan_id)
        .is_some_and(|c| c.leader_id == player);
    if action != "create" && !leader {
        helpers::send_sm_to_client(
            world,
            client_id,
            sm_ids::S1_IS_NOT_A_CLAN_LEADER,
            &[SmParam::Text(name)],
        );
        show_main_page(world, client_id);
        return;
    }
    let parameter = args.get(1).copied();
    let show_panel = match action {
        "create" => pledge_create(world, client_id, player, &name, parameter),
        "dismiss" => {
            clans::destroy_clan(world, clan_id);
            if clans::clan_of_or_zero(world, player) == 0 {
                send_message(world, client_id, "Clan disbanded.");
                false
            } else {
                send_message(
                    world,
                    client_id,
                    "There was a problem while destroying the clan.",
                );
                true
            }
        }
        "info" => {
            // Java hands `getClanByName`'s null to `GMViewPledgeInfo`, which
            // throws (J, fixed: an unknown name sends nothing).
            let clan = match parameter {
                Some(clan_name) => world
                    .clans
                    .values()
                    .find(|c| c.name.eq_ignore_ascii_case(clan_name)),
                None => world.clans.get(&clan_id),
            };
            if let Some(clan) = clan {
                let pkt = server_packets::gm_view_pledge_info(
                    clan,
                    clans::pledge_standing(world, clan.id),
                    &name,
                    &world.objects,
                );
                send_to_client(world, client_id, pkt);
            }
            false
        }
        "setlevel" => pledge_setlevel(world, client_id, clan_id, parameter),
        "rep" => pledge_rep(world, client_id, clan_id, parameter),
        _ => {
            send_message(world, client_id, "Clan action not allowed.");
            true
        }
    };
    if show_panel {
        show_main_page(world, client_id);
    }
}

/// `//pledge create <name>`: Java zeroes the recreate cooldown so
/// `createClan`'s expiry guard passes, and restores it when creation fails.
/// Returns whether the Game panel comes back.
fn pledge_create(
    world: &mut World,
    client_id: u32,
    player: i32,
    name: &str,
    parameter: Option<&str>,
) -> bool {
    let Some(clan_name) = parameter else {
        send_message(world, client_id, "Please, enter clan name.");
        return true;
    };
    let penalty = world
        .objects
        .get_component::<Player>(&player)
        .map(|p| p.clan_create_expiry_time)
        .unwrap_or(0);
    if let Some(p) = world.objects.get_component_mut::<Player>(&player) {
        p.clan_create_expiry_time = 0;
    }
    if clans::create_clan(world, player, clan_name).is_some() {
        send_message(
            world,
            client_id,
            &format!("Clan {clan_name} created. Leader: {name}"),
        );
        return false;
    }
    if let Some(p) = world.objects.get_component_mut::<Player>(&player) {
        p.clan_create_expiry_time = penalty;
    }
    send_message(
        world,
        client_id,
        "There was a problem while creating the clan.",
    );
    true
}

/// `//pledge setlevel <level>`, `0 ..= ClanLevelData.getMaxLevel()`.
fn pledge_setlevel(
    world: &mut World,
    client_id: u32,
    clan_id: i32,
    parameter: Option<&str>,
) -> bool {
    let Some(parameter) = parameter else {
        send_message(world, client_id, PLEDGE_USAGE);
        return true;
    };
    match parameter.parse::<i32>() {
        Ok(level) if (0..=world.data.clan_levels.max_level()).contains(&level) => {
            clans::set_clan_level(world, clan_id, level);
            let clan_name = clan_name_or_empty(world, clan_id);
            send_message(
                world,
                client_id,
                &format!("You set level {level} for clan {clan_name}"),
            );
            false
        }
        _ => {
            send_message(world, client_id, "Level incorrect.");
            send_message(world, client_id, PLEDGE_USAGE);
            true
        }
    }
}

/// `//pledge rep <points>` — clans of level 5 and up.
fn pledge_rep(world: &mut World, client_id: u32, clan_id: i32, parameter: Option<&str>) -> bool {
    let Some(parameter) = parameter else {
        send_message(world, client_id, PLEDGE_USAGE);
        return true;
    };
    let Ok(points) = parameter.parse::<i32>() else {
        send_message(world, client_id, "Points incorrect.");
        send_message(world, client_id, PLEDGE_USAGE);
        return true;
    };
    if world
        .clans
        .get(&clan_id)
        .is_some_and(|c| c.level < REP_POINTS_REWARD_LEVEL)
    {
        send_message(
            world,
            client_id,
            "Only clans of level 5 or above may receive reputation points.",
        );
        return true;
    }
    if let Some(score) = clans::add_clan_reputation(world, clan_id, points) {
        let clan_name = clan_name_or_empty(world, clan_id);
        let (verb, dir) = if points > 0 {
            ("add", "to")
        } else {
            ("remove", "from")
        };
        send_message(
            world,
            client_id,
            &format!(
                "You {verb} {} points {dir} {clan_name}'s reputation. Their current score is {score}",
                points.unsigned_abs()
            ),
        );
    }
    true
}

/// Java `AdminClan.getPlayer`: a numeric token is an online player's object id
/// (`THAT_PLAYER_IS_NOT_ONLINE`), any other token a name
/// (`INCORRECT_NAME_PLEASE_TRY_AGAIN`); no token is the GM's player target
/// (`INVALID_TARGET`).
fn clan_command_player(
    world: &World,
    client_id: u32,
    gm_object_id: i32,
    args: &[&str],
) -> Option<i32> {
    let found = match args.first() {
        Some(token) if is_numeric(token) => token
            .parse::<i32>()
            .ok()
            .filter(|oid| world.objects.get_component::<Player>(oid).is_some())
            .ok_or(sm_ids::THAT_PLAYER_IS_NOT_ONLINE),
        Some(token) => {
            super::find_online_player(world, token).ok_or(sm_ids::INCORRECT_NAME_PLEASE_TRY_AGAIN)
        }
        None => target::current_player(world, gm_object_id).ok_or(sm_ids::INVALID_TARGET),
    };
    match found {
        Ok(oid) => Some(oid),
        Err(id) => {
            helpers::send_sm_bare_to_client(world, client_id, id);
            None
        }
    }
}

/// Java `StringUtil.isNumeric`: non-empty, digits only (no sign).
fn is_numeric(token: &str) -> bool {
    !token.is_empty() && token.bytes().all(|b| b.is_ascii_digit())
}

/// `//clan_info [objectId|name]` — `claninfo.htm` for the player's clan.
pub(super) fn admin_clan_info(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    let Some(player) = clan_command_player(world, client_id, object_id, args) else {
        return;
    };
    let Some(clan) = world.clans.get(&clans::clan_of_or_zero(world, player)) else {
        helpers::send_sm_bare_to_client(world, client_id, sm_ids::THE_TARGET_MUST_BE_A_CLAN_MEMBER);
        return;
    };
    let castle = (clan.castle_id > 0)
        .then(|| world.castle(clan.castle_id).map(|c| c.name.clone()))
        .flatten()
        .unwrap_or_else(|| "No".into());
    let hall = world
        .clan_halls
        .get(&clans::hideout_of(world, clan.id))
        .map_or_else(|| "No".into(), |h| h.name.clone());
    let fort = world
        .forts
        .get(&crate::game_loop::fort::fort_of(world, clan.id))
        .map_or_else(|| "No".into(), |f| f.name.clone());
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
        ("clan_has_clanhall", hall),
        ("clan_has_fortress", fort),
        ("clan_points", clan.reputation_score.to_string()),
        ("clan_players_count", clan.members.len().to_string()),
        ("clan_ally", ally),
        ("current_player_objectId", player.to_string()),
        (
            "current_player_name",
            helpers::player_name_or_empty(world, player),
        ),
    ];
    super::menu::show_admin_html_replace(world, client_id, "claninfo.htm", &r);
}

/// `AdminClan`'s `//clan_show_pending` — the "Pen. leaders" button: one row per
/// clan carrying a `new_leader_id` (stamped by the village master's delegated
/// transfer, applied at the Wednesday reset), with a Force link that runs the
/// transfer now.
pub(super) fn admin_clan_show_pending(world: &mut World, client_id: u32) {
    let mut clans: Vec<&data::model::clan::Clan> = world
        .clans
        .values()
        .filter(|c| c.new_leader_id != 0)
        .collect();
    // Java iterates `ClanTable.getClans()`; sort by id so the panel is stable.
    clans.sort_by_key(|c| c.id);
    let mut data = String::new();
    for clan in clans {
        // Java `getNewLeaderName()` reads the member roster, so a nominee who
        // has left the clan renders blank — the same row Java would draw.
        let new_leader = clan
            .members
            .iter()
            .find(|m| m.char_id == clan.new_leader_id)
            .map(|m| m.name.as_str())
            .unwrap_or("");
        data.push_str(&format!(
            "<tr><td>{}</td><td>{new_leader}</td><td><a action=\"bypass -h admin_clan_force_pending {}\">Force</a></td></tr>",
            clan.name, clan.id
        ));
    }
    super::menu::show_admin_html_replace(world, client_id, "clanchanges.htm", &[("data", data)]);
}

/// `AdminClan`'s `//clan_force_pending <clanId>` — run a pending transfer at
/// once instead of waiting for Wednesday. Java bails silently on a
/// non-numeric argument (`isNumeric`: digits only), an unknown clan, or a
/// nominee who is no longer a member.
pub(super) fn admin_clan_force_pending(world: &mut World, client_id: u32, args: &[&str]) {
    let Some(clan_id) = args
        .first()
        .filter(|t| is_numeric(t))
        .and_then(|t| t.parse::<i32>().ok())
    else {
        return;
    };
    let Some(new_leader) = world
        .clans
        .get(&clan_id)
        .filter(|c| c.new_leader_id != 0)
        .filter(|c| c.members.iter().any(|m| m.char_id == c.new_leader_id))
        .map(|c| c.new_leader_id)
    else {
        return;
    };
    clans::force_new_leader(world, clan_id, new_leader);
    send_message(world, client_id, "Task have been forcely executed.");
}

/// `//clan_changeleader [objectId|name]` — make the player their clan's
/// leader at once (`Clan.setNewLeader`). An academy member is refused with
/// `THAT_PRIVILEGE_CANNOT_BE_GRANTED_TO_A_CLAN_ACADEMY_MEMBER`, sent to that
/// player as in Java; the GM gets no line either way.
pub(super) fn admin_clan_changeleader(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    args: &[&str],
) {
    let Some(player) = clan_command_player(world, client_id, object_id, args) else {
        return;
    };
    let Some(clan_id) = clans::clan_of(world, player) else {
        helpers::send_sm_bare_to_client(world, client_id, sm_ids::THE_TARGET_MUST_BE_A_CLAN_MEMBER);
        return;
    };
    if !world
        .clans
        .get(&clan_id)
        .is_some_and(|c| c.members.iter().any(|m| m.char_id == player))
    {
        return;
    }
    if clans::academy::is_academy_member(world, player) {
        helpers::send_sm_bare_to_player(
            world,
            player,
            sm_ids::THAT_PRIVILEGE_CANNOT_BE_GRANTED_TO_A_CLAN_ACADEMY_MEMBER,
        );
    } else {
        clans::force_new_leader(world, clan_id, player);
    }
}

/// `//add_clan_skill <id> <level>` — grant one pledge skill to the targeted
/// leader's clan (Java `AdminSkill.adminAddClanSkill`; the target must be the
/// clan leader).
pub(super) fn admin_add_clan_skill(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    args: &[&str],
) {
    let result = add_clan_skill(world, client_id, object_id, args);
    guard::finish(world, client_id, result);
}

fn add_clan_skill(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) -> Guard<()> {
    // `Integer.parseInt(val[1])`, `Integer.parseInt(val[2])`: anything missing
    // or non-numeric is the usage line.
    let (Some(skill_id), Some(level)) = (nth_arg::<i32>(args, 0), nth_arg::<i32>(args, 1)) else {
        return Err(Reject::Msg(
            "Usage: //add_clan_skill <skill_id> <level>".to_string(),
        ));
    };
    let Some(target) = target::current_player(world, object_id) else {
        super::skills::show_char_skills(world, client_id, object_id);
        return Ok(());
    };
    let clan_id = clans::clan_of(world, target);
    let leader = clan_id
        .and_then(|clan_id| world.clans.get(&clan_id))
        .is_some_and(|c| c.leader_id == target);
    let Some(clan_id) = clan_id.filter(|_| leader) else {
        let name = crate::game_loop::helpers::player_name_or_empty(world, target);
        helpers::send_sm_to_client(
            world,
            client_id,
            sm_ids::S1_IS_NOT_A_CLAN_LEADER,
            &[SmParam::Text(name)],
        );
        super::skills::show_char_skills(world, client_id, object_id);
        return Ok(());
    };
    if !(370..=391).contains(&skill_id) || !(1..=3).contains(&level) {
        send_message(
            world,
            client_id,
            "Usage: //add_clan_skill <skill_id> <level>",
        );
        super::skills::show_char_skills(world, client_id, object_id);
        return Ok(());
    }
    let skill_name = world
        .data
        .skill_data
        .get(skill_id, level)
        .map(|s| s.name.clone())
        .or_msg("Error: there is no such skill.")?;
    // `Clan.addNewSkill` tells every qualifying member "The clan skill S1 has
    // been added."; Java's admin body sends it to the leader and the clan
    // first as well, so members read it two or three times (J, fixed: once).
    clans::add_clan_skill(world, clan_id, skill_id, level);
    let clan_name = clan_name_or_empty(world, clan_id);
    send_message(
        world,
        client_id,
        &format!("You gave the Clan Skill: {skill_name} to the clan {clan_name}."),
    );
    super::skills::show_char_skills(world, client_id, object_id);
    Ok(())
}

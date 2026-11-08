//! `AdminPledge`: `//pledge`, the Game panel's clan buttons.

use crate::game_loop::clans::clan_name_or_empty;
use crate::game_loop::helpers::send_to_client;
use crate::game_loop::{clans, helpers};
use crate::model::Player;
use crate::network::server_packets::{self, SmParam, sm_ids};
use crate::world::World;

use super::send_sys_message;
use crate::game_loop::combat::target;

/// Re-show the Game panel (`game_menu.htm`), Java `AdminPledge.showMainPage`.
fn show_main_page(world: &World, client_id: u32) {
    super::menu::show_admin_html(world, client_id, "game_menu.htm");
}

/// `REP_POINTS_REWARD_LEVEL`.
const REP_POINTS_REWARD_LEVEL: i32 = 5;

/// `AdminPledge.onCommand`: `//pledge <action> [parameter]` on the targeted
/// player, else the GM.
///
/// Java's quirks, kept as written:
///
/// - **Every action but `create` needs a clan leader**, so `info`, `dismiss`,
///   `setlevel`, `rep` and `arena` on anyone else are "S1 is not a clan
///   leader." `info <name>` then shows any clan by name, and a name no clan
///   has sends nothing (the packet's `NullPointerException`).
/// - **The successes of `create`, `dismiss`, `info` and `setlevel` leave the
///   panel closed**; their failures and `rep`'s success reopen it.
/// - **`arena` falls through the outer `switch`**: after its message (or
///   usage line) comes "Clan command not allowed." and the panel.
pub(super) fn admin_pledge(world: &mut World, client_id: u32, gm: i32, args: &[&str]) {
    let player = target::current_player(world, gm).unwrap_or(gm);
    let name = helpers::player_name_or_empty(world, player);
    let Some(&action) = args.first() else {
        send_sys_message(world, client_id, "Not allowed Action on Clan");
        show_main_page(world, client_id);
        return;
    };
    let clan_id = clans::clan_of(world, player);
    let is_leader = clan_id
        .and_then(|c| world.clans.get(&c))
        .is_some_and(|c| c.leader_id == player);
    if action != "create" && !is_leader {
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
    // Past the leader check every action but `create` has a clan.
    let cid = clan_id.unwrap_or(0);
    const USAGE: &str = "Usage: //pledge <setlevel|rep> <number>";
    let refuse = |world: &World, lines: &[&str]| {
        for line in lines {
            send_sys_message(world, client_id, line);
        }
        show_main_page(world, client_id);
    };
    match action {
        "create" => {
            let Some(clan_name) = parameter.filter(|p| !p.is_empty()) else {
                return refuse(world, &["Please, enter clan name."]);
            };
            let cet = world
                .objects
                .get_component::<Player>(&player)
                .map_or(0, |p| p.clan_create_expiry_time);
            if let Some(p) = world.objects.get_component_mut::<Player>(&player) {
                p.clan_create_expiry_time = 0;
            }
            if clans::create_clan(world, player, clan_name).is_some() {
                send_sys_message(
                    world,
                    client_id,
                    &format!("Clan {clan_name} created. Leader: {name}"),
                );
                return;
            }
            if let Some(p) = world.objects.get_component_mut::<Player>(&player) {
                p.clan_create_expiry_time = cet;
            }
            refuse(world, &["There was a problem while creating the clan."]);
        }
        "dismiss" => {
            clans::destroy_clan(world, cid);
            if clans::clan_of(world, player).is_none() {
                send_sys_message(world, client_id, "Clan disbanded.");
                return;
            }
            refuse(world, &["There was a problem while destroying the clan."]);
        }
        "info" => {
            let clan = match parameter {
                Some(n) => clans::by_name(world, n),
                None => world.clans.get(&cid),
            };
            if let Some(clan) = clan {
                let pkt = server_packets::gm_view_pledge_info(
                    clan,
                    clans::pledge_standing(world, clan.id),
                    &helpers::player_name_or_empty(world, player),
                    &world.objects,
                );
                send_to_client(world, client_id, pkt);
            }
        }
        "setlevel" => {
            let Some(param) = parameter else {
                return refuse(world, &[USAGE]);
            };
            let Ok(level) = param.parse::<i32>() else {
                return refuse(world, &["Level incorrect.", USAGE]);
            };
            if !(0..=world.data.clan_levels.max_level()).contains(&level) {
                return refuse(world, &["Level incorrect.", USAGE]);
            }
            clans::set_clan_level(world, cid, level);
            let exp = world.data.clan_levels.level_exp(level);
            clans::pledge_v3::set_exp(world, cid, gm, exp);
            let clan_name = clan_name_or_empty(world, cid);
            send_sys_message(
                world,
                client_id,
                &format!("You set level {level} for clan {clan_name}"),
            );
        }
        "rep" => {
            let Some(param) = parameter else {
                return refuse(world, &[USAGE]);
            };
            let Ok(points) = param.parse::<i32>() else {
                return refuse(world, &["Points incorrect.", USAGE]);
            };
            if world.clans.get(&cid).map_or(0, |c| c.level) < REP_POINTS_REWARD_LEVEL {
                return refuse(
                    world,
                    &["Only clans of level 5 or above may receive reputation points."],
                );
            }
            let score = clans::add_clan_reputation(world, cid, points).unwrap_or(0);
            let clan_name = clan_name_or_empty(world, cid);
            let (verb, dir) = if points > 0 {
                ("add", "to")
            } else {
                ("remove", "from")
            };
            refuse(
                world,
                &[&format!(
                    "You {verb} {} points {dir} {clan_name}'s reputation. Their current score is {score}",
                    points.unsigned_abs()
                )],
            );
        }
        "arena" => {
            match parameter.and_then(|p| p.parse::<i32>().ok()) {
                Some(stage) => {
                    use crate::game_loop::upkeep::global_vars::{self, MONSTER_ARENA_VARIABLE};
                    global_vars::set(world, &format!("{MONSTER_ARENA_VARIABLE}{cid}"), stage);
                    let clan_name = clan_name_or_empty(world, cid);
                    send_sys_message(
                        world,
                        client_id,
                        &format!("You set {stage} Monster Arena stage for clan {clan_name}"),
                    );
                }
                None => send_sys_message(world, client_id, "Usage: //pledge arena <number>"),
            }
            refuse(world, &["Clan command not allowed."]);
        }
        _ => refuse(world, &["Clan action not allowed."]),
    }
}

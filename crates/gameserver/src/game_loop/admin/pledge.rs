//! `AdminPledge` + `AdminClan`'s `//clan_show_pending` — the Game panel's "Clan
//! Related" buttons. Clan create/dismiss/level/reputation drive the G11 clan
//! slice's mutation helpers in [`clans`]. The "War Related"
//! (castle / clan-hall / fort-siege), cursed-weapon, manor, grand-boss, olympiad
//! and hero buttons on the same panel stay unimplemented until their subsystems
//! land (G21/G24/G25).

use super::guard::{self, Guard, OrReject, Reject};
use crate::game_loop::clans::clan_name_or_empty;
use crate::game_loop::helpers::send_to_client;
use crate::game_loop::{clans, helpers};
use crate::model::Player;
use crate::network::server_packets::{self, SmParam, sm_ids};
use crate::world::World;

use super::send_sys_message;
use crate::game_loop::combat::target;

/// Re-show the Game panel (`game_menu.htm`) — Java `AdminPledge.showMainPage`,
/// run at the end of every branch.
fn show_main_page(world: &World, client_id: u32) {
    super::menu::show_admin_html(world, client_id, "game_menu.htm");
}

/// `AdminPledge.useAdminCommand`. `args` is the whitespace-split tail after
/// `admin_pledge`: `args[0]` is the action (create/info/setlevel/dismiss/rep),
/// `args[1]` its parameter. Operates on the GM's current target (which must be a
/// player) and finishes by re-showing the Game panel.
pub(super) fn admin_pledge(world: &mut World, client_id: u32, gm_object_id: i32, args: &[&str]) {
    let result = pledge_action(world, client_id, gm_object_id, args);
    // Java's `showMainPage` tail runs after every branch — including the failed
    // ones — but NOT when the handler threw, because the throw unwinds past it
    // into `AdminCommandHandler`. That is the whole reason `Reject::Abort`
    // exists, and the reason this tail lives here rather than in `guard`.
    let reached_tail = !matches!(result, Err(Reject::Abort(_)));
    guard::finish(world, client_id, result);
    if reached_tail {
        show_main_page(world, client_id);
    }
}

/// The body of [`admin_pledge`]; every precondition bails through `?`.
fn pledge_action(world: &mut World, client_id: u32, gm_object_id: i32, args: &[&str]) -> Guard<()> {
    // Java: the target must be a player, else INVALID_TARGET + showMainPage.
    let target = target::current_player(world, gm_object_id).or_sm(sm_ids::INVALID_TARGET)?;

    // Java requires BOTH an action and a parameter token for every sub-command —
    // including `info`/`dismiss`, whose Game-panel buttons carry no parameter, so
    // those buttons print "Missing parameters!" on retail too (the parameter is
    // then ignored by `info`). Kept faithful to `AdminPledge`.
    let (Some(action), Some(param)) = (args.first().copied(), args.get(1).copied()) else {
        return Err(Reject::Msg("Missing parameters!".to_string()));
    };

    let clan_id = clans::clan_of(world, target);
    let target_name = helpers::player_name_or_empty(world, target);

    match action {
        "create" => {
            if clan_id.is_some() {
                send_sys_message(world, client_id, "Target player has clan!");
            } else {
                // Java: save the recreate cooldown, zero it so `createClan`'s
                // expiry guard passes, then restore it if creation fails.
                let penalty = world
                    .objects
                    .get_component::<Player>(&target)
                    .map(|p| p.clan_create_expiry_time)
                    .unwrap_or(0);
                if let Some(p) = world.objects.get_component_mut::<Player>(&target) {
                    p.clan_create_expiry_time = 0;
                }
                match clans::create_clan(world, target, param) {
                    Some(_) => send_sys_message(
                        world,
                        client_id,
                        &format!("Clan {param} created. Leader: {target_name}"),
                    ),
                    None => {
                        if let Some(p) = world.objects.get_component_mut::<Player>(&target) {
                            p.clan_create_expiry_time = penalty;
                        }
                        send_sys_message(
                            world,
                            client_id,
                            "There was a problem while creating the clan.",
                        );
                    }
                }
            }
        }
        "dismiss" => {
            let cid = clan_id.or_msg("Target player has no clan!")?;
            // Java: "$s1 is not a clan leader." then showMainPage + return.
            world
                .clans
                .get(&cid)
                .is_some_and(|c| c.leader_id == target)
                .then_some(())
                .or_sm_with(
                    sm_ids::S1_IS_NOT_A_CLAN_LEADER,
                    vec![SmParam::Text(target_name.clone())],
                )?;
            clans::destroy_clan(world, cid);
            // Java re-reads targetPlayer.getClan() after destroyClan.
            let still_in_clan = world
                .objects
                .get_component::<Player>(&target)
                .is_some_and(|p| p.clan_id != 0);
            if still_in_clan {
                send_sys_message(
                    world,
                    client_id,
                    "There was a problem while destroying the clan.",
                );
            } else {
                send_sys_message(world, client_id, "Clan disbanded.");
            }
        }
        "info" => {
            let cid = clan_id.or_msg("Target player has no clan!")?;
            if let Some(clan) = world.clans.get(&cid) {
                let pkt = server_packets::gm_view_pledge_info(
                    clan,
                    crate::game_loop::clans::pledge_standing(world, clan.id),
                    &target_name,
                    &world.objects,
                );
                send_to_client(world, client_id, pkt);
            }
        }
        "setlevel" => {
            let cid = clan_id.or_msg("Target player has no clan!")?;
            // Java calls Integer.parseInt(param) unguarded here (unlike `rep`'s
            // try/catch): a non-numeric param throws to the command handler's
            // exception line, with no "Level incorrect." and no showMainPage.
            let level = param.parse::<i32>().ok().or_abort(format!(
                "Exception during execution of  'admin_pledge {}': java.lang.NumberFormatException: For input string: \"{param}\"",
                args.join(" ")
            ))?;
            // Java: `0..=ClanLevelData.getMaxLevel()`, and the clan exp set to
            // the level's, credited to the GM.
            if (0..=world.data.clan_levels.max_level()).contains(&level) {
                clans::set_clan_level(world, cid, level);
                let exp = world.data.clan_levels.level_exp(level);
                clans::pledge_v3::set_exp(world, cid, gm_object_id, exp);
                let name = clan_name_or_empty(world, cid);
                send_sys_message(
                    world,
                    client_id,
                    &format!("You set level {level} for clan {name}"),
                );
            } else {
                send_sys_message(world, client_id, "Level incorrect.");
            }
        }
        "rep" => {
            let cid = clan_id.or_msg("Target player has no clan!")?;
            if world.clans.get(&cid).is_some_and(|c| c.level < 5) {
                return Err(Reject::Msg(
                    "Only clans of level 5 or above may receive reputation points.".to_string(),
                ));
            }
            match param.parse::<i32>() {
                Ok(points) => {
                    if let Some(score) = clans::add_clan_reputation(world, cid, points) {
                        let name = clan_name_or_empty(world, cid);
                        let (verb, dir) = if points > 0 {
                            ("add", "to")
                        } else {
                            ("remove", "from")
                        };
                        send_sys_message(
                            world,
                            client_id,
                            &format!(
                                "You {verb} {} points {dir} {name}'s reputation. Their current score is {score}",
                                points.abs()
                            ),
                        );
                    }
                }
                Err(_) => send_sys_message(world, client_id, "Usage: //pledge <rep> <number>"),
            }
        }
        // Unknown action: Java's inner switch has no default, so it silently
        // falls through to showMainPage.
        _ => {}
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Category-4 sweep: `AdminClan` leader override + `AdminSkill` clan skill
// ---------------------------------------------------------------------------

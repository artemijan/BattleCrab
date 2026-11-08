//! `AdminOlympiad` — `//olympiad_game`, `//addolypoints`,
//! `//removeolypoints`, `//setolypoints`.
//!
//! Java quirks kept:
//! - The points are `Integer.decode` of the next token after an
//!   `isNumeric` check (digits only: `010` is 8, a sign is refused as `-1`);
//!   a missing token is the uncaught `NoSuchElementException`.
//! - `//addolypoints` clamps at 0 and refuses past 1000; it creates the
//!   noble record if there is none.
//! - `//removeolypoints` needs an existing record and only clamps at 0.
//! - `//setolypoints` *subtracts* the value, and its range check
//!   (`points < 1 && points > 1000`) never holds.
//! - The checks print `Player.toString()`, `Player:<name>[<objectId>]`.
//! - `//olympiad_game` takes the first free stadium (or does nothing). The
//!   port's own match ceremony runs it; Java's `OlympiadGameNonClassed` and
//!   stadium tasks come with batch 7's olympiad match-making.

use super::{find_online_player, send_sys_message};
use crate::game_loop::combat::target::current_player;
use crate::model::Player;
use crate::model::olympiad::NobleStats;
use crate::network::server_packets::sm_ids;
use crate::world::World;

pub(super) fn admin_olympiad(world: &mut World, client_id: u32, gm: i32, full: &str) {
    let mut st = full.split_whitespace();
    let cmd = st.next().unwrap_or_default();
    match cmd {
        "admin_olympiad_game" => olympiad_game(world, client_id, gm, st.next()),
        "admin_addolypoints" | "admin_removeolypoints" | "admin_setolypoints" => {
            let verb = &cmd[6..cmd.len() - 9];
            let Some(player) = current_player(world, gm) else {
                send_sys_message(
                    world,
                    client_id,
                    &format!(
                        "Usage: target a player and write the amount of points you would like to {verb}."
                    ),
                );
                send_sys_message(world, client_id, &format!("Example: //{verb}olypoints 10"));
                send_sys_message(
                    world,
                    client_id,
                    "However, keep in mind that you can't have less than 0 or more than 1000 points.",
                );
                return;
            };
            let Some(token) = st.next() else {
                super::handler_exception(
                    world,
                    client_id,
                    full,
                    "java.util.NoSuchElementException",
                );
                return;
            };
            let val = if commons::util::is_numeric(token) {
                match super::pforge::decode_int(token) {
                    Some(v) => v,
                    None => {
                        super::handler_nfe(world, client_id, full, token);
                        return;
                    }
                }
            } else {
                -1
            };
            if val == -1 {
                send_sys_message(
                    world,
                    client_id,
                    &format!("Syntax: //{verb}olypoints <points>"),
                );
                return;
            }
            let Some((noble, name, base)) = world
                .objects
                .get_component::<Player>(&player)
                .map(|p| (p.is_noble, p.name.clone(), p.base_class_id))
            else {
                return;
            };
            if !noble {
                send_sys_message(world, client_id, "This player is not noblesse!");
                return;
            }
            let start = world.cfg.olympiad.start_points;
            let points = match verb {
                "add" => {
                    let old = noble_points(world, player, base, &name, start);
                    let points = old.wrapping_add(val).max(0);
                    if points > 1000 {
                        send_sys_message(
                            world,
                            client_id,
                            "You can't set more than 1000 or less than 0 Olympiad points!",
                        );
                        return;
                    }
                    points
                }
                "remove" => {
                    let Some(n) = world.olympiad.nobles.get(&player) else {
                        send_sys_message(
                            world,
                            client_id,
                            "This player hasn't played on Olympiad yet!",
                        );
                        return;
                    };
                    n.points.wrapping_sub(val).max(0)
                }
                // `(points < 1) && (points > 1000)` is never true.
                _ => noble_points(world, player, base, &name, start).wrapping_sub(val),
            };
            if let Some(n) = world.olympiad.nobles.get_mut(&player) {
                n.points = points;
            }
            send_sys_message(
                world,
                client_id,
                &format!("Player {name} now has {points} Olympiad points."),
            );
        }
        _ => {}
    }
}

/// `Olympiad.getNoblePoints(player)`: creates the record when missing.
fn noble_points(world: &mut World, oid: i32, base: i32, name: &str, start: i32) -> i32 {
    world
        .olympiad
        .nobles
        .entry(oid)
        .or_insert_with(|| NobleStats::fresh(base, name.to_string(), start))
        .points
}

fn olympiad_game(world: &mut World, client_id: u32, gm: i32, name: Option<&str>) {
    let Some(name) = name else {
        send_sys_message(world, client_id, "Syntax: //olympiad_game <player name>");
        return;
    };
    let Some(player) = find_online_player(world, name) else {
        crate::game_loop::helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::YOUR_TARGET_CANNOT_BE_FOUND,
        );
        return;
    };
    if player == gm {
        crate::game_loop::helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::YOU_CANNOT_USE_THIS_ON_YOURSELF,
        );
        return;
    }
    if !check_player(world, client_id, player) || !check_player(world, client_id, gm) {
        return;
    }
    use crate::game_loop::olympiad::NUM_ARENAS;
    let Some(arena) =
        (0..NUM_ARENAS).find(|a| !world.olympiad.matches.iter().any(|m| m.arena == *a))
    else {
        return;
    };
    world.olympiad.in_competition.insert(gm);
    world.olympiad.in_competition.insert(player);
    crate::game_loop::olympiad::matches::start_match(world, arena, gm, player);
}

/// `checkplayer`.
fn check_player(world: &mut World, client_id: u32, oid: i32) -> bool {
    let Some((name, sub, class_id, base)) = world.objects.get_component::<Player>(&oid).map(|p| {
        (
            p.name.clone(),
            p.class_index != 0,
            p.class_id,
            p.base_class_id,
        )
    }) else {
        return false;
    };
    let shown = format!("Player:{name}[{oid}]");
    let start = world.cfg.olympiad.start_points;
    let message = if sub {
        format!("Player {shown} subclass active.")
    } else if crate::game_loop::helpers::class_level(world, class_id) < 3 {
        format!("Player {shown} has not 3rd class.")
    } else if noble_points(world, oid, base, &name, start) <= 0 {
        format!("Player {shown} has 0 oly points (add them with (//addolypoints).")
    } else if world.olympiad.is_registered(oid) {
        format!("Player {shown} registered to oly.")
    } else {
        return true;
    };
    send_sys_message(world, client_id, &message);
    false
}

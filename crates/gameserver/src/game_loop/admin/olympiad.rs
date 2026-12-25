//! `AdminOlympiad`: `//olympiad_game <name>` pits the GM against a player in
//! a free stadium, and `//addolypoints`, `//removeolypoints`,
//! `//setolypoints` edit the targeted noble's Olympiad points.
//!
//! **F163:** Java reads the number with a bare `nextToken()`, so a command
//! typed without one throws instead of printing its syntax line; here it
//! prints the line. It also lets `//olympiad_game` pull a player who is
//! fighting in one stadium into a second; here a fighter counts as
//! registered and is refused.
//!
//! **F164:** Java's `//setolypoints N` stores *old − N* and its range check
//! `(points < 1) && (points > 1000)` can never hold. Here the points become
//! N, and N above 1000 is refused with Java's message.

use super::send_message;
use crate::game_loop::combat::target;
use crate::game_loop::helpers::send_sm_bare_to_client;
use crate::game_loop::olympiad;
use crate::game_loop::world::World;
use data::model::Player;
use data::model::olympiad::CompetitionType;
use network::server_packets::sm_ids;

pub(super) fn admin_olympiad(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    command: &str,
    args: &[&str],
) {
    match command {
        "admin_olympiad_game" => olympiad_game(world, client_id, object_id, args),
        "admin_addolypoints" => add_points(world, client_id, object_id, args),
        "admin_removeolypoints" => remove_points(world, client_id, object_id, args),
        _ => set_points(world, client_id, object_id, args),
    }
}

/// `Player.toString()`: `Player:<name>[<object id>]`.
fn describe(world: &World, object_id: i32) -> String {
    let name = crate::game_loop::helpers::player_name_or_empty(world, object_id);
    format!("Player:{name}[{object_id}]")
}

/// `Olympiad.getNoblePoints`, which creates the noble's row on first read.
fn noble_points(world: &mut World, object_id: i32) -> i32 {
    let Some((base, name)) = world
        .objects
        .get_component::<Player>(&object_id)
        .map(|p| (p.base_class_id, p.name.clone()))
    else {
        return 0;
    };
    let start = world.cfg.olympiad.start_points;
    world
        .olympiad
        .noble_points_or_create(object_id, base, &name, start)
}

/// `AdminOlympiad.checkplayer`.
fn check_player(world: &mut World, client_id: u32, object_id: i32) -> bool {
    let Some((sub, class_id)) = world
        .objects
        .get_component::<Player>(&object_id)
        .map(|p| (p.is_subclass_active(), p.class_id))
    else {
        return false;
    };
    let who = describe(world, object_id);
    let refusal = if sub {
        Some(format!("Player {who} subclass active."))
    } else if data::model::class_names::class_level(class_id) < 3 {
        Some(format!("Player {who} has not 3rd class."))
    } else if noble_points(world, object_id) <= 0 {
        Some(format!(
            "Player {who} has 0 oly points (add them with (//addolypoints)."
        ))
    } else if olympiad::registration::is_registered_in_comp(world, object_id) {
        Some(format!("Player {who} registered to oly."))
    } else {
        None
    };
    match refusal {
        Some(text) => {
            send_message(world, client_id, &text);
            false
        }
        None => true,
    }
}

/// `//olympiad_game <name>`: the GM and the player in the first idle
/// stadium, as an all-class bout. No idle stadium: nothing happens.
fn olympiad_game(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    let Some(name) = args.first() else {
        send_message(world, client_id, "Syntax: //olympiad_game <player name>");
        return;
    };
    let Some(player) = super::lookup::find_online_player(world, name) else {
        send_sm_bare_to_client(world, client_id, sm_ids::YOUR_TARGET_CANNOT_BE_FOUND);
        return;
    };
    if player == object_id {
        send_sm_bare_to_client(world, client_id, sm_ids::YOU_CANNOT_USE_THIS_ON_YOURSELF);
        return;
    }
    if !check_player(world, client_id, player) || !check_player(world, client_id, object_id) {
        return;
    }
    let Some(arena) =
        (0..olympiad::stadium::STADIUM_COUNT).find(|&a| world.olympiad.match_in(a).is_none())
    else {
        return;
    };
    olympiad::matches::start_match(world, arena, CompetitionType::NonClassed, object_id, player);
}

/// The targeted player for the points commands (`target.asPlayer()`).
fn target_player(world: &World, object_id: i32) -> Option<i32> {
    target::current(world, object_id).filter(|t| world.objects.has_component::<Player>(t))
}

/// `AdminOlympiad.parseInt`: digits only (`StringUtil.isNumeric`), else none.
fn parse_points(args: &[&str]) -> Option<i32> {
    args.first()
        .filter(|a| !a.is_empty() && a.bytes().all(|b| b.is_ascii_digit()))
        .and_then(|a| a.parse().ok())
}

fn usage(world: &World, client_id: u32, verb: &str, command: &str) {
    send_message(
        world,
        client_id,
        &format!("Usage: target a player and write the amount of points you would like to {verb}."),
    );
    send_message(world, client_id, &format!("Example: //{command} 10"));
    send_message(
        world,
        client_id,
        "However, keep in mind that you can't have less than 0 or more than 1000 points.",
    );
}

/// The checks the three points commands share: a player target, a number,
/// and noblesse. Returns the target and the number.
fn points_target(
    world: &World,
    client_id: u32,
    object_id: i32,
    args: &[&str],
    verb: &str,
    command: &str,
) -> Option<(i32, i32)> {
    let Some(player) = target_player(world, object_id) else {
        usage(world, client_id, verb, command);
        return None;
    };
    let Some(val) = parse_points(args) else {
        send_message(world, client_id, &format!("Syntax: //{command} <points>"));
        return None;
    };
    if !world
        .objects
        .get_component::<Player>(&player)
        .is_some_and(|p| p.is_noble)
    {
        send_message(world, client_id, "This player is not noblesse!");
        return None;
    }
    Some((player, val))
}

fn set_noble_points(world: &mut World, client_id: u32, player: i32, points: i32) {
    if let Some(n) = world.olympiad.nobles.get_mut(&player) {
        n.points = points;
    }
    let name = crate::game_loop::helpers::player_name_or_empty(world, player);
    send_message(
        world,
        client_id,
        &format!("Player {name} now has {points} Olympiad points."),
    );
}

fn add_points(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    let Some((player, val)) =
        points_target(world, client_id, object_id, args, "add", "addolypoints")
    else {
        return;
    };
    let points = (noble_points(world, player).saturating_add(val)).max(0);
    if points > 1000 {
        send_message(
            world,
            client_id,
            "You can't set more than 1000 or less than 0 Olympiad points!",
        );
        return;
    }
    set_noble_points(world, client_id, player, points);
}

fn remove_points(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    let Some((player, val)) = points_target(
        world,
        client_id,
        object_id,
        args,
        "remove",
        "removeolypoints",
    ) else {
        return;
    };
    // `getNobleStats` without creating: a noble who never played is refused.
    let Some(old) = world.olympiad.nobles.get(&player).map(|n| n.points) else {
        send_message(
            world,
            client_id,
            "This player hasn't played on Olympiad yet!",
        );
        return;
    };
    set_noble_points(world, client_id, player, (old - val).max(0));
}

fn set_points(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    let Some((player, val)) =
        points_target(world, client_id, object_id, args, "set", "setolypoints")
    else {
        return;
    };
    if val > 1000 {
        send_message(
            world,
            client_id,
            "You can't set more than 1000 or less than 0 Olympiad points! or lower then 0",
        );
        return;
    }
    // `getPlayerSet` creates the row for a noble who never played.
    noble_points(world, player);
    set_noble_points(world, client_id, player, val);
}

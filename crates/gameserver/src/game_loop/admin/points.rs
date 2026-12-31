use crate::game_loop::helpers::{format_amount, nth_arg};
use crate::game_loop::world::World;
use data::model::Player;
use network::server_packets;

use super::{lookup::target_player, menu::show_admin_html_replace, send_message};
use crate::game_loop::helpers::player_name_or_empty;

const PRIME_PAGE: &str = "primepoints.htm";
const PCCAFE_PAGE: &str = "pccafe.htm";

fn max_points(world: &World) -> i32 {
    world.cfg.premium.pc_cafe_max_points
}

pub(super) fn admin_pccafepoints(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    if let Some(&action) = args.first() {
        let target = target_player(world, object_id);
        let Some(value_tok) = args.get(1) else { return };
        let Some(value) = value_tok.parse::<i32>().ok() else {
            show_points_menu(world, client_id, object_id, PCCAFE_PAGE, points_of);
            send_message(world, client_id, "Invalid Value!");
            return;
        };
        let name = player_name_or_empty(world, target);
        let cur = points_of(world, target);
        match action {
            "set" => {
                if value > max_points(world) {
                    show_points_menu(world, client_id, object_id, PCCAFE_PAGE, points_of);
                    send_message(
                        world,
                        client_id,
                        &format!("You cannot set more than {} PC points!", max_points(world)),
                    );
                    return;
                }
                let value = value.max(0);
                set_points(world, target, value);
                announce(
                    world,
                    client_id,
                    target,
                    &format!("Admin set your PC Cafe point(s) to {value}!"),
                    &format!("You set {value} PC Cafe point(s) to player {name}"),
                );
                send_pccafe_packet(world, target, value, value);
            }
            "increase" => {
                if cur == max_points(world) {
                    show_points_menu(world, client_id, object_id, PCCAFE_PAGE, points_of);
                    send_message(
                        world,
                        client_id,
                        &format!("{name} already have max count of PC points!"),
                    );
                    return;
                }
                let new_count = cur.saturating_add(value).clamp(0, max_points(world));
                set_points(world, target, new_count);
                announce(
                    world,
                    client_id,
                    target,
                    &format!("Admin increased your PC Cafe point(s) by {value}!"),
                    &format!("You increased PC Cafe point(s) of {name} by {value}"),
                );
                send_pccafe_packet(world, target, new_count, value);
            }
            "decrease" => {
                if cur == 0 {
                    show_points_menu(world, client_id, object_id, PCCAFE_PAGE, points_of);
                    send_message(
                        world,
                        client_id,
                        &format!("{name} already have min count of PC points!"),
                    );
                    return;
                }
                let new_count = cur.saturating_sub(value).max(0);
                set_points(world, target, new_count);
                announce(
                    world,
                    client_id,
                    target,
                    &format!("Admin decreased your PC Cafe point(s) by {value}!"),
                    &format!("You decreased PC Cafe point(s) of {name} by {value}"),
                );
                send_pccafe_packet(
                    world,
                    target,
                    points_of(world, target),
                    value.saturating_neg(),
                );
            }
            "rewardOnline" => {
                let range = nth_arg::<i32>(args, 2).unwrap_or(0);
                let count = reward_online_pccafe(world, object_id, value, range);
                if range <= 0 {
                    send_message(
                        world,
                        client_id,
                        &format!(
                            "You increased PC Cafe point(s) of all online players ({count}) by {value}."
                        ),
                    );
                } else {
                    send_message(
                        world,
                        client_id,
                        &format!(
                            "You increased PC Cafe point(s) of all players ({count}) in range {range} by {value}."
                        ),
                    );
                }
            }
            _ => {}
        }
    }
    show_points_menu(world, client_id, object_id, PCCAFE_PAGE, points_of);
}

fn rewarded_players(world: &World, gm_oid: i32, range: i32) -> Vec<i32> {
    if range <= 0 {
        world.in_game_player_oids().collect()
    } else {
        super::lookup::creatures_in_range(world, gm_oid, range, true, false)
    }
}

fn reward_online_pccafe(world: &mut World, gm_oid: i32, value: i32, range: i32) -> i32 {
    let mut count = 0;
    for t in rewarded_players(world, gm_oid, range) {
        let Some(cur) = world
            .objects
            .get_component::<Player>(&t)
            .map(|p| p.pccafe_points)
        else {
            continue;
        };
        let new_count = cur.saturating_add(value).clamp(0, max_points(world));
        set_points(world, t, new_count);
        send_player_message(
            world,
            t,
            &format!("Admin increased your PC Cafe point(s) by {value}!"),
        );
        send_pccafe_packet(world, t, new_count, value);
        count += 1;
    }
    count
}

/// Prime points are account-scoped; the per-player mirror is written through to
/// the DB on each change.
pub(super) fn admin_primepoints(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    if let Some(&action) = args.first() {
        let target = target_player(world, object_id);
        let Some(value_tok) = args.get(1) else { return };
        let Some(value) = value_tok.parse::<i32>().ok() else {
            show_points_menu(world, client_id, object_id, PRIME_PAGE, prime_of);
            send_message(world, client_id, "Invalid Value!");
            return;
        };
        let name = player_name_or_empty(world, target);
        let cur = prime_of(world, target);
        match action {
            "set" => {
                set_prime(world, target, value);
                let stored = value.max(0);
                announce(
                    world,
                    client_id,
                    target,
                    &format!("Admin set your Prime Point(s) to {stored}!"),
                    &format!("You set {stored} Prime Point(s) to player {name}"),
                );
            }
            "increase" => {
                if cur == i32::MAX {
                    show_points_menu(world, client_id, object_id, PRIME_PAGE, prime_of);
                    send_message(
                        world,
                        client_id,
                        &format!("{name} already have max count of Prime Points!"),
                    );
                    return;
                }
                let new_count = cur.saturating_add(value).max(0);
                set_prime(world, target, new_count);
                announce(
                    world,
                    client_id,
                    target,
                    &format!("Admin increase your Prime Point(s) by {value}!"),
                    &format!("You increased Prime Point(s) of {name} by {value}"),
                );
            }
            "decrease" => {
                if cur == 0 {
                    show_points_menu(world, client_id, object_id, PRIME_PAGE, prime_of);
                    send_message(
                        world,
                        client_id,
                        &format!("{name} already have min count of Prime Points!"),
                    );
                    return;
                }
                let new_count = cur.saturating_sub(value).max(0);
                set_prime(world, target, new_count);
                announce(
                    world,
                    client_id,
                    target,
                    &format!("Admin decreased your Prime Point(s) by {value}!"),
                    &format!("You decreased Prime Point(s) of {name} by {value}"),
                );
            }
            "rewardOnline" => {
                let range = nth_arg::<i32>(args, 2).unwrap_or(0);
                let count = reward_online_prime(world, object_id, value, range);
                if range <= 0 {
                    send_message(
                        world,
                        client_id,
                        &format!(
                            "You increased Prime Point(s) of all online players ({count}) by {value}."
                        ),
                    );
                } else {
                    send_message(
                        world,
                        client_id,
                        &format!(
                            "You increased Prime Point(s) of all players ({count}) in range {range} by {value}."
                        ),
                    );
                }
            }
            _ => {}
        }
    }
    show_points_menu(world, client_id, object_id, PRIME_PAGE, prime_of);
}

fn reward_online_prime(world: &mut World, gm_oid: i32, value: i32, range: i32) -> i32 {
    let mut count = 0;
    for t in rewarded_players(world, gm_oid, range) {
        let Some(cur) = world
            .objects
            .get_component::<Player>(&t)
            .map(|p| p.prime_points)
        else {
            continue;
        };
        if cur == i32::MAX {
            continue;
        }
        let new_count = cur.saturating_add(value).max(0);
        set_prime(world, t, new_count);
        send_player_message(
            world,
            t,
            &format!("Admin increase your Prime Point(s) by {value}!"),
        );
        count += 1;
    }
    count
}

fn show_points_menu(
    world: &World,
    client_id: u32,
    object_id: i32,
    page: &str,
    points: fn(&World, i32) -> i32,
) {
    let target = target_player(world, object_id);
    let points = format_amount(i64::from(points(world, target)));
    let name = player_name_or_empty(world, target);
    show_admin_html_replace(
        world,
        client_id,
        page,
        &[("points", points), ("targetName", name)],
    );
}

fn prime_of(world: &World, target: i32) -> i32 {
    world.comp_or(target, 0, |p: &Player| p.prime_points)
}

fn set_prime(world: &mut World, target: i32, value: i32) {
    let value = value.max(0);
    let Some(account) = ({
        let p = world.objects.get_component_mut::<Player>(&target);
        p.map(|p| {
            p.prime_points = value;
            p.account.clone()
        })
    }) else {
        return;
    };
    let _ = world.db.send(db::DbCommand::StoreAccountVar {
        account_name: account,
        var: "PRIME_POINTS".to_string(),
        value: value.to_string(),
    });
}

fn points_of(world: &World, target: i32) -> i32 {
    world.comp_or(target, 0, |p: &Player| p.pccafe_points)
}

fn set_points(world: &mut World, target: i32, value: i32) {
    let capped = value.min(max_points(world));
    if let Some(p) = world.objects.get_component_mut::<Player>(&target) {
        p.pccafe_points = capped;
    }
}

fn announce(world: &World, client_id: u32, target: i32, to_target: &str, to_gm: &str) {
    send_player_message(world, target, to_target);
    send_message(world, client_id, to_gm);
}

fn send_player_message(world: &World, target: i32, text: &str) {
    if let Some(cid) = super::helpers::client_for_player(world, target) {
        send_message(world, cid, text);
    }
}

fn send_pccafe_packet(world: &World, target: i32, points: i32, add: i32) {
    super::helpers::send_to_player(
        world,
        target,
        server_packets::ex_pccafe_point_info(points, add, 1),
    );
}

//! Loyalty/currency point commands — `AdminPcCafePoints` (`//pccafepoints`,
//! character-scoped `characters.pccafe_points`) and `AdminPrimePoints`
//! (`//primepoints`, account-scoped `account_gsdata` "PRIME_POINTS"). Both
//! operate on the current target player (or the GM when nothing/no player is
//! targeted) and re-render their HTML menu after every action, exactly like the
//! Java handlers.

use crate::game_loop::helpers::format_amount;
use crate::model::Player;
use crate::network::server_packets;
use crate::world::World;

use super::{menu::send_admin_htm, send_message, send_sys_message};
use crate::game_loop::helpers::player_name_or_empty;

/// `Config.PC_CAFE_MAX_POINTS` — the stored-value ceiling, read from
/// `config/Custom/PremiumSystem.ini` alongside the rest of the PC-café block.
///
/// It used to be inlined here as 200 000 with a comment crediting
/// `config/Custom/PcCafe.ini`. That file exists on this dist but **no Java
/// constant names it**, so nothing reads it — `CUSTOM_PREMIUM_SYSTEM_CONFIG_FILE`
/// is the only PC-café config path. Both files happen to say 200 000, so the
/// value was right and the provenance was not.
fn max_points(world: &World) -> i32 {
    world.cfg.premium.pc_cafe_max_points
}

/// `AdminPcCafePoints` — the `//pccafepoints [action] [value] [range]` command
/// and the `pccafe.htm` menu it renders. `action` ∈ `set`/`increase`/`decrease`
/// (target player or self) or `rewardOnline` (every online / in-range player).
/// With no action it just (re)opens the menu.
///
/// The arithmetic is Java's `int` arithmetic: `increase` by a negative value
/// that takes the count below zero lands on the maximum (`pcCafeCount < 0` →
/// `PC_CAFE_MAX_POINTS`), and a sum past `Integer.MAX_VALUE` wraps and does
/// the same.
pub(super) fn admin_pccafepoints(world: &mut World, client_id: u32, object_id: i32, full: &str) {
    // `actualCommand.equals("admin_pccafepoints")` — case-sensitive, unlike
    // the handler lookup that routed it here.
    if full.split(' ').find(|t| !t.is_empty()) != Some("admin_pccafepoints") {
        return;
    }
    let mut st = full.split(' ').filter(|t| !t.is_empty()).skip(1);
    if let Some(action) = st.next() {
        let target = points_target(world, object_id);
        // Java: no value token after the action → `return false` (no menu, no
        // message); a present-but-non-numeric value → menu + "Invalid Value!".
        let Some(value_tok) = st.next() else { return };
        let Ok(mut value) = value_tok.parse::<i32>() else {
            if show_pccafe_menu(world, client_id, object_id, full) {
                send_sys_message(world, client_id, "Invalid Value!");
            }
            return;
        };
        let name = player_name_or_empty(world, target);
        let cur = points_of(world, target);
        let max = max_points(world);
        match action {
            "set" => {
                if value > max {
                    if show_pccafe_menu(world, client_id, object_id, full) {
                        send_sys_message(
                            world,
                            client_id,
                            &format!("You cannot set more than {max} PC points!"),
                        );
                    }
                    return;
                }
                value = value.max(0);
                crate::game_loop::character::pc_cafe::set_points(world, target, value);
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
                if cur == max {
                    if show_pccafe_menu(world, client_id, object_id, full) {
                        send_message(
                            world,
                            client_id,
                            &format!("{name} already have max count of PC points!"),
                        );
                    }
                    return;
                }
                let mut new_count = cur.wrapping_add(value).min(max);
                if new_count < 0 {
                    new_count = max;
                }
                crate::game_loop::character::pc_cafe::set_points(world, target, new_count);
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
                    if show_pccafe_menu(world, client_id, object_id, full) {
                        send_message(
                            world,
                            client_id,
                            &format!("{name} already have min count of PC points!"),
                        );
                    }
                    return;
                }
                let new_count = cur.wrapping_sub(value).max(0);
                crate::game_loop::character::pc_cafe::set_points(world, target, new_count);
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
                    value.wrapping_neg(),
                );
            }
            "rewardOnline" => {
                // Java `rewardOnline`: the parsed `value` is the amount; the
                // optional next token is the range (a bad or missing one is 0,
                // every online player).
                let range = st.next().and_then(|t| t.parse::<i32>().ok()).unwrap_or(0);
                let count = reward_online_pccafe(world, object_id, value, range);
                if range <= 0 {
                    send_sys_message(
                        world,
                        client_id,
                        &format!(
                            "You increased PC Cafe point(s) of all online players ({count}) by {value}."
                        ),
                    );
                } else {
                    send_sys_message(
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
    show_pccafe_menu(world, client_id, object_id, full);
}

/// Both handlers' `getTarget`: `target.asPlayer()`, else the GM. A player is
/// itself and a summon (servitor or pet) its owner; anything else is the GM.
///
/// Gap: Java's `EffectPoint` and `Decoy` also answer `asPlayer()` with their
/// owner. The port's totems and decoys carry `SummonerRef`, but so do
/// script-summoned NPCs, which Java answers with null, so they fall back to
/// the GM here.
fn points_target(world: &World, gm_oid: i32) -> i32 {
    crate::game_loop::combat::target::current(world, gm_oid)
        .and_then(|t| {
            if world.objects.has_component::<Player>(&t) {
                Some(t)
            } else {
                crate::game_loop::servitor::owner_of(world, t)
            }
        })
        .unwrap_or(gm_oid)
}

/// The players `rewardOnline` walks: `World.getPlayers()` for no range, else
/// `World.getVisibleObjectsInRange(gm, Player.class, range)` (the 3×3×3
/// regions, same instance, 3D distance, the GM left out). Java's
/// `increaseForAll` then keeps only `isOnlineInt() == 1`, a player with a
/// connection.
fn reward_targets(world: &World, gm_oid: i32, range: i32) -> Vec<i32> {
    let targets: Vec<i32> = if range <= 0 {
        world.in_game_player_oids().collect()
    } else {
        crate::game_loop::helpers::visible_players_in_range(world, gm_oid, range)
    };
    targets
        .into_iter()
        .filter(|&t| super::helpers::client_for_player(world, t).is_some())
        .collect()
}

/// Java `AdminPcCafePoints.increaseForAll` — raise every target's PC-cafe
/// points by `value`; returns how many. Unlike `increase` it caps at
/// `Integer.MAX_VALUE`, not the PC maximum: a player already at
/// `Integer.MAX_VALUE` is skipped, and a negative result becomes it. The
/// stored value is still capped by `setPcCafePoints`, but the message and
/// the `ExPCCafePointInfo` carry the uncapped count.
fn reward_online_pccafe(world: &mut World, gm_oid: i32, value: i32, range: i32) -> i32 {
    let mut count = 0;
    for t in reward_targets(world, gm_oid, range) {
        let cur = points_of(world, t);
        if cur == i32::MAX {
            continue;
        }
        let mut new_count = cur.wrapping_add(value);
        if new_count < 0 {
            new_count = i32::MAX;
        }
        crate::game_loop::character::pc_cafe::set_points(world, t, new_count);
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

/// `AdminPrimePoints` — `//primepoints [action] [value] [range]` and the
/// `primepoints.htm` menu. Prime (NCoin) points are account-scoped: Java stores
/// them in the `account_gsdata` "PRIME_POINTS" variable via
/// `AccountVariables.setPrimePoints`/`storeMe` (always `max(value, 0)`).
/// This port keeps a per-player mirror (`Player.prime_points`, loaded at
/// enter-world) and write-throughs each change to the DB immediately. One
/// account has one online character here, so the per-player mirror is a
/// documented multi-box simplification.
///
/// `set` reports the value as typed, even a negative one that is stored as
/// 0. `increase` and `decrease` use Java's `int` arithmetic like
/// [`admin_pccafepoints`], with `Integer.MAX_VALUE` as the ceiling.
pub(super) fn admin_primepoints(world: &mut World, client_id: u32, object_id: i32, full: &str) {
    // `actualCommand.equals("admin_primepoints")`, as above.
    if full.split(' ').find(|t| !t.is_empty()) != Some("admin_primepoints") {
        return;
    }
    let mut st = full.split(' ').filter(|t| !t.is_empty()).skip(1);
    if let Some(action) = st.next() {
        let target = points_target(world, object_id);
        // Java: no value token → `return false` (no menu); non-numeric → menu +
        // "Invalid Value!".
        let Some(value_tok) = st.next() else { return };
        let Ok(value) = value_tok.parse::<i32>() else {
            if show_primepoints_menu(world, client_id, object_id, full) {
                send_sys_message(world, client_id, "Invalid Value!");
            }
            return;
        };
        let name = player_name_or_empty(world, target);
        let cur = prime_of(world, target);
        match action {
            "set" => {
                set_prime(world, target, value);
                announce(
                    world,
                    client_id,
                    target,
                    &format!("Admin set your Prime Point(s) to {value}!"),
                    &format!("You set {value} Prime Point(s) to player {name}"),
                );
            }
            "increase" => {
                if cur == i32::MAX {
                    if show_primepoints_menu(world, client_id, object_id, full) {
                        send_message(
                            world,
                            client_id,
                            &format!("{name} already have max count of Prime Points!"),
                        );
                    }
                    return;
                }
                let mut new_count = cur.wrapping_add(value);
                if new_count < 0 {
                    new_count = i32::MAX;
                }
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
                    if show_primepoints_menu(world, client_id, object_id, full) {
                        send_message(
                            world,
                            client_id,
                            &format!("{name} already have min count of Prime Points!"),
                        );
                    }
                    return;
                }
                let new_count = cur.wrapping_sub(value).max(0);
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
                let range = st.next().and_then(|t| t.parse::<i32>().ok()).unwrap_or(0);
                let count = reward_online_prime(world, object_id, value, range);
                if range <= 0 {
                    send_sys_message(
                        world,
                        client_id,
                        &format!(
                            "You increased Prime Point(s) of all online players ({count}) by {value}."
                        ),
                    );
                } else {
                    send_sys_message(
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
    show_primepoints_menu(world, client_id, object_id, full);
}

/// Java `AdminPrimePoints.increaseForAll` — raise every target's prime
/// points by `value`; a player at `Integer.MAX_VALUE` is skipped and a
/// negative result becomes it. Returns how many were raised.
fn reward_online_prime(world: &mut World, gm_oid: i32, value: i32, range: i32) -> i32 {
    let mut count = 0;
    for t in reward_targets(world, gm_oid, range) {
        let cur = prime_of(world, t);
        if cur == i32::MAX {
            continue;
        }
        let mut new_count = cur.wrapping_add(value);
        if new_count < 0 {
            new_count = i32::MAX;
        }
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

/// `showMenuHtml`: `primepoints.htm` for the current target. Returns whether
/// it went out; a missing page is `setHtml`'s exception instead.
fn show_primepoints_menu(world: &World, client_id: u32, object_id: i32, full: &str) -> bool {
    let target = points_target(world, object_id);
    let points = format_amount(prime_of(world, target) as i64);
    let name = player_name_or_empty(world, target);
    send_admin_htm(
        world,
        client_id,
        full,
        1,
        "primepoints.htm",
        &[("points", points), ("targetName", name)],
    )
}

fn prime_of(world: &World, target: i32) -> i32 {
    world
        .objects
        .get_component::<Player>(&target)
        .map_or(0, |p| p.prime_points)
}

/// Java `Player.setPrimePoints` — store `max(value, 0)` on the account var,
/// with immediate write-through to `account_gsdata` (Java `storeMe`).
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
    let _ = world.db.send(crate::db::DbCommand::StoreAccountVar {
        account_name: account,
        var: "PRIME_POINTS".to_string(),
        value: value.to_string(),
    });
}

/// `showMenuHtml`: `pccafe.htm` for the current target. Returns whether it
/// went out; a missing page is `setHtml`'s exception instead.
fn show_pccafe_menu(world: &World, client_id: u32, object_id: i32, full: &str) -> bool {
    let target = points_target(world, object_id);
    let points = format_amount(points_of(world, target) as i64);
    let name = player_name_or_empty(world, target);
    send_admin_htm(
        world,
        client_id,
        full,
        1,
        "pccafe.htm",
        &[("points", points), ("targetName", name)],
    )
}

fn points_of(world: &World, target: i32) -> i32 {
    world
        .objects
        .get_component::<Player>(&target)
        .map_or(0, |p| p.pccafe_points)
}

/// Tell the target what a GM just did to them, and confirm it back to the GM.
///
/// Every `set` / `increase` / `decrease` arm of both point commands sends this
/// pair; only the two message texts differ.
fn announce(world: &World, client_id: u32, target: i32, to_target: &str, to_gm: &str) {
    send_player_message(world, target, to_target);
    send_sys_message(world, client_id, to_gm);
}

/// Java `target.sendMessage(...)` — a system message to the target player (the
/// GM themselves when self-targeted).
fn send_player_message(world: &World, target: i32, text: &str) {
    if let Some(cid) = super::helpers::client_for_player(world, target) {
        send_message(world, cid, text);
    }
}

/// Push an `ExPCCafePointInfo` to the target player so the client updates its
/// point display (`time = 1`, matching the Java admin handler).
fn send_pccafe_packet(world: &World, target: i32, points: i32, add: i32) {
    super::helpers::send_to_player(
        world,
        target,
        server_packets::ex_pccafe_point_info(points, add, 1),
    );
}

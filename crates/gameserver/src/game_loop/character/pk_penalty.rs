//! The PK penalty list (`World.addPkPlayer` / `removePkPlayer`,
//! `RequestExPkPenaltyList` 0x1C2 and `RequestExPkPenaltyListOnlyLoc`
//! 0x1C3): the top PKs and the time the list last changed.
//!
//! `PkPenaltyList` is False on this dist, so both answers list nobody; the
//! time still moves as Java moves it.
//!
//! Java quirks kept:
//! - A character joins when their PK count is set above
//!   `PkPenaltyMinimumCount`, whatever their reputation; at login also when
//!   it is above it with a negative reputation. A reputation change to 0 or
//!   more takes them off and stamps the time, even when they were not on
//!   it; so does every join, even one already on the list.
//! - Past 29 entries a newcomer only gets in by pushing out one with fewer
//!   PKs; one already on the list can push another out too.
//! - The time is `(int) currentTimeMillis() / 1000`: the milliseconds are
//!   cut to an int before the division.
//! - A character leaves on logout only with a negative reputation.
//! - The names are padded to 23 characters.
//!
//! Differences:
//! - Java's set holds `Player` objects in identity-hash order; here they keep
//!   join order. An entry for a character no longer in the world is not
//!   listed (Java lists the stale object).

use crate::game_loop::helpers;
use crate::model::Player;
use crate::network::server_packets as sp;
use crate::world::World;

/// `_pkPlayers` holds at most this many before a newcomer must push one
/// out.
const LIST_LIMIT: usize = 29;

/// `(int) System.currentTimeMillis() / 1000`.
pub(crate) fn java_pk_time(now_ms: i64) -> i32 {
    (now_ms as i32) / 1000
}

fn stamp(world: &mut World) {
    world.last_pk_time = java_pk_time(world.now_millis());
}

fn pk_kills_of(world: &World, oid: i32) -> i32 {
    world
        .objects
        .get_component::<Player>(&oid)
        .map_or(0, |p| p.pk_kills)
}

/// `World.addPkPlayer`.
fn add_pk_player(world: &mut World, oid: i32) {
    if world.pk_players.len() > LIST_LIMIT {
        let mut lowest: Option<(i32, i32)> = None;
        for &pk in &world.pk_players {
            let kills = pk_kills_of(world, pk);
            if lowest.is_none_or(|(_, k)| kills < k) {
                lowest = Some((pk, kills));
            }
        }
        match lowest {
            Some((pk, kills)) if kills < pk_kills_of(world, oid) => {
                world.pk_players.retain(|&p| p != pk);
            }
            _ => return,
        }
    }
    if !world.pk_players.contains(&oid) {
        world.pk_players.push(oid);
    }
    stamp(world);
}

/// `World.removePkPlayer`.
fn remove_pk_player(world: &mut World, oid: i32) {
    world.pk_players.retain(|&p| p != oid);
    stamp(world);
}

/// `Player.setPkKills`'s tail: above the minimum, onto the list.
pub(crate) fn on_pk_kills_set(world: &mut World, oid: i32) {
    if pk_kills_of(world, oid) > world.cfg.feature.pk_penalty_list_minimum_count {
        add_pk_player(world, oid);
    }
}

/// `Player.setReputation`'s tail, given the reputation before the write: a
/// change to 0 or more takes the character off. Java returns before this
/// when the value did not move.
pub(crate) fn on_reputation_set(world: &mut World, oid: i32, before: i32) {
    if world
        .objects
        .get_component::<Player>(&oid)
        .is_some_and(|p| p.reputation != before && p.reputation >= 0)
    {
        remove_pk_player(world, oid);
    }
}

/// The load's `setPkKills`, then `onPlayerEnter`'s check.
pub(crate) fn on_enter_world(world: &mut World, oid: i32) {
    on_pk_kills_set(world, oid);
    let (pk, rep) = world
        .objects
        .get_component::<Player>(&oid)
        .map_or((0, 0), |p| (p.pk_kills, p.reputation));
    if pk > world.cfg.feature.pk_penalty_list_minimum_count && rep < 0 {
        add_pk_player(world, oid);
    }
}

/// `Player.deleteMe`: off the list with a negative reputation.
pub(crate) fn on_logout(world: &mut World, oid: i32) {
    if world
        .objects
        .get_component::<Player>(&oid)
        .is_some_and(|p| p.reputation < 0)
    {
        remove_pk_player(world, oid);
    }
}

/// `World.getPkPlayers()`: none while `PkPenaltyList` is off.
fn listed(world: &World) -> Vec<&Player> {
    if !world.cfg.feature.pk_penalty_list {
        return Vec::new();
    }
    world
        .pk_players
        .iter()
        .filter_map(|oid| world.objects.get_component::<Player>(oid))
        .collect()
}

/// `RequestExPkPenaltyList`: `ExPkPenaltyList`.
pub(crate) fn handle_list(world: &mut World, client_id: u32) {
    if world.player_oid(client_id).is_none() {
        return;
    }
    let rows: Vec<sp::PkPenaltyRow> = listed(world)
        .into_iter()
        .map(|p| sp::PkPenaltyRow {
            object_id: p.object_id,
            name: format!("{:<23}", p.name),
            level: p.level,
            class_id: p.class_id,
        })
        .collect();
    let packet = sp::ex_pk_penalty_list(world.last_pk_time, &rows);
    helpers::send_to_client(world, client_id, packet);
}

/// `RequestExPkPenaltyListOnlyLoc`: `ExPkPenaltyListOnlyLoc`.
pub(crate) fn handle_list_only_loc(world: &mut World, client_id: u32) {
    if world.player_oid(client_id).is_none() {
        return;
    }
    let rows: Vec<(i32, i32, i32, i32)> = listed(world)
        .into_iter()
        .filter_map(|p| {
            let pos = crate::game_loop::space::position::maybe_position(world, p.object_id)?;
            Some((p.object_id, pos.x, pos.y, pos.z))
        })
        .collect();
    let packet = sp::ex_pk_penalty_list_only_loc(world.last_pk_time, &rows);
    helpers::send_to_client(world, client_id, packet);
}

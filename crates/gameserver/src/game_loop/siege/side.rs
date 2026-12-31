//! A castle's side — `Castle.setSide` / `spawnSideNpcs` and the
//! `ExCastleState` that tells the client which banner a castle flies.
//!
//! The side decides which of the castle's `<spawns>` stand: the Chamberlain of
//! Light and the town's Proclaimer, or the Chamberlain of Darkness. A neutral
//! castle has neither.

use crate::game_loop::helpers::send_to_player;
use crate::game_loop::npc::{death::despawn_npc_by_oid, spawn::spawn_npc_at};
use crate::game_loop::world::World;
use data::model::castle::CastleSide;
use db::DbCommand;
use network::server_packets::ex_castle_state;

/// `Castle.setSide`: nothing when it is the side already; otherwise store it,
/// tell everyone online and change the side NPCs.
pub(crate) fn set_side(world: &mut World, castle_id: i32, side: CastleSide) {
    let Some(castle) = world.castle_mut(castle_id) else {
        return;
    };
    if castle.side == side {
        return;
    }
    castle.side = side;
    let _ = world.db.send(DbCommand::UpdateCastleSide {
        castle_id,
        side: side.into_str().to_string(),
    });
    world.broadcast_to_all_online(&ex_castle_state(castle_id, side));
    spawn_side_npcs(world, castle_id);
}

/// `Castle.spawnSideNpcs`: the NPCs of the old side go, those of the current
/// one come.
pub(crate) fn spawn_side_npcs(world: &mut World, castle_id: i32) {
    for oid in world
        .castle_side_npcs
        .remove(&castle_id)
        .unwrap_or_default()
    {
        despawn_npc_by_oid(world, oid);
    }
    let Some(side) = world.castle(castle_id).map(|c| c.side) else {
        return;
    };
    let spawns: Vec<_> = world
        .data
        .castle_siege_guards
        .spawns_for_side(castle_id, side)
        .copied()
        .collect();
    let mut npcs = Vec::with_capacity(spawns.len());
    for s in spawns {
        if let Some(oid) = spawn_npc_at(world, s.npc_id, s.x, s.y, s.z, s.heading) {
            npcs.push(oid);
        }
    }
    if !npcs.is_empty() {
        world.castle_side_npcs.insert(castle_id, npcs);
    }
}

/// `CastleSideEffect.onEnterZone`: every castle's side, to one player.
pub(crate) fn send_castle_states(world: &World, player_oid: i32) {
    for castle in &world.castles {
        send_to_player(world, player_oid, ex_castle_state(castle.id, castle.side));
    }
}

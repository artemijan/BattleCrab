//! `GrandBossManager`: the status rows, `addBoss`/`storeMe`, and the pieces
//! the `ai/bosses` scripts share (the respawn roll, the stored HP restore,
//! the roars).
//!
//! Every grand boss is a script (`scripts/`) that drives its own lifecycle
//! from `on_grand_bosses_loaded`, as in Java.

use crate::game_loop::time::{MILLIS_PER_HOUR, TICKS_PER_SECOND};

use crate::db::DbCommand;
use crate::game_loop::net::broadcast;
use crate::world::World;

/// Java's `ALIVE`/`DEAD` for the simple bosses (Baium and Antharas use wider
/// ladders of their own).
pub const ALIVE: i32 = 0;
pub const DEAD: i32 = 1;

/// `npc.broadcastPacket(new PlaySound(1, sound, 1, oid, x, y, z))` — the roar,
/// anchored to the boss and sent to everyone near its region.
pub(crate) fn roar(world: &World, boss_oid: i32, sound: &str) {
    use crate::model::components::space::Position;
    let Some(pos) = world.objects.get_component::<Position>(&boss_oid) else {
        return;
    };
    let pkt = crate::network::server_packets::play_sound_at(sound, boss_oid, pos.x, pos.y, pos.z);
    broadcast::broadcast_from(world, boss_oid, &pkt);
}

/// `GrandBossManager.getStatus`.
pub(crate) fn status(world: &World, boss_id: i32) -> Option<i32> {
    world.grand_bosses.get(&boss_id).map(|b| b.status)
}

/// `GrandBossManager.setStatus` — move a boss's state machine and write it
/// through, so a restart mid-fight resumes where the encounter left off.
///
/// A no-op for a boss id with no row, matching the read half above.
pub(crate) fn set_status(world: &mut World, boss_id: i32, status: i32) {
    if let Some(b) = world.grand_bosses.get_mut(&boss_id) {
        b.status = status;
    }
    persist(world, boss_id);
}

/// The object id of an NPC with this template id, alive or dead.
#[cfg(test)]
pub(crate) fn find_spawned(world: &World, npc_id: i32) -> Option<i32> {
    world.npcs_with_id(npc_id).first().copied()
}

/// The simple scripts' `onKill` roll: `interval * 3600000 +
/// getRandom(-random * 3600000, random * 3600000)` milliseconds.
pub(crate) fn respawn_delay_ms(
    world: &mut World,
    window: crate::config::grand_boss::RespawnWindow,
) -> i64 {
    let range = i64::from(window.random_hours) * MILLIS_PER_HOUR;
    let spread = if range > 0 {
        world.roll_i64(range * 2 + 1) - range
    } else {
        0
    };
    i64::from(window.interval_hours) * MILLIS_PER_HOUR + spread
}

/// `info.set("respawn_time", now + delay); setStatSet(...)`.
pub(crate) fn set_respawn_time(world: &mut World, boss_id: i32, at_millis: i64) {
    if let Some(b) = world.grand_bosses.get_mut(&boss_id) {
        b.respawn_time = at_millis;
    }
    persist(world, boss_id);
}

/// `setCurrentHpMp(info.getDouble("currentHP"), info.getDouble("currentMP"))`
/// from the boss's row, capped at the maximums as Java's setters cap them.
pub(crate) fn restore_hp_mp(world: &mut World, boss_id: i32, oid: i32) {
    let Some((hp, mp)) = world
        .grand_bosses
        .get(&boss_id)
        .map(|b| (b.current_hp, b.current_mp))
    else {
        return;
    };
    if let Some(v) = world
        .objects
        .get_component_mut::<crate::model::components::stats::Vitals>(&oid)
    {
        v.cur_hp = hp.clamp(0.0, f64::from(v.max_hp));
        v.cur_mp = mp.clamp(0.0, f64::from(v.max_mp));
    }
}

/// `GrandBossManager.addBoss(bossId, boss)`: the live NPC `storeMe` reads the
/// location and HP from.
pub(crate) fn add_boss(world: &mut World, boss_id: i32, oid: i32) {
    world.grand_boss_npcs.insert(boss_id, oid);
}

/// `GrandBossManager.storeMe`'s period: every 5 minutes.
pub(crate) const STORE_PERIOD_TICKS: u64 = 5 * 60 * TICKS_PER_SECOND;

/// `GrandBossManager.storeMe` (every 5 minutes and at shutdown): each boss
/// with a live NPC writes that NPC's location and HP/MP (full when dead);
/// the rest write their status only.
pub(crate) fn store_me(world: &mut World) {
    use crate::model::components::space::Position;
    use crate::model::components::stats::Vitals;
    let ids: Vec<i32> = world.grand_bosses.keys().copied().collect();
    for boss_id in ids {
        let live = world.grand_boss_npcs.get(&boss_id).and_then(|oid| {
            let pos = world.objects.get_component::<Position>(oid)?;
            let v = world.objects.get_component::<Vitals>(oid)?;
            let (hp, mp) = if v.dead {
                (f64::from(v.max_hp), f64::from(v.max_mp))
            } else {
                (v.cur_hp, v.cur_mp)
            };
            Some((pos.x, pos.y, pos.z, pos.heading, hp, mp))
        });
        if let Some((x, y, z, heading, hp, mp)) = live
            && let Some(b) = world.grand_bosses.get_mut(&boss_id)
        {
            (b.loc_x, b.loc_y, b.loc_z, b.heading) = (x, y, z, heading);
            (b.current_hp, b.current_mp) = (hp, mp);
        }
        persist(world, boss_id);
    }
}

pub(crate) fn persist(world: &mut World, boss_id: i32) {
    if let Some(b) = world.grand_bosses.get(&boss_id).cloned() {
        let _ = world.db.send(DbCommand::StoreGrandBoss { boss: b });
    }
}

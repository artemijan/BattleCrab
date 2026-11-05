//! `GrandBossManager`: the status rows, `addBoss`/`storeMe`, and the pieces
//! the `ai/bosses` scripts share (the respawn roll, the stored HP restore,
//! the roars).
//!
//! Baium still runs the generic lifecycle below (boot resolution, the
//! respawn timer); Antharas, Core, Orfen, Queen Ant and Zaken are scripts
//! (`scripts/`) that drive their own, as in Java.

use crate::game_loop::time::{MILLIS_PER_HOUR, TICKS_PER_SECOND};
use commons::util::now_millis;

use crate::db::DbCommand;
use crate::game_loop::net::broadcast;
use crate::scheduler::ScheduledTask;
use crate::world::World;

/// Java's `ALIVE`/`DEAD` for every boss but Baium, who uses a wider ladder.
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

/// The stored "dead" status differs by boss family: the simple bosses use the
/// two-state 0/1 pair, but Baium's four states (DORMANT 0, WAITING 1,
/// IN_FIGHT 2, DEAD 3) read **1 as WAITING**, so writing the generic `DEAD`
/// there would let `try_enter` admit raids into a dead boss's lair.
pub(crate) fn dead_status(boss_id: i32) -> i32 {
    if boss_id == crate::game_loop::baium::BAIUM {
        3
    } else {
        DEAD
    }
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

/// The object id of a **living** NPC with this template id, if one stands in
/// the world.
///
/// Backed by [`World::npcs_with_id`] — a map hit, not the whole-entity-store
/// sweep this used to be.
///
/// Use [`find_spawned`] when a dead-but-not-yet-despawned corpse should still
/// count.
pub(crate) fn find_alive(world: &World, npc_id: i32) -> Option<i32> {
    world.npcs_with_id(npc_id).iter().copied().find(|oid| {
        world
            .objects
            .get_component::<crate::model::components::stats::Vitals>(oid)
            .is_some_and(|v| !v.dead)
    })
}

/// The object id of an NPC with this template id, **alive or dead** — the
/// corpse-inclusive counterpart of [`find_alive`].
#[cfg(test)]
pub(crate) fn find_spawned(world: &World, npc_id: i32) -> Option<i32> {
    world.npcs_with_id(npc_id).first().copied()
}

/// A grand boss died: mark it dead, roll the respawn window, persist, and arm
/// the timer.
///
/// The window is Java's `(interval + getRandom(-random, random)) * 3600000`, so
/// a boss is never up at a predictable hour — the whole point of the spread.
pub(crate) fn on_grand_boss_killed(world: &mut World, boss_id: i32) {
    let Some(window) = world.cfg.grand_boss.window_for(boss_id) else {
        return;
    };
    // `getRandom(-r, r)` is inclusive on both ends.
    let spread = if window.random_hours > 0 {
        world.roll(window.random_hours * 2 + 1) - window.random_hours
    } else {
        0
    };
    let hours = (window.interval_hours + spread).max(1);
    let respawn_millis = hours as i64 * MILLIS_PER_HOUR;

    let dead = dead_status(boss_id);
    if let Some(b) = world.grand_bosses.get_mut(&boss_id) {
        b.status = dead;
        b.respawn_time = now_millis() + respawn_millis;
        // Java stores the *stored* HP/MP as full so a restored boss comes back
        // whole; a dead boss's live HP is meaningless.
        b.current_hp = 0.0;
        b.current_mp = 0.0;
    }
    persist(world, boss_id);

    // Baium drops the exit cube and roars.
    if boss_id == crate::game_loop::baium::BAIUM {
        crate::game_loop::baium::on_baium_killed(world);
    }

    world.scheduler.schedule(
        world.tick + (respawn_millis / 1000) as u64 * TICKS_PER_SECOND,
        ScheduledTask::GrandBossRespawn { boss_id },
    );
}

/// The `*_unlock` timer firing — the boss comes back.
pub(crate) fn handle_grand_boss_respawn(world: &mut World, boss_id: i32) {
    // Already alive (an admin spawned it, or a duplicate timer): do nothing
    // rather than stacking a second boss.
    if status(world, boss_id) == Some(ALIVE) {
        return;
    }
    if let Some(b) = world.grand_bosses.get_mut(&boss_id) {
        b.status = ALIVE;
        b.respawn_time = 0;
    }
    persist(world, boss_id);
    spawn_from_record(world, boss_id);
}

/// Boot resolution — Java's `onSpawn`/init block, which is a three-way branch
/// and the reason boss state is in a table at all:
///
/// - **alive**: spawn at the stored location with the stored HP/MP.
/// - **dead, timer still running**: arm the remaining time.
/// - **dead, timer already expired while the server was down**: spawn now.
///
/// The third case is the one that is easy to miss and the most visible when
/// missing: a boss whose window elapsed during downtime would otherwise stay
/// dead until someone killed it again, which cannot happen.
pub(crate) fn resolve_at_boot(world: &mut World) {
    let ids: Vec<i32> = world.grand_bosses.keys().copied().collect();
    for boss_id in ids {
        if world.cfg.grand_boss.window_for(boss_id).is_none() {
            continue; // not a boss this slice drives
        }
        match status(world, boss_id) {
            Some(s) if s == dead_status(boss_id) => {
                let remaining = world
                    .grand_bosses
                    .get(&boss_id)
                    .map(|b| b.respawn_time - now_millis())
                    .unwrap_or(0);
                if remaining > 0 {
                    world.scheduler.schedule(
                        world.tick + (remaining / 1000).max(1) as u64 * TICKS_PER_SECOND,
                        ScheduledTask::GrandBossRespawn { boss_id },
                    );
                } else {
                    handle_grand_boss_respawn(world, boss_id);
                }
            }
            Some(_) => spawn_from_record(world, boss_id),
            None => {}
        }
    }
}

/// Place the boss at its stored location with its stored vitals.
fn spawn_from_record(world: &mut World, boss_id: i32) {
    let Some(b) = world.grand_bosses.get(&boss_id).cloned() else {
        return;
    };
    // Baium at rest is a **stone statue** (29025), not the live boss — the live
    // boss only exists mid-fight (or on crash-recovery of one). His script owns
    // the whole spawn, so hand off before the generic live-NPC spawn below.
    if boss_id == crate::game_loop::baium::BAIUM {
        crate::game_loop::baium::spawn_from_record(world, &b);
        return;
    }
    let Some(oid) =
        crate::game_loop::npc::spawn_npc_at(world, boss_id, b.loc_x, b.loc_y, b.loc_z, b.heading)
    else {
        return;
    };
    // `GrandBossManager.addBoss(npc)` in every simple script's `spawnBoss`.
    add_boss(world, boss_id, oid);

    // A stored HP of 0 means "was never wounded" (a fresh respawn), so only a
    // positive value overrides the template's full vitals.
    if b.current_hp > 0.0
        && let Some(v) = world
            .objects
            .get_component_mut::<crate::model::components::stats::Vitals>(&oid)
    {
        v.cur_hp = b.current_hp.min(v.max_hp as f64);
        v.cur_mp = b.current_mp.min(v.max_mp as f64);
    }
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

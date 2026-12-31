//! The grand-boss respawn lifecycle — the part every `ai/bosses` script shares.
//!
//! Each script's `onKill` does the same four things: mark the boss **dead**,
//! roll a respawn window, **persist** it so a restart doesn't forget, and arm a
//! timer to bring the boss back. Java repeats that block in every boss file;
//! the port keeps it here once, driven by `GrandBoss.ini`.
//!
//! What stays per-boss is the interesting part — Queen Ant's nurses, Antharas's
//! phases, Baium's sleep — not the bookkeeping.

use commons::util::now_millis;

use crate::game_loop::net::broadcast;
use crate::game_loop::npc::area::find_by_npc_id;
use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::world::World;
use db::DbCommand;

/// Java's `ALIVE`/`DEAD` for the simple bosses (Queen Ant, Orfen, Core).
/// Antharas/Valakas/Baium use a wider ladder; this slice only drives the
/// two-state ones.
pub const ALIVE: i32 = 0;
pub const DEAD: i32 = 1;

// The four-state bosses whose fights live in `scripts` (the ones above are
// driven from `npc::bosses`), and the zones of their lairs: the respawn
// lifecycle here and `//grandboss` read them as much as the scripts do.
pub const TRASKEN: i32 = 29197;
/// `Trasken_Zone`.
pub const TRASKEN_LAIR: i32 = 12108;
pub const BELETH: i32 = 29118;
pub const BELETH_CHAMBER: i32 = 60022;
/// The last of his forms, the one whose death counts.
pub const LINDVIOR: i32 = 29240;
/// `Lindvior Boss`.
pub const LINDVIOR_LAIR: i32 = 12107;
/// The last of his forms, the one whose death counts.
pub const HELIOS: i32 = 29305;
/// `Helios_Zone`.
pub const HELIOS_THRONE: i32 = 210_109;
pub const KELBIM: i32 = 26124;
/// `Kelbim Zone`.
pub const KELBIM_CASTLE: i32 = 60023;
pub const ANAKIM: i32 = 25286;
pub const LILITH: i32 = 25283;

/// The bosses whose scripts play the stock roars — `BS01_A` on spawn, `BS02_D`
/// on death: Queen Ant, Core, Orfen. The cinematic bosses voice
/// themselves (Baium roars `BS01_D` from his death tail, Antharas `BS01_D` and
/// Valakas `B03_D` from theirs) and spawn silently, DORMANT.
fn plays_stock_roars(boss_id: i32) -> bool {
    boss_id == crate::game_loop::npc::bosses::queen_ant::QUEEN
        || boss_id == crate::game_loop::npc::bosses::core_boss::CORE
        || boss_id == crate::game_loop::npc::bosses::orfen::ORFEN
}

/// `npc.broadcastPacket(new PlaySound(1, sound, 1, oid, x, y, z))` — the roar,
/// anchored to the boss and sent to everyone near its region.
fn roar(world: &World, boss_oid: i32, sound: &str) {
    use data::model::components::space::Position;
    let Some(pos) = world.objects.get_component::<Position>(&boss_oid) else {
        return;
    };
    let pkt = network::server_packets::play_sound_at(sound, boss_oid, pos.x, pos.y, pos.z);
    broadcast::broadcast_from(world, boss_oid, &pkt);
}

/// The stored "dead" status differs by boss family: the simple bosses use the
/// two-state 0/1 pair, but the four-state bosses (Antharas, Valakas —
/// DORMANT 0, WAITING 1, IN_FIGHT 2, DEAD 3) read **1 as WAITING**, so
/// writing the generic `DEAD` there would let `try_enter` admit raids into a
/// dead boss's lair. Latent until the entry flows landed, because nothing
/// ever set WAITING before.
pub(crate) fn dead_status(boss_id: i32) -> i32 {
    if boss_id == crate::game_loop::npc::bosses::antharas::ANTHARAS
        || boss_id == crate::game_loop::npc::bosses::valakas::VALAKAS
        || boss_id == crate::game_loop::npc::bosses::baium::BAIUM
        || boss_id == TRASKEN
        || boss_id == BELETH
        || boss_id == LINDVIOR
        || boss_id == HELIOS
        || boss_id == KELBIM
        || boss_id == ANAKIM
        || boss_id == LILITH
    {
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
    world
        .npcs_with_id(npc_id)
        .iter()
        .copied()
        .find(|oid| !crate::game_loop::helpers::is_dead(world, *oid))
}

/// The object id of an NPC with this template id, **alive or dead** — the
/// corpse-inclusive counterpart of [`find_alive`].
pub(crate) fn find_spawned(world: &World, npc_id: i32) -> Option<i32> {
    world.npcs_with_id(npc_id).first().copied()
}

/// The body of Java's `DISTANCE_CHECK` timer, shared by the scripts that arm
/// one (Queen Ant, Orfen): a boss dragged more than `leash` from `home` drops
/// its hate and walks back — the anti-drag rule.
///
/// Returns whether the timer should keep beating: `false` once the boss is
/// dead, matching Java's `cancelQuestTimer` on death. A boss with no
/// [`Position`] is *not* treated as far away — it has left the world, and
/// leashing a ghost would only queue a move for an object that cannot receive
/// it.
pub(crate) fn leash_to_home(
    world: &mut World,
    boss_oid: i32,
    home: (i32, i32, i32),
    leash: f64,
) -> bool {
    use data::model::components::space::Position;
    use data::model::components::stats::Vitals;

    let alive = world
        .objects
        .get_component::<Vitals>(&boss_oid)
        .is_some_and(|v| !v.dead);
    if !alive {
        return false;
    }
    let far = world
        .objects
        .get_component::<Position>(&boss_oid)
        .is_some_and(|p| {
            crate::game_loop::space::distance::distance_2d_xy(p.x, p.y, home.0, home.1) > leash
        });
    if far {
        crate::game_loop::ai::clear_aggro(world, boss_oid);
        crate::game_loop::ai::move_npc_to(world, boss_oid, home.0, home.1, home.2);
    }
    true
}

/// How long a boss stays dead: until his day of the week, or as long as his
/// window says. `None` for one this module does not drive.
fn roll_respawn(world: &World, boss_id: i32) -> Option<i64> {
    let returns = (world.script_hooks.weekly_boss_returns_in)(boss_id, now_millis());
    if returns.is_some() {
        return returns;
    }
    let window = world.cfg.grand_boss.window_for(boss_id)?;
    Some(window.delay_millis(|bound| world.roll(bound)))
}

/// A grand boss died: mark it dead, roll the respawn window, persist, and arm
/// the timer.
///
/// The window is Java's `(interval + getRandom(-random, random)) * 3600000`, so
/// a boss is never up at a predictable hour — the whole point of the spread.
pub(crate) fn on_grand_boss_killed(world: &mut World, boss_id: i32) {
    let Some(respawn_millis) = roll_respawn(world, boss_id) else {
        return;
    };
    // His body shown after the fight dies too, for the client's sake.
    if boss_id == BELETH && status(world, boss_id) == Some(3) {
        return;
    }
    // The stock death roar, first thing in every simple script's `onKill`.
    if plays_stock_roars(boss_id)
        && let Some(oid) = find_by_npc_id(world, boss_id)
    {
        roar(world, oid, "BS02_D");
    }
    // `setStatSet` → `updateDb`: the full row, from the registered boss — its
    // corpse's place and, because it `isDead()`, its *max* HP/MP.
    let corpse = find_spawned(world, boss_id).map(|oid| {
        let pos = crate::game_loop::space::position::maybe_position(world, oid);
        let max = world
            .objects
            .get_component::<data::model::components::stats::Vitals>(&oid)
            .map(|v| (f64::from(v.max_hp), f64::from(v.max_mp)));
        (pos, max)
    });
    let dead = dead_status(boss_id);
    if let Some(b) = world.grand_bosses.get_mut(&boss_id) {
        b.status = dead;
        b.respawn_time = now_millis() + respawn_millis;
        if let Some((pos, max)) = corpse {
            if let Some(p) = pos {
                (b.loc_x, b.loc_y, b.loc_z, b.heading) = (p.x, p.y, p.z, p.heading);
            }
            if let Some((hp, mp)) = max {
                (b.current_hp, b.current_mp) = (hp, mp);
            }
        }
    }
    persist(world, boss_id);

    // Per-boss death tails. Queen Ant removes her immortal larva; Baium drops
    // the exit cube and roars.
    if boss_id == crate::game_loop::npc::bosses::queen_ant::QUEEN {
        crate::game_loop::npc::bosses::queen_ant::on_queen_killed(world);
    }
    if boss_id == crate::game_loop::npc::bosses::baium::BAIUM {
        crate::game_loop::npc::bosses::baium::on_baium_killed(world);
    }

    world.scheduler.schedule(
        world.tick + data::model::ticks::ms_to_ticks(respawn_millis),
        ScheduledTask::GrandBossRespawn { boss_id },
    );
}

/// The `*_unlock` timer firing — the boss comes back.
pub(crate) fn handle_grand_boss_respawn(world: &mut World, boss_id: i32) {
    respawn(world, boss_id, false);
}

/// A dead boss comes back: by his `*_unlock` timer, or at boot (`at_boot`)
/// when his window ran out while the server was down — Java's constructor
/// branch, which in some scripts does less than the timer (Kelbim's
/// earthquake comes only with the timer).
fn respawn(world: &mut World, boss_id: i32, at_boot: bool) {
    // Already alive (an admin spawned it, or a duplicate timer): do nothing
    // rather than stacking a second boss.
    if status(world, boss_id) == Some(ALIVE) {
        return;
    }
    // `cancelQuestTimer(*_UNLOCK)`: an administrator's respawn leaves no
    // timer behind to bring a second boss — or, once this one has died
    // again, to bring him back before his new window.
    cancel_respawn_timer(world, boss_id);
    // Java's unlock is `setStatus(ALIVE)` alone, which writes the row with
    // the old `respawn_time` still in it; nothing reads it while he lives.
    if let Some(b) = world.grand_bosses.get_mut(&boss_id) {
        b.status = ALIVE;
    }
    persist(world, boss_id);
    spawn_from_record(world, boss_id, true, !at_boot);
}

/// Drop a boss's armed `*_UNLOCK` timer. O(queue), and only on a respawn.
fn cancel_respawn_timer(world: &mut World, boss_id: i32) {
    world.scheduler.cancel_where(
        |t| matches!(t, ScheduledTask::GrandBossRespawn { boss_id: b } if *b == boss_id),
    );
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
        let weekly = (world.script_hooks.weekly_boss_returns_in)(boss_id, 0).is_some();
        if !weekly && world.cfg.grand_boss.window_for(boss_id).is_none() {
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
                    // `//respawnall` runs this again: one timer, not two.
                    cancel_respawn_timer(world, boss_id);
                    world.scheduler.schedule(
                        world.tick + data::model::ticks::ms_to_ticks(remaining).max(1),
                        ScheduledTask::GrandBossRespawn { boss_id },
                    );
                } else {
                    respawn(world, boss_id, true);
                }
            }
            Some(_) => spawn_from_record(world, boss_id, false, false),
            None => {}
        }
    }
}

/// Where a script puts its boss rather than at the stored location: on a
/// fresh respawn (`fresh`) its own spawn point, and at boot the rules each
/// constructor applies to a living boss. `None` keeps the stored location.
fn script_spawn_point(
    world: &mut World,
    boss: &data::model::grand_boss::GrandBoss,
    fresh: bool,
) -> Option<(i32, i32, i32)> {
    let id = boss.boss_id;
    if id == crate::game_loop::npc::bosses::queen_ant::QUEEN {
        // `QUEEN_NEST` on unlock; at boot, the nest when she was saved
        // outside zone 12012.
        let outside = !fresh
            && world
                .data
                .zone_data
                .by_id(crate::game_loop::npc::bosses::queen_ant::NEST_ZONE)
                .is_some_and(|z| !z.contains(boss.loc_x, boss.loc_y, boss.loc_z));
        return (fresh || outside).then_some(crate::game_loop::npc::bosses::queen_ant::QUEEN_HOME);
    }
    if fresh && id == crate::game_loop::npc::bosses::core_boss::CORE {
        return Some(crate::game_loop::npc::bosses::core_boss::CORE_DEFAULT_SPAWN);
    }
    if fresh && id == crate::game_loop::npc::bosses::orfen::ORFEN {
        return Some(crate::game_loop::npc::bosses::orfen::roll_spawn_point(
            world,
        ));
    }
    if id == crate::game_loop::npc::bosses::antharas::ANTHARAS
        && (fresh || boss.status != crate::game_loop::npc::bosses::antharas::IN_FIGHT)
    {
        // `ANTHARAS_IDLE_LOCATION` for every state but IN_FIGHT.
        return Some(crate::game_loop::npc::bosses::antharas::ANTHARAS_HOME);
    }
    if id == crate::game_loop::npc::bosses::valakas::VALAKAS
        && (fresh || boss.status != crate::game_loop::npc::bosses::valakas::FIGHTING)
    {
        // `teleToLocation(LOC_VALAKAS_HIDE)` straight after the spawn.
        return Some(crate::game_loop::npc::bosses::valakas::VALAKAS_HIDE);
    }
    None
}

/// Write a live grand boss's place and vitals into its row and persist it —
/// Java `GrandBossManager.storeMe`, every five minutes and at shutdown, so a
/// restart in the middle of a fight brings the boss back where and as hurt
/// as it was.
pub(crate) fn store_all(world: &mut World) {
    use data::model::components::stats::Vitals;
    let ids: Vec<i32> = world.grand_bosses.keys().copied().collect();
    for boss_id in ids {
        if status(world, boss_id) == Some(dead_status(boss_id)) {
            continue;
        }
        let Some(oid) = super::common::living_npc(world, boss_id) else {
            continue;
        };
        let Some(pos) = crate::game_loop::space::position::maybe_position(world, oid) else {
            continue;
        };
        let Some((hp, mp)) = world
            .objects
            .get_component::<Vitals>(&oid)
            .map(|v| (v.cur_hp, v.cur_mp))
        else {
            continue;
        };
        if let Some(b) = world.grand_bosses.get_mut(&boss_id) {
            b.loc_x = pos.x;
            b.loc_y = pos.y;
            b.loc_z = pos.z;
            b.heading = pos.heading;
            b.current_hp = hp;
            b.current_mp = mp;
        }
        persist(world, boss_id);
    }
}

/// `scheduleAtFixedRate(this::storeMe, 5 min, 5 min)`.
pub(crate) const STORE_INTERVAL_TICKS: u64 = 3_000;

/// The five-minute beat.
pub(crate) fn handle_store_tick(world: &mut World) {
    store_all(world);
    world.scheduler.schedule(
        world.tick + STORE_INTERVAL_TICKS,
        ScheduledTask::GrandBossStore,
    );
}

/// Place the boss at its stored location with its stored vitals. `fresh` is
/// a respawn after death, else a boot restore of a living boss; `by_timer`
/// is a respawn by the `*_unlock` timer rather than at boot.
fn spawn_from_record(world: &mut World, boss_id: i32, fresh: bool, by_timer: bool) {
    let Some(b) = world.grand_bosses.get(&boss_id).cloned() else {
        return;
    };
    let b = match script_spawn_point(world, &b, fresh) {
        Some((x, y, z)) => {
            if let Some(r) = world.grand_bosses.get_mut(&boss_id) {
                (r.loc_x, r.loc_y, r.loc_z) = (x, y, z);
            }
            data::model::grand_boss::GrandBoss {
                loc_x: x,
                loc_y: y,
                loc_z: z,
                ..b
            }
        }
        None => b,
    };
    // Baium at rest is a **stone statue** (29025), not the live boss — the live
    // boss only exists mid-fight (or on crash-recovery of one). His script owns
    // the whole spawn, so hand off before the generic live-NPC spawn below.
    if boss_id == crate::game_loop::npc::bosses::baium::BAIUM {
        crate::game_loop::npc::bosses::baium::spawn_from_record(world, &b);
        return;
    }
    // Trasken comes only in the course of a fight, and a fight does not outlast
    // the server's run.
    if boss_id == TRASKEN {
        world.trasken = None;
        if b.status != ALIVE {
            set_status(world, boss_id, ALIVE);
        }
        return;
    }
    // Nor does Lindvior. Java spawns a live Lindvior (and below, Helios) at
    // (-126920, -234182, -15563) only so that `GrandBossManager.addBoss` has
    // an NPC to hold; the port's table needs none, so no stray, killable
    // raid boss stands there (J, fixed).
    if boss_id == LINDVIOR {
        world.lindvior = None;
        if b.status != ALIVE {
            set_status(world, boss_id, ALIVE);
        }
        return;
    }
    // Nor does Helios.
    if boss_id == HELIOS {
        (world.script_hooks.helios_reset)(world);
        if b.status != ALIVE {
            set_status(world, boss_id, ALIVE);
        }
        return;
    }
    // Nor does Kelbim; the doors to him open, and by his timer the earth
    // quakes.
    if boss_id == KELBIM {
        (world.script_hooks.kelbim_reset)(world, by_timer);
        return;
    }
    // Nor do Anakim and Lilith.
    if (world.script_hooks.weekly_boss_returns_in)(boss_id, 0).is_some() {
        (world.script_hooks.weekly_boss_reset)(world, boss_id);
        return;
    }
    // Beleth neither; his chamber opens instead.
    if boss_id == BELETH {
        (world.script_hooks.beleth_reset)(world);
        return;
    }
    let Some(oid) = crate::game_loop::npc::spawn::spawn_npc_at(
        world, boss_id, b.loc_x, b.loc_y, b.loc_z, b.heading,
    ) else {
        return;
    };
    // The stock spawn roar, common to the four simple scripts' `spawnBoss`.
    if plays_stock_roars(boss_id) {
        roar(world, oid, "BS01_A");
    }
    // Per-boss script hooks. Queen Ant brings out her larva and starts the
    // nurse rotation.
    if boss_id == crate::game_loop::npc::bosses::queen_ant::QUEEN {
        crate::game_loop::npc::bosses::queen_ant::on_queen_spawned(world, oid);
    }
    if boss_id == crate::game_loop::npc::bosses::core_boss::CORE {
        crate::game_loop::npc::bosses::core_boss::on_core_spawned(world, oid);
    }
    if boss_id == crate::game_loop::npc::bosses::orfen::ORFEN {
        crate::game_loop::npc::bosses::orfen::on_orfen_spawned(world, oid);
    }
    // Antharas and Valakas rest DORMANT; their cinematics fire from their
    // entry flows. Brought back WAITING or mid-fight, the constructors re-arm
    // the clock or the fight.
    if boss_id == crate::game_loop::npc::bosses::antharas::ANTHARAS {
        crate::game_loop::npc::bosses::antharas::on_spawned_from_record(
            world, oid, b.status, fresh,
        );
    }
    if boss_id == crate::game_loop::npc::bosses::valakas::VALAKAS {
        crate::game_loop::npc::bosses::valakas::on_spawned_from_record(world, oid, b.status, fresh);
    }

    restore_wounds(world, oid, &b);
}

/// The stored HP and MP on a boss brought back. An HP of 0 means "was never
/// wounded" (a fresh respawn): the template's full vitals stay.
pub(super) fn restore_wounds(
    world: &mut World,
    oid: i32,
    boss: &data::model::grand_boss::GrandBoss,
) {
    use data::model::components::stats::Vitals;
    if boss.current_hp > 0.0 {
        world.comp_edit::<Vitals>(oid, |v| {
            v.cur_hp = boss.current_hp.min(v.max_hp as f64);
            v.cur_mp = boss.current_mp.min(v.max_mp as f64);
        });
    }
}

pub(crate) fn persist(world: &mut World, boss_id: i32) {
    if let Some(b) = world.grand_bosses.get(&boss_id).cloned() {
        let _ = world.db.send(DbCommand::StoreGrandBoss { boss: b });
    }
}

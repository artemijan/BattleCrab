use commons::util::now_millis;

use crate::game_loop::net::broadcast;
use crate::game_loop::npc::area::find_by_npc_id;
use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::world::World;
use db::DbCommand;

pub const ALIVE: i32 = 0;
pub const DEAD: i32 = 1;

pub const TRASKEN: i32 = 29197;
pub const TRASKEN_LAIR: i32 = 12108;
pub const BELETH: i32 = 29118;
pub const BELETH_CHAMBER: i32 = 60022;
pub const LINDVIOR: i32 = 29240;
pub const LINDVIOR_LAIR: i32 = 12107;
pub const HELIOS: i32 = 29305;
pub const HELIOS_THRONE: i32 = 210_109;
pub const KELBIM: i32 = 26124;
pub const KELBIM_CASTLE: i32 = 60023;
pub const ANAKIM: i32 = 25286;
pub const LILITH: i32 = 25283;

fn plays_stock_roars(boss_id: i32) -> bool {
    boss_id == crate::game_loop::npc::bosses::queen_ant::QUEEN
        || boss_id == crate::game_loop::npc::bosses::core_boss::CORE
        || boss_id == crate::game_loop::npc::bosses::orfen::ORFEN
}

fn roar(world: &World, boss_oid: i32, sound: &str) {
    use data::model::components::space::Position;
    let Some(pos) = world.objects.get_component::<Position>(&boss_oid) else {
        return;
    };
    let pkt = network::server_packets::play_sound_at(sound, boss_oid, pos.x, pos.y, pos.z);
    broadcast::broadcast_from(world, boss_oid, &pkt);
}

/// Four-state bosses read 1 as WAITING, so writing the two-state `DEAD` would
/// let raids into a dead boss's lair.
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

pub(crate) fn status(world: &World, boss_id: i32) -> Option<i32> {
    world.grand_bosses.get(&boss_id).map(|b| b.status)
}

/// A no-op for a boss id with no row.
pub(crate) fn set_status(world: &mut World, boss_id: i32, status: i32) {
    if let Some(b) = world.grand_bosses.get_mut(&boss_id) {
        b.status = status;
    }
    persist(world, boss_id);
}

/// Living only; use [`find_spawned`] to count a corpse not yet despawned.
pub(crate) fn find_alive(world: &World, npc_id: i32) -> Option<i32> {
    world
        .npcs_with_id(npc_id)
        .iter()
        .copied()
        .find(|oid| !crate::game_loop::helpers::is_dead(world, *oid))
}

pub(crate) fn find_spawned(world: &World, npc_id: i32) -> Option<i32> {
    world.npcs_with_id(npc_id).first().copied()
}

/// Returns whether the timer should keep running (`false` once the boss is
/// dead). A boss with no [`Position`] is not treated as far away.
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

/// `None` for a boss this module does not drive.
fn roll_respawn(world: &World, boss_id: i32) -> Option<i64> {
    let returns = (world.script_hooks.weekly_boss_returns_in)(boss_id, now_millis());
    if returns.is_some() {
        return returns;
    }
    let window = world.cfg.grand_boss.window_for(boss_id)?;
    Some(window.delay_millis(|bound| world.roll(bound)))
}

pub(crate) fn on_grand_boss_killed(world: &mut World, boss_id: i32) {
    let Some(respawn_millis) = roll_respawn(world, boss_id) else {
        return;
    };
    if boss_id == BELETH && status(world, boss_id) == Some(3) {
        return;
    }
    if plays_stock_roars(boss_id)
        && let Some(oid) = find_by_npc_id(world, boss_id)
    {
        roar(world, oid, "BS02_D");
    }
    // The row takes the corpse's place and, because the boss is dead, its max
    // HP/MP.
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

pub(crate) fn handle_grand_boss_respawn(world: &mut World, boss_id: i32) {
    respawn(world, boss_id, false);
}

fn respawn(world: &mut World, boss_id: i32, at_boot: bool) {
    if status(world, boss_id) == Some(ALIVE) {
        return;
    }
    // The armed unlock timer must be cancelled, or it brings a second boss or
    // an early one.
    cancel_respawn_timer(world, boss_id);
    if let Some(b) = world.grand_bosses.get_mut(&boss_id) {
        b.status = ALIVE;
    }
    persist(world, boss_id);
    spawn_from_record(world, boss_id, true, !at_boot);
}

fn cancel_respawn_timer(world: &mut World, boss_id: i32) {
    world.scheduler.cancel_where(
        |t| matches!(t, ScheduledTask::GrandBossRespawn { boss_id: b } if *b == boss_id),
    );
}

/// A window that ran out while the server was down spawns the boss at boot, or
/// it would stay dead forever.
pub(crate) fn resolve_at_boot(world: &mut World) {
    let ids: Vec<i32> = world.grand_bosses.keys().copied().collect();
    for boss_id in ids {
        let weekly = (world.script_hooks.weekly_boss_returns_in)(boss_id, 0).is_some();
        if !weekly && world.cfg.grand_boss.window_for(boss_id).is_none() {
            continue;
        }
        match status(world, boss_id) {
            Some(s) if s == dead_status(boss_id) => {
                let remaining = world
                    .grand_bosses
                    .get(&boss_id)
                    .map_or(0, |b| b.respawn_time - now_millis());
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

/// `None` keeps the stored location.
fn script_spawn_point(
    world: &mut World,
    boss: &data::model::grand_boss::GrandBoss,
    fresh: bool,
) -> Option<(i32, i32, i32)> {
    let id = boss.boss_id;
    if id == crate::game_loop::npc::bosses::queen_ant::QUEEN {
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
        return Some(crate::game_loop::npc::bosses::antharas::ANTHARAS_HOME);
    }
    if id == crate::game_loop::npc::bosses::valakas::VALAKAS
        && (fresh || boss.status != crate::game_loop::npc::bosses::valakas::FIGHTING)
    {
        return Some(crate::game_loop::npc::bosses::valakas::VALAKAS_HIDE);
    }
    None
}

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

pub(crate) const STORE_INTERVAL_TICKS: u64 = 3_000;

pub(crate) fn handle_store_tick(world: &mut World) {
    store_all(world);
    world.scheduler.schedule(
        world.tick + STORE_INTERVAL_TICKS,
        ScheduledTask::GrandBossStore,
    );
}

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
    if boss_id == crate::game_loop::npc::bosses::baium::BAIUM {
        crate::game_loop::npc::bosses::baium::spawn_from_record(world, &b);
        return;
    }
    if boss_id == TRASKEN {
        world.trasken = None;
        if b.status != ALIVE {
            set_status(world, boss_id, ALIVE);
        }
        return;
    }
    if boss_id == LINDVIOR {
        world.lindvior = None;
        if b.status != ALIVE {
            set_status(world, boss_id, ALIVE);
        }
        return;
    }
    if boss_id == HELIOS {
        (world.script_hooks.helios_reset)(world);
        if b.status != ALIVE {
            set_status(world, boss_id, ALIVE);
        }
        return;
    }
    if boss_id == KELBIM {
        (world.script_hooks.kelbim_reset)(world, by_timer);
        return;
    }
    if (world.script_hooks.weekly_boss_returns_in)(boss_id, 0).is_some() {
        (world.script_hooks.weekly_boss_reset)(world, boss_id);
        return;
    }
    if boss_id == BELETH {
        (world.script_hooks.beleth_reset)(world);
        return;
    }
    let Some(oid) = crate::game_loop::npc::spawn::spawn_npc_at(
        world, boss_id, b.loc_x, b.loc_y, b.loc_z, b.heading,
    ) else {
        return;
    };
    if plays_stock_roars(boss_id) {
        roar(world, oid, "BS01_A");
    }
    if boss_id == crate::game_loop::npc::bosses::queen_ant::QUEEN {
        crate::game_loop::npc::bosses::queen_ant::on_queen_spawned(world, oid);
    }
    if boss_id == crate::game_loop::npc::bosses::core_boss::CORE {
        crate::game_loop::npc::bosses::core_boss::on_core_spawned(world, oid);
    }
    if boss_id == crate::game_loop::npc::bosses::orfen::ORFEN {
        crate::game_loop::npc::bosses::orfen::on_orfen_spawned(world, oid);
    }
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

/// An HP of 0 means never wounded: the template's full vitals stay.
pub(super) fn restore_wounds(
    world: &mut World,
    oid: i32,
    boss: &data::model::grand_boss::GrandBoss,
) {
    use data::model::components::stats::Vitals;
    if boss.current_hp > 0.0 {
        world.comp_edit::<Vitals>(oid, |v| {
            v.cur_hp = boss.current_hp.min(f64::from(v.max_hp));
            v.cur_mp = boss.current_mp.min(f64::from(v.max_mp));
        });
    }
}

pub(crate) fn persist(world: &mut World, boss_id: i32) {
    if let Some(b) = world.grand_bosses.get(&boss_id).cloned() {
        let _ = world.db.send(DbCommand::StoreGrandBoss { boss: b });
    }
}

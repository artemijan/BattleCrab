use crate::game_loop::helpers::announce_to_all_online;
use crate::game_loop::npc::death::despawn_npc_by_oid;
use crate::game_loop::npc::npc_id_of;
use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::session::ClientSession;
use crate::game_loop::space::position::pos_of;
use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::model::components::space::Position;
use data::model::npc::Npc;
use data::model::ticks::ms_to_ticks;
use network::server_packets;

pub(crate) fn spawn_at_boot(world: &mut World) {
    respawn_mammons(world);
    for spawn in world.script_hooks.spawn_at_boot {
        spawn(world);
    }
    let night = data::model::game_time::is_night_at(commons::util::now_millis());
    super::spawn_scripts::activate_at_boot(world);
    eilhalder_on_day_night_change(world, night);
    world.scheduler.schedule(
        world.tick + DAY_NIGHT_CHECK_TICKS,
        ScheduledTask::DayNightCheck { was_night: night },
    );
    world
        .scheduler
        .schedule(world.tick + FOG_REFRESH_TICKS, ScheduledTask::FogRefresh);
}

const FOG_REFRESH_TICKS: u64 = 150;

pub(crate) fn handle_fog_refresh(world: &mut World) {
    world.fog_kill_count = 0;
    world
        .scheduler
        .schedule(world.tick + FOG_REFRESH_TICKS, ScheduledTask::FogRefresh);
}

pub fn find_by_npc_id(world: &mut World, npc_id: i32) -> Option<i32> {
    let mut found = world
        .objects
        .filter_map::<(&Npc, &Position), _>(|(n, _)| (n.npc_id == npc_id).then_some(n.object_id));
    found.pop()
}

pub(crate) const BLACKSMITH_OF_MAMMON: i32 = 31126;
pub(crate) const MERCHANT_OF_MAMMON: i32 = 33739;
pub(crate) const PRIEST_OF_MAMMON: i32 = 33511;

const MAMMONS: [(i32, [(i32, i32, i32, i32); 3]); 3] = [
    (
        BLACKSMITH_OF_MAMMON,
        [
            (146_873, 29448, -2264, 0),
            (81266, 150_091, -3528, 891),
            (42825, -41337, -2184, 0),
        ],
    ),
    (
        MERCHANT_OF_MAMMON,
        [
            (146_872, 29569, -2264, 0),
            (81272, 150_041, -3528, 891),
            (42803, -41283, -2184, 37972),
        ],
    ),
    (
        PRIEST_OF_MAMMON,
        [
            (146_882, 29665, -2264, 0),
            (81284, 150_155, -3528, 891),
            (42784, -41236, -2192, 37972),
        ],
    ),
];

const MAMMON_SAY: [i32; 3] = [1_000_431, 1_000_432, 1_000_433];

const MAMMON_RESPAWN_TICKS: u64 = 60 * 60 * 10;

pub(crate) fn respawn_mammons(world: &mut World) {
    for oid in std::mem::take(&mut world.mammon_spawns) {
        despawn_npc_by_oid(world, oid);
    }
    let town = world.roll_index(3);
    let mut blacksmith = None;
    for (npc_id, locs) in MAMMONS {
        let (x, y, z, heading) = locs[town];
        if let Some(oid) =
            crate::game_loop::npc::spawn::spawn_npc_at(world, npc_id, x, y, z, heading)
        {
            world.mammon_spawns.push(oid);
            if npc_id == BLACKSMITH_OF_MAMMON {
                blacksmith = Some((oid, x, y, z));
            }
        }
    }
    if let Some((oid, x, y, z)) = blacksmith {
        let line = *world.pick(&MAMMON_SAY);
        crate::game_loop::npc::say::npc_say(world, oid, line);
        if world.cfg.npc.announce_mammon_spawn {
            let castle = nearest_castle_name(world, x, y, z);
            announce_to_all_online(
                world,
                &format!("Mammon's has been spawned in Town of {castle}."),
            );
        }
    }
    world.scheduler.schedule(
        world.tick + MAMMON_RESPAWN_TICKS,
        ScheduledTask::MammonRespawn,
    );
}

/// Empty only in a test world with no castles.
fn nearest_castle_name(world: &World, x: i32, y: i32, z: i32) -> String {
    world
        .data
        .zone_data
        .nearest_castle_at(x, y, z)
        .and_then(|id| world.castle(id))
        .map_or_default(|c| c.name.clone())
}

const DEFENDERS_TELEPORTED_STRING_ID: i32 = 1_000_443;
const NPC_SHOUT: i32 = 23;

pub(crate) fn arm_castle_mass_teleport(world: &mut World, npc_oid: i32, delay_ms: u64) {
    let task = ScheduledTask::CastleMassTeleport { npc_oid };
    world.schedule_in(ms_to_ticks(delay_ms), task);
}

pub(crate) fn handle_castle_mass_teleport(world: &mut World, npc_oid: i32) {
    let Some((template_id, x, y, z)) = npc_id_of(world, npc_oid)
        .zip(pos_of(world, npc_oid))
        .map(|(id, (x, y, z))| (id, x, y, z))
    else {
        return;
    };
    let Some(castle_id) = world.data.zone_data.nearest_castle_at(x, y, z) else {
        return;
    };

    let name = nearest_castle_name(world, x, y, z);
    let say = server_packets::npc_say_param_typed(
        npc_oid,
        template_id,
        NPC_SHOUT,
        DEFENDERS_TELEPORTED_STRING_ID,
        &name,
    );
    // The shout goes by `locId`, not by region: several regions share one.
    let from_region = world
        .data
        .map_region
        .region_at(x, y)
        .map_or(0, |r| r.loc_id);
    for cs in world.clients.values() {
        let ClientSession::InGame(session) = cs else {
            continue;
        };
        let other_pos = world
            .objects
            .get_component::<data::model::components::space::Position>(&session.player_object_id());
        let Some(pos) = other_pos else { continue };
        let other_region = world
            .data
            .map_region
            .region_at(pos.x, pos.y)
            .map_or(0, |r| r.loc_id);
        if from_region == other_region {
            cs.send(say.clone());
        }
    }

    crate::game_loop::siege::oust_all_players(world, castle_id);

    if let Some(n) = world
        .objects
        .get_component_mut::<data::model::npc::Npc>(&npc_oid)
    {
        n.script_value = 0;
    }
}

pub(crate) const EILHALDER: i32 = 25328;
const EILHALDER_SPAWN: (i32, i32, i32) = (59090, -42188, -3003);

const DAY_NIGHT_CHECK_TICKS: u64 = 600;
const EILHALDER_DESPAWN_RETRY_TICKS: u64 = 300;

pub(crate) fn handle_day_night_check(world: &mut World, was_night: bool) {
    let night = data::model::game_time::is_night_at(commons::util::now_millis());
    if night != was_night {
        super::spawn_scripts::on_day_night_change(world, night);
        eilhalder_on_day_night_change(world, night);
        crate::game_loop::stats::night_stats::on_day_night_change(world, night);
    }
    world.scheduler.schedule(
        world.tick + DAY_NIGHT_CHECK_TICKS,
        ScheduledTask::DayNightCheck { was_night: night },
    );
}

/// Combat means the attack stance, not a hate list, which outlasts the fight.
pub(crate) fn npc_in_combat(world: &World, oid: i32) -> bool {
    crate::game_loop::combat::has_attack_stance(world, oid)
}

/// Daybreak never spawns him; it only despawns him, retrying while he fights.
pub(crate) fn eilhalder_on_day_night_change(world: &mut World, night: bool) {
    let alive = find_by_npc_id(world, EILHALDER).and_then(|oid| {
        world
            .objects
            .get_component::<data::model::components::stats::Vitals>(&oid)
            .map(|v| (oid, !v.dead))
    });
    match alive {
        Some((oid, true)) if !night => {
            if npc_in_combat(world, oid) {
                world.scheduler.schedule(
                    world.tick + EILHALDER_DESPAWN_RETRY_TICKS,
                    ScheduledTask::EilhalderDespawnRetry,
                );
            } else {
                despawn_npc_by_oid(world, oid);
            }
        }
        Some((_, true)) => {}
        _ if night => {
            crate::game_loop::npc::spawn::spawn_npc_at(
                world,
                EILHALDER,
                EILHALDER_SPAWN.0,
                EILHALDER_SPAWN.1,
                EILHALDER_SPAWN.2,
                0,
            );
        }
        _ => {}
    }
}

pub(crate) fn handle_eilhalder_despawn_retry(world: &mut World) {
    let Some(oid) = find_by_npc_id(world, EILHALDER) else {
        return;
    };
    if npc_in_combat(world, oid) {
        world.scheduler.schedule(
            world.tick + EILHALDER_DESPAWN_RETRY_TICKS,
            ScheduledTask::EilhalderDespawnRetry,
        );
    } else {
        despawn_npc_by_oid(world, oid);
    }
}

const GUARD_WALK_MIN_TICKS: u64 = 150;
const GUARD_WALK_MAX_TICKS: u64 = 450;

pub(crate) fn arm_guard_walk(world: &mut World, npc_oid: i32) {
    let span = (GUARD_WALK_MAX_TICKS - GUARD_WALK_MIN_TICKS).to_i32();
    let delay = GUARD_WALK_MIN_TICKS + world.roll(span + 1).to_u64();
    world.scheduler.schedule(
        world.tick + delay,
        ScheduledTask::GuardRandomWalk { npc_oid },
    );
}

pub(crate) fn handle_guard_random_walk(world: &mut World, npc_oid: i32) {
    let Some(spawn) = crate::game_loop::npc::spawn_loc_of(world, npc_oid) else {
        return;
    };
    let alive = world
        .objects
        .get_component::<data::model::components::stats::Vitals>(&npc_oid)
        .is_some_and(|v| !v.dead);
    if alive && !npc_in_combat(world, npc_oid) {
        let drift = world.cfg.npc.max_drift_range;
        let (rx, ry) = (world.roll(drift + 1), world.roll(drift + 1));
        let angle = f64::from(world.roll(360)).to_radians();
        let dest_x = spawn.0 + (f64::from(rx) * angle.cos()).to_i32();
        let dest_y = spawn.1 + (f64::from(ry) * angle.sin()).to_i32();
        let (vx, vy, vz) = world
            .geo_of(npc_oid)
            .get_valid_location(spawn.0, spawn.1, spawn.2, dest_x, dest_y, spawn.2);
        crate::game_loop::ai::move_npc_to(world, npc_oid, vx, vy, vz);
    }
    arm_guard_walk(world, npc_oid);
}

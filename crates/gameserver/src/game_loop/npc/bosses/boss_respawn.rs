//! The DB owns `db_save` bosses: [`spawn_all`] only queues them and
//! [`resolve_boot`] settles them once the `npc_respawns` rows arrive, so boot
//! never blocks on the DB. [`spawn_all`]:
//! `crate::game_loop::npc::spawn::spawn_all`
use crate::game_loop::npc::npc_id_of;
use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::space::position::maybe_position;
use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::model::components::space::Position;
use data::model::components::stats::Vitals;
use data::spawn_data;
use db::{DbCommand, NpcRespawnRow};

pub(crate) fn resolve_boot(world: &mut World, rows: &[NpcRespawnRow]) {
    let pending = std::mem::take(&mut world.pending_boss_spawns);
    let now = commons::util::now_millis();
    let mut spawned = 0usize;
    let mut scheduled = 0usize;

    for spawn_ref in pending {
        let Some(npc_id) = npc_spawn_def(world, spawn_ref).map(|d| d.npc_id) else {
            continue;
        };
        let row = rows.iter().find(|r| r.npc_id == npc_id).copied();

        match row {
            Some(r) if r.respawn_time > now => {
                let delay_ticks = data::model::ticks::ms_to_ticks(r.respawn_time - now).max(1);
                world.scheduler.schedule(
                    world.tick + delay_ticks,
                    ScheduledTask::BossRespawn { spawn_ref },
                );
                world.boss_spawn_refs.insert(npc_id, spawn_ref);
                scheduled += 1;
            }
            _ => {
                if let Some(oid) = crate::game_loop::npc::spawn::spawn_one(
                    world,
                    spawn_ref.0,
                    spawn_ref.1,
                    spawn_ref.2,
                ) {
                    if let Some(r) = row {
                        restore_vitals(world, oid, r.cur_hp, r.cur_mp);
                    }
                    world.boss_spawn_refs.insert(npc_id, spawn_ref);
                    persist_alive(world, npc_id, oid);
                    spawned += 1;
                }
            }
        }
    }

    if spawned + scheduled > 0 {
        tracing::info!(
            "DBSpawnManager: {spawned} raid bosses spawned, {scheduled} awaiting respawn."
        );
    }
}

fn restore_vitals(world: &mut World, oid: i32, cur_hp: f64, cur_mana: f64) {
    if let Some(v) = world.objects.get_component_mut::<Vitals>(&oid) {
        // A dead boss's row holds 0 HP, which must not be restored or the boss
        // dies on the next tick.
        if cur_hp > 0.0 {
            v.cur_hp = cur_hp.min(f64::from(v.max_hp));
        }
        if cur_mana > 0.0 {
            v.cur_mp = cur_mana.min(f64::from(v.max_mp));
        }
    }
}

pub(crate) fn persist_alive(world: &World, npc_id: i32, oid: i32) {
    let Some(pos) = maybe_position(world, oid) else {
        return;
    };
    let (cur_hp, cur_mana) = world
        .objects
        .get_component::<Vitals>(&oid)
        .map_or((0.0, 0.0), |v| (v.cur_hp, v.cur_mp));
    let _ = world.db.send(DbCommand::StoreNpcRespawn {
        npc_id,
        x: pos.x,
        y: pos.y,
        z: pos.z,
        heading: pos.heading,
        respawn_time: 0,
        cur_hp,
        cur_mp: cur_mana,
    });
}

pub(crate) fn persist_death_at(world: &World, npc_id: i32, pos: Position, respawn_delay_secs: i32) {
    let _ = world.db.send(DbCommand::StoreNpcRespawn {
        npc_id,
        x: pos.x,
        y: pos.y,
        z: pos.z,
        heading: pos.heading,
        respawn_time: commons::util::now_millis() + i64::from(respawn_delay_secs) * 1000,
        cur_hp: 0.0,
        cur_mp: 0.0,
    });
}
/// A `dbSave` boss's respawn is rolled and scheduled at its death, not at
/// corpse decay, and the due time is stored so a restart resumes the wait.
pub(crate) fn on_boss_death(world: &mut World, npc_oid: i32) {
    let Some((template_id, spawn_ref, respawn, random)) = world
        .objects
        .get_component::<data::model::npc::Npc>(&npc_oid)
        .map(|n| (n.npc_id, n.spawn_ref, n.respawn_secs, n.respawn_random_secs))
    else {
        return;
    };
    // A spawn line without a respawn time is not respawned.
    if !is_db_saved(world, spawn_ref) || respawn <= 0 {
        return;
    }
    let (min, max) = crate::game_loop::npc::death::respawn_window_secs(respawn, random);
    let min = (f64::from(min) * world.cfg.npc.raid_min_respawn_multiplier).to_i32();
    let max = (f64::from(max) * world.cfg.npc.raid_max_respawn_multiplier)
        .to_i32()
        .max(min);
    let delay_secs =
        crate::game_loop::npc::death::schedule_line_respawn(world, spawn_ref, (min, max), None);
    if let Some(pos) = maybe_position(world, npc_oid) {
        persist_death_at(world, template_id, pos, delay_secs);
    }
}

/// The spawn file is left alone, so the next boot hands the boss back. Matching
/// is by npc id, so deleting a GM-spawned copy also drops the managed boss's
/// record. `false` when the id is not managed.
pub(crate) fn delete_db_spawn(world: &mut World, npc_id: i32) -> bool {
    let Some(spawn_ref) = world.boss_spawn_refs.remove(&npc_id) else {
        return false;
    };
    let (s, g, n) = spawn_ref;
    world.scheduler.cancel_where(|t| match t {
        ScheduledTask::BossRespawn { spawn_ref: r } => *r == spawn_ref,
        ScheduledTask::NpcRespawn {
            spawn_idx,
            group_idx,
            npc_idx,
            ..
        } => (*spawn_idx, *group_idx, *npc_idx) == (s, g, n),
        _ => false,
    });
    let _ = world.db.send(DbCommand::DeleteNpcRespawn { npc_id });
    true
}

pub(crate) fn is_db_saved(world: &World, spawn_ref: (usize, usize, usize)) -> bool {
    npc_spawn_def(world, spawn_ref).is_some_and(|d| d.db_save)
}

pub(crate) fn handle_boss_respawn(world: &mut World, spawn_ref: (usize, usize, usize)) {
    // A GM may already have respawned it; do not stack a second one.
    if let Some(npc_id) = npc_spawn_def(world, spawn_ref).map(|d| d.npc_id)
        && world
            .npcs_with_id(npc_id)
            .iter()
            .any(|oid| !crate::game_loop::helpers::is_dead(world, *oid))
    {
        return;
    }
    if let Some(oid) =
        crate::game_loop::npc::spawn::spawn_one(world, spawn_ref.0, spawn_ref.1, spawn_ref.2)
        && let Some(npc_id) = npc_id_of(world, oid)
    {
        persist_alive(world, npc_id, oid);
    }
}

pub(crate) fn save_all_bosses(world: &mut World) {
    let boss_ids: Vec<i32> = world.boss_spawn_refs.keys().copied().collect();
    for npc_id in boss_ids {
        let alive = world
            .npcs_with_id(npc_id)
            .iter()
            .copied()
            .find(|oid| !crate::game_loop::helpers::is_dead(world, *oid));
        if let Some(oid) = alive {
            persist_alive(world, npc_id, oid);
        }
    }
}

fn npc_spawn_def(
    world: &World,
    spawn_ref: (usize, usize, usize),
) -> Option<&spawn_data::NpcSpawnDef> {
    world
        .data
        .spawn_data
        .spawns
        .get(spawn_ref.0)
        .and_then(|t| t.groups.get(spawn_ref.1))
        .and_then(|g| g.npcs.get(spawn_ref.2))
}

pub(crate) fn handle_request_raid_boss_spawn_info(world: &mut World, client_id: u32, body: &[u8]) {
    let Some((player, count, mut r)) =
        crate::game_loop::helpers::player_fields_and_rest::<i32>(world, client_id, body)
    else {
        return;
    };
    let mut alive = Vec::new();
    for _ in 0..count.max(0) {
        let Some(id) = r.read_i32() else {
            break;
        };
        let raid_alive = world.npcs_with_id(id).iter().any(|oid| {
            world
                .objects
                .get_component::<data::model::npc::Npc>(oid)
                .is_some_and(|n| is_db_saved(world, n.spawn_ref))
                && world
                    .objects
                    .get_component::<Vitals>(oid)
                    .is_some_and(|v| !v.dead)
        });
        if raid_alive || crate::game_loop::npc::bosses::grand_boss::status(world, id) == Some(0) {
            alive.push(id);
        }
    }
    crate::game_loop::helpers::send_to_player(
        world,
        player,
        network::server_packets::ex_raid_boss_spawn_info(&alive),
    );
}

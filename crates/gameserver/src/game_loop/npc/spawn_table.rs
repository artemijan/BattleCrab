//! Runtime `Spawn` objects — Java's `Spawn` methods and `SpawnTable` /
//! `SpawnData.addNewSpawn` for the spawns made while the server runs
//! (`world.spawn_table`, model in [`crate::model::spawn_table`]).
//!
//! The lifecycle is Java's:
//!
//! - `init` places `amount` NPCs, then arms respawn only when the delay is
//!   positive (`_doRespawn = _respawnMinDelay > 0`).
//! - Every NPC leaving the world, by decay **or** by `deleteMe`, runs
//!   [`decrease_count`] (Java `Npc.onDecay`), which schedules a replacement while
//!   respawn is on. That is why the admin delete paths call [`stop_respawn`]
//!   after the delete: the task still fires and finds respawn off.
//! - The replacement lands at the spawn's own point. Java reuses the old
//!   `Npc` object (`respawnNpc` → `initializeNpc`); the port spawns a fresh
//!   entity, so the object id changes.
//!
//! [`add_new_spawn`] is `SpawnData.addNewSpawn`: it also writes the spawn into
//! `data/spawns/Others/<tileX>_<tileY>.xml` (appended before `</group>`, or a
//! new file), so the next boot loads it as an ordinary spawn line.

use crate::model::spawn_table::{RuntimeSpawn, RuntimeSpawnRef};
use crate::scheduler::{ScheduledTask, ms_to_ticks};
use crate::world::World;

/// `World.TILE_X_MIN` / `TILE_Y_MIN` and the world's minimum coordinates
/// (`(TILE_MIN - TILE_ZERO_COORD) * TILE_SIZE`).
const TILE_X_MIN: i32 = 11;
const TILE_Y_MIN: i32 = 10;
const WORLD_X_MIN: i32 = (TILE_X_MIN - 20) * 32768;
const WORLD_Y_MIN: i32 = (TILE_Y_MIN - 18) * 32768;

/// `SpawnTable.addSpawn`: register a spawn and return its id.
pub(crate) fn add_spawn(world: &mut World, spawn: RuntimeSpawn) -> u32 {
    world.spawn_table.next_id += 1;
    let id = world.spawn_table.next_id;
    world.spawn_table.spawns.insert(id, spawn);
    id
}

/// `SpawnTable.removeSpawn`.
pub(crate) fn remove_spawn(world: &mut World, id: u32) {
    world.spawn_table.spawns.remove(&id);
}

/// `Spawn.init`: fill up to `amount`, then arm respawn from the delay.
/// Returns `_currentCount`.
pub(crate) fn init(world: &mut World, id: u32) -> usize {
    loop {
        let Some(spawn) = world.spawn_table.spawns.get(&id) else {
            return 0;
        };
        if spawn.spawned.len() >= spawn.amount.max(0) as usize {
            break;
        }
        // `doSpawn()` returns null with respawn off; Java's loop would spin,
        // the port stops.
        if !spawn.do_respawn || do_spawn(world, id).is_none() {
            break;
        }
    }
    let Some(spawn) = world.spawn_table.spawns.get_mut(&id) else {
        return 0;
    };
    spawn.do_respawn = spawn.respawn_min_ms > 0;
    spawn.spawned.len()
}

/// `Spawn.doSpawn(false)` + `initializeNpc`: one NPC at the spawn's point,
/// in its instance, announced.
fn do_spawn(world: &mut World, id: u32) -> Option<i32> {
    let spawn = world.spawn_table.spawns.get(&id)?;
    let (npc_id, (x, y, z), heading, instance) =
        (spawn.npc_id, spawn.loc, spawn.heading, spawn.instance_id);
    if instance != 0 && world.instances.get(instance).is_none() {
        return None;
    }
    let oid = super::spawn_npc_at_in(world, npc_id, x, y, z, heading, instance)?;
    world.objects.add_components(&oid, RuntimeSpawnRef(id));
    if let Some(spawn) = world.spawn_table.spawns.get_mut(&id) {
        spawn.spawned.push(oid);
    }
    super::introduce_npc(world, oid);
    Some(oid)
}

/// `Spawn.stopRespawn`.
pub(crate) fn stop_respawn(world: &mut World, id: u32) {
    if let Some(spawn) = world.spawn_table.spawns.get_mut(&id) {
        spawn.do_respawn = false;
    }
}

/// `Spawn.getLastSpawn`.
pub(crate) fn last_spawn(world: &World, id: u32) -> Option<i32> {
    world
        .spawn_table
        .spawns
        .get(&id)
        .and_then(|s| s.spawned.last().copied())
}

/// `Npc.getSpawn()` for a runtime spawn.
pub(crate) fn spawn_of(world: &World, npc_oid: i32) -> Option<u32> {
    world
        .objects
        .get_component::<RuntimeSpawnRef>(&npc_oid)
        .map(|r| r.0)
}

/// `Spawn.decreaseCount`, from `Npc.onDecay`: drop the NPC from the spawn
/// and, while respawn is on and the spawn is short, schedule a replacement
/// after a delay rolled in `[min, max]`.
pub(crate) fn decrease_count(world: &mut World, npc_oid: i32) {
    let Some(id) = spawn_of(world, npc_oid) else {
        return;
    };
    let Some(spawn) = world.spawn_table.spawns.get_mut(&id) else {
        return;
    };
    let Some(index) = spawn.spawned.iter().position(|&o| o == npc_oid) else {
        return;
    };
    spawn.spawned.remove(index);
    let current = spawn.spawned.len() as i32;
    if !(spawn.do_respawn && spawn.scheduled + current < spawn.amount) {
        return;
    }
    spawn.scheduled += 1;
    let (min, max) = (spawn.respawn_min_ms, spawn.respawn_max_ms);
    let delay = if max > min {
        min + world.roll_i64(max - min + 1)
    } else {
        min
    };
    world.scheduler.schedule(
        world.tick + ms_to_ticks(delay).max(1),
        ScheduledTask::RuntimeSpawnRespawn { spawn_id: id },
    );
}

/// `RespawnTaskManager` firing: `respawnNpc` (only while respawn is on), then
/// `_scheduledCount--`.
pub(crate) fn handle_respawn(world: &mut World, id: u32) {
    let Some(spawn) = world.spawn_table.spawns.get(&id) else {
        return;
    };
    if spawn.do_respawn {
        do_spawn(world, id);
    }
    if let Some(spawn) = world.spawn_table.spawns.get_mut(&id) {
        spawn.scheduled -= 1;
    }
}

/// `SpawnData.addNewSpawn`: [`add_spawn`], then write the spawn into its
/// tile's file under `data/spawns/Others`. A write failure is logged, as in
/// Java.
pub(crate) fn add_new_spawn(world: &mut World, spawn: RuntimeSpawn) -> u32 {
    let line = spawn_xml_line(world, &spawn);
    let tile = (
        ((spawn.loc.0 - WORLD_X_MIN) >> 15) + TILE_X_MIN,
        ((spawn.loc.1 - WORLD_Y_MIN) >> 15) + TILE_Y_MIN,
    );
    let id = add_spawn(world, spawn);
    if let Some(dir) = world.spawn_table.xml_dir.clone()
        && let Err(e) = write_spawn_line(&dir, tile, &line)
    {
        tracing::warn!("SpawnData: Could not store spawn in the spawn XML files: {e}");
    }
    id
}

/// The `<npc …/>` line Java writes: `count` only above 1, `heading` only
/// above 0, the respawn as `getRespawnDelay() / 1000` seconds, and the
/// template's name (with its title) as a comment.
fn spawn_xml_line(world: &World, spawn: &RuntimeSpawn) -> String {
    let (name, title) = world
        .data
        .npc_data
        .get(spawn.npc_id)
        .map(|t| (t.name.clone(), t.title.clone()))
        .unwrap_or_default();
    let label = if title.is_empty() {
        name
    } else {
        format!("{name} - {title}")
    };
    let count = if spawn.amount > 1 {
        format!("\" count=\"{}", spawn.amount)
    } else {
        String::new()
    };
    let heading = if spawn.heading > 0 {
        format!("\" heading=\"{}", spawn.heading)
    } else {
        String::new()
    };
    format!(
        "\t\t\t<npc id=\"{}{count}\" x=\"{}\" y=\"{}\" z=\"{}{heading}\" respawnTime=\"{}sec\" /> <!-- {label} -->\n",
        spawn.npc_id,
        spawn.loc.0,
        spawn.loc.1,
        spawn.loc.2,
        spawn.respawn_delay_ms() / 1000,
    )
}

/// Append `line` before every `</group>` of an existing tile file (Java
/// writes it ahead of each one), or create the file with one spawn and one
/// group.
fn write_spawn_line(dir: &std::path::Path, (x, y): (i32, i32), line: &str) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let path = dir.join(format!("{x}_{y}.xml"));
    let content = if path.exists() {
        let mut out = String::new();
        for current in std::fs::read_to_string(&path)?.lines() {
            if current.contains("</group>") {
                out.push_str(line);
            }
            out.push_str(current);
            out.push('\n');
        }
        out
    } else {
        tracing::info!("SpawnData: Created file: data/spawns/Others/{x}_{y}.xml");
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<list xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" xsi:noNamespaceSchemaLocation=\"../../xsd/spawns.xsd\">\n\t<spawn name=\"{x}_{y}\">\n\t\t<group>\n{line}\t\t</group>\n\t</spawn>\n</list>\n"
        )
    };
    std::fs::write(path, content)
}

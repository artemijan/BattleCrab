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
//! [`delete_spawn`] is `SpawnData.deleteSpawn`, the text rewrite that takes a
//! spawn back out of its file.
//!
//! Every NPC has a Java `Spawn` (script and minion spawns build one too), so
//! [`npc_spawn`] answers for every NPC: its runtime spawn, its static spawn
//! line, or a template-less spawn at the NPC's spawn point.

use crate::model::npc::Npc;
use crate::model::spawn_table::{RuntimeSpawn, RuntimeSpawnRef, SpawnLineNpc};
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
    if let Some(dir) = world.spawn_table.spawns_dir.clone()
        && let Err(e) = write_spawn_line(&dir.join("Others"), tile, &line)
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

/// `Npc.getSpawn()` as the delete paths read it: the runtime spawn, the static
/// spawn line (`getNpcSpawnTemplate()`), the npc id (`getId()`) and the point
/// (`getX/Y/Z()`).
#[derive(Debug, Clone, Copy)]
pub(crate) struct NpcSpawn {
    pub runtime: Option<u32>,
    pub line: Option<(usize, usize, usize)>,
    pub npc_id: i32,
    pub loc: (i32, i32, i32),
}

/// [`NpcSpawn`] for a live NPC.
pub(crate) fn npc_spawn(world: &World, npc_oid: i32) -> Option<NpcSpawn> {
    let npc = world.objects.get_component::<Npc>(&npc_oid)?;
    if let Some(id) = spawn_of(world, npc_oid)
        && let Some(spawn) = world.spawn_table.spawns.get(&id)
    {
        return Some(NpcSpawn {
            runtime: Some(id),
            line: None,
            npc_id: spawn.npc_id,
            loc: spawn.loc,
        });
    }
    let line = world
        .objects
        .has_component::<SpawnLineNpc>(&npc_oid)
        .then_some(npc.spawn_ref);
    Some(NpcSpawn {
        runtime: None,
        line,
        npc_id: npc.npc_id,
        loc: npc.spawn_loc,
    })
}

/// `Spawn.hasSpawnTerritory()` / `isInsideSpawnTerritory(x, y)` in one call:
/// `None` when the NPC's spawn line has no territory (a fixed point, or a
/// runtime spawn with no template), otherwise whether `(x, y)` lies in the
/// group's territories (else the template's) and in none of the matching
/// banned ones (`NpcSpawnTemplate.isInsideTerritory`).
pub(crate) fn inside_spawn_territory(world: &World, npc_oid: i32, x: i32, y: i32) -> Option<bool> {
    if !world.objects.has_component::<SpawnLineNpc>(&npc_oid) {
        return None;
    }
    let (s, g, _) = world.objects.get_component::<Npc>(&npc_oid)?.spawn_ref;
    let template = world.data.spawn_data.spawns.get(s)?;
    let group = template.groups.get(g)?;
    let (terrs, banned) = if !group.territories.is_empty() {
        (&group.territories, &group.banned_territories)
    } else if !template.territories.is_empty() {
        (&template.territories, &template.banned_territories)
    } else {
        return None;
    };
    Some(terrs.iter().any(|t| t.contains_2d(x, y)) && !banned.iter().any(|t| t.contains_2d(x, y)))
}

/// The territory lookup `AdminDelete` and `deleteSpawn` share: the group's
/// territories, else the template's (`simpleTerritory`). Returns each
/// territory's name (Java concatenates `getName()`, so an unnamed one reads
/// `null`) and the `simpleTerritory` flag.
pub(crate) fn spawn_territories(world: &World, spawn: &NpcSpawn) -> (Vec<String>, bool) {
    let Some((s, g, _)) = spawn.line else {
        return (Vec::new(), false);
    };
    let Some(template) = world.data.spawn_data.spawns.get(s) else {
        return (Vec::new(), false);
    };
    let names = |list: &[crate::data::spawn_data::Territory]| -> Vec<String> {
        list.iter()
            .map(|t| t.name.clone().unwrap_or_else(|| "null".to_owned()))
            .collect()
    };
    match template.groups.get(g) {
        Some(group) if !group.territories.is_empty() => (names(&group.territories), false),
        _ => (names(&template.territories), true),
    }
}

/// `SpawnData.deleteSpawn`: drop a runtime spawn from the table, then rewrite
/// the spawn's file without it: the template's own file for a spawn line,
/// else `Others/<tileX>_<tileY>.xml`.
///
/// Java's rewrite, quirks included:
///
/// - Without territories it drops the first line holding the npc id and the
///   point's x, y and z as **substrings** (a spawn line's point is
///   `getSpawnLocation()`, so a `<locations>` line rolls one by chance), and a
///   multi-line `<npc>` up to its `</npc>`.
/// - With territories it drops from the first line holding a territory's
///   quoted name up to `</group>` (or, for a template territory, up to the
///   next `<territories>`).
/// - It counts the lines before `</list>`; under 8, the file is deleted, even
///   when other spawns were left in it.
///
/// A missing file is logged, as Java's `FileNotFoundException` is.
pub(crate) fn delete_spawn(world: &mut World, spawn: &NpcSpawn) {
    if let Some(id) = spawn.runtime {
        remove_spawn(world, id);
    }
    let Some(dir) = world.spawn_table.spawns_dir.clone() else {
        return;
    };
    let path = match spawn
        .line
        .and_then(|(s, _, _)| world.data.spawn_data.spawns.get(s))
    {
        Some(template) => dir.join(&template.file),
        None => {
            let x = ((spawn.loc.0 - WORLD_X_MIN) >> 15) + TILE_X_MIN;
            let y = ((spawn.loc.1 - WORLD_Y_MIN) >> 15) + TILE_Y_MIN;
            dir.join(format!("Others/{x}_{y}.xml"))
        }
    };
    let (territories, simple) = spawn_territories(world, spawn);
    let point = if territories.is_empty() {
        let def = spawn.line.and_then(|(s, g, n)| {
            world
                .data
                .spawn_data
                .spawns
                .get(s)?
                .groups
                .get(g)?
                .npcs
                .get(n)
                .cloned()
        });
        match def {
            Some(def) => match def.loc {
                Some(loc) => Some((loc.x, loc.y, loc.z)),
                None => {
                    let roll = 100.0 * world.roll_f64();
                    let mut cumulative = 0.0;
                    def.locations.iter().find_map(|c| {
                        cumulative += c.chance;
                        (roll <= cumulative).then_some((c.loc.x, c.loc.y, c.loc.z))
                    })
                }
            },
            None => Some(spawn.loc),
        }
    } else {
        None
    };
    if territories.is_empty() && point.is_none() {
        tracing::warn!(
            "SpawnData: Spawn {} could not be removed from the spawn XML files: no spawn location",
            spawn.npc_id
        );
        return;
    }
    if let Err(e) = rewrite_without(&path, spawn.npc_id, point, &territories, simple) {
        tracing::warn!(
            "SpawnData: Spawn {} could not be removed from the spawn XML files: {e}",
            spawn.npc_id
        );
    }
}

/// The line loop of [`delete_spawn`]: `point` set searches by id and point,
/// otherwise by territory name.
fn rewrite_without(
    path: &std::path::Path,
    npc_id: i32,
    point: Option<(i32, i32, i32)>,
    territories: &[String],
    simple: bool,
) -> std::io::Result<()> {
    let content = std::fs::read_to_string(path)?;
    let mut out = String::new();
    let mut found = false;
    let mut multi_line = false;
    let mut last_line_found = false;
    let mut line_count = 0;
    let keys = point.map(|(x, y, z)| {
        [
            npc_id.to_string(),
            x.to_string(),
            y.to_string(),
            z.to_string(),
        ]
    });
    for line in content.lines() {
        if !found {
            match &keys {
                Some(keys) => {
                    if multi_line {
                        if line.contains("</npc>") {
                            found = true;
                        }
                        continue;
                    }
                    if keys.iter().all(|k| line.contains(k.as_str())) {
                        if !line.contains("/>") && !line.contains("</npc>") {
                            multi_line = true;
                        } else {
                            found = true;
                        }
                        continue;
                    }
                }
                None => {
                    if multi_line {
                        if line.contains("</group>") || (simple && line.contains("<territories>")) {
                            found = true;
                        }
                        continue;
                    }
                    if territories
                        .iter()
                        .any(|name| line.contains(&format!("\"{name}\"")))
                    {
                        multi_line = true;
                        continue;
                    }
                }
            }
        }
        out.push_str(line);
        out.push('\n');
        if line.contains("</list>") {
            last_line_found = true;
        }
        if !last_line_found {
            line_count += 1;
        }
    }
    std::fs::write(path, out)?;
    if line_count < 8 {
        tracing::info!("SpawnData: Deleted empty file: {}", path.display());
        std::fs::remove_file(path)?;
    }
    Ok(())
}

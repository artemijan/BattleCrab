//! Port of `SpawnData.addNewSpawn` / `SpawnData.deleteSpawn`: a GM's
//! permanent spawn is written to `data/spawns/Others/<tileX>_<tileY>.xml`,
//! and a deleted spawn's line is taken out of the file it came from (the
//! datapack file of a spawn line, the `Others` tile file of a runtime spawn).
//!
//! Both edit the files line by line, as Java does: the new `<npc …/>` goes in
//! before every `</group>` of an existing tile file, and a deletion drops the
//! first line naming the npc id and the three coordinates (with its body, when
//! the element spans lines). The datapack in memory is not touched; the files
//! are read at the next boot.
//!
//! The writes run on the game thread, like Java's `synchronized` methods: a
//! GM command's one small file, rare enough not to need the I/O thread.
//! [`World::spawn_xml_root`] is `None` in tests (and anywhere the datapack
//! root is not the live one), which turns both into no-ops.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use tracing::{info, warn};

use crate::world::World;

/// Java's `OTHER_XML_FOLDER`, under the datapack root.
const OTHER_XML_FOLDER: &str = "data/spawns/Others";
/// `World.TILE_X_MIN` / `TILE_Y_MIN` and the world's low corner
/// (`(TILE_MIN - TILE_ZERO_COORD) * TILE_SIZE`).
const TILE_X_MIN: i32 = 11;
const TILE_Y_MIN: i32 = 10;
const WORLD_X_MIN: i32 = (TILE_X_MIN - 20) * 32768;
const WORLD_Y_MIN: i32 = (TILE_Y_MIN - 18) * 32768;

/// One spawn as `addNewSpawn` writes it.
#[derive(Debug, Clone, Copy)]
pub(crate) struct NewSpawn {
    pub npc_id: i32,
    pub count: i32,
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub heading: i32,
    pub respawn_secs: i32,
}

/// The `<tileX>_<tileY>` a point's spawn file is named after.
fn tile_name(x: i32, y: i32) -> String {
    format!(
        "{}_{}",
        ((x - WORLD_X_MIN) >> 15) + TILE_X_MIN,
        ((y - WORLD_Y_MIN) >> 15) + TILE_Y_MIN
    )
}

/// The `Others` tile file a runtime spawn at `(x, y)` is written to.
fn other_file(root: &str, x: i32, y: i32) -> PathBuf {
    PathBuf::from(format!("{root}{OTHER_XML_FOLDER}/{}.xml", tile_name(x, y)))
}

/// Java's `<npc …/> <!-- name -->` line: `count` only above 1, `heading`
/// only above 0, the respawn in whole seconds.
fn npc_line(world: &World, s: &NewSpawn) -> String {
    let name = world
        .data
        .npc_data
        .get(s.npc_id)
        .map(|t| {
            if t.title.is_empty() {
                t.name.clone()
            } else {
                format!("{} - {}", t.name, t.title)
            }
        })
        .unwrap_or_default();
    let mut line = format!("\t\t\t<npc id=\"{}", s.npc_id);
    if s.count > 1 {
        let _ = write!(line, "\" count=\"{}", s.count);
    }
    let _ = write!(line, "\" x=\"{}\" y=\"{}\" z=\"{}", s.x, s.y, s.z);
    if s.heading > 0 {
        let _ = write!(line, "\" heading=\"{}", s.heading);
    }
    let _ = write!(
        line,
        "\" respawnTime=\"{}sec\" /> <!-- {name} -->",
        s.respawn_secs
    );
    line
}

/// Java's temp-file swap: write `lines` beside `file`, then replace it.
fn rewrite(file: &Path, lines: &[String]) -> std::io::Result<()> {
    let mut tmp = file.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    let mut out = String::new();
    for l in lines {
        out.push_str(l);
        out.push('\n');
    }
    std::fs::write(&tmp, out)?;
    std::fs::rename(&tmp, file)
}

/// `SpawnData.addNewSpawn`'s file half.
pub(crate) fn add_new_spawn(world: &World, spawn: &NewSpawn) {
    let Some(root) = world.spawn_xml_root.as_deref() else {
        return;
    };
    let dir = format!("{root}{OTHER_XML_FOLDER}");
    if !Path::new(&dir).exists() && std::fs::create_dir(&dir).is_ok() {
        info!("SpawnData: Created directory: {OTHER_XML_FOLDER}");
    }
    let file = other_file(root, spawn.x, spawn.y);
    let line = npc_line(world, spawn);
    if file.exists() {
        let result = std::fs::read_to_string(&file).and_then(|content| {
            let mut lines = Vec::new();
            for current in content.lines() {
                if current.contains("</group>") {
                    lines.push(line.clone());
                }
                lines.push(current.to_string());
            }
            rewrite(&file, &lines)
        });
        if let Err(e) = result {
            warn!("SpawnData: Could not store spawn in the spawn XML files: {e}");
        }
        return;
    }
    let tile = tile_name(spawn.x, spawn.y);
    let content = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <list xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\" xsi:noNamespaceSchemaLocation=\"../../xsd/spawns.xsd\">\n\
         \t<spawn name=\"{tile}\">\n\
         \t\t<group>\n\
         {line}\n\
         \t\t</group>\n\
         \t</spawn>\n\
         </list>\n"
    );
    match std::fs::write(&file, content) {
        Ok(()) => info!("SpawnData: Created file: {OTHER_XML_FOLDER}/{tile}.xml"),
        Err(e) => warn!(
            "SpawnData: Spawn {} could not be added to the spawn XML files: {e}",
            spawn.npc_id
        ),
    }
}

/// Where `deleteSpawn` looks: the spawn line's own file, or the `Others`
/// tile file of the spawn's point.
pub(crate) enum SpawnFile<'a> {
    /// A datapack line: its file, relative to `data/spawns/`.
    Datapack(&'a str),
    /// A runtime spawn.
    Other,
}

/// `SpawnData.deleteSpawn`'s file half, for a spawn with no territory: drop
/// the first line holding the npc id and the three coordinates (up to its
/// `</npc>` when it spans lines). A file left with fewer than 8 lines before
/// `</list>` is deleted.
pub(crate) fn delete_spawn(
    world: &World,
    file: SpawnFile<'_>,
    npc_id: i32,
    (x, y, z): (i32, i32, i32),
) {
    let Some(root) = world.spawn_xml_root.as_deref() else {
        return;
    };
    let path = match file {
        SpawnFile::Datapack(rel) => PathBuf::from(format!(
            "{root}{}/{rel}",
            crate::data::spawn_data::SPAWNS_DIR
        )),
        SpawnFile::Other => other_file(root, x, y),
    };
    let (id, xs, ys, zs) = (
        npc_id.to_string(),
        x.to_string(),
        y.to_string(),
        z.to_string(),
    );
    let result = std::fs::read_to_string(&path).and_then(|content| {
        let mut found = false;
        let mut multi_line = false;
        let mut last_line_found = false;
        let mut line_count = 0;
        let mut lines = Vec::new();
        for current in content.lines() {
            if !found {
                if multi_line {
                    if current.contains("</npc>") {
                        found = true;
                    }
                    continue;
                }
                if current.contains(&id)
                    && current.contains(&xs)
                    && current.contains(&ys)
                    && current.contains(&zs)
                {
                    if !current.contains("/>") && !current.contains("</npc>") {
                        multi_line = true;
                    } else {
                        found = true;
                    }
                    continue;
                }
            }
            lines.push(current.to_string());
            if current.contains("</list>") {
                last_line_found = true;
            }
            if !last_line_found {
                line_count += 1;
            }
        }
        rewrite(&path, &lines)?;
        if line_count < 8 {
            info!("SpawnData: Deleted empty file: {}", path.display());
            std::fs::remove_file(&path)?;
        }
        Ok(())
    });
    if let Err(e) = result {
        warn!("SpawnData: Spawn {npc_id} could not be removed from the spawn XML files: {e}");
    }
}

/// `SpawnData.deleteSpawn`'s territory branch: the territory spawn's group
/// comes out of its file — `group` is its place among the `ordinal`-th
/// `<spawn>`'s `<group>` elements, `None` for territories on the spawn
/// template itself (Java's `simpleTerritory`). A file left with fewer than 8
/// lines before `</list>` is deleted.
///
/// J, fixed: Java skips from the line naming one of the territories up to
/// the next `</group>` (a group's territories) or the next `<territories>`
/// (the template's, which is the *next* spawn's), so it leaves the `<group>`
/// / `<spawn>` opening tags behind and, for a template territory, eats into
/// the following spawn — the file no longer parses. What it means is the
/// spawn group gone from the file: here the whole `<group>` element, or the
/// whole `<spawn>` element for template territories, is removed.
pub(crate) fn delete_territory_spawn(
    world: &World,
    rel_file: &str,
    ordinal: usize,
    group: Option<usize>,
) {
    let Some(root) = world.spawn_xml_root.as_deref() else {
        return;
    };
    let path = PathBuf::from(format!(
        "{root}{}/{rel_file}",
        crate::data::spawn_data::SPAWNS_DIR
    ));
    let result = std::fs::read_to_string(&path).and_then(|content| {
        let lines: Vec<&str> = content.lines().collect();
        let Some(range) = territory_spawn_range(&lines, ordinal, group) else {
            return Ok(());
        };
        let mut last_line_found = false;
        let mut line_count = 0;
        let mut kept = Vec::new();
        for (i, current) in lines.iter().enumerate() {
            if range.contains(&i) {
                continue;
            }
            kept.push((*current).to_string());
            if current.contains("</list>") {
                last_line_found = true;
            }
            if !last_line_found {
                line_count += 1;
            }
        }
        rewrite(&path, &kept)?;
        if line_count < 8 {
            info!("SpawnData: Deleted empty file: {}", path.display());
            std::fs::remove_file(&path)?;
        }
        Ok(())
    });
    if let Err(e) = result {
        warn!("SpawnData: Spawn group could not be removed from the spawn XML files: {e}");
    }
}

/// The lines of the `ordinal`-th `<spawn>` element (or of its `group`-th
/// `<group>`), opening tag to closing tag.
fn territory_spawn_range(
    lines: &[&str],
    ordinal: usize,
    group: Option<usize>,
) -> Option<std::ops::RangeInclusive<usize>> {
    let opens =
        |l: &str, tag: &str| l.contains(&format!("<{tag} ")) || l.contains(&format!("<{tag}>"));
    let spawn_start = lines
        .iter()
        .enumerate()
        .filter(|(_, l)| opens(l, "spawn"))
        .nth(ordinal)?
        .0;
    let spawn_end = (spawn_start..lines.len()).find(|&i| lines[i].contains("</spawn>"))?;
    let Some(g) = group else {
        return Some(spawn_start..=spawn_end);
    };
    let group_start = (spawn_start..=spawn_end)
        .filter(|&i| opens(lines[i], "group"))
        .nth(g)?;
    let group_end = (group_start..=spawn_end).find(|&i| {
        lines[i].contains("</group>") || (i == group_start && lines[i].trim_end().ends_with("/>"))
    })?;
    Some(group_start..=group_end)
}

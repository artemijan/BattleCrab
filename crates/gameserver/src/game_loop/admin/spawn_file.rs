//! Permanent GM spawns are edited in the files on disk only; the loaded
//! datapack does not change until the next boot.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use tracing::{info, warn};

use crate::game_loop::world::World;
use data::model::region::{TILE_X_MIN, TILE_Y_MIN};
use data::model::region::{WORLD_X_MIN, WORLD_Y_MIN};

const OTHER_XML_FOLDER: &str = "data/spawns/Others";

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

fn tile_name(x: i32, y: i32) -> String {
    format!(
        "{}_{}",
        (x.saturating_sub(WORLD_X_MIN) >> 15) + TILE_X_MIN,
        (y.saturating_sub(WORLD_Y_MIN) >> 15) + TILE_Y_MIN
    )
}

fn other_file(root: &str, x: i32, y: i32) -> PathBuf {
    PathBuf::from(format!("{root}{OTHER_XML_FOLDER}/{}.xml", tile_name(x, y)))
}

fn npc_line(world: &World, s: &NewSpawn) -> String {
    let name = world.data.npc_data.get(s.npc_id).map_or_default(|t| {
        if t.title.is_empty() {
            t.name.clone()
        } else {
            format!("{} - {}", t.name, t.title)
        }
    });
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

#[derive(Clone, Copy)]
pub(crate) enum SpawnFile<'a> {
    Datapack(&'a str),
    Other,
}

/// A file left with fewer than 8 lines before `</list>` is deleted.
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
        SpawnFile::Datapack(rel) => {
            PathBuf::from(format!("{root}{}/{rel}", data::spawn_data::SPAWNS_DIR))
        }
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

/// `group` indexes the `<group>`s of the `ordinal`-th `<spawn>`; `None` means
/// the territories are the template's own, and the whole `<spawn>` is removed.
/// A file left with fewer than 8 lines before `</list>` is deleted.
pub(crate) fn delete_territory_spawn(
    world: &World,
    rel_file: &str,
    ordinal: usize,
    group: Option<usize>,
) {
    let Some(root) = world.spawn_xml_root.as_deref() else {
        return;
    };
    let path = PathBuf::from(format!("{root}{}/{rel_file}", data::spawn_data::SPAWNS_DIR));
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

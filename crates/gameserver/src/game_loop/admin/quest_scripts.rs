//! `AdminQuest` — `//quest_reload`, `//script_load`, `//script_unload`,
//! `//script_dir`, `//show_quests` and `//quest_info`.
//!
//! The scripts are compiled in, so the engine's verbs map onto the registry:
//!
//! * unload — [`unload_script`](crate::game_loop::quests::dispatch::unload_script):
//!   timers cancelled, the script leaves the registry with its listeners.
//! * reload / load — the script is registered again, last, and its load
//!   hooks run once more, as a re-executed constructor does. `//script_load`
//!   resolves its path under `data/scripts/` like `executeScript` and loads
//!   the compiled script named by the file. A file with no compiled script
//!   behind it is "Failed to load script!" here, where Java would compile
//!   and run it.
//!
//! Kept: `//script_unload` with no name prints the `//script_load` usage, as
//! Java does. `//quest_info` needs the trailing space (`startsWith("admin_quest_info ")`),
//! so the bare command does nothing.
//!
//! Deviations: `//quest_info` lists listener types in `EventType` order (Java
//! lists them in registration order) and only the types the hook lists show,
//! and it has no Timers block (the port's quest timers keep no NPC or
//! repeat flag to print). `//show_quests` on a player lists the scripts with
//! player-wide listeners; the NPC-wide containers aren't modelled.

use std::path::Path;

use crate::game_loop::combat::target;
use crate::game_loop::helpers::send_sys_message;
use crate::game_loop::npc;
use crate::game_loop::quests::QuestScript;
use crate::model::Player;
use crate::world::World;

/// Java `findScript`: an all-digit name is a quest id
/// (`ScriptManager.getQuest(parseInt(...))`, quests only), anything else a
/// quest or script name. `Err` is the `parseInt` overflow.
fn find_script(world: &World, script: &str) -> Result<Option<std::sync::Arc<dyn QuestScript>>, ()> {
    if !script.is_empty() && script.chars().all(|c| c.is_ascii_digit()) {
        let id: i32 = script.parse().map_err(|_| ())?;
        return Ok(world.quests.by_id(id).filter(|q| q.id() > 0));
    }
    Ok(world.quests.by_name(script))
}

pub(super) fn admin_quest(world: &mut World, client_id: u32, object_id: i32, full: &str) {
    let mut st = full.split_whitespace().skip(1);
    if full.starts_with("admin_quest_reload") || full.starts_with("admin_script_unload") {
        let reload = full.starts_with("admin_quest_reload");
        let Some(script) = st.next() else {
            send_sys_message(
                world,
                client_id,
                if reload {
                    "Usage: //quest_reload <questName> or <questId>"
                } else {
                    "Usage: //script_load path/to/script.java"
                },
            );
            return;
        };
        let quest = match find_script(world, script) {
            Ok(q) => q,
            Err(()) => {
                return super::handler_nfe(world, client_id, full, script);
            }
        };
        let Some(quest) = quest else {
            send_sys_message(
                world,
                client_id,
                &format!("The script {script} couldn't be found!"),
            );
            return;
        };
        if reload {
            crate::game_loop::quests::dispatch::reload_script(world, quest);
            send_sys_message(world, client_id, "Script successfully reloaded.");
        } else {
            crate::game_loop::quests::dispatch::unload_script(world, quest.name());
            send_sys_message(world, client_id, "Script successfully unloaded!");
        }
    } else if full.starts_with("admin_script_load") {
        let Some(script) = st.next() else {
            send_sys_message(world, client_id, "Usage: //script_load path/to/script.java");
            return;
        };
        match compiled_script_at(world, script) {
            Some(s) => {
                crate::game_loop::quests::dispatch::reload_script(world, s);
                send_sys_message(world, client_id, "Script loaded successfully!");
            }
            None => {
                tracing::warn!("Failed to load script {script}!");
                send_sys_message(world, client_id, "Failed to load script!");
            }
        }
    } else if full.starts_with("admin_script_dir") {
        show_dir(world, client_id, full.split(' ').nth(1));
    } else if full.starts_with("admin_show_quests") {
        show_quests(world, client_id, object_id);
    } else if let Some(name) = full.strip_prefix("admin_quest_info ") {
        quest_info(world, client_id, name);
    }
}

/// `executeScript(Paths.get(script))`: relative to `data/scripts/`, the file
/// must exist; the compiled script is the one named by the file's stem.
fn compiled_script_at(world: &World, script: &str) -> Option<std::sync::Arc<dyn QuestScript>> {
    let path = Path::new(script);
    let path = if path.is_absolute() {
        path.to_path_buf()
    } else {
        Path::new(&format!("{}data/scripts", world.data.root)).join(path)
    };
    if !path.exists() {
        return None;
    }
    let stem = path.file_stem()?.to_str()?;
    crate::scripts::build_registry().by_name(stem)
}

/// `showDir`: the `data/scripts` listing, or one directory of it.
fn show_dir(world: &World, client_id: u32, dir: Option<&str>) {
    let root = format!("{}data/scripts", world.data.root);
    let listing = |path: &Path| -> Vec<(String, bool)> {
        let mut children: Vec<String> = std::fs::read_dir(path)
            .map(|rd| {
                rd.filter_map(|e| e.ok())
                    .filter_map(|e| e.file_name().into_string().ok())
                    .collect()
            })
            .unwrap_or_default();
        children.sort();
        children
            .into_iter()
            .filter(|c| !c.starts_with('.'))
            .map(|c| {
                let is_dir = path.join(&c).is_dir();
                (c, is_dir)
            })
            .collect()
    };
    let mut current_path = "/".to_string();
    let mut replace = String::new();
    match dir.filter(|d| !d.trim().is_empty() && !d.contains("..")) {
        None => {
            for (c, is_dir) in listing(Path::new(&root)) {
                if is_dir {
                    replace.push_str(&format!(
                        "<a action=\"bypass -h admin_script_dir {c}\">{c}</a><br1>"
                    ));
                } else if c.ends_with(".java") {
                    replace.push_str(&format!(
                        "<a action=\"bypass -h admin_script_load {c}\"><font color=\"LEVEL\">{c}</font></a><br1>"
                    ));
                }
            }
        }
        Some(dir) => {
            let path = Path::new(&root).join(dir);
            if !path.is_dir() {
                send_sys_message(world, client_id, "Wrong path.");
                return;
            }
            current_path = dir.to_string();
            let reduced = current_path.eq_ignore_ascii_case("quests");
            let up = current_path
                .rfind('/')
                .map_or("", |i| &current_path[..i])
                .to_string();
            replace.push_str(&format!(
                "<a action=\"bypass -h admin_script_dir {up}\">..</a><br1>"
            ));
            for (c, is_dir) in listing(&path) {
                if is_dir {
                    // Java `getQuestName`: `split("_")[0]`.
                    let shown = if reduced {
                        c.split('_').next().unwrap_or_default()
                    } else {
                        &c
                    };
                    replace.push_str(&format!(
                        "<a action=\"bypass -h admin_script_dir {current_path}/{c}\">{shown}</a><br1>"
                    ));
                } else if c.ends_with(".java") {
                    replace.push_str(&format!(
                        "<a action=\"bypass -h admin_script_load {current_path}/{c}\"><font color=\"LEVEL\">{c}</font></a><br1>"
                    ));
                }
            }
            if reduced {
                current_path.push_str(" (limited list - HTML too long)");
            }
        }
    }
    // The packet limit: `substring(0, 17200)`.
    if replace.chars().count() > 17200 {
        replace = replace.chars().take(17200).collect();
    }
    super::menu::send_admin_file(
        world,
        client_id,
        "scriptdirectory.htm",
        &[("path", current_path), ("list", replace)],
    );
}

/// `//show_quests`: the scripts listening on the target creature.
fn show_quests(world: &mut World, client_id: u32, object_id: i32) {
    let Some(target) = target::current(world, object_id) else {
        send_sys_message(world, client_id, "Get a target first.");
        return;
    };
    let npc_id = npc::npc_id_of(world, target);
    let is_player = world.objects.has_component::<Player>(&target);
    if npc_id.is_none() && !is_player {
        send_sys_message(world, client_id, "Invalid Target.");
        return;
    }
    let names = match npc_id {
        Some(id) => world.quests.scripts_for_npc(id),
        None => world.quests.global_player_scripts(),
    };
    let rows: String = names
        .into_iter()
        .map(|name| {
            format!(
                "<tr><td colspan=\"4\"><font color=\"LEVEL\"><a action=\"bypass -h admin_quest_info {name}\">{name}</a></font></td></tr>"
            )
        })
        .collect();
    super::menu::send_admin_file(
        world,
        client_id,
        "npc-quests.htm",
        &[
            ("quests", rows),
            ("objid", target.to_string()),
            ("questName", String::new()),
        ],
    );
}

/// One `//quest_info` row.
fn info_row(label: &str, value: &str) -> String {
    format!(
        "<tr><td colspan=\"4\"><table width=270 border=0 bgcolor=131210><tr><td width=270><font color=\"LEVEL\">{label}:</font> <font color=00FF00>{value}</font></td></tr></table></td></tr>"
    )
}

/// `//quest_info <name>`, with Java's one running counter capping the
/// events at 11, then the NPCs at 51 and the items at 21 counted on from
/// wherever the previous list left it.
fn quest_info(world: &World, client_id: u32, quest_name: &str) {
    let Some(quest) = world.quests.by_name(quest_name) else {
        send_sys_message(
            world,
            client_id,
            &format!("Couldn't find quest or script with name {quest_name} !"),
        );
        return;
    };
    let (types, npc_ids) = world.quests.listener_info(quest.name()).unwrap_or_default();
    let mut counter = 0;
    let mut events = String::new();
    let mut added = 0;
    for t in &types {
        events.push_str(&format!(", {t}"));
        added += 1;
        counter += 1;
        if counter > 10 {
            counter = 0;
            break;
        }
    }
    let mut npcs = String::new();
    for id in &npc_ids {
        npcs.push_str(&format!(", {id}"));
        counter += 1;
        if counter > 50 {
            counter = 0;
            break;
        }
    }
    if !events.is_empty() {
        events = format!("{added}: {}", &events[2..]);
    }
    if !npcs.is_empty() {
        npcs = format!("{}: {}", npc_ids.len(), &npcs[2..]);
    }
    let mut items = String::new();
    let quest_items = quest.quest_items();
    if !quest_items.is_empty() {
        for id in quest_items {
            items.push_str(&format!(", {id}"));
            counter += 1;
            if counter > 20 {
                break;
            }
        }
        items = format!("{}:{}", quest_items.len(), &items[2..]);
    }
    let mut sb = String::new();
    sb.push_str(&info_row("ID", &quest.id().to_string()));
    sb.push_str(&info_row("Name", quest.name()));
    sb.push_str(&info_row("Path", quest.html_dir()));
    sb.push_str(&info_row("Events", &events));
    if !npcs.is_empty() {
        sb.push_str(&info_row("NPCs", &npcs));
    }
    if !items.is_empty() {
        sb.push_str(&info_row("Items", &items));
    }
    let name = quest.name();
    super::menu::send_admin_file(
        world,
        client_id,
        "npc-quests.htm",
        &[
            ("quests", sb),
            (
                "questName",
                format!(
                    "<table><tr><td width=\"50\" align=\"left\"><a action=\"bypass -h admin_quest_reload {name}\">Reload</a></td> <td width=\"150\"  align=\"center\"><a action=\"bypass -h admin_quest_info {name}\">{name}</a></td> <td width=\"50\" align=\"right\"><a action=\"bypass -h admin_script_unload {name}\">Unload</a></td></tr></table>"
                ),
            ),
        ],
    );
}

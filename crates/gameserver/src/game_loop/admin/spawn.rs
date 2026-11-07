//! NPC spawn commands: `AdminSpawn`, `AdminScan`, `AdminSummon` and
//! `AdminDelete`, all ported against Java.
//!
//! **`AdminSpawn` is one if-chain over the raw command** ([`admin_spawn`]),
//! in Java's order. The order carries behaviour: `startsWith("admin_spawn")`
//! is late in the chain and catches every `admin_spawn…` the earlier arms
//! missed, so `//spawn_misc x` is a name search for "x".
//!
//! Spawns are Java `Spawn` objects (`npc::spawn_table`):
//!
//! - `//spawn`, `//spawn_monster`, `//spawnat` and `//circlespawn` are
//!   permanent unless the GM stands in an instance. A permanent spawn is
//!   `SpawnData.addNewSpawn`, written into `data/spawns/Others` for the next
//!   boot.
//! - `//spawn_once` is not permanent. A non-permanent spawn, or a respawn
//!   of 0 or less, has its respawn stopped after `init`.
//! - `//spawnat` always uses a respawn of 60. In an instance it still writes
//!   the file, then stops the respawn.
//!
//! Java's quirks, kept as written:
//!
//! - **An unknown npc is two different answers.** With fake players off,
//!   `template.isFakePlayer()` on the `null` template throws out of
//!   `spawnMonster` into the command's `catch`, which opens `spawns.htm`.
//!   With them on, `new Spawn(null)` throws inside and answers
//!   `YOUR_TARGET_CANNOT_BE_FOUND`.
//! - **A count of 0 still registers the spawn.** `getLastSpawn()` is then
//!   `null` and the `broadcastInfo` NPE answers `YOUR_TARGET_CANNOT_BE_FOUND`.
//! - **Name search takes the longest run of words naming a template**
//!   (`getTemplateByName`, case-blind), then reads count and respawn after
//!   it. A name nothing matches goes on to `spawnMonster`, which tries it
//!   once more with `_` read as a space.
//! - **`//spawn_debug_print` writes to the server log**, not to the GM.
//! - **`//unspawnall` and `//respawnall` only stop the spawns of NPCs that
//!   are in the world.** A spawn whose NPC is waiting on its respawn timer
//!   comes back when the timer fires. `//spawn_reload` is the same command
//!   as `//respawnall`: `SpawnData.init()` re-spawns what is already loaded
//!   and does not re-read the files.
//!
//! `//list_spawns` lists the spawns of the NPCs in the world (static spawn
//! lines have no `Spawn` object once their NPC is gone) and every runtime
//! spawn of the id. Java's `Spawn.toString()` heading is the spawn's own for
//! a runtime spawn and the NPC's current heading for a static line.
//!
//! The delete paths (`//delete`, `//delete_group`, `//deleteNpcByObjectId`)
//! end in `SpawnData.deleteSpawn` (`spawn_table::delete_spawn`), which
//! rewrites the spawn's file, or in `DatabaseSpawnManager.deleteSpawn` for a
//! database boss. Java's quirks, kept as written:
//!
//! - **`//delete` on a territory spawn asks for `//delete_group`.** The
//!   re-dispatch goes through the confirm dialog and reads the GM's target
//!   again, also from `//delete <range>`.
//! - **`//delete_group` takes the whole group**, and cuts the file from the
//!   territory's name line to `</group>`, leaving the lines before it.
//! - **A file left with under 8 lines is deleted**, so deleting one of two
//!   spawns in an `Others` tile file removes both.
//! - **`//scan`'s pager drops the filter**: its bypass is the bare
//!   `admin_scan` plus `page=`.

use crate::game_loop::combat::target;
use crate::game_loop::helpers::{
    instance_of, send_message, send_message_to_player, send_sm_bare_to_client, send_sys_message,
};
use crate::game_loop::npc::spawn_table;
use crate::game_loop::space::position;
use crate::game_loop::space::position::maybe_position;
use crate::game_loop::{helpers, npc};
use crate::model::Player;
use crate::model::components::space::Position;
use crate::model::npc::Npc;
use crate::model::spawn_table::RuntimeSpawn;
use crate::network::server_packets::sm_ids;
use crate::world::World;

/// `StringUtil.isNumeric`: non-empty and all digits.
fn is_numeric(text: &str) -> bool {
    !text.is_empty() && text.chars().all(|c| c.is_ascii_digit())
}

/// Java `String.split(" ")`: inner empty strings stay, trailing ones go.
fn java_split(full: &str) -> Vec<&str> {
    let mut parts: Vec<&str> = full.split(' ').collect();
    while parts.last().is_some_and(|p| p.is_empty()) {
        parts.pop();
    }
    parts
}

/// `AdminSpawn.onCommand`: the whole if-chain, in Java's order.
pub(super) fn admin_spawn(world: &mut World, client_id: u32, object_id: i32, full: &str) {
    let show = |world: &World, page: &str| super::menu::show_admin_html(world, client_id, page);
    if full == "admin_show_spawns" {
        show(world, "spawns.htm");
    } else if full.eq_ignore_ascii_case("admin_spawn_debug_menu") {
        show(world, "spawns_debug.htm");
    } else if full.starts_with("admin_spawn_debug_print") {
        spawn_debug_print(world, client_id, object_id, full);
    } else if full.starts_with("admin_spawn_index") {
        if !spawn_index(world, client_id, full) {
            show(world, "spawns.htm");
        }
    } else if full == "admin_show_npcs" {
        show(world, "npcs.htm");
    } else if full.starts_with("admin_npc_index") {
        if !npc_index(world, client_id, full) {
            show(world, "npcs.htm");
        }
    } else if full.starts_with("admin_instance_spawns") {
        instance_spawns(world, client_id, full);
    } else if full.starts_with("admin_unspawnall") {
        unspawn_all(world, false);
    } else if full.starts_with("admin_respawnall") || full.starts_with("admin_spawn_reload") {
        unspawn_all(world, true);
    } else if full == "admin_spawn_misc" || full == "admin_spawnmisc" {
        spawn_misc(world, client_id, object_id);
    } else if full.starts_with("admin_spawnat") {
        if !spawnat(world, client_id, object_id, full) {
            show(world, "spawns.htm");
        }
    } else if full.starts_with("admin_spawn_monster") || full.starts_with("admin_spawn") {
        if !spawn_command(world, client_id, object_id, full) {
            show(world, "spawns.htm");
        }
    } else if full.starts_with("admin_list_spawns") || full.starts_with("admin_list_positions") {
        list_spawns(world, client_id, object_id, full);
    } else if full.starts_with("admin_topspawncount") || full.starts_with("admin_top_spawn_count") {
        top_spawn_count(world, client_id, full);
    } else if full.starts_with("admin_circlespawn")
        && !circlespawn(world, client_id, object_id, full)
    {
        send_message(
            world,
            client_id,
            "Us: //circlespawn <npcId|name> <quantity> <radio> [respawn] [permanent]",
        );
    }
}

/// `admin_spawn_debug_print <type>`: a target NPC's spawn line, printed to
/// the server log in one of three formats. Any parse failure, or an NPC with
/// no spawn, is swallowed; the `_menu` form reopens `spawns_debug.htm`.
fn spawn_debug_print(world: &mut World, client_id: u32, object_id: i32, full: &str) {
    let Some(npc_oid) = target::current_npc(world, object_id) else {
        send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
        return;
    };
    let Some(kind) = full
        .split_whitespace()
        .nth(1)
        .and_then(|t| t.parse::<i32>().ok())
    else {
        return;
    };
    let Some((id, (x, y, z), h)) = spawn_point(world, npc_oid) else {
        return;
    };
    match kind {
        1 => tracing::info!(
            "<spawn npcId=\"{id}\" x=\"{x}\" y=\"{y}\" z=\"{z}\" heading=\"{h}\" respawn=\"0\" />"
        ),
        2 => tracing::info!("{{ {id}, {x}, {y}, {z}, {h} }},"),
        _ => tracing::info!("('',1,{id},{x},{y},{z},0,0,{h},60,0,0),"),
    }
    if full.contains("_menu") {
        super::menu::show_admin_html(world, client_id, "spawns_debug.htm");
    }
}

/// `Npc.getSpawn()`'s id, point and heading: the runtime spawn's own, or the
/// static line's point with the NPC's heading (module doc).
fn spawn_point(world: &World, npc_oid: i32) -> Option<(i32, (i32, i32, i32), i32)> {
    if let Some(spawn) =
        spawn_table::spawn_of(world, npc_oid).and_then(|id| world.spawn_table.spawns.get(&id))
    {
        return Some((spawn.npc_id, spawn.loc, spawn.heading));
    }
    let npc = world.objects.get_component::<Npc>(&npc_oid)?;
    let heading = maybe_position(world, npc_oid).map_or(0, |p| p.heading);
    Some((npc.npc_id, npc.spawn_loc, heading))
}

/// `admin_spawn_index <level> [from]`. `false` is the `catch` (spawns.htm).
fn spawn_index(world: &mut World, client_id: u32, full: &str) -> bool {
    let mut st = full.split_whitespace().skip(1);
    let Some(level) = st.next().and_then(|t| t.parse::<i32>().ok()) else {
        return false;
    };
    let from = match st.next() {
        None => 0,
        Some(t) => match t.parse::<i32>() {
            Ok(v) => v,
            Err(_) => return false,
        },
    };
    let mobs = world.data.npc_data.monsters_of_level(level);
    let Some(html) = render_npc_listing(
        &format!("Level : {level}<br>Total NPCs : {}", mobs.len()),
        &mobs,
        from,
        &format!("admin_spawn_index {level}"),
        "admin_show_spawns",
    ) else {
        return false;
    };
    super::menu::send_admin_html_content(world, client_id, &html);
    true
}

/// `admin_npc_index <letter> [from]`. `false` is the `catch` (npcs.htm).
fn npc_index(world: &mut World, client_id: u32, full: &str) -> bool {
    let mut st = full.split_whitespace().skip(1);
    let Some(starting) = st.next() else {
        return false;
    };
    let from = match st.next() {
        None => 0,
        Some(t) => match t.parse::<i32>() {
            Ok(v) => v,
            Err(_) => return false,
        },
    };
    let mobs = world.data.npc_data.folk_starting_with(starting);
    let Some(html) = render_npc_listing(
        &format!(
            "There are {} Npcs whose name starts with {starting}:",
            mobs.len()
        ),
        &mobs,
        from,
        &format!("admin_npc_index {starting}"),
        "admin_show_npcs",
    ) else {
        return false;
    };
    super::menu::send_admin_html_content(world, client_id, &html);
    true
}

/// `showMonsters` / `showNpcs`: up to 50 `admin_spawn_monster` links from
/// `from`, then Back alone when the loop ended on the last template and
/// Next + Back otherwise (so a `from` past the end still gets a Next). A
/// negative `from` indexes the list and throws: `None`.
fn render_npc_listing(
    header: &str,
    mobs: &[&crate::data::npc_data::NpcTemplate],
    from: i32,
    next_command: &str,
    back_command: &str,
) -> Option<String> {
    let count = mobs.len() as i32;
    let mut html = format!("<html><title>Spawn Monster:</title><body><p> {header}<br>");
    let mut i = from;
    let mut j = 0;
    while i < count && j < 50 {
        let t = mobs.get(usize::try_from(i).ok()?)?;
        html.push_str(&format!(
            "<a action=\"bypass -h admin_spawn_monster {}\">{}</a><br1>",
            t.id, t.name
        ));
        i += 1;
        j += 1;
    }
    if i == count {
        html.push_str(&format!(
            "<br><center><button value=\"Back\" action=\"bypass -h {back_command}\" width=40 height=15 back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"></center></body></html>"
        ));
    } else {
        html.push_str(&format!(
            "<br><center><button value=\"Next\" action=\"bypass -h {next_command} {i}\" width=40 height=15 back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"><button value=\"Back\" action=\"bypass -h {back_command}\" width=40 height=15 back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"></center></body></html>"
        ));
    }
    Some(html)
}

/// `admin_instance_spawns <instance>`: the live NPCs of one instance, 50
/// with a "Go" link and the rest counted as skipped.
///
/// Java's guard is `instance >= 300000`, where its `InstanceManager` starts
/// allocating. The port allocates from 1 and keeps 0 for the open world, so
/// the guard reads `> 0`.
fn instance_spawns(world: &mut World, client_id: u32, full: &str) {
    let Some(instance_id) = full
        .split_whitespace()
        .nth(1)
        .and_then(|t| t.parse::<i32>().ok())
    else {
        send_sys_message(
            world,
            client_id,
            "Usage //instance_spawns <instance_number>",
        );
        return;
    };
    if instance_id <= 0 {
        send_sys_message(world, client_id, "Invalid instance number.");
        return;
    }
    let Some(instance) = world.instances.get(instance_id) else {
        send_sys_message(
            world,
            client_id,
            &format!("Cannot find instance {instance_id}"),
        );
        return;
    };
    let npcs: Vec<i32> = instance.npcs.clone();
    let mut rows = String::new();
    let (mut shown, mut skipped) = (0, 0);
    for npc_oid in npcs {
        if helpers::is_dead(world, npc_oid) {
            continue;
        }
        if shown >= 50 {
            skipped += 1;
            continue;
        }
        let Some(pos) = maybe_position(world, npc_oid) else {
            continue;
        };
        rows.push_str(&format!(
            "<tr><td>{}</td><td><a action=\"bypass -h admin_move_to {} {} {}\">Go</a></td></tr>",
            npc::npc_name_or_empty(world, npc_oid),
            pos.x,
            pos.y,
            pos.z
        ));
        shown += 1;
    }
    let html = format!(
        "<html><table width=\"100%\"><tr><td width=45><button value=\"Main\" action=\"bypass admin_admin\" width=45 height=21 back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"></td><td width=180><center><font color=\"LEVEL\">Spawns for {instance_id}</font></td><td width=45><button value=\"Back\" action=\"bypass -h admin_current_player\" width=45 height=21 back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"></td></tr></table><br><table width=\"100%\"><tr><td width=200>NpcName</td><td width=70>Action</td></tr>{rows}<tr><td>Skipped:</td><td>{skipped}</td></tr></table></body></html>"
    );
    super::menu::send_admin_html_content(world, client_id, &html);
}

/// `admin_unspawnall` (`respawn == false`) and `admin_respawnall` /
/// `admin_spawn_reload` (`true`).
///
/// Both tell every online player "The NPC server is not operating at this
/// time." only on unspawn, then:
///
/// - delete the database-saved bosses in the world, with their
///   `npc_respawns` rows, and clear the manager (`cleanUp` cancels its timers);
/// - delete every NPC in the world, stopping and dropping its spawn;
/// - reload the scripts, which put their own NPCs (the grand bosses) back.
///
/// The respawn form re-runs the spawn pass and the boss manager in between,
/// and each form ends with its line to every GM.
fn unspawn_all(world: &mut World, respawn: bool) {
    if !respawn {
        for oid in world.in_game_player_oids().collect::<Vec<_>>() {
            if let Some(client) = helpers::client_for_player(world, oid) {
                send_sm_bare_to_client(
                    world,
                    client,
                    sm_ids::THE_NPC_SERVER_IS_NOT_OPERATING_AT_THIS_TIME,
                );
            }
        }
    }
    let bosses: Vec<(i32, (usize, usize, usize))> = world
        .boss_spawn_refs
        .iter()
        .map(|(&id, &r)| (id, r))
        .collect();
    for (npc_id, spawn_ref) in bosses {
        if world
            .npcs_by_id
            .get(&npc_id)
            .is_some_and(|ids| !ids.is_empty())
        {
            let _ = world
                .db
                .send(crate::db::DbCommand::DeleteNpcRespawn { npc_id });
        }
        world
            .scheduler
            .cancel(&crate::scheduler::ScheduledTask::BossRespawn { spawn_ref });
    }
    world.boss_spawn_refs.clear();
    let mut all = Vec::new();
    world
        .objects
        .for_each_mut::<&Npc>(|n| all.push(n.object_id));
    for oid in all {
        let spawn = spawn_table::spawn_of(world, oid);
        npc::despawn_npc_by_oid(world, oid);
        if let Some(id) = spawn {
            spawn_table::stop_respawn(world, id);
            spawn_table::remove_spawn(world, id);
        }
    }
    if respawn {
        npc::spawn_all(world);
        crate::game_loop::boss_respawn::resolve_boot(world, Vec::new());
    }
    // `ScriptManager.reloadAllScripts()`: the boss scripts start over and their
    // constructors put the grand bosses back.
    world.antharas = Default::default();
    world.baium = Default::default();
    world.core = Default::default();
    world.queen_ant = Default::default();
    crate::game_loop::quests::dispatch::notify_grand_bosses_loaded(world);
    if respawn {
        // The boot pass does not announce what it places.
        let mut placed = Vec::new();
        world
            .objects
            .for_each_mut::<&Npc>(|n| placed.push(n.object_id));
        for oid in placed {
            npc::introduce_npc(world, oid);
        }
    }
    let line = if respawn {
        "NPC respawn completed!"
    } else {
        "NPC unspawn completed!"
    };
    let gms: Vec<i32> = world
        .in_game_player_oids()
        .filter(|oid| {
            world
                .objects
                .get_component::<Player>(oid)
                .is_some_and(|p| p.is_gm(&world.data))
        })
        .collect();
    for gm in gms {
        send_message_to_player(world, gm, line);
    }
}

/// `admin_spawn_misc`: one NPC of every template id below 100 000 (skipping
/// display-id clones, grand bosses and fake players) on a 200-unit grid in
/// the GM test room, immobile and without AI, minions removed, respawn
/// stopped; then the GM is moved to where the grid stopped.
fn spawn_misc(world: &mut World, client_id: u32, object_id: i32) {
    const WARNING: &str = "WARNING: There are several known issues regarding this feature. Spawning all NPCs during runtime is STRONGLY NOT RECOMMENDED for live servers, just for developing environments.";
    tracing::info!(
        "{} is spawning GM misc room...",
        helpers::object_name(world, object_id)
    );
    send_sys_message(world, client_id, WARNING);
    let (start_x, start_y, spawn_z, end_x, distance) = (-128_670, -230_115, -15_536, -100_432, 200);
    let (mut x, mut y) = (start_x, start_y);
    for id in 1..=100_000 {
        let Some(t) = world.data.npc_data.get(id) else {
            continue;
        };
        if t.id != t.display_id
            || t.type_name.eq_ignore_ascii_case("GrandBoss")
            || t.fake_player.is_some()
        {
            continue;
        }
        let mut spawn = RuntimeSpawn::new(id, (x, y, spawn_z), 0, 1, 60);
        spawn.do_respawn = true;
        let sid = spawn_table::add_spawn(world, spawn);
        spawn_table::init(world, sid);
        spawn_table::stop_respawn(world, sid);
        if let Some(npc_oid) = spawn_table::last_spawn(world, sid) {
            world.objects.add_components(
                &npc_oid,
                (
                    crate::model::components::combat::Immobilized,
                    crate::model::components::combat::CoreAiDisabled,
                ),
            );
            npc::broadcast_npc_info(world, npc_oid);
            for minion in npc::minions::live_pack(world, npc_oid) {
                npc::despawn_npc_by_oid(world, minion);
            }
        }
        x += distance;
        if x > end_x {
            x = start_x;
            y -= distance;
        }
    }
    crate::game_loop::combat::death::teleport_player(world, object_id, x, y, spawn_z);
    tracing::info!(
        "{} spawned all NPCs at GM misc room.\n{WARNING}",
        helpers::object_name(world, object_id)
    );
}

/// `!FAKE_PLAYERS_ENABLED && template.isFakePlayer()`. `None` is the `null`
/// template's NPE (module doc), which only throws with fake players off.
fn fake_player_refused(world: &World, npc_id: Option<i32>) -> Option<bool> {
    if world.cfg.fake_players.enabled {
        return Some(false);
    }
    let t = world.data.npc_data.get(npc_id?)?;
    Some(t.fake_player.is_some())
}

/// The object a spawn lands on (`target == null ? activeChar : target`).
fn spawn_anchor(world: &World, object_id: i32) -> (i32, Option<Position>) {
    let anchor = target::current(world, object_id).unwrap_or(object_id);
    (anchor, maybe_position(world, anchor))
}

/// `admin_spawnat <id> <x> <y> <z> [heading]`. `false` is the `catch`.
fn spawnat(world: &mut World, client_id: u32, object_id: i32, full: &str) -> bool {
    let tokens: Vec<&str> = full.split(' ').filter(|t| !t.is_empty()).skip(1).collect();
    if tokens.len() < 4 {
        return false;
    }
    let gm_heading = maybe_position(world, object_id).map_or(0, |p| p.heading);
    let heading = match tokens.get(4) {
        Some(h) => match h.parse::<i32>() {
            Ok(h) => h,
            Err(_) => return false,
        },
        None => gm_heading,
    };
    let (Ok(id), Ok(x), Ok(y), Ok(z)) = (
        tokens[0].parse::<i32>(),
        tokens[1].parse::<i32>(),
        tokens[2].parse::<i32>(),
        tokens[3].parse::<i32>(),
    ) else {
        return false;
    };
    let (anchor, _) = spawn_anchor(world, object_id);
    let known = world.data.npc_data.get(id).map(|t| t.id);
    match fake_player_refused(world, known) {
        None => return false,
        Some(true) => {
            send_sm_bare_to_client(world, client_id, sm_ids::YOUR_TARGET_CANNOT_BE_FOUND);
            return true;
        }
        Some(false) => {}
    }
    let Some(id) = known else {
        send_sm_bare_to_client(world, client_id, sm_ids::YOUR_TARGET_CANNOT_BE_FOUND);
        return true;
    };
    let instance = instance_of(world, object_id);
    let mut spawn = RuntimeSpawn::new(id, (x, y, z), heading, 1, 60);
    spawn.instance_id = instance;
    let sid = spawn_table::add_new_spawn(world, spawn);
    spawn_table::init(world, sid);
    if instance != 0 {
        spawn_table::stop_respawn(world, sid);
    }
    finish_spawn(world, client_id, sid, id, anchor);
    true
}

/// `spawn.getLastSpawn().broadcastInfo()` and the GM's line; no NPC is the
/// `broadcastInfo` NPE.
fn finish_spawn(world: &mut World, client_id: u32, sid: u32, npc_id: i32, anchor: i32) {
    let Some(last) = spawn_table::last_spawn(world, sid) else {
        send_sm_bare_to_client(world, client_id, sm_ids::YOUR_TARGET_CANNOT_BE_FOUND);
        return;
    };
    npc::broadcast_npc_info(world, last);
    let name = npc::npc_template_name(world, npc_id);
    send_sys_message(world, client_id, &format!("Created {name} on {anchor}"));
}

/// `admin_spawn_monster` / `admin_spawn` / `admin_spawn_once <id|name>
/// [count] [respawn]`. `false` is the `catch` (spawns.htm).
fn spawn_command(world: &mut World, client_id: u32, object_id: i32, full: &str) -> bool {
    let mut st = full.split(' ').filter(|t| !t.is_empty());
    let Some(cmd) = st.next() else {
        return false;
    };
    let Some(mut npc_id) = st.next().map(str::to_string) else {
        return false;
    };
    if !is_numeric(&npc_id) {
        let params = java_split(full);
        let mut search = String::new();
        let mut found: Option<(i32, usize)> = None;
        for (i, param) in params.iter().enumerate().skip(1) {
            search.push_str(param);
            search.push(' ');
            if let Some(t) = world.data.npc_data.get_by_name(search.trim()) {
                found = Some((t.id, i));
            }
        }
        if let Some((id, pos)) = found {
            for _ in 1..pos {
                st.next();
            }
            npc_id = id.to_string();
        }
    }
    let mob_count = match st.next() {
        Some(t) => match t.parse::<i32>() {
            Ok(v) => v,
            Err(_) => return false,
        },
        None => 1,
    };
    let respawn_time = match st.next() {
        Some(t) => match t.parse::<i32>() {
            Ok(v) => v,
            Err(_) => return false,
        },
        None => 60,
    };
    spawn_monster(
        world,
        client_id,
        object_id,
        &npc_id,
        respawn_time,
        mob_count,
        !cmd.eq_ignore_ascii_case("admin_spawn_once"),
    )
}

/// `spawnMonster(activeChar, id|name, respawnTime, mobCount, permanent)`.
/// `false` is the null-template NPE escaping to the command's `catch`.
fn spawn_monster(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    monster_id: &str,
    respawn_time: i32,
    mob_count: i32,
    permanent: bool,
) -> bool {
    let (anchor, anchor_pos) = spawn_anchor(world, object_id);
    let template = if is_numeric(monster_id) {
        monster_id
            .parse::<i32>()
            .ok()
            .and_then(|id| world.data.npc_data.get(id))
            .map(|t| t.id)
    } else {
        world
            .data
            .npc_data
            .get_by_name(&monster_id.replace('_', " "))
            .map(|t| t.id)
    };
    match fake_player_refused(world, template) {
        None => return false,
        Some(true) => {
            send_sm_bare_to_client(world, client_id, sm_ids::YOUR_TARGET_CANNOT_BE_FOUND);
            return true;
        }
        Some(false) => {}
    }
    let (Some(npc_id), Some(pos)) = (template, anchor_pos) else {
        send_sm_bare_to_client(world, client_id, sm_ids::YOUR_TARGET_CANNOT_BE_FOUND);
        return true;
    };
    let gm_heading = maybe_position(world, object_id).map_or(0, |p| p.heading);
    let instance = instance_of(world, object_id);
    let mut spawn = RuntimeSpawn::new(
        npc_id,
        (pos.x, pos.y, pos.z),
        gm_heading,
        mob_count,
        respawn_time,
    );
    spawn.instance_id = instance;
    let permanent = permanent && instance == 0;
    let sid = if permanent {
        spawn_table::add_new_spawn(world, spawn)
    } else {
        spawn_table::add_spawn(world, spawn)
    };
    spawn_table::init(world, sid);
    if !permanent || respawn_time <= 0 {
        spawn_table::stop_respawn(world, sid);
    }
    finish_spawn(world, client_id, sid, npc_id, anchor);
    true
}

/// `admin_circlespawn <id|name> <count> <radius> [respawn] [permanent]`:
/// `count` spawns evenly on a circle around the GM, at the GM's z and
/// heading. `false` is the usage line.
fn circlespawn(world: &mut World, client_id: u32, object_id: i32, full: &str) -> bool {
    let mut st = full.split_whitespace().skip(1);
    let Some(id_str) = st.next() else {
        return false;
    };
    let (Some(count), Some(radius)) = (
        st.next().and_then(|t| t.parse::<i32>().ok()),
        st.next().and_then(|t| t.parse::<i32>().ok()),
    ) else {
        return false;
    };
    let respawn = match st.next() {
        Some(t) => match t.parse::<i32>() {
            Ok(v) => v,
            Err(_) => return false,
        },
        None => 60,
    };
    let mut permanent = st.next().is_none_or(|t| t.eq_ignore_ascii_case("true"));
    let template = if is_numeric(id_str) {
        id_str
            .parse::<i32>()
            .ok()
            .and_then(|id| world.data.npc_data.get(id))
    } else {
        world.data.npc_data.get_by_name(&id_str.replace('_', " "))
    }
    .map(|t| (t.id, t.name.clone()));
    let Some((npc_id, name)) = template else {
        send_message(world, client_id, "NPC not found.");
        return true;
    };
    let Some(center) = maybe_position(world, object_id) else {
        return true;
    };
    let instance = instance_of(world, object_id);
    for i in 0..count {
        let angle = (2.0 * std::f64::consts::PI * f64::from(i)) / f64::from(count);
        let x = center.x + (f64::from(radius) * angle.cos()) as i32;
        let y = center.y + (f64::from(radius) * angle.sin()) as i32;
        let mut spawn = RuntimeSpawn::new(npc_id, (x, y, center.z), center.heading, 1, respawn);
        if instance != 0 {
            spawn.instance_id = instance;
            permanent = false;
        }
        let sid = if permanent {
            spawn_table::add_new_spawn(world, spawn)
        } else {
            spawn_table::add_spawn(world, spawn)
        };
        spawn_table::init(world, sid);
        if !permanent || respawn <= 0 {
            spawn_table::stop_respawn(world, sid);
        }
    }
    send_message(
        world,
        client_id,
        &format!("Spawn circle created: {count}{name}"),
    );
    true
}

/// `admin_list_spawns` / `admin_list_positions <id|name> [index]`.
///
/// The words between the command and a trailing number (only a number when
/// a search word precedes it) are the search: a number is the id, anything
/// else a template name. A failed lookup is npc 0 (the swallowed NPE).
fn list_spawns(world: &mut World, client_id: u32, object_id: i32, full: &str) {
    let show_position = full.starts_with("admin_list_positions");
    let params = java_split(full);
    let has_index = params.len() > 2 && is_numeric(params[params.len() - 1]);
    let search_end = if has_index {
        params.len() - 1
    } else {
        params.len()
    };
    let search = params
        .get(1..search_end)
        .unwrap_or_default()
        .join(" ")
        .trim()
        .to_string();
    let npc_id = if is_numeric(&search) {
        search.parse::<i32>().unwrap_or(0)
    } else {
        world.data.npc_data.get_by_name(&search).map_or(0, |t| t.id)
    };
    // The index is read after the lookup, so a name nothing matches (the NPE)
    // leaves it at -1.
    let looked_up = is_numeric(&search) || npc_id != 0;
    let tele_index = if has_index && looked_up {
        params[params.len() - 1].parse::<i32>().unwrap_or(-1)
    } else {
        -1
    };
    find_npcs(
        world,
        client_id,
        object_id,
        npc_id,
        tele_index,
        show_position,
    );
}

/// One `SpawnTable.getSpawns(npcId)` entry: the spawn's point, its
/// `toString()` heading and the NPC standing for it, if any.
struct SpawnEntry {
    loc: (i32, i32, i32),
    heading: i32,
    npc: Option<i32>,
}

fn spawns_of(world: &World, npc_id: i32) -> Vec<SpawnEntry> {
    let mut out = Vec::new();
    for &oid in world.npcs_by_id.get(&npc_id).into_iter().flatten() {
        if spawn_table::spawn_of(world, oid).is_some() {
            continue;
        }
        if let Some((_, loc, heading)) = spawn_point(world, oid) {
            out.push(SpawnEntry {
                loc,
                heading,
                npc: Some(oid),
            });
        }
    }
    let mut runtime: Vec<(&u32, &RuntimeSpawn)> = world
        .spawn_table
        .spawns
        .iter()
        .filter(|(_, s)| s.npc_id == npc_id)
        .collect();
    runtime.sort_by_key(|(id, _)| **id);
    for (_, s) in runtime {
        out.push(SpawnEntry {
            loc: s.loc,
            heading: s.heading,
            npc: s.spawned.last().copied(),
        });
    }
    out
}

/// `findNpcs`.
fn find_npcs(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    npc_id: i32,
    tele_index: i32,
    show_position: bool,
) {
    let name = npc::npc_template_name(world, npc_id);
    let entries = spawns_of(world, npc_id);
    for (i, entry) in entries.iter().enumerate() {
        let index = i as i32 + 1;
        let npc_pos = entry.npc.and_then(|o| position::pos_of(world, o));
        let point = match npc_pos {
            Some(p) if show_position => p,
            _ => entry.loc,
        };
        if tele_index > -1 {
            if tele_index == index {
                crate::game_loop::combat::death::teleport_player_scattered(
                    world, object_id, point.0, point.1, point.2,
                );
                send_sys_message(world, client_id, "You have been teleported.");
            }
            continue;
        }
        let (x, y, z) = entry.loc;
        let shown = point;
        send_message(
            world,
            client_id,
            &format!(
                "{index} - {name} (Spawn ID: {npc_id} X: {x} Y: {y} Z: {z} Heading: {}): {} {} {}",
                entry.heading, shown.0, shown.1, shown.2
            ),
        );
    }
    if entries.is_empty() {
        let any = world
            .npcs_by_id
            .get(&npc_id)
            .and_then(|ids| ids.first().copied());
        match any.and_then(|o| position::pos_of(world, o).map(|p| (o, p))) {
            Some((npc_oid, (x, y, z))) => {
                let instance = instance_of(world, npc_oid);
                if instance_of(world, object_id) != instance {
                    crate::game_loop::space::instances::leave(world, object_id);
                    if instance != 0 {
                        crate::game_loop::space::instances::enter_at(
                            world, object_id, instance, None,
                        );
                    }
                }
                crate::game_loop::combat::death::teleport_player_scattered(
                    world, object_id, x, y, z,
                );
                send_message(world, client_id, "The current spawn is not stored.");
            }
            None => send_message(
                world,
                client_id,
                "The specified teleport target does not exist.",
            ),
        }
    }
}

/// `admin_topspawncount` / `admin_top_spawn_count [n]`: the `n` (5) most
/// common NPC ids in the world. A numeric `n` of 0 or less ends the command
/// silently. Ties are ordered by id (Java's map order is unspecified).
fn top_spawn_count(world: &mut World, client_id: u32, full: &str) {
    let mut count = 5;
    if let Some(token) = full.split_whitespace().nth(1) {
        if is_numeric(token) {
            count = token.parse::<i32>().unwrap_or(i32::MAX);
        }
        if count <= 0 {
            return;
        }
    }
    let mut found: std::collections::HashMap<i32, i32> = std::collections::HashMap::new();
    world
        .objects
        .for_each_mut::<&Npc>(|n| *found.entry(n.npc_id).or_default() += 1);
    let mut sorted: Vec<(i32, i32)> = found.into_iter().collect();
    sorted.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    send_sys_message(world, client_id, &format!("Top {count} spawn count."));
    for (npc_id, n) in sorted {
        count -= 1;
        if count < 0 {
            break;
        }
        let name = npc::npc_template_name(world, npc_id);
        send_sys_message(world, client_id, &format!("{name} ({npc_id}): {n}"));
    }
}

/// `AdminScan.DEFAULT_RADIUS` — `//scan` only lists NPCs this close (3D).
const SCAN_DEFAULT_RADIUS: i32 = 1000;
/// `PageBuilder.newBuilder(…, 15, …)` — scan rows per page.
const SCAN_PAGE_SIZE: usize = 15;

/// `DefaultPageHandler` (offset 2) + `ButtonsStyle` — `PageBuilder`'s *default*
/// pager, the numbered strip `1 | 2 3 4 | 9 10`: the two pages either side of
/// the current one, plus the first two and last two when they fall outside that
/// window, and the current page as plain text rather than a button.
///
/// Java's `IBypassFormatter` here is `DefaultFormatter`, which appends
/// `" " + page` to the bypass.
///
/// `pages` is what `PageBuilder` hands the handler: the page count **minus
/// one**. So the window and the trailing run stop one page short, and with two
/// pages only the first is offered (Java's quirk, kept).
pub(super) fn default_pager(bypass: &str, current: i32, pages: i32) -> String {
    const SEP: &str = "<td align=center> | </td>";
    const OFFSET: i32 = 2;
    let entry = |i: i32| -> String {
        if i == current {
            format!("<td>{}</td>", i + 1)
        } else {
            format!(
                "<td><button action=\"{bypass} {i}\" value=\"{}\" width=\"40\" height=\"15\" \
                 back=\"L2UI_CT1.Button_DF_Down\" fore=\"L2UI_CT1.Button_DF\"></td>",
                i + 1
            )
        }
    };
    let pager_start = (current - OFFSET).max(0);
    let pager_finish = (current + OFFSET + 1).min(pages);
    let mut s = String::new();
    // The leading pages, once the window has moved past them.
    if pager_start > OFFSET {
        for i in 0..OFFSET {
            s.push_str(&entry(i));
        }
        s.push_str(SEP);
    }
    for i in pager_start..pager_finish {
        s.push_str(&entry(i));
    }
    // ...and the trailing ones, while the window has not reached them.
    if pages > pager_finish {
        s.push_str(SEP);
        for i in (pages - OFFSET).max(0)..pages {
            s.push_str(&entry(i));
        }
    }
    s
}

/// `NextPrevPageHandler` + `ButtonsStyle` — the
/// `First | Prev | Page: x/y | Next | Last` strip.
///
/// `page_prefix` is Java's `IBypassFormatter`: `DefaultFormatter` appends
/// `" " + page`, while the scan list reads a `page=<n>` bypass param.
///
/// **Two deliberate deviations from Java, because its pager renders broken on
/// this client:**
///   * Java labels the arrows `<<`/`<`/`>`/`>>`, and a *disabled* arrow is
///     emitted as bare text (`<td><<</td>`). The client parses that `<` as the
///     start of a tag and the strip falls apart, which is exactly how the
///     first page renders (both left arrows disabled). Word labels avoid the
///     escaping question entirely — no dist html has an angle bracket in a
///     button label, so there is no known-good escaping to copy.
///   * Java prints `pages + 1` as the total and points `>>` at index `pages`,
///     one past the last real page — so a 3-page list reads "Page: 1/4" and
///     the last click lands on an empty page. The count and the target are
///     the real ones here.
pub(crate) fn next_prev_pager(bypass: &str, current: i32, pages: i32, page_prefix: &str) -> String {
    let last = (pages - 1).max(0);
    let button = |target: i32, label: &str, disabled: bool| -> String {
        if disabled {
            format!("<td align=center>{label}</td>")
        } else {
            format!(
                "<td><button action=\"{bypass}{page_prefix}{target}\" value=\"{label}\" \
                 width=\"40\" height=\"15\" back=\"L2UI_CT1.Button_DF\" fore=\"L2UI_CT1.Button_DF\"></td>"
            )
        }
    };
    const SEP: &str = "<td align=center> | </td>";
    let mut s = String::new();
    s.push_str(&button(0, "First", current <= 0));
    s.push_str(SEP);
    s.push_str(&button(current - 1, "Prev", current <= 0));
    s.push_str(SEP);
    s.push_str(&format!(
        "<td align=\"center\">Page: {}/{}</td>",
        current + 1,
        pages.max(1)
    ));
    s.push_str(SEP);
    s.push_str(&button(current + 1, "Next", current >= last));
    s.push_str(SEP);
    s.push_str(&button(last, "Last", current >= last));
    s
}

/// Java `AdminScan.parseInt`/`parseString`: the first `name=` followed by at
/// least one non-space character, **anywhere** in the raw command (so a
/// `page=` inside any other token still counts).
fn scan_param<'a>(full: &'a str, name: &str) -> Option<&'a str> {
    let key = format!("{name}=");
    let mut from = 0;
    while let Some(i) = full[from..].find(&key) {
        let start = from + i + key.len();
        let value = full[start..]
            .split(char::is_whitespace)
            .next()
            .unwrap_or("");
        if !value.is_empty() {
            return Some(value);
        }
        from = start;
    }
    None
}

/// `parseInt(command, name, default)`: an unparsable value is the default.
fn scan_int(full: &str, name: &str, default: i32) -> i32 {
    scan_param(full, name)
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

/// `AdminScan`: `//scan` and `//deleteNpcByObjectId`.
pub(super) fn admin_scan(world: &mut World, client_id: u32, object_id: i32, full: &str) {
    let mut st = full.split_whitespace();
    let actual = st.next().unwrap_or("").to_ascii_lowercase();
    match actual.as_str() {
        "admin_scan" => scan_list(world, client_id, object_id, full),
        "admin_deletenpcbyobjectid" => {
            if st.next().is_none() {
                send_sys_message(
                    world,
                    client_id,
                    "Usage: //deletenpcbyobjectid objectId=<object_id>",
                );
                return;
            }
            let target = scan_int(full, "objectId", 0);
            if target == 0 {
                send_sys_message(world, client_id, "objectId is not set or invalid!");
                return;
            }
            let Some(spawn) = spawn_table::npc_spawn(world, target) else {
                send_sys_message(
                    world,
                    client_id,
                    "NPC does not exist or object_id does not belong to an NPC",
                );
                return;
            };
            let name = npc::npc_template_name(world, npc_name_id(world, target));
            delete_npc_spawn(world, target, &spawn);
            send_message(world, client_id, &format!("{name} has been deleted."));
        }
        _ => {}
    }
}

/// The template id `Npc.getName()` reads.
fn npc_name_id(world: &World, npc_oid: i32) -> i32 {
    world
        .objects
        .get_component::<Npc>(&npc_oid)
        .map_or(0, |n| n.npc_id)
}

/// `World.getVisibleObjectsInRange(gm, Npc.class, range)`: the NPCs of the
/// GM's 3×3 region block, in the GM's instance, within `range` in 3D.
fn npcs_in_range(world: &World, object_id: i32, range: i32) -> Vec<i32> {
    let (Some(region), Some(gm_pos)) = (
        position::region_cell_of(world, object_id),
        maybe_position(world, object_id),
    ) else {
        return Vec::new();
    };
    let gm_instance = helpers::instance_of(world, object_id);
    world
        .npcs_visible_from(region)
        .into_iter()
        .filter(|&oid| {
            world.objects.has_component::<Npc>(&oid)
                && helpers::instance_of(world, oid) == gm_instance
                && maybe_position(world, oid).is_some_and(|p| {
                    crate::geo::distance::dist3d_xyz(p.x, p.y, p.z, gm_pos.x, gm_pos.y, gm_pos.z)
                        <= range as f64
                })
        })
        .collect()
}

/// `AdminScan.processBypass` + `sendNpcList`: the NPCs within `radius` of the
/// GM (3D, `World.getVisibleObjectsInRange`), 15 to a page.
///
/// The params are `id=`, else `name=` (a case-blind name prefix), `radius=`
/// (falling back to `range=`, then 1000) and `page=`. Java's pager bypass is
/// the bare `bypass -h admin_scan` plus ` page=N`, so paging drops the filter
/// and radius, and the **Delete** links carry only the object id.
fn scan_list(world: &mut World, client_id: u32, object_id: i32, full: &str) {
    let id = scan_int(full, "id", 0);
    let name = scan_param(full, "name").map(str::to_lowercase);
    let radius = scan_int(full, "radius", scan_int(full, "range", SCAN_DEFAULT_RADIUS));
    // `PageBuilder.currentPage` clamps negatives to 0.
    let page = scan_int(full, "page", 0).max(0);

    let Some(gm_pos) = maybe_position(world, object_id) else {
        return;
    };
    let mut rows_data = Vec::new();
    for oid in npcs_in_range(world, object_id, radius) {
        let npc_id = npc_name_id(world, oid);
        let tname = npc::npc_template_name(world, npc_id);
        let keep = if id > 0 {
            npc_id == id
        } else if let Some(n) = &name {
            tname.to_lowercase().starts_with(n.as_str())
        } else {
            true
        };
        if !keep {
            continue;
        }
        let Some(pos) = maybe_position(world, oid) else {
            continue;
        };
        rows_data.push((oid, npc_id, tname, pos));
    }

    // `PageBuilder.build()`: the pager only past one page; a `page` beyond
    // the end is clamped to the last page (`page == pages` stays, and lists
    // nothing).
    let count = rows_data.len();
    let pages =
        (count / SCAN_PAGE_SIZE + usize::from(!count.is_multiple_of(SCAN_PAGE_SIZE))) as i32;
    let pager = if pages > 1 {
        next_prev_pager("bypass -h admin_scan", page, pages, " page=")
    } else {
        String::new()
    };
    let current = if page > pages { pages - 1 } else { page };
    let start = (SCAN_PAGE_SIZE as i32 * current).max(0) as usize;

    let mut rows = String::new();
    for (oid, npc_id, tname, pos) in rows_data.iter().skip(start).take(SCAN_PAGE_SIZE) {
        let label = if tname.is_empty() {
            "No name NPC"
        } else {
            tname.as_str()
        };
        let dist = crate::geo::distance::distance_2d_xy(pos.x, pos.y, gm_pos.x, gm_pos.y);
        rows.push_str(&format!(
            "<tr><td width=\"45\">{npc_id}</td>\
             <td><a action=\"bypass -h admin_move_to {} {} {}\">{label}</a></td>\
             <td width=\"60\">{}</td>\
             <td width=\"54\"><a action=\"bypass -h admin_deleteNpcByObjectId objectId={oid}\"><font color=\"LEVEL\">Delete</font></a></td></tr>",
            pos.x,
            pos.y,
            pos.z,
            helpers::format_amount(dist.round() as i64),
        ));
    }
    let pages_html = if pages > 1 {
        format!("<center><table width=\"100%\" cellspacing=0><tr>{pager}</tr></table></center>")
    } else {
        String::new()
    };
    super::menu::show_admin_html_replace(
        world,
        client_id,
        "scan.htm",
        &[("pages", pages_html), ("data", rows)],
    );
}

/// The delete every `AdminDelete`/`AdminScan` path runs on an NPC and its
/// spawn: `deleteMe`, `stopRespawn`, then `DatabaseSpawnManager.deleteSpawn`
/// when the npc id is a database spawn, else `SpawnData.deleteSpawn`.
///
/// A static spawn line's `stopRespawn` has nothing to stop here: removing
/// the NPC schedules no respawn, only a decay does.
fn delete_npc_spawn(world: &mut World, npc_oid: i32, spawn: &spawn_table::NpcSpawn) {
    npc::despawn_npc_by_oid(world, npc_oid);
    if let Some(id) = spawn.runtime {
        spawn_table::stop_respawn(world, id);
    }
    if let Some(spawn_ref) = world.boss_spawn_refs.remove(&spawn.npc_id) {
        // `DatabaseSpawnManager.deleteSpawn(spawn, true)`: forget the boss,
        // cancel its respawn, drop its row, `SpawnTable.removeSpawn`.
        world
            .scheduler
            .cancel(&crate::scheduler::ScheduledTask::BossRespawn { spawn_ref });
        let _ = world.db.send(crate::db::DbCommand::DeleteNpcRespawn {
            npc_id: spawn.npc_id,
        });
        if let Some(id) = spawn.runtime {
            spawn_table::remove_spawn(world, id);
        }
    } else {
        spawn_table::delete_spawn(world, spawn);
    }
}

/// `AdminDelete`: `//delete [range]` and `//delete_group`. Any command holding
/// `group` is the group delete; `//delete <n>` with an all-digit `n` deletes
/// every NPC within `n` (3D), otherwise the target.
///
/// A target spawned in a territory is not deleted by `//delete`: Java
/// re-dispatches `admin_delete_group` (through its confirm dialog), which
/// reads the GM's **target** again, also from the range form.
pub(super) fn admin_delete(world: &mut World, client_id: u32, object_id: i32, full: &str) {
    if full.contains("group") {
        match target::current(world, object_id).filter(|t| world.objects.has_component::<Npc>(t)) {
            Some(target) => delete_group(world, client_id, target),
            None => send_sys_message(world, client_id, "Incorrect target."),
        }
        return;
    }
    let split = java_split(full);
    let range = match split.get(1) {
        Some(token) if is_numeric(token) => match token.parse::<i32>() {
            Ok(range) => range,
            // `Integer.parseInt` throws past `i32`.
            Err(_) => return,
        },
        _ => 0,
    };
    if range > 0 {
        for oid in npcs_in_range(world, object_id, range) {
            if world.objects.has_component::<Npc>(&oid) {
                delete_npc(world, client_id, oid);
            }
        }
        return;
    }
    match target::current(world, object_id).filter(|t| world.objects.has_component::<Npc>(t)) {
        Some(target) => delete_npc(world, client_id, target),
        None => send_sys_message(world, client_id, "Incorrect target."),
    }
}

/// `AdminDelete.deleteNpc`.
fn delete_npc(world: &mut World, client_id: u32, target: i32) {
    let Some(spawn) = spawn_table::npc_spawn(world, target) else {
        return;
    };
    if spawn_table::spawn_territories(world, &spawn).0.is_empty() {
        let name = npc::npc_template_name(world, npc_name_id(world, target));
        delete_npc_spawn(world, target, &spawn);
        send_sys_message(world, client_id, &format!("Deleted {name} from {target}."));
    } else {
        super::use_admin_command(world, client_id, "admin_delete_group", true);
    }
}

/// `AdminDelete.deleteGroup`: a territory spawn's NPC, its spawn, and every
/// NPC of its group. Java's group is never null for a spawn line (bare
/// `<npc>` children get a default group), so the template-only branch never
/// runs and the group's NPCs go in both territory cases.
fn delete_group(world: &mut World, client_id: u32, target: i32) {
    let Some(spawn) = spawn_table::npc_spawn(world, target) else {
        return;
    };
    if spawn_table::spawn_territories(world, &spawn).0.is_empty() {
        send_sys_message(world, client_id, "Incorrect target.");
        return;
    }
    let name = npc::npc_template_name(world, npc_name_id(world, target));
    delete_npc_spawn(world, target, &spawn);
    // `NpcSpawnTemplate.despawn` for every line of the group.
    if let Some((s, g, _)) = spawn.line {
        let mut group = Vec::new();
        world
            .objects
            .for_each_mut::<(&Npc, &crate::model::spawn_table::SpawnLineNpc)>(|(n, _)| {
                if (n.spawn_ref.0, n.spawn_ref.1) == (s, g) {
                    group.push(n.object_id);
                }
            });
        for oid in group {
            npc::despawn_npc_by_oid(world, oid);
        }
    }
    send_sys_message(
        world,
        client_id,
        &format!("Deleted {name} group from {target}."),
    );
}

/// `AdminSummon`: `//summon <id> [count]` and `//summon2 [count] <id>`. An id
/// under 1 000 000 is `//create_item id count`; above, a temporary spawn of
/// `id - 1000000` (`//spawn_once`), announced before the id and count are
/// checked.
pub(super) fn admin_summon(world: &mut World, client_id: u32, full: &str) {
    let data = java_split(full);
    let summon2 = data.first() == Some(&"admin_summon2");
    if data.len() < 2 {
        let usage = if summon2 {
            "Usage: //summon2 [count] <id>"
        } else {
            "Usage: //summon <id> [count]"
        };
        send_sys_message(world, client_id, usage);
        return;
    }
    let (id_token, count_token) = if summon2 {
        (data.get(2), Some(&data[1]))
    } else {
        (Some(&data[1]), data.get(2))
    };
    let mut id = 0;
    let mut count = 1;
    let parsed = (|| -> Option<()> {
        if summon2 {
            count = count_token?.parse::<i64>().ok()?;
            if let Some(t) = id_token {
                id = t.parse::<i32>().ok()?;
            }
        } else {
            id = id_token?.parse::<i32>().ok()?;
            if let Some(t) = count_token {
                count = t.parse::<i64>().ok()?;
            }
        }
        Some(())
    })();
    if parsed.is_none() {
        send_sys_message(world, client_id, "Incorrect format for command 'summon'");
        return;
    }
    let sub = if id < 1_000_000 {
        "admin_create_item"
    } else {
        send_sys_message(
            world,
            client_id,
            "This is only a temporary spawn.  The mob(s) will NOT respawn.",
        );
        id -= 1_000_000;
        "admin_spawn_once"
    };
    if id > 0 && count > 0 {
        super::use_admin_command(world, client_id, &format!("{sub} {id} {count}"), true);
    }
}

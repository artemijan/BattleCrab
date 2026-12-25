//! NPC spawn commands — `AdminSpawn` (`//spawn`, `//spawn_monster`,
//! `//spawn_once`, `//spawnat`, the spawn/npc HTML menus, `//list_spawns`,
//! `//top_spawn_count`, `//spawn_debug_print`), `AdminScan`'s `//scan`,
//! `AdminSummon`'s `//summon`, and `AdminDelete`'s `//delete`.
//!
//! `AdminSpawn`'s `//spawn_misc` fills the GM misc room.
//!
//! Runtime admin spawns carry their `Spawn` as a [`RuntimeSpawn`]: a
//! permanent one (`//spawn`, `//spawnat`, `//circlespawn`, `//recall_npc`
//! outside an instance) is written to the `Others` spawn file
//! (`SpawnData.addNewSpawn`, [`super::spawn_file`]) and, with a positive delay,
//! comes back that long after its corpse decays; `//spawn_once` and instanced
//! spawns do not (`stopRespawn`). `//delete` takes the spawn's line out of its
//! file (`SpawnData.deleteSpawn`).

use crate::game_loop::combat::target;
use crate::game_loop::helpers::{send_message, send_sm_bare_to_client};
use crate::game_loop::space::position;
use crate::game_loop::space::position::maybe_position;
use crate::game_loop::world::World;
use crate::game_loop::{helpers, npc};
use data::model::components::space::Position;
use data::model::npc::{Npc, RuntimeSpawn};
use data::npc_data::NpcTemplate;

/// `Spawn.setInstanceId(activeChar.getInstanceId())` + `Spawn.init()`: one NPC
/// at the point, inside the GM's instance when they stand in one, introduced
/// to the players around it and with its escort (`initializeNpc` spawns the
/// minions).
pub(super) fn place_npc(
    world: &mut World,
    gm: i32,
    npc_id: i32,
    (x, y, z): (i32, i32, i32),
    heading: i32,
) -> Option<i32> {
    let instance = helpers::instance_of(world, gm);
    if instance != 0 {
        return crate::game_loop::space::instances::spawn_npc(
            world, instance, npc_id, x, y, z, heading,
        );
    }
    let oid = npc::spawn::spawn_npc_at(world, npc_id, x, y, z, heading)?;
    npc::introduce_npc(world, oid);
    npc::minions::spawn_minions(world, oid);
    Some(oid)
}

/// `new Spawn(template)` … `addNewSpawn` / `addSpawn` … `stopRespawn` for a
/// GM spawn of `count` NPCs at one point: Java's `permanent` is cleared inside
/// an instance, a permanent spawn is written to the `Others` file, and the
/// respawn is kept only for a permanent spawn with a positive delay. J,
/// fixed: `//spawnat` and `//recall_npc` write an instanced spawn to the
/// overworld file too (their `addNewSpawn` skips the instance test); here no
/// spawn made inside an instance is written or respawns.
fn runtime_spawn(
    world: &World,
    gm: i32,
    npc_id: i32,
    count: i32,
    (x, y, z): (i32, i32, i32),
    heading: i32,
    respawn_secs: i32,
    permanent: bool,
) -> RuntimeSpawn {
    let permanent = permanent && helpers::instance_of(world, gm) == 0;
    if permanent {
        super::spawn_file::add_new_spawn(
            world,
            &super::spawn_file::NewSpawn {
                npc_id,
                count,
                x,
                y,
                z,
                heading,
                respawn_secs,
            },
        );
    }
    RuntimeSpawn {
        npc_id,
        x,
        y,
        z,
        heading,
        respawn_secs: if permanent { respawn_secs.max(0) } else { 0 },
        permanent,
    }
}

/// [`place_npc`] for a GM runtime spawn: the NPC carries its `Spawn`.
fn place_runtime_npc(world: &mut World, gm: i32, spawn: RuntimeSpawn) -> Option<i32> {
    let oid = place_npc(
        world,
        gm,
        spawn.npc_id,
        (spawn.x, spawn.y, spawn.z),
        spawn.heading,
    )?;
    world.objects.add_components(&oid, spawn);
    Some(oid)
}

/// `//recall_npc`'s new `Spawn`: permanent, at the GM, with the old spawn's
/// delay.
pub(super) fn recall_runtime_npc(
    world: &mut World,
    gm: i32,
    npc_id: i32,
    loc: (i32, i32, i32),
    heading: i32,
    respawn_secs: i32,
) {
    let spawn = runtime_spawn(world, gm, npc_id, 1, loc, heading, respawn_secs, true);
    place_runtime_npc(world, gm, spawn);
}

/// `RespawnTaskManager` → `Spawn.respawnNpc` for a GM runtime spawn: the NPC
/// again at the spawn's point and heading, with its escort.
pub(crate) fn respawn_runtime_spawn(world: &mut World, spawn: RuntimeSpawn, object_id: i32) {
    let Some(oid) = npc::spawn::place_npc_at(
        world,
        spawn.npc_id,
        (spawn.x, spawn.y, spawn.z),
        spawn.heading,
        None,
        Some(object_id),
    ) else {
        return;
    };
    world.objects.add_components(&oid, spawn);
    npc::introduce_npc(world, oid);
    npc::minions::spawn_minions(world, oid);
}

/// `SpawnData.deleteSpawn` for an NPC going by a GM's hand: the line of its
/// spawn out of the file it came from. A territory spawn's group goes
/// through [`delete_territory_spawn`] instead, and a `DatabaseSpawnManager`
/// boss's record through `boss_respawn::delete_db_spawn` (Java deletes its
/// database row and leaves the file).
pub(super) fn delete_spawn_line(world: &World, oid: i32) {
    if let Some(spawn) = world.objects.get_component::<RuntimeSpawn>(&oid) {
        if spawn.permanent {
            super::spawn_file::delete_spawn(
                world,
                super::spawn_file::SpawnFile::Other,
                spawn.npc_id,
                (spawn.x, spawn.y, spawn.z),
            );
        }
        return;
    }
    let Some(npc) = world.objects.get_component::<Npc>(&oid) else {
        return;
    };
    let (t, g, l) = npc.spawn_ref;
    let Some(template) = world.data.spawn_data.spawns.get(t) else {
        return;
    };
    let Some(group) = template.groups.get(g) else {
        return;
    };
    let Some(line) = group.npcs.get(l).filter(|d| d.npc_id == npc.npc_id) else {
        return;
    };
    if !group.territories.is_empty() || !template.territories.is_empty() || line.db_save {
        return;
    }
    let Some(loc) = line.loc else {
        return;
    };
    super::spawn_file::delete_spawn(
        world,
        super::spawn_file::SpawnFile::Datapack(&template.file),
        npc.npc_id,
        (loc.x, loc.y, loc.z),
    );
}

/// The object a GM spawn is anchored on and reported against: the current
/// target of any kind, else the GM (Java `target == null ? activeChar : target`).
fn spawn_anchor(world: &World, gm: i32) -> i32 {
    target::current(world, gm).unwrap_or(gm)
}

/// `AdminSpawn`'s `//spawn` / `//spawn_monster` / `//spawn_once
/// <npcId|name> [count] [respawn]` (the main-menu "Spawn" button is
/// `admin_spawn_monster $qbox`) — port of the command's token walk and
/// `AdminSpawn.spawnMonster`.
///
/// A name may run over several words: Java appends the words one by one and
/// keeps the longest prefix `getTemplateByName` knows, then reads `count` and
/// `respawn` from what follows. A single token may also join the words with
/// `_`. Any parse failure or an unknown npc opens `spawns.htm` (Java's
/// `catch`); otherwise `count` NPCs spawn on the current target (or the GM),
/// facing the GM's heading, and the GM gets "Created NAME on OBJECTID".
///
/// The empty quick box (no argument at all) reads the targeted NPC, the
/// round-12 convention [`super::quick_box_npc_id`] documents. Respawn is not
/// persisted for runtime spawns (module note).
pub(super) fn admin_spawn(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    args: &[&str],
    permanent: bool,
) {
    let resolved = if args.is_empty() {
        super::lookup::quick_box_npc_id(world, object_id, &[]).map(|id| (id, &args[..0]))
    } else {
        resolve_spawn_tokens(world, args)
    };
    let Some((npc_id, rest)) = resolved else {
        super::menu::show_admin_html(world, client_id, "spawns.htm");
        return;
    };
    // `mobCount` and `respawnTime`: present tokens must parse.
    let parse = |i: usize, default: i32| match rest.get(i) {
        None => Some(default),
        Some(t) => t.parse::<i32>().ok(),
    };
    let (Some(count), Some(respawn)) = (parse(0, 1), parse(1, 60)) else {
        super::menu::show_admin_html(world, client_id, "spawns.htm");
        return;
    };
    spawn_at_anchor(
        world, client_id, object_id, npc_id, count, respawn, permanent,
    );
}

/// The command's npc tokens (Java's walk), resolved to a template id, and the
/// tokens left after the name. `None` is Java's null template.
fn resolve_spawn_tokens<'a>(world: &World, args: &'a [&'a str]) -> Option<(i32, &'a [&'a str])> {
    let first = *args.first()?;
    let mut token = first.to_string();
    let mut rest = &args[1..];
    if !super::world_cmds::is_numeric(first) {
        let mut search = String::new();
        let mut found = None;
        for (i, word) in args.iter().enumerate() {
            search.push_str(word);
            search.push(' ');
            if let Some(t) = world.data.npc_data.get_by_name(search.trim()) {
                found = Some((t.id, i));
            }
        }
        if let Some((id, last)) = found {
            token = id.to_string();
            rest = &args[last + 1..];
        }
    }
    // `spawnMonster`: `matches("[0-9]*")` is an id, anything else a name with
    // `_` for spaces.
    let id = if token.bytes().all(|b| b.is_ascii_digit()) {
        let id = token.parse::<i32>().ok()?;
        world.data.npc_data.get(id).map(|_| id)
    } else {
        world
            .data
            .npc_data
            .get_by_name(&token.replace('_', " "))
            .map(|t| t.id)
    }?;
    Some((id, rest))
}

/// `spawnMonster`'s body: `count` NPCs on the anchor's spot, the GM's heading.
fn spawn_at_anchor(
    world: &mut World,
    client_id: u32,
    gm: i32,
    npc_id: i32,
    count: i32,
    respawn_secs: i32,
    permanent: bool,
) {
    let anchor = spawn_anchor(world, gm);
    let Some(pos) = world
        .objects
        .get_component::<Position>(&anchor)
        .or_else(|| world.objects.get_component::<Position>(&gm))
        .copied()
    else {
        return;
    };
    let heading = world
        .objects
        .get_component::<Position>(&gm)
        .map_or(0, |p| p.heading);
    // `setAmount(0)` spawns nothing, and `getLastSpawn().broadcastInfo()`
    // then throws into the catch.
    if count <= 0 {
        send_sm_bare_to_client(
            world,
            client_id,
            network::server_packets::sm_ids::YOUR_TARGET_CANNOT_BE_FOUND,
        );
        return;
    }
    let spawn = runtime_spawn(
        world,
        gm,
        npc_id,
        count,
        (pos.x, pos.y, pos.z),
        heading,
        respawn_secs,
        permanent,
    );
    for _ in 0..count {
        place_runtime_npc(world, gm, spawn);
    }
    let name = npc::npc_template_name(world, npc_id);
    send_message(world, client_id, &format!("Created {name} on {anchor}"));
}

/// `AdminSpawn`'s `//spawnat <npcId> <x> <y> <z> [heading]` — one NPC at
/// explicit coordinates (Java's second `spawnMonster`). Any bad or missing
/// number, or an unknown id, opens `spawns.htm`; the GM gets "Created NAME on
/// OBJECTID", the id being the GM's target's (or the GM's own).
pub(super) fn admin_spawnat(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    let num = |i: usize| args.get(i).and_then(|t| t.parse::<i32>().ok());
    let heading = match args.get(4) {
        None => Some(
            world
                .objects
                .get_component::<Position>(&object_id)
                .map_or(0, |p| p.heading),
        ),
        Some(t) => t.parse::<i32>().ok(),
    };
    let (Some(npc_id), Some(x), Some(y), Some(z), Some(heading)) =
        (num(0), num(1), num(2), num(3), heading)
    else {
        super::menu::show_admin_html(world, client_id, "spawns.htm");
        return;
    };
    if world.data.npc_data.get(npc_id).is_none() {
        super::menu::show_admin_html(world, client_id, "spawns.htm");
        return;
    }
    let anchor = spawn_anchor(world, object_id);
    // Always `addNewSpawn` with a 60 s respawn.
    let spawn = runtime_spawn(world, object_id, npc_id, 1, (x, y, z), heading, 60, true);
    place_runtime_npc(world, object_id, spawn);
    let name = npc::npc_template_name(world, npc_id);
    send_message(world, client_id, &format!("Created {name} on {anchor}"));
}

/// `AdminSpawn`'s `//circlespawn <npcId|name> <count> <radius> [respawn]
/// [permanent]` — `count` NPCs evenly round a circle of `radius` about the GM,
/// facing the GM's heading. Answers "Spawn circle created: COUNTNAME" (Java
/// glues the two), "NPC not found." for an unknown npc, and its usage line on
/// any bad number.
pub(super) fn admin_circlespawn(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    let usage = "Us: //circlespawn <npcId|name> <quantity> <radio> [respawn] [permanent]";
    let num = |i: usize| args.get(i).and_then(|t| t.parse::<i32>().ok());
    let respawn = match args.get(3) {
        None => Some(60),
        Some(t) => t.parse::<i32>().ok(),
    };
    // `Boolean.parseBoolean`: "true" in any case, anything else false.
    let permanent = args.get(4).is_none_or(|t| t.eq_ignore_ascii_case("true"));
    let (Some(&token), Some(count), Some(radius), Some(respawn)) =
        (args.first(), num(1), num(2), respawn)
    else {
        send_message(world, client_id, usage);
        return;
    };
    let npc_id = if !token.is_empty() && token.bytes().all(|b| b.is_ascii_digit()) {
        // `Integer.parseInt` overflowing throws into the usage catch.
        let Ok(id) = token.parse::<i32>() else {
            send_message(world, client_id, usage);
            return;
        };
        world.data.npc_data.get(id).map(|_| id)
    } else {
        world
            .data
            .npc_data
            .get_by_name(&token.replace('_', " "))
            .map(|t| t.id)
    };
    let Some(npc_id) = npc_id else {
        send_message(world, client_id, "NPC not found.");
        return;
    };
    let Some(center) = maybe_position(world, object_id) else {
        return;
    };
    for i in 0..count.max(0) {
        let angle = (2.0 * std::f64::consts::PI * f64::from(i)) / f64::from(count);
        let x = center.x + (f64::from(radius) * angle.cos()) as i32;
        let y = center.y + (f64::from(radius) * angle.sin()) as i32;
        let spawn = runtime_spawn(
            world,
            object_id,
            npc_id,
            1,
            (x, y, center.z),
            center.heading,
            respawn,
            permanent,
        );
        place_runtime_npc(world, object_id, spawn);
    }
    let name = npc::npc_template_name(world, npc_id);
    send_message(
        world,
        client_id,
        &format!("Spawn circle created: {count}{name}"),
    );
}

/// `AdminSpawn`'s `//spawn_misc` / `//spawnmisc`: every NPC template id
/// 1..=100000 whose id is its display id, not a `GrandBoss` (fake players are
/// never registered on this dist), one per 200-unit cell of the GM misc room
/// rows from (-128670, -230115) east to -100432, at z -15536 and heading 0;
/// each immobilized with its core AI off and no escort (Java spawns the
/// minions and decays them at once), no respawn. The GM goes to the cell
/// after the last.
pub(super) fn admin_spawn_misc(world: &mut World, client_id: u32, object_id: i32) {
    const NPC_COUNT: i32 = 100_000;
    const START_X: i32 = -128_670;
    const START_Y: i32 = -230_115;
    const SPAWN_Z: i32 = -15_536;
    const END_X: i32 = -100_432;
    const DISTANCE: i32 = 200;
    const WARNING: &str = "WARNING: There are several known issues regarding this feature. \
         Spawning all NPCs during runtime is STRONGLY NOT RECOMMENDED for live servers, just for \
         developing environments.";
    let gm_name = helpers::object_name(world, object_id);
    tracing::info!("{gm_name} is spawning GM misc room...");
    send_message(world, client_id, WARNING);
    let (mut x, mut y) = (START_X, START_Y);
    for id in 1..=NPC_COUNT {
        let eligible = world
            .data
            .npc_data
            .get(id)
            .is_some_and(|t| t.id == t.display_id && t.type_name != "GrandBoss");
        if !eligible {
            continue;
        }
        if let Some(oid) = npc::spawn::spawn_npc_at(world, id, x, y, SPAWN_Z, 0) {
            world.objects.add_components(
                &oid,
                (
                    data::model::components::combat::Immobilized,
                    data::model::components::combat::CoreAiDisabled,
                ),
            );
            npc::introduce_npc(world, oid);
        }
        x += DISTANCE;
        if x > END_X {
            x = START_X;
            y -= DISTANCE;
        }
    }
    super::death::teleport_player(world, object_id, x, y, SPAWN_Z);
    tracing::info!("{gm_name} spawned all NPCs at GM misc room.\n{WARNING}");
}

/// `AdminSpawn`'s static HTML menu commands (`//show_spawns`, `//show_npcs`,
/// `//spawn_debug_menu`) — open the matching admin HTML page. The dynamic
/// listings (`//spawn_index`, `//npc_index`) have their own handlers below.
pub(super) fn admin_spawn_menu(world: &mut World, client_id: u32, command: &str) {
    let page = match command {
        "admin_show_npcs" => "npcs.htm",
        "admin_spawn_debug_menu" => "spawns_debug.htm",
        _ => "spawns.htm",
    };
    super::menu::show_admin_html(world, client_id, page);
}

/// Number of rows one listing page shows before the `Next` button (Java's
/// `j < 50` loop bound in `showMonsters`/`showNpcs`).
const LISTING_PAGE_SIZE: usize = 50;

/// Shared page body of the two NPC listings (Java `AdminSpawn.showMonsters` /
/// `showNpcs`): the `header` intro line, then one `admin_spawn_monster` link per
/// template starting at `from` and capped at [`LISTING_PAGE_SIZE`], closed by a
/// `Next` button carrying the running offset (`bypass -h <next_command> <i>`,
/// omitted on the last page) and a `Back` to `back_command`.
fn render_npc_listing(
    header: &str,
    mobs: &[&NpcTemplate],
    from: usize,
    next_command: &str,
    back_command: &str,
) -> String {
    let mut html = format!("<html><title>Spawn Monster:</title><body><p> {header}<br>");
    let mut i = from;
    for t in mobs.iter().skip(from).take(LISTING_PAGE_SIZE) {
        html.push_str(&format!(
            "<a action=\"bypass -h admin_spawn_monster {}\">{}</a><br1>",
            t.id, t.name
        ));
        i += 1;
    }
    html.push_str("<br><center>");
    if i < mobs.len() {
        html.push_str(&format!(
            "<button value=\"Next\" action=\"bypass -h {next_command} {i}\" width=40 height=15 back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\">"
        ));
    }
    html.push_str(&format!(
        "<button value=\"Back\" action=\"bypass -h {back_command}\" width=40 height=15 back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"></center></body></html>"
    ));
    html
}

/// `AdminSpawn.showMonsters` — the spawn menu's "Spawn by Level" **List** buttons
/// (`admin_spawn_index <level> [from]`). Lists every `Monster`-type NPC of that
/// exact level as `admin_spawn_monster <id>` links, 50 per page, with a `Next`
/// button carrying the running offset and a `Back` to the spawn menu. A missing
/// or non-numeric level falls back to `spawns.htm` (Java's `catch`).
pub(super) fn admin_spawn_index(world: &mut World, client_id: u32, args: &[&str]) {
    // Java's `catch`: a bad level, or a `from` that does not parse (or is
    // negative, which then indexes the list at -1), is the menu page.
    let (Some(level), Some(from)) = (helpers::nth_arg::<i32>(args, 0), listing_from(args)) else {
        super::menu::show_admin_html(world, client_id, "spawns.htm");
        return;
    };
    let mobs = world.data.npc_data.monsters_of_level(level);
    let html = render_npc_listing(
        &format!("Level : {level}<br>Total NPCs : {}", mobs.len()),
        &mobs,
        from,
        &format!("admin_spawn_index {level}"),
        "admin_show_spawns",
    );
    super::menu::send_admin_html_content(world, client_id, &html);
}

/// `AdminSpawn.showNpcs` — the NPC menu's A–Z **letter** buttons
/// (`admin_npc_index <letter> [from]`). Lists `Folk`-type NPCs whose name starts
/// with `letter` (case-sensitive prefix, as Java) as `admin_spawn_monster <id>`
/// links, paged like [`admin_spawn_index`]. A missing letter falls back to
/// `npcs.htm` (Java's `catch`).
pub(super) fn admin_npc_index(world: &mut World, client_id: u32, args: &[&str]) {
    let (Some(&starting), Some(from)) = (args.first(), listing_from(args)) else {
        super::menu::show_admin_html(world, client_id, "npcs.htm");
        return;
    };
    let mobs = world.data.npc_data.folk_starting_with(starting);
    let html = render_npc_listing(
        &format!(
            "There are {} Npcs whose name starts with {starting}:",
            mobs.len()
        ),
        &mobs,
        from,
        &format!("admin_npc_index {starting}"),
        "admin_show_npcs",
    );
    super::menu::send_admin_html_content(world, client_id, &html);
}

/// The listings' optional `from` token: absent is 0 (Java's
/// `NoSuchElementException` catch), present must be a whole non-negative
/// number.
fn listing_from(args: &[&str]) -> Option<usize> {
    match args.get(1) {
        None => Some(0),
        Some(t) => t.parse().ok(),
    }
}

/// All NPC object ids currently in the world (across every region index).
fn all_npc_ids(world: &World) -> Vec<i32> {
    world.npc_regions.values().flatten().copied().collect()
}

/// `AdminSpawn.findNpcs` — the `//list_spawns` / `//list_positions
/// <npcId> [tele_index]` commands. Lists every configured spawn line of `npcId`
/// 1-indexed; with a numeric `tele_index` it teleports the GM to that line
/// instead of listing. `show_position` (`//list_positions`) reports the current
/// location of the nearest live NPC of that id when one exists, else the
/// configured point; `//list_spawns` always reports the configured point.
///
/// Java keys this off `SpawnTable.getSpawns(npcId)` — the **live spawn
/// objects**, one per NPC actually placed, each knowing both where it was
/// configured (`spawn.getX/Y/Z()`) and what currently stands there
/// (`getLastSpawn()`). This port walks the live NPCs of that id (`npcs_by_id`)
/// and reads the same pair off them: `Npc::spawn_loc` is the point the spawn
/// picked, the `Position` component is where the NPC is now.
///
/// Java ends on "The specified teleport target does not exist." when nothing
/// matches (an unknown name is npc id 0), and a teleport says "You have been
/// teleported.". Java reads the name from the middle words only, so a bare
/// `//list_spawns 20001` (the menu box) finds npc 0 — J, fixed: a lone token
/// is the npc.
///
/// It used to enumerate the *loaded spawn definitions* instead, and only those
/// with a fixed `<npc>` location — which is why it answered "No current spawns
/// found" for most of the world: the bulk of this dist spawns inside
/// `<territory>` polygons, where the definition carries no single point and the
/// location is chosen per NPC at spawn time.
///
/// One narrowing remains: a spawn whose NPC is dead and already decayed has no
/// entity here, so it is not listed, where Java's `Spawn` object outlives the
/// NPC and appears with a null `getLastSpawn()`.
///
/// The npc itself comes from [`super::quick_box_npc_id`], so an empty quick box (or an
/// unknown id/name) falls back to the GM's target.
pub(super) fn admin_list_spawns(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    args: &[&str],
    show_position: bool,
) {
    // Java takes an id **or a name**: it concatenates the middle words of the
    // command and, if that isn't a number, resolves it through
    // `NpcData.getTemplateByName`. A GM typing "Goblin" into the menu's box got
    // the usage line here instead of a list (GitHub #4).
    //
    // The optional tele index is the *trailing* numeric token, and only when
    // words stand in front of it (`//list_spawns 20001 1`) — otherwise a bare
    // `//list_spawns 20001` would teleport instead of listing. The one
    // exception is `goSpawn`/`goPosition` fired on an empty quick box: the
    // client sends `$qbox 1` either way, so the index arrives alone and the npc
    // has to come from the target.
    let trailing = args.last().and_then(|t| t.parse::<i32>().ok());
    let (name_words, tele_index) = match trailing {
        Some(idx) if args.len() > 1 => (&args[..args.len() - 1], Some(idx)),
        Some(idx) if super::lookup::resolve_npc_id(world, args[0]).is_none() => {
            (&args[..0], Some(idx))
        }
        _ => (args, None),
    };
    let npc_id = super::lookup::quick_box_npc_id(world, object_id, name_words);

    // One entry per live spawn of this id, which is Java's `SpawnTable` row:
    // the point the spawn was placed at, and where its NPC is standing now.
    // An id or name that resolves to nothing is Java's npc id 0, which has no
    // spawns and no NPC.
    let entries: Vec<((i32, i32, i32), (i32, i32, i32), i32)> = npc_id
        .and_then(|id| world.npcs_by_id.get(&id).cloned())
        .unwrap_or_default()
        .into_iter()
        .filter_map(|oid| {
            let npc = world.objects.get_component::<Npc>(&oid)?;
            let spawn_loc = npc.spawn_loc;
            let heading = spawn_heading(world, oid, npc);
            // `showposition && (npc != null)` — the live position; otherwise the
            // spawn's own point.
            let shown = if show_position {
                position::pos_of(world, oid).unwrap_or(spawn_loc)
            } else {
                spawn_loc
            };
            Some((spawn_loc, shown, heading))
        })
        .collect();

    if entries.is_empty() {
        // `World.getNpc(npcId)`: every live NPC of the id is already an entry,
        // so there is none to fall back on.
        send_message(
            world,
            client_id,
            "The specified teleport target does not exist.",
        );
        return;
    }
    let npc_id = npc_id.unwrap_or(0);
    if let Some(idx) = tele_index {
        // `teleToLocation(loc, true)`: scattered, in the GM's own instance.
        // An index past the end teleports nobody and says nothing.
        if let Some(&(_, (x, y, z), _)) = usize::try_from(idx - 1).ok().and_then(|i| entries.get(i))
        {
            super::death::teleport_player_scattered(world, object_id, x, y, z);
            send_message(world, client_id, "You have been teleported.");
        }
        return;
    }
    let name = npc::npc_template_name(world, npc_id);
    for (i, &((sx, sy, sz), (x, y, z), h)) in entries.iter().enumerate() {
        // Java: `index + " - " + name + " (" + spawn + "): " + x + " " + y + " " + z`,
        // `spawn` being `Spawn.toString()`.
        send_message(
            world,
            client_id,
            &format!(
                "{} - {name} (Spawn ID: {npc_id} X: {sx} Y: {sy} Z: {sz} Heading: {h}): {x} {y} {z}",
                i + 1
            ),
        );
    }
}

/// `Spawn.getHeading()`: a fixed spawn point's own heading, `-1` for a
/// territory or chance-location line (`NpcSpawnTemplate` sets that), and the
/// NPC's heading for a runtime spawn (the GM's, for an admin spawn).
fn spawn_heading(world: &World, oid: i32, npc: &Npc) -> i32 {
    let line = world
        .data
        .spawn_data
        .spawns
        .get(npc.spawn_ref.0)
        .and_then(|t| t.groups.get(npc.spawn_ref.1))
        .and_then(|g| g.npcs.get(npc.spawn_ref.2))
        .filter(|d| d.npc_id == npc.npc_id);
    match line {
        Some(def) => def.loc.map_or(-1, |l| l.heading),
        None => maybe_position(world, oid).map_or(0, |p| p.heading),
    }
}

/// `AdminSpawn`'s `//top_spawn_count [n]` / `//topspawncount` — the `n`
/// (default 5) most-spawned NPC ids in the live world: "Top N spawn count."
/// then "NAME (ID): COUNT" lines. A non-numeric `n` keeps 5; zero or less
/// answers nothing.
pub(super) fn admin_top_spawn_count(world: &mut World, client_id: u32, args: &[&str]) {
    let mut top = 5usize;
    if let Some(t) = args.first() {
        if super::world_cmds::is_numeric(t) {
            top = t.parse().unwrap_or(usize::MAX);
        }
        if top == 0 {
            return;
        }
    }
    let mut counts: rustc_hash::FxHashMap<i32, i32> = rustc_hash::FxHashMap::default();
    for oid in all_npc_ids(world) {
        if let Some(npc) = world.objects.get_component::<Npc>(&oid) {
            *counts.entry(npc.npc_id).or_default() += 1;
        }
    }
    let mut sorted: Vec<(i32, i32)> = counts.into_iter().collect();
    // `MapUtil.sortByValue(…, true)`: descending count (ties by id, where
    // Java's hash order is arbitrary).
    sorted.sort_by_key(|&(id, count)| (std::cmp::Reverse(count), id));
    send_message(world, client_id, &format!("Top {top} spawn count."));
    for (npc_id, count) in sorted.into_iter().take(top) {
        let name = npc::npc_template_name(world, npc_id);
        send_message(world, client_id, &format!("{name} ({npc_id}): {count}"));
    }
}

/// `AdminSpawn`'s `//spawn_debug_print <type>` /
/// `//spawn_debug_print_menu <type>` — write the targeted NPC's spawn as a
/// line of SQL (0, the default), XML (1) or a Java array (2) to the **server
/// log** (`printSpawn` is `LOGGER.info`; the GM sees nothing), then re-serve
/// `spawns_debug.htm` for the `_menu` form. No NPC targeted is
/// `INVALID_TARGET`; a missing or bad type does nothing.
pub(super) fn admin_spawn_debug_print(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    command: &str,
    args: &[&str],
) {
    let Some(target) =
        target::current(world, object_id).filter(|oid| world.objects.has_component::<Npc>(oid))
    else {
        send_sm_bare_to_client(
            world,
            client_id,
            network::server_packets::sm_ids::INVALID_TARGET,
        );
        return;
    };
    let Some(kind) = helpers::nth_arg::<i32>(args, 0) else {
        return;
    };
    let Some(npc) = world.objects.get_component::<Npc>(&target) else {
        return;
    };
    let (i, (x, y, z)) = (npc.npc_id, npc.spawn_loc);
    let h = spawn_heading(world, target, npc);
    let line = match kind {
        1 => format!(
            "<spawn npcId=\"{i}\" x=\"{x}\" y=\"{y}\" z=\"{z}\" heading=\"{h}\" respawn=\"0\" />"
        ),
        2 => format!("{{ {i}, {x}, {y}, {z}, {h} }},"),
        _ => format!("('',1,{i},{x},{y},{z},0,0,{h},60,0,0),"),
    };
    tracing::info!("{line}");
    if command.contains("_menu") {
        super::menu::show_admin_html(world, client_id, "spawns_debug.htm");
    }
}

/// `AdminScan.DEFAULT_RADIUS` — `//scan` only lists NPCs this close (3D).
const SCAN_DEFAULT_RADIUS: i32 = 1000;
/// `PageBuilder.newBuilder(…, 15, …)` — scan rows per page.
const SCAN_PAGE_SIZE: usize = 15;

/// `AdminScan`'s `//scan` (`processBypass` + `sendNpcList`) — list the NPCs
/// within `radius` of the GM, 15 to a page.
///
/// The range is **3D** (`World.getVisibleObjectsInRange` measures
/// `calculateDistance3D`) and defaults to 1000: on a stacked map (Tower of
/// Insolence stairs, Cruma floors) the NPCs of the floors above/below are
/// horizontally on top of the GM but hundreds of z away, and it is exactly the
/// 3D metric that keeps them (and their hundreds of rows) out of the list.
/// The earlier port dumped every NPC of the 3×3×3 region block into one
/// unpaginated html — past `setHtml`'s 17 200-char clip, that dialog crashed
/// the client.
///
/// Bypass params (Java `BypassParser`): `id=` exact npc id, `name=` name
/// prefix (case-insensitive), `radius=`/`range=`, `page=`.
pub(super) fn admin_scan(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    let id = bypass_param(args, "id")
        .and_then(|v| v.parse::<i32>().ok())
        .unwrap_or(0);
    let name = bypass_param(args, "name").map(str::to_owned);
    let radius = bypass_param(args, "radius")
        .or_else(|| bypass_param(args, "range"))
        .and_then(|v| v.parse::<i32>().ok())
        .unwrap_or(SCAN_DEFAULT_RADIUS);
    // `PageBuilder.currentPage` clamps negatives to 0.
    let page = bypass_param(args, "page")
        .and_then(|v| v.parse::<i32>().ok())
        .unwrap_or(0)
        .max(0);

    let (Some(region), Some(gm_pos)) = (
        position::region_cell_of(world, object_id),
        maybe_position(world, object_id),
    ) else {
        return;
    };
    let gm_instance = helpers::instance_of(world, object_id);

    struct Row {
        oid: i32,
        npc_id: i32,
        name: String,
        x: i32,
        y: i32,
        z: i32,
        dist_2d: f64,
    }
    let mut list: Vec<Row> = Vec::new();
    for oid in world.npcs_visible_from(region) {
        let Some(npc) = world.objects.get_component::<Npc>(&oid) else {
            continue;
        };
        let Some(pos) = maybe_position(world, oid) else {
            continue;
        };
        let npc_id = npc.npc_id;
        if helpers::instance_of(world, oid) != gm_instance {
            continue;
        }
        if crate::game_loop::space::distance::dist3d_xyz(
            pos.x, pos.y, pos.z, gm_pos.x, gm_pos.y, gm_pos.z,
        ) > radius as f64
        {
            continue;
        }
        let tname = npc::npc_template_name(world, npc_id);
        // `processBypass`'s condition: id beats name beats everything.
        if id > 0 {
            if npc_id != id {
                continue;
            }
        } else if let Some(n) = &name
            && !tname.to_lowercase().starts_with(&n.to_lowercase())
        {
            continue;
        }
        list.push(Row {
            oid,
            npc_id,
            name: tname,
            x: pos.x,
            y: pos.y,
            z: pos.z,
            dist_2d: crate::game_loop::space::distance::distance_2d_xy(
                pos.x, pos.y, gm_pos.x, gm_pos.y,
            ),
        });
    }

    // `createBypassBuilder`: the filter params survive paging and deletes.
    let mut filter_params = String::new();
    if id > 0 {
        filter_params.push_str(&format!(" id={id}"));
    } else if let Some(n) = &name {
        filter_params.push_str(&format!(" name={n}"));
    }
    if radius > SCAN_DEFAULT_RADIUS {
        filter_params.push_str(&format!(" radius={radius}"));
    }

    // `PageBuilder.build()`: pages = ceil(n / 15); the pager renders only past
    // one page; a `page` beyond the end is clamped to the last page.
    let pages = (list.len() / SCAN_PAGE_SIZE
        + usize::from(!list.len().is_multiple_of(SCAN_PAGE_SIZE))) as i32;
    let pager = if pages > 1 {
        next_prev_pager(
            &format!("bypass -h admin_scan{filter_params}"),
            page,
            pages,
            " page=",
        )
    } else {
        String::new()
    };
    let current = if page > pages { pages - 1 } else { page };
    let start = (SCAN_PAGE_SIZE as i32 * current).max(0) as usize;

    let mut rows = String::new();
    for row in list.iter().skip(start).take(SCAN_PAGE_SIZE) {
        let name = if row.name.is_empty() {
            "No name NPC"
        } else {
            &row.name
        };
        rows.push_str(&format!(
            "<tr><td width=\"45\">{}</td>\
             <td><a action=\"bypass -h admin_move_to {} {} {}\">{name}</a></td>\
             <td width=\"60\">{}</td>\
             <td width=\"54\"><a action=\"bypass -h admin_deleteNpcByObjectId objectId={}\"><font color=\"LEVEL\">Delete</font></a></td></tr>",
            row.npc_id,
            row.x,
            row.y,
            row.z,
            helpers::format_amount(row.dist_2d.round() as i64),
            row.oid,
        ));
    }

    // `getPages() > 1`: a single page has no strip.
    let pages_html = if pages > 1 {
        format!("<center><table width=\"100%\" cellspacing=0><tr>{pager}</tr></table></center>")
    } else {
        String::new()
    };
    super::menu::show_admin_html_replace(
        world,
        client_id,
        "scan.htm",
        &[("data", rows), ("pages", pages_html)],
    );
}

/// `DefaultPageHandler` (offset 2) + `ButtonsStyle` — `PageBuilder`'s *default*
/// pager, the numbered strip `1 | 2 3 4 | 9 10`: the two pages either side of
/// the current one, plus the first two and last two when they fall outside that
/// window, and the current page as plain text rather than a button.
///
/// Java's `IBypassFormatter` here is `DefaultFormatter`, which appends
/// `" " + page` to the bypass.
pub(super) fn default_pager(bypass: &str, current: i32, pages: i32) -> String {
    const SEP: &str = "<td align=center> | </td>";
    const OFFSET: i32 = 2;
    let entry = |i: i32| -> String {
        if i == current {
            format!("<td>{}</td>", i + 1)
        } else {
            format!(
                "<td><button action=\"{bypass} {i}\" value=\"{}\" width=\"40\" height=\"15\" \
                 back=\"L2UI_CT1.Button_DF\" fore=\"L2UI_CT1.Button_DF\"></td>",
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

/// `AdminScan`'s `//deleteNpcByObjectId objectId=<id>` — the scan list's
/// **Delete** links (confirm dialog in `AdminCommands.xml`). No token is the
/// usage line; an unset or bad id is "objectId is not set or invalid!"; an id
/// that is not an NPC is Java's not-found line; otherwise the NPC goes and the
/// GM is told "NAME has been deleted.". Java does not redraw the list.
/// `deleteMe` + `stopRespawn` + `SpawnData.deleteSpawn`: the despawn never
/// schedules a respawn, and [`delete_spawn_line`] edits the spawn's file.
pub(super) fn admin_delete_npc_by_object_id(world: &mut World, client_id: u32, args: &[&str]) {
    if args.is_empty() {
        send_message(
            world,
            client_id,
            "Usage: //deletenpcbyobjectid objectId=<object_id>",
        );
        return;
    }
    // `parseInt(command, "objectId", 0)` over the `key=value` tokens.
    let target_oid = bypass_param(args, "objectId")
        .and_then(|v| v.parse::<i32>().ok())
        .unwrap_or(0);
    if target_oid == 0 {
        send_message(world, client_id, "objectId is not set or invalid!");
        return;
    }
    let Some(region) = position::region_cell_of(world, target_oid)
        .filter(|_| world.objects.has_component::<Npc>(&target_oid))
    else {
        send_message(
            world,
            client_id,
            "NPC does not exist or object_id does not belong to an NPC",
        );
        return;
    };
    let name = npc::npc_name_or_empty(world, target_oid);
    delete_spawn_line(world, target_oid);
    npc::death::despawn_npc(world, target_oid, region);
    send_message(world, client_id, &format!("{name} has been deleted."));
}

/// Extract a `key=value` bypass parameter (Java `BypassParser`). The key is
/// matched case-insensitively; the first match wins.
fn bypass_param<'a>(args: &[&'a str], key: &str) -> Option<&'a str> {
    args.iter().find_map(|tok| {
        let (k, v) = tok.split_once('=')?;
        k.eq_ignore_ascii_case(key).then_some(v)
    })
}

/// `AdminSummon`'s `//summon <id> [count]` — Java delegates: `id < 1000000`
/// is `//create_item id count`; otherwise `//spawn_once (id - 1000000) count`,
/// announced as a temporary spawn. No id is the usage line, a bad number
/// "Incorrect format for command 'summon'"; a zero id or count does nothing.
pub(super) fn admin_summon(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    let Some(id_token) = args.first() else {
        send_message(world, client_id, "Usage: //summon <id> [count]");
        return;
    };
    let count = match args.get(1) {
        None => Some(1i64),
        Some(t) => t.parse::<i64>().ok(),
    };
    let (Ok(mut id), Some(count)) = (id_token.parse::<i32>(), count) else {
        send_message(world, client_id, "Incorrect format for command 'summon'");
        return;
    };
    let create_item = id < 1_000_000;
    if !create_item {
        send_message(
            world,
            client_id,
            "This is only a temporary spawn.  The mob(s) will NOT respawn.",
        );
        id -= 1_000_000;
    }
    if id <= 0 || count <= 0 {
        return;
    }
    let (id, count) = (id.to_string(), count.to_string());
    if create_item {
        super::items::admin_create_item(world, client_id, object_id, &[&id, &count]);
    } else {
        admin_spawn(world, client_id, object_id, &[&id, &count], false);
    }
}

/// `AdminDelete`'s `//delete [range]`. With a numeric range every NPC within
/// it goes (Java `forEachVisibleObjectInRange`); otherwise the targeted NPC,
/// or "Incorrect target.". Each deleted NPC answers "Deleted NAME from
/// OBJECTID."; one from a territory spawn takes its whole group instead
/// (`//delete_group`).
pub(super) fn admin_delete(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    let range = args
        .first()
        .filter(|t| super::world_cmds::is_numeric(t))
        .and_then(|t| t.parse::<i32>().ok())
        .unwrap_or(0);
    if range > 0 {
        for oid in super::lookup::creatures_in_range(world, object_id, range, false, true) {
            delete_npc(world, client_id, oid);
        }
        return;
    }
    match target::current(world, object_id).filter(|t| world.objects.has_component::<Npc>(t)) {
        Some(target) => delete_npc(world, client_id, target),
        None => send_message(world, client_id, "Incorrect target."),
    }
}

/// `AdminDelete`'s `//delete_group` (confirm dialog): the targeted NPC's whole
/// territory group. A target that is no NPC, or one not from a territory
/// spawn, is "Incorrect target.".
pub(super) fn admin_delete_group(world: &mut World, client_id: u32, object_id: i32) {
    let Some(target) =
        target::current(world, object_id).filter(|t| world.objects.has_component::<Npc>(t))
    else {
        send_message(world, client_id, "Incorrect target.");
        return;
    };
    delete_group(world, client_id, target);
}

/// `AdminDelete.deleteGroup` on one NPC.
fn delete_group(world: &mut World, client_id: u32, target: i32) {
    let Some((spawn_idx, group_idx)) = territory_group_of(world, target) else {
        send_message(world, client_id, "Incorrect target.");
        return;
    };
    let name = npc::npc_name_or_empty(world, target);
    if !delete_db_spawn_of(world, target) {
        delete_territory_spawn(world, spawn_idx, group_idx);
    }
    npc::spawn_scripts::despawn_group(world, spawn_idx, group_idx);
    send_message(
        world,
        client_id,
        &format!("Deleted {name} group from {target}."),
    );
}

/// `AdminDelete.deleteNpc`: a plain spawn goes alone, a territory spawn hands
/// over to `//delete_group`. Java's hand-over re-reads the GM's *target*, so
/// the range form deleted the target's group (or answered "Incorrect target.")
/// for every territory NPC in range — J, fixed: the group is this NPC's. An
/// NPC an earlier group sweep already took is skipped.
fn delete_npc(world: &mut World, client_id: u32, target: i32) {
    if !world.objects.has_component::<Npc>(&target) {
        return;
    }
    if territory_group_of(world, target).is_some() {
        delete_group(world, client_id, target);
        return;
    }
    let name = npc::npc_name_or_empty(world, target);
    // `if (DatabaseSpawnManager.isDefined(spawn.getId())) deleteSpawn(spawn,
    // true); else SpawnData.deleteSpawn(spawn)`.
    if !delete_db_spawn_of(world, target) {
        delete_spawn_line(world, target);
    }
    npc::death::despawn_npc_by_oid(world, target);
    send_message(world, client_id, &format!("Deleted {name} from {target}."));
}

/// `DatabaseSpawnManager.isDefined(spawn.getId())` → `deleteSpawn(spawn,
/// true)` for the NPC's id; `false` when the manager does not hold it.
fn delete_db_spawn_of(world: &mut World, oid: i32) -> bool {
    npc::npc_id_of(world, oid)
        .is_some_and(|id| crate::game_loop::npc::bosses::boss_respawn::delete_db_spawn(world, id))
}

/// `SpawnData.deleteSpawn`'s territory branch for a territory spawn's group:
/// the spawn's group (a group with territories of its own) or the whole
/// spawn (territories on the spawn template, Java's `simpleTerritory`) comes
/// out of its file. See [`super::spawn_file::delete_territory_spawn`] for the
/// Java bug this fixes.
fn delete_territory_spawn(world: &World, spawn_idx: usize, group_idx: usize) {
    let spawns = &world.data.spawn_data.spawns;
    let Some(template) = spawns.get(spawn_idx) else {
        return;
    };
    // The template's place among its file's `<spawn>` elements: templates
    // are loaded file by file in document order.
    let ordinal = spawns[..spawn_idx]
        .iter()
        .filter(|t| t.file == template.file)
        .count();
    // Explicit `<group>`s are kept in document order; the implicit group of
    // bare `<npc>` lines is pushed after them.
    let group = template
        .groups
        .get(group_idx)
        .filter(|g| !g.territories.is_empty())
        .map(|_| group_idx);
    super::spawn_file::delete_territory_spawn(world, &template.file, ordinal, group);
}

/// The spawn line an NPC came from, when that line's group (or, failing that,
/// its spawn template) has territories — Java's `territories.isEmpty()` test.
/// Runtime spawns carry the placeholder `(0, 0, 0)` reference, which only
/// counts when the line it names really declares this npc id.
fn territory_group_of(world: &World, oid: i32) -> Option<(usize, usize)> {
    let npc = world.objects.get_component::<Npc>(&oid)?;
    let (t, g, l) = npc.spawn_ref;
    let template = world.data.spawn_data.spawns.get(t)?;
    let group = template.groups.get(g)?;
    if group.npcs.get(l)?.npc_id != npc.npc_id {
        return None;
    }
    (!group.territories.is_empty() || !template.territories.is_empty()).then_some((t, g))
}

// ---------------------------------------------------------------------------
// `AdminSpawn` world-scale controls (category-4 sweep)
// ---------------------------------------------------------------------------

/// `//unspawnall` (confirm dialog): every player is told "The NPC server is
/// not operating at this time.", every live NPC goes, and the GMs get "NPC
/// unspawn completed!". Grand-boss lifecycle timers keep running; a following
/// `//respawnall` puts the world back.
pub(super) fn admin_unspawnall(world: &mut World) {
    world.broadcast_to_all_online(&network::server_packets::system_message_with(
        network::server_packets::sm_ids::THE_NPC_SERVER_IS_NOT_OPERATING_AT_THIS_TIME,
        &[],
    ));
    despawn_all_npcs(world);
    crate::game_loop::moderation::punishment::broadcast_message_to_gms(
        world,
        "NPC unspawn completed!",
    );
}

/// The delete sweep `//unspawnall` and `//respawnall` share.
fn despawn_all_npcs(world: &mut World) {
    let mut all: Vec<(i32, data::model::region::RegionKey)> = Vec::new();
    world
        .objects
        .for_each_mut::<(&Npc, &data::model::components::space::RegionCell)>(|(n, r)| {
            all.push((n.object_id, r.0))
        });
    for (oid, region) in all {
        npc::death::despawn_npc(world, oid, region);
    }
}

/// `//respawnall` (confirm dialog) — clear the world and re-run the boot spawn
/// pass, then tell the GMs "NPC respawn completed!".
///
/// The boot pass places NPCs without announcing them, because at boot there is
/// nobody to announce them to (Java's `Spawn.doSpawn` does both, and its own
/// startup runs before any player logs in). A GM running this on a live world
/// is the case where that matters: the NPCs were in the world but no
/// `NpcInfo` was ever sent, so they stayed invisible until the player walked
/// out of the region and back, which is what re-runs the visibility pass.
pub(super) fn admin_respawnall(world: &mut World) {
    despawn_all_npcs(world);
    npc::spawn::spawn_all(world);
    // Java's `//respawnall` ends with `SpawnData.init()` **and**
    // `DBSpawnManager.load()`: the db-driven spawns come back too. The static
    // pass above deliberately defers those — raid bosses to
    // `pending_boss_spawns`, grand bosses to their own table — so without this
    // the command emptied the world of every boss until the next restart, which
    // is what made Orfen and Queen Ant vanish (GitHub #19).
    crate::game_loop::npc::bosses::boss_respawn::resolve_boot(world, Vec::new());
    crate::game_loop::npc::bosses::grand_boss::resolve_at_boot(world);
    for oid in npc_object_ids(world) {
        npc::introduce_npc(world, oid);
    }
    crate::game_loop::moderation::punishment::broadcast_message_to_gms(
        world,
        "NPC respawn completed!",
    );
}

/// Every live NPC's object id. Collected first because `introduce_npc` needs
/// `&mut World` while the store would otherwise still be borrowed.
fn npc_object_ids(world: &mut World) -> Vec<i32> {
    let mut out = Vec::new();
    world
        .objects
        .for_each_mut::<&Npc>(|npc| out.push(npc.object_id));
    out
}

/// `//spawnnight` / `//spawnday` — the two buttons the shipped
/// `data/html/admin/spawn.htm` carries, which force the `DayNightSpawns` phase
/// instead of waiting for the in-game clock to reach it.
///
/// **Java ships the buttons and no handler.** `AdminSpawn`'s command list has
/// neither `admin_spawnnight` nor `admin_spawnday`, so clicking either one
/// there logs "couldn't find handler" and nothing happens. The buttons are in
/// this dist's own HTML, and the port has the phase swap the minute beat
/// already drives (`spawn_scripts::on_day_night_change`), so they are wired to
/// it rather than left dead — a deliberate step past Java, not a port of it.
///
/// The clock keeps running underneath: the next real phase flip
/// (`area_npcs::handle_day_night_check`) overrides whatever a GM forced here,
/// which is what makes this a "show me the other set" button rather than a
/// mode.
pub(super) fn admin_spawn_phase(world: &mut World, client_id: u32, night: bool) {
    npc::spawn_scripts::on_day_night_change(world, night);
    send_message(
        world,
        client_id,
        if night {
            "Night spawns are up."
        } else {
            "Day spawns are up."
        },
    );
}

/// `//spawn_reload` (confirm dialog) — Java's `//respawnall` branch, whose
/// `SpawnData.init()` re-reads `data/spawns/**` from disk.
pub(super) fn admin_spawn_reload(world: &mut World) {
    let root = world.data.root.clone();
    world.data.spawn_data = data::SpawnData::load_from(&root).into();
    admin_respawnall(world);
}

/// `AdminSpawn`'s `//instance_spawns <instance_id>` — the live NPCs of one
/// instance, first 50 with a "Go" link and the rest counted as skipped ("Only
/// 50 because of client html limitation", as Java's comment puts it).
///
/// Java's guard is `instance >= 300000`, which is where its `InstanceManager`
/// starts allocating ids. The port allocates from 1 and keeps **0** for the
/// shared overworld, so the same guard reads `> 0` here — it exists to reject
/// "not an instance", not to name a number.
pub(super) fn admin_instance_spawns(world: &mut World, client_id: u32, args: &[&str]) {
    let Some(instance_id) = helpers::nth_arg::<i32>(args, 0) else {
        send_message(
            world,
            client_id,
            "Usage //instance_spawns <instance_number>",
        );
        return;
    };
    if instance_id <= 0 {
        send_message(world, client_id, "Invalid instance number.");
        return;
    }
    let Some(instance) = world.instances.get(instance_id) else {
        send_message(
            world,
            client_id,
            &format!("Cannot find instance {instance_id}"),
        );
        return;
    };
    // Java walks `inst.getNpcs()` and skips the dead — a corpse still in the
    // instance is not a spawn you can go to.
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
        "<html><table width=\"100%\"><tr>\
         <td width=45><button value=\"Main\" action=\"bypass admin_admin\" width=45 height=21 \
         back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"></td>\
         <td width=180><center><font color=\"LEVEL\">Spawns for {instance_id}</font></td>\
         <td width=45><button value=\"Back\" action=\"bypass -h admin_current_player\" width=45 \
         height=21 back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"></td></tr></table><br>\
         <table width=\"100%\"><tr><td width=200>NpcName</td><td width=70>Action</td></tr>\
         {rows}<tr><td>Skipped:</td><td>{skipped}</td></tr></table></body></html>"
    );
    super::menu::send_admin_html_content(world, client_id, &html);
}

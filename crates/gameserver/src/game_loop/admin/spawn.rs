//! A permanent runtime spawn is written to the `Others` spawn file; `//delete`
//! takes the spawn's line out of its file.

use crate::game_loop::combat::target;
use crate::game_loop::helpers::{send_message, send_sm_bare_to_client};
use crate::game_loop::space::position;
use crate::game_loop::space::position::maybe_position;
use crate::game_loop::world::World;
use crate::game_loop::{helpers, npc};
use commons::number::ToNumber;
use data::model::components::space::Position;
use data::model::npc::{Npc, RuntimeSpawn};
use data::npc_data::NpcTemplate;
use std::fmt::Write as _;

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

/// No spawn made inside an instance is written to file or respawns.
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

/// A territory spawn's group and a database-managed boss are deleted by other
/// paths.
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

fn spawn_anchor(world: &World, gm: i32) -> i32 {
    target::current(world, gm).unwrap_or(gm)
}

/// A name may run over several words: the longest prefix that names a template
/// wins, then `count` and `respawn` follow.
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
    if world.data.npc_data.get(npc_id).is_none() || !position::reported::in_world((x, y, z)) {
        super::menu::show_admin_html(world, client_id, "spawns.htm");
        return;
    }
    let anchor = spawn_anchor(world, object_id);
    let spawn = runtime_spawn(world, object_id, npc_id, 1, (x, y, z), heading, 60, true);
    place_runtime_npc(world, object_id, spawn);
    let name = npc::npc_template_name(world, npc_id);
    send_message(world, client_id, &format!("Created {name} on {anchor}"));
}

pub(super) fn admin_circlespawn(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    let usage = "Us: //circlespawn <npcId|name> <quantity> <radio> [respawn] [permanent]";
    let num = |i: usize| args.get(i).and_then(|t| t.parse::<i32>().ok());
    let respawn = match args.get(3) {
        None => Some(60),
        Some(t) => t.parse::<i32>().ok(),
    };
    let permanent = args.get(4).is_none_or(|t| t.eq_ignore_ascii_case("true"));
    let (Some(&token), Some(count), Some(radius), Some(respawn)) =
        (args.first(), num(1), num(2), respawn)
    else {
        send_message(world, client_id, usage);
        return;
    };
    let npc_id = if !token.is_empty() && token.bytes().all(|b| b.is_ascii_digit()) {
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
        let x = center
            .x
            .saturating_add((f64::from(radius) * angle.cos()).to_i32());
        let y = center
            .y
            .saturating_add((f64::from(radius) * angle.sin()).to_i32());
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

pub(super) fn admin_spawn_menu(world: &mut World, client_id: u32, command: &str) {
    let page = match command {
        "admin_show_npcs" => "npcs.htm",
        "admin_spawn_debug_menu" => "spawns_debug.htm",
        _ => "spawns.htm",
    };
    super::menu::show_admin_html(world, client_id, page);
}

const LISTING_PAGE_SIZE: usize = 50;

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
        let _ = write!(
            html,
            "<a action=\"bypass -h admin_spawn_monster {}\">{}</a><br1>",
            t.id, t.name
        );
        i += 1;
    }
    html.push_str("<br><center>");
    if i < mobs.len() {
        let _ = write!(
            html,
            "<button value=\"Next\" action=\"bypass -h {next_command} {i}\" width=40 height=15 back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\">"
        );
    }
    let _ = write!(
        html,
        "<button value=\"Back\" action=\"bypass -h {back_command}\" width=40 height=15 back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"></center></body></html>"
    );
    html
}

pub(super) fn admin_spawn_index(world: &mut World, client_id: u32, args: &[&str]) {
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

fn listing_from(args: &[&str]) -> Option<usize> {
    match args.get(1) {
        None => Some(0),
        Some(t) => t.parse().ok(),
    }
}

fn all_npc_ids(world: &World) -> Vec<i32> {
    world.npc_regions.values().flatten().copied().collect()
}

/// A lone token is the npc, not a teleport index.
pub(super) fn admin_list_spawns(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    args: &[&str],
    show_position: bool,
) {
    // The tele index is the trailing number only when words stand before it, or
    // when it arrives alone from an empty quick box.
    let trailing = args.last().and_then(|t| t.parse::<i32>().ok());
    let (name_words, tele_index) = match trailing {
        Some(idx) if args.len() > 1 => (&args[..args.len() - 1], Some(idx)),
        Some(idx) if super::lookup::resolve_npc_id(world, args[0]).is_none() => {
            (&args[..0], Some(idx))
        }
        _ => (args, None),
    };
    let npc_id = super::lookup::quick_box_npc_id(world, object_id, name_words);

    let entries: Vec<((i32, i32, i32), (i32, i32, i32), i32)> = npc_id
        .and_then(|id| world.npcs_by_id.get(&id).cloned())
        .unwrap_or_default()
        .into_iter()
        .filter_map(|oid| {
            let npc = world.objects.get_component::<Npc>(&oid)?;
            let spawn_loc = npc.spawn_loc;
            let heading = spawn_heading(world, oid, npc);
            let shown = if show_position {
                position::pos_of(world, oid).unwrap_or(spawn_loc)
            } else {
                spawn_loc
            };
            Some((spawn_loc, shown, heading))
        })
        .collect();

    if entries.is_empty() {
        send_message(
            world,
            client_id,
            "The specified teleport target does not exist.",
        );
        return;
    }
    let npc_id = npc_id.unwrap_or(0);
    if let Some(idx) = tele_index {
        if let Some(&(_, (x, y, z), _)) = usize::try_from(idx - 1).ok().and_then(|i| entries.get(i))
        {
            super::death::teleport_player_scattered(world, object_id, x, y, z);
            send_message(world, client_id, "You have been teleported.");
        }
        return;
    }
    let name = npc::npc_template_name(world, npc_id);
    for (i, &((sx, sy, sz), (x, y, z), h)) in entries.iter().enumerate() {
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

/// -1 for a territory or chance-location line.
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
    sorted.sort_by_key(|&(id, count)| (std::cmp::Reverse(count), id));
    send_message(world, client_id, &format!("Top {top} spawn count."));
    for (npc_id, count) in sorted.into_iter().take(top) {
        let name = npc::npc_template_name(world, npc_id);
        send_message(world, client_id, &format!("{name} ({npc_id}): {count}"));
    }
}

pub(super) fn admin_spawn_debug_print(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    command: &str,
    args: &[&str],
) {
    let Some(target) = target::current_npc(world, object_id) else {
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
    let (id, (x, y, z)) = (npc.npc_id, npc.spawn_loc);
    let h = spawn_heading(world, target, npc);
    let line = match kind {
        1 => format!(
            "<spawn npcId=\"{id}\" x=\"{x}\" y=\"{y}\" z=\"{z}\" heading=\"{h}\" respawn=\"0\" />"
        ),
        2 => format!("{{ {id}, {x}, {y}, {z}, {h} }},"),
        _ => format!("('',1,{id},{x},{y},{z},0,0,{h},60,0,0),"),
    };
    tracing::info!("{line}");
    if command.contains("_menu") {
        super::menu::show_admin_html(world, client_id, "spawns_debug.htm");
    }
}

const SCAN_DEFAULT_RADIUS: i32 = 1000;
const SCAN_PAGE_SIZE: usize = 15;

/// The range is 3D, so NPCs on floors above and below are left out; a dialog
/// past 17200 characters crashes the client.
pub(super) fn admin_scan(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    struct Row {
        oid: i32,
        npc_id: i32,
        name: String,
        x: i32,
        y: i32,
        z: i32,
        dist_2d: f64,
    }

    let id = bypass_param(args, "id")
        .and_then(|v| v.parse::<i32>().ok())
        .unwrap_or(0);
    let name = bypass_param(args, "name").map(str::to_owned);
    let radius = bypass_param(args, "radius")
        .or_else(|| bypass_param(args, "range"))
        .and_then(|v| v.parse::<i32>().ok())
        .unwrap_or(SCAN_DEFAULT_RADIUS);
    let page = bypass_param(args, "page")
        .and_then(|v| v.parse::<i32>().ok())
        .unwrap_or(0)
        .max(0);

    let Some((region, gm_pos, gm_instance)) = position::place_of(world, object_id) else {
        return;
    };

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
        ) > f64::from(radius)
        {
            continue;
        }
        let tname = npc::npc_template_name(world, npc_id);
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

    let mut filter_params = String::new();
    if id > 0 {
        let _ = write!(filter_params, " id={id}");
    } else if let Some(n) = &name {
        let _ = write!(filter_params, " name={n}");
    }
    if radius > SCAN_DEFAULT_RADIUS {
        let _ = write!(filter_params, " radius={radius}");
    }

    let pages = (list.len() / SCAN_PAGE_SIZE
        + usize::from(!list.len().is_multiple_of(SCAN_PAGE_SIZE)))
    .to_i32();
    let page_links = if pages > 1 {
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
    let start = (SCAN_PAGE_SIZE.to_i32() * current).to_usize();

    let mut rows = String::new();
    for row in list.iter().skip(start).take(SCAN_PAGE_SIZE) {
        let name = if row.name.is_empty() {
            "No name NPC"
        } else {
            &row.name
        };
        let _ = write!(
            rows,
            "<tr><td width=\"45\">{}</td>\
             <td><a action=\"bypass -h admin_move_to {} {} {}\">{name}</a></td>\
             <td width=\"60\">{}</td>\
             <td width=\"54\"><a action=\"bypass -h admin_deleteNpcByObjectId objectId={}\"><font color=\"LEVEL\">Delete</font></a></td></tr>",
            row.npc_id,
            row.x,
            row.y,
            row.z,
            helpers::format_amount(row.dist_2d.round().to_i64()),
            row.oid
        );
    }

    let pages_html = (pages > 1).then(|| {
        format!(
            "<center><table width=\"100%\" cellspacing=0><tr>{page_links}</tr></table></center>"
        )
    });
    super::menu::show_paged_list(world, client_id, "scan.htm", ("data", rows), pages_html);
}

const SEP: &str = "<td align=center> | </td>";

pub(super) fn default_pager(bypass: &str, current: i32, pages: i32) -> String {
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
    if pager_start > OFFSET {
        for i in 0..OFFSET {
            s.push_str(&entry(i));
        }
        s.push_str(SEP);
    }
    for i in pager_start..pager_finish {
        s.push_str(&entry(i));
    }
    if pages > pager_finish {
        s.push_str(SEP);
        for i in (pages - OFFSET).max(0)..pages {
            s.push_str(&entry(i));
        }
    }
    s
}

/// Word labels, not arrows: the client reads `<` as the start of a tag.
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
    let mut s = String::new();
    s.push_str(&button(0, "First", current <= 0));
    s.push_str(SEP);
    s.push_str(&button(current - 1, "Prev", current <= 0));
    s.push_str(SEP);
    let _ = write!(
        s,
        "<td align=\"center\">Page: {}/{}</td>",
        current + 1,
        pages.max(1)
    );
    s.push_str(SEP);
    s.push_str(&button(current + 1, "Next", current >= last));
    s.push_str(SEP);
    s.push_str(&button(last, "Last", current >= last));
    s
}

pub(super) fn admin_delete_npc_by_object_id(world: &mut World, client_id: u32, args: &[&str]) {
    if args.is_empty() {
        send_message(
            world,
            client_id,
            "Usage: //deletenpcbyobjectid objectId=<object_id>",
        );
        return;
    }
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

fn bypass_param<'a>(args: &[&'a str], key: &str) -> Option<&'a str> {
    args.iter().find_map(|tok| {
        let (k, v) = tok.split_once('=')?;
        k.eq_ignore_ascii_case(key).then_some(v)
    })
}

/// An `id` of 1000000 or more spawns NPC `id - 1000000`; a smaller one creates
/// an item.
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

pub(super) fn admin_delete_group(world: &mut World, client_id: u32, object_id: i32) {
    let Some(target) =
        target::current(world, object_id).filter(|t| world.objects.has_component::<Npc>(t))
    else {
        send_message(world, client_id, "Incorrect target.");
        return;
    };
    delete_group(world, client_id, target);
}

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

/// The group is this NPC's, not the target's. An NPC an earlier group sweep
/// took is skipped.
fn delete_npc(world: &mut World, client_id: u32, target: i32) {
    if !world.objects.has_component::<Npc>(&target) {
        return;
    }
    if territory_group_of(world, target).is_some() {
        delete_group(world, client_id, target);
        return;
    }
    let name = npc::npc_name_or_empty(world, target);
    if !delete_db_spawn_of(world, target) {
        delete_spawn_line(world, target);
    }
    npc::death::despawn_npc_by_oid(world, target);
    send_message(world, client_id, &format!("Deleted {name} from {target}."));
}

fn delete_db_spawn_of(world: &mut World, oid: i32) -> bool {
    npc::npc_id_of(world, oid)
        .is_some_and(|id| crate::game_loop::npc::bosses::boss_respawn::delete_db_spawn(world, id))
}

fn delete_territory_spawn(world: &World, spawn_idx: usize, group_idx: usize) {
    let spawns = &world.data.spawn_data.spawns;
    let Some(template) = spawns.get(spawn_idx) else {
        return;
    };
    let ordinal = spawns[..spawn_idx]
        .iter()
        .filter(|t| t.file == template.file)
        .count();
    // Explicit groups keep document order; the implicit group of bare `<npc>`
    // lines comes after them.
    let group = template
        .groups
        .get(group_idx)
        .filter(|g| !g.territories.is_empty())
        .map(|_| group_idx);
    super::spawn_file::delete_territory_spawn(world, &template.file, ordinal, group);
}

/// Runtime spawns carry `(0, 0, 0)`, so the reference counts only when that
/// line declares this npc id.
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

fn despawn_all_npcs(world: &mut World) {
    let mut all: Vec<(i32, data::model::region::RegionKey)> = Vec::new();
    world
        .objects
        .for_each_mut::<(&Npc, &data::model::components::space::RegionCell)>(|(n, r)| {
            all.push((n.object_id, r.0));
        });
    for (oid, region) in all {
        npc::death::despawn_npc(world, oid, region);
    }
}

/// The boot spawn pass announces nothing, so on a live world each NPC must be
/// introduced or it stays invisible.
pub(super) fn admin_respawnall(world: &mut World) {
    despawn_all_npcs(world);
    npc::spawn::spawn_all(world);
    // The boot pass defers bosses, so they must be resolved here or they vanish
    // until restart.
    crate::game_loop::npc::bosses::boss_respawn::resolve_boot(world, &Vec::new());
    crate::game_loop::npc::bosses::grand_boss::resolve_at_boot(world);
    for oid in npc_object_ids(world) {
        npc::introduce_npc(world, oid);
    }
    crate::game_loop::moderation::punishment::broadcast_message_to_gms(
        world,
        "NPC respawn completed!",
    );
}

fn npc_object_ids(world: &mut World) -> Vec<i32> {
    let mut out = Vec::new();
    world
        .objects
        .for_each_mut::<&Npc>(|npc| out.push(npc.object_id));
    out
}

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

pub(super) fn admin_spawn_reload(world: &mut World) {
    let root = world.data.root.clone();
    world.data.spawn_data = data::SpawnData::load_from(&root).into();
    admin_respawnall(world);
}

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
        let _ = write!(
            rows,
            "<tr><td>{}</td><td><a action=\"bypass -h admin_move_to {} {} {}\">Go</a></td></tr>",
            npc::npc_name_or_empty(world, npc_oid),
            pos.x,
            pos.y,
            pos.z
        );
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

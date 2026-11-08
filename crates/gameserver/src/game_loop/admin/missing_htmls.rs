//! `AdminMissingHtmls` — the datapack audit that finds talkable NPCs with no
//! dialog file of their own.
//!
//! A builder tool: walk the spawned NPCs, ask each whether clicking it would
//! produce a real page, and list the ids that would fall back to
//! `npcdefault.htm` (or, for the subclassed folk, find nothing at all).
//!
//! Three commands, all Java's: `//geomap_missing_htmls` scopes to the geodata
//! tile the GM is standing in, `//world_missing_htmls` sweeps everything, and
//! `//next_missing_html` teleports the GM to the first offender so they can
//! look at it.

use crate::game_loop::space::position::maybe_position;
use crate::world::World;

use super::send_sys_message;

/// Java's exclusion list, by this port's `type_name`. Monsters and artefacts
/// are not talkable folk; broadcasting towers and fly-terrain objects are
/// scenery that happens to be an NPC.
fn is_excluded_type(type_name: &str) -> bool {
    matches!(
        type_name,
        "Artefact" | "BroadcastingTower" | "FlyTerrainObject"
    )
}

/// Java's five-way test for "this NPC has no page of its own".
///
/// The first clause is `getHtmlPath(id, 0, null).equals("data/html/npcdefault.htm")`,
/// and only `Npc`'s own `getHtmlPath` ever returns that fallback: every class
/// overriding it (`Merchant` and its subclasses, `Warehouse`, `Guard`,
/// `VillageMaster`, `FriendlyNpc`, `SchemeBuffer`, `FortLogistics`) builds a
/// path under its own directory and never falls back. So a type keeping the
/// base method is reported when `data/html/default/<id>.htm` is missing.
///
/// The other four clauses are `instanceof` file checks: `Fisherman` in
/// `fisherman/`, `Warehouse` in `warehouse/`, `Guard` in `guard/`, and any
/// other `Merchant` in `merchant/`. `Teleporter`, `PetManager`, `FortManager`
/// and `FortLogistics` all extend `Merchant`, so they are judged by
/// `merchant/<id>.htm` rather than the directory they actually read — Java's
/// quirk, kept. The village masters, `FriendlyNpc` and `SchemeBuffer` match
/// no clause and are never reported.
fn lacks_own_html(root: &str, type_name: &str, npc_id: i32) -> bool {
    let missing = |dir: &str| {
        crate::data::htm_cache::read_htm(format!("{root}data/html/{dir}/{npc_id}.htm")).is_none()
    };
    match type_name {
        "Fisherman" => missing("fisherman"),
        "Merchant" | "Teleporter" | "PetManager" | "FortManager" | "FortLogistics" => {
            missing("merchant")
        }
        "Warehouse" => missing("warehouse"),
        "Guard" => missing("guard"),
        "FriendlyNpc" | "SchemeBuffer" => false,
        t if crate::game_loop::npc::is_village_master_type(t) => false,
        _ => missing("default"),
    }
}

/// `World.getVisibleObjects()` order for `oids`: `_allObjects` is a
/// `ConcurrentHashMap<Integer, WorldObject>`, walked by bucket — the id with
/// its high half folded in, masked to the table the whole object count grows
/// it to — then by id within a bucket.
///
/// Gap: Java's map also holds every inventory item, which the port does not
/// keep as world objects, so the table can be smaller here and the first
/// offender `//next_missing_html` picks can differ on a populated server.
fn visible_objects_order(world: &World, mut oids: Vec<i32>) -> Vec<i32> {
    let mut cap = 16usize;
    while world.objects.len() * 4 > cap * 3 {
        cap *= 2;
    }
    let mask = cap as i32 - 1;
    oids.sort_unstable();
    oids.sort_by_key(|&id| (id ^ ((id as u32) >> 16) as i32) & mask);
    oids
}

/// Every spawned NPC that would open a page it does not have: `(npc_id, x, y,
/// z)` of the first instance of each id, in `World.getVisibleObjects()`
/// order — the first is `//next_missing_html`'s pick; the two reports sort
/// by id afterwards (`results.sort(null)`).
///
/// `bounds` is `(min_x, min_y, max_x, max_y)` when scoping to a geodata tile.
/// Java compares strictly (`>` / `<`), so an NPC exactly on the tile edge is
/// excluded; kept as written.
fn scan(world: &mut World, bounds: Option<(i32, i32, i32, i32)>) -> Vec<(i32, i32, i32, i32)> {
    let mut found: Vec<(i32, i32, i32, i32)> = Vec::new();
    let mut npcs: Vec<i32> = Vec::new();
    world
        .objects
        .for_each_mut::<&crate::model::npc::Npc>(|n| npcs.push(n.object_id));
    let npcs = visible_objects_order(world, npcs);

    for oid in npcs {
        let Some(npc) = world.objects.get_component::<crate::model::npc::Npc>(&oid) else {
            continue;
        };
        let npc_id = npc.npc_id;
        if found.iter().any(|f| f.0 == npc_id) {
            continue; // `!results.contains(obj.getId())`
        }
        let Some(t) = world.data.npc_data.get(npc_id) else {
            continue;
        };
        if t.is_monster() || is_excluded_type(&t.type_name) || !t.talkable {
            continue;
        }
        // `!npc.hasListener(ON_NPC_FIRST_TALK)` — a script owning the chat
        // window supplies the page itself, so a missing file is not a gap.
        if !world.quests.first_talk_quests(npc_id).is_empty() {
            continue;
        }
        let Some(pos) = world
            .objects
            .get_component::<crate::model::components::space::Position>(&oid)
        else {
            continue;
        };
        if let Some((min_x, min_y, max_x, max_y)) = bounds
            && !(pos.x > min_x && pos.x < max_x && pos.y > min_y && pos.y < max_y)
        {
            continue;
        }
        if lacks_own_html(&world.data.root, &t.type_name, npc_id) {
            found.push((npc_id, pos.x, pos.y, pos.z));
        }
    }
    found
}

/// `//geomap_missing_htmls` — the geodata tile the GM is standing in.
pub(super) fn admin_geomap_missing_htmls(world: &mut World, client_id: u32, object_id: i32) {
    let Some(pos) = maybe_position(world, object_id) else {
        return;
    };
    let ((tx, ty), (min_x, min_y), (max_x, max_y)) = world.geo.geomap_tile(pos.x, pos.y);
    send_sys_message(
        world,
        client_id,
        &format!("GeoMap: {tx}_{ty} ({min_x},{min_y} to {max_x},{max_y})"),
    );
    let mut results = scan(world, Some((min_x, min_y, max_x, max_y)));
    results.sort_by_key(|r| r.0); // `results.sort(null)`
    report(world, client_id, &results);
}

/// `//world_missing_htmls` — everything spawned.
pub(super) fn admin_world_missing_htmls(world: &mut World, client_id: u32) {
    send_sys_message(world, client_id, "Missing htmls for the whole world.");
    let mut results = scan(world, None);
    results.sort_by_key(|r| r.0);
    report(world, client_id, &results);
}

/// `//next_missing_html` — teleport to the first offender.
pub(super) fn admin_next_missing_html(world: &mut World, client_id: u32, object_id: i32) {
    let results = scan(world, None);
    let Some(&(npc_id, x, y, z)) = results.first() else {
        return; // Java's loop simply finds nothing and returns
    };
    crate::game_loop::death::teleport_player(world, object_id, x, y, z);
    send_sys_message(
        world,
        client_id,
        &format!("NPC {npc_id} does not have a default html."),
    );
}

fn report(world: &mut World, client_id: u32, results: &[(i32, i32, i32, i32)]) {
    for &(npc_id, ..) in results {
        send_sys_message(
            world,
            client_id,
            &format!("NPC {npc_id} does not have a default html."),
        );
    }
    send_sys_message(
        world,
        client_id,
        &format!("Found {} results.", results.len()),
    );
}

#[doc(hidden)]
#[cfg(test)]
pub(crate) fn scan_for_test(
    world: &mut World,
    bounds: Option<(i32, i32, i32, i32)>,
) -> Vec<(i32, i32, i32, i32)> {
    scan(world, bounds)
}

use crate::game_loop::world::World;

use super::send_message;

fn is_excluded_type(type_name: &str) -> bool {
    matches!(
        type_name,
        "Artefact" | "BroadcastingTower" | "FlyTerrainObject"
    )
}

/// Plain folk fall back to `npcdefault.htm`, so the fallback path means
/// missing; the subclassed folk have no fallback, so the file must exist.
fn has_own_html(root: &str, type_name: &str, npc_id: i32) -> bool {
    let dir = match type_name {
        "Merchant" => "merchant",
        "Fisherman" => "fisherman",
        "Teleporter" => "teleporter",
        "Warehouse" => "warehouse",
        "Guard" => "guard",
        "PetManager" => "petmanager",
        "VillageMaster" => "villagemaster",
        _ => "default",
    };
    data::htm_cache::read_htm(format!("{root}data/html/{dir}/{npc_id}.htm")).is_some()
}

/// `bounds` is `(min_x, min_y, max_x, max_y)`, compared strictly: an NPC on the
/// tile edge is excluded.
fn scan(world: &mut World, bounds: Option<(i32, i32, i32, i32)>) -> Vec<(i32, i32, i32, i32)> {
    use std::collections::BTreeMap;
    let mut found: BTreeMap<i32, (i32, i32, i32)> = BTreeMap::new();
    let mut npcs: Vec<i32> = Vec::new();
    world
        .objects
        .for_each_mut::<&data::model::npc::Npc>(|n| npcs.push(n.object_id));

    for oid in npcs {
        let Some(npc) = world.objects.get_component::<data::model::npc::Npc>(&oid) else {
            continue;
        };
        let npc_id = npc.npc_id;
        if found.contains_key(&npc_id) {
            continue;
        }
        let Some(t) = world.data.npc_data.get(npc_id) else {
            continue;
        };
        if t.is_monster() || is_excluded_type(&t.type_name) || !t.talkable {
            continue;
        }
        // A script that owns the first talk supplies the page, so a missing
        // file is not a gap.
        if !world.quests.first_talk_quests(npc_id).is_empty() {
            continue;
        }
        let Some(pos) = world
            .objects
            .get_component::<data::model::components::space::Position>(&oid)
        else {
            continue;
        };
        if let Some((min_x, min_y, max_x, max_y)) = bounds
            && !(pos.x > min_x && pos.x < max_x && pos.y > min_y && pos.y < max_y)
        {
            continue;
        }
        if !has_own_html(&world.data.root, &t.type_name, npc_id) {
            found.insert(npc_id, (pos.x, pos.y, pos.z));
        }
    }
    found
        .into_iter()
        .map(|(id, (x, y, z))| (id, x, y, z))
        .collect()
}

pub(super) fn admin_geomap_missing_htmls(world: &mut World, client_id: u32, object_id: i32) {
    let Some(((min_x, min_y), (max_x, max_y))) =
        super::world_cmds::report_geomap(world, client_id, object_id)
    else {
        return;
    };
    let results = scan(world, Some((min_x, min_y, max_x, max_y)));
    report(world, client_id, &results);
}

pub(super) fn admin_world_missing_htmls(world: &mut World, client_id: u32) {
    send_message(world, client_id, "Missing htmls for the whole world.");
    let results = scan(world, None);
    report(world, client_id, &results);
}

pub(super) fn admin_next_missing_html(world: &mut World, client_id: u32, object_id: i32) {
    let results = scan(world, None);
    let Some(&(npc_id, x, y, z)) = results.first() else {
        return;
    };
    crate::game_loop::death::teleport_player(world, object_id, x, y, z);
    send_message(
        world,
        client_id,
        &format!("NPC {npc_id} does not have a default html."),
    );
}

fn report(world: &mut World, client_id: u32, results: &[(i32, i32, i32, i32)]) {
    for &(npc_id, ..) in results {
        send_message(
            world,
            client_id,
            &format!("NPC {npc_id} does not have a default html."),
        );
    }
    send_message(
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

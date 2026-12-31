use crate::game_loop::helpers::maybe_object_name;
use crate::game_loop::session::ClientSession;

use crate::game_loop::combat::target;
use crate::game_loop::space::distance::{position_of, within_2d_xy};
use crate::game_loop::space::position::region_cell_of;
use crate::game_loop::world::World;
use data::model::Player;

pub(in crate::game_loop) fn target_player(world: &World, object_id: i32) -> i32 {
    target::current_player(world, object_id).unwrap_or(object_id)
}

pub(in crate::game_loop) fn resolve_npc_id(world: &World, token: &str) -> Option<i32> {
    if !token.is_empty() && token.bytes().all(|b| b.is_ascii_digit()) {
        let id = token.parse::<i32>().ok()?;
        return world.data.npc_data.get(id).map(|_| id);
    }
    world
        .data
        .npc_data
        .get_by_name(&token.replace('_', " "))
        .map(|t| t.id)
}

pub(in crate::game_loop) fn quick_box_npc_id(
    world: &World,
    object_id: i32,
    words: &[&str],
) -> Option<i32> {
    let typed = words.join(" ");
    let typed = typed.trim();
    if !typed.is_empty()
        && let Some(id) = resolve_npc_id(world, typed)
    {
        return Some(id);
    }
    let target = target::current_npc(world, object_id)?;
    world
        .objects
        .get_component::<data::model::npc::Npc>(&target)
        .map(|npc| npc.npc_id)
}

pub(in crate::game_loop) fn quick_box_player_name(
    world: &World,
    object_id: i32,
    words: &[&str],
) -> Option<String> {
    let typed = words.join(" ");
    let typed = typed.trim();
    if !typed.is_empty() {
        return Some(typed.to_lowercase());
    }
    let target = target::current_player(world, object_id)?;
    world
        .objects
        .get_component::<Player>(&target)
        .map(|p| p.name.to_lowercase())
}

pub(super) fn target_display_name(world: &World, gm_object_id: i32) -> String {
    let Some(target_id) = target::current(world, gm_object_id) else {
        return "no-target".to_string();
    };
    maybe_object_name(world, target_id).unwrap_or(format!("object:{target_id}"))
}

pub(in crate::game_loop) fn find_online_player(world: &World, name: &str) -> Option<i32> {
    online_player_where(world, |p| p.name.eq_ignore_ascii_case(name))
}

pub(super) fn online_player_where(world: &World, test: impl Fn(&Player) -> bool) -> Option<i32> {
    world
        .in_game_player_oids()
        .find(|&oid| world.comp_is::<Player>(oid, &test))
}

pub(in crate::game_loop) fn creatures_in_range(
    world: &World,
    center_oid: i32,
    radius: i32,
    include_players: bool,
    include_npcs: bool,
) -> Vec<i32> {
    let Some((x, y, _)) = position_of(world, center_oid) else {
        return Vec::new();
    };
    let r = f64::from(radius);
    let mut out = Vec::new();
    if include_players {
        for cs in world.clients.values() {
            if let ClientSession::InGame(s) = cs {
                let oid = s.player_object_id();
                if oid == center_oid {
                    continue;
                }
                if within_2d_xy(world, oid, x, y, r) {
                    out.push(oid);
                }
            }
        }
    }
    if include_npcs && let Some(region) = region_cell_of(world, center_oid) {
        for oid in world.npcs_visible_from(region) {
            if within_2d_xy(world, oid, x, y, r) {
                out.push(oid);
            }
        }
    }
    out
}

//! Target and name lookups the admin commands share.

use crate::game_loop::helpers::maybe_object_name;

use crate::game_loop::combat::target;
use crate::game_loop::session::ClientSession;
use crate::game_loop::space::position::region_cell_of;
use crate::game_loop::world::World;
use data::model::Player;

/// EditChar target = the current target if it's a player, else the GM.
pub(in crate::game_loop) fn target_player(world: &World, object_id: i32) -> i32 {
    target::current_player(world, object_id).unwrap_or(object_id)
}

// ---------------------------------------------------------------------------
// Quick box
//
// `data/html/admin/main_menu.htm` carries one text field, `qbox`, and its
// buttons paste it straight into the bypass (`admin_list_spawns $qbox`). An
// empty box therefore reaches a handler as no argument at all, which Java
// answers with a usage line. This port's convention instead reads the GM's
// current target as the missing argument: with something selected, a menu
// button pressed on an empty box means *that* object. The resolvers below are
// the one place that convention lives, so every admin command taking an npc or
// a character name behaves the same way.
// ---------------------------------------------------------------------------

/// Resolve an admin "Id/Name" token to an npc id. All-digit tokens are npc ids
/// (Java `monsterId.matches("[0-9]*")`); anything else is a name — `_` maps to
/// a space and lookup is case-insensitive (Java `getTemplateByName`). Returns
/// `None` when the id/name is unknown (Java's null-template → `spawns.htm`).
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

/// The npc a quick-box command acts on: the `<npcId|name>` the GM typed, or —
/// when they left the box empty — the npc they have targeted. An id or name no
/// template matches falls back the same way, so a typo with a target selected
/// still does something useful rather than nothing.
///
/// `words` is the id/name part of the command only — callers strip the trailing
/// count/tele-index arguments first.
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

/// The character a quick-box command acts on: the name the GM typed, or — when
/// they left the box empty — the name of the player they have targeted.
/// Lowercased, since every caller matches case-insensitively.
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

/// Java `target.getName()` for the GM-audit record, with Java's `"no-target"`
/// sentinel when nothing is selected. Players answer with their character name;
/// NPCs resolve through the template, since the object itself only carries the
/// template id.
pub(super) fn target_display_name(world: &World, gm_object_id: i32) -> String {
    let Some(target_id) = target::current(world, gm_object_id) else {
        return "no-target".to_string();
    };
    maybe_object_name(world, target_id).unwrap_or(format!("object:{target_id}"))
}

/// `World.getPlayer(name)` — case-insensitive scan over in-game players.
pub(in crate::game_loop) fn find_online_player(world: &World, name: &str) -> Option<i32> {
    world.clients.values().find_map(|cs| match cs {
        ClientSession::InGame(s) => {
            let oid = s.player_object_id();
            world
                .objects
                .get_component::<Player>(&oid)
                .filter(|p| p.name.eq_ignore_ascii_case(name))
                .map(|_| oid)
        }
        _ => None,
    })
}

/// Java `World.forEachVisibleObjectInRange(center, …, radius, …)`, narrowed to
/// the creature kinds the admin radius commands touch. Returns the object ids of
/// visible players and/or NPCs within `radius` (2D) of `center_oid`, excluding
/// `center_oid` itself. Visibility follows the knownlist (adjacent regions),
/// matching Java's iteration over the object's visible set.
pub(in crate::game_loop) fn creatures_in_range(
    world: &World,
    center_oid: i32,
    radius: i32,
    include_players: bool,
    include_npcs: bool,
) -> Vec<i32> {
    use data::model::components::space::Position;
    let Some(&center) = world.objects.get_component::<Position>(&center_oid) else {
        return Vec::new();
    };
    let r = radius as f64;
    let mut out = Vec::new();
    if include_players {
        for cs in world.clients.values() {
            if let ClientSession::InGame(s) = cs {
                let oid = s.player_object_id();
                if oid == center_oid {
                    continue;
                }
                if world
                    .objects
                    .get_component::<Position>(&oid)
                    .is_some_and(|p| p.distance_2d(&center) <= r)
                {
                    out.push(oid);
                }
            }
        }
    }
    if include_npcs && let Some(region) = region_cell_of(world, center_oid) {
        for oid in world.npcs_visible_from(region) {
            if world
                .objects
                .get_component::<Position>(&oid)
                .is_some_and(|p| p.distance_2d(&center) <= r)
            {
                out.push(oid);
            }
        }
    }
    out
}

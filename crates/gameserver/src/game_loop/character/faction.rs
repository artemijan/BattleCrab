//! The faction system (`Custom/FactionSystem.ini`): Good against Evil. The
//! side a player chose at the Faction Manager (`custom/FactionSystem`), Java's
//! `World` good/evil player maps, and the `EnterWorld` greeting.
//!
//! Off on this dist (`EnableFactionSystem = False`).
//!
//! # Java quirks kept
//!
//! - The maps are what Java's are: a player joins one at login (only with
//!   the system on) and on choosing a side, and leaves the one matching their
//!   side at logout. A player who changes sides stays counted on the old side
//!   until the server restarts.

use crate::model::{FACTION_EVIL, FACTION_GOOD, Player};
use crate::network::server_packets;
use crate::world::World;

fn faction_of(world: &World, oid: i32) -> i32 {
    world
        .objects
        .get_component::<Player>(&oid)
        .map_or(0, |p| p.faction)
}

/// Java `Player.isGood()`.
pub(crate) fn is_good(world: &World, oid: i32) -> bool {
    faction_of(world, oid) == FACTION_GOOD
}

/// Java `Player.isEvil()`.
pub(crate) fn is_evil(world: &World, oid: i32) -> bool {
    faction_of(world, oid) == FACTION_EVIL
}

/// `(a.isGood() && b.isEvil()) || (a.isEvil() && b.isGood())`.
pub(crate) fn opposed(world: &World, a: i32, b: i32) -> bool {
    (is_good(world, a) && is_evil(world, b)) || (is_evil(world, a) && is_good(world, b))
}

/// `(a.isGood() && b.isGood()) || (a.isEvil() && b.isEvil())`. Two players
/// with no side are *not* on the same side.
pub(crate) fn same_side(world: &World, a: i32, b: i32) -> bool {
    (is_good(world, a) && is_good(world, b)) || (is_evil(world, a) && is_evil(world, b))
}

/// Java `World.addFactionPlayerToWorld`.
pub(crate) fn add_to_world(world: &mut World, oid: i32) {
    match faction_of(world, oid) {
        FACTION_GOOD => {
            world.faction_good_players.insert(oid);
        }
        FACTION_EVIL => {
            world.faction_evil_players.insert(oid);
        }
        _ => {}
    }
}

/// `World.getAllGoodPlayers().size()` / `getAllEvilPlayers().size()`.
pub(crate) fn counts(world: &World) -> (usize, usize) {
    (
        world.faction_good_players.len(),
        world.faction_evil_players.len(),
    )
}

/// `World.removeObject`'s faction arm.
pub(crate) fn on_leave_world(world: &mut World, oid: i32) {
    if !world.cfg.faction.enabled {
        return;
    }
    match faction_of(world, oid) {
        FACTION_GOOD => {
            world.faction_good_players.remove(&oid);
        }
        FACTION_EVIL => {
            world.faction_evil_players.remove(&oid);
        }
        _ => {}
    }
}

/// `World.addObject`'s faction arm and `EnterWorld`'s "Faction System"
/// block: the side's color on name and title, and the welcome line in the
/// chat and on the screen.
pub(crate) fn on_enter_world(world: &mut World, oid: i32) {
    let cfg = world.cfg.faction.clone();
    if !cfg.enabled {
        return;
    }
    add_to_world(world, oid);
    let (team, color) = match faction_of(world, oid) {
        FACTION_GOOD => (cfg.good_team_name, cfg.good_name_color),
        FACTION_EVIL => (cfg.evil_team_name, cfg.evil_name_color),
        _ => return,
    };
    let Some(name) = world.objects.get_component_mut::<Player>(&oid).map(|p| {
        p.name_color = color;
        p.title_color = color;
        p.name.clone()
    }) else {
        return;
    };
    let text = format!("Welcome {name}, you are fighting for the {team} faction.");
    crate::game_loop::helpers::send_message_to_player(world, oid, &text);
    crate::game_loop::helpers::send_to_player(
        world,
        oid,
        server_packets::ex_show_screen_message(&text, 2, 10_000),
    );
}

/// `MapRegionData.getTeleToLocation`'s faction arm: with
/// `RespawnAtFactionBase`, a sided player goes to their base. Java's karma
/// arm comes first, so a player with negative reputation is not sent here.
pub(crate) fn base_location(world: &World, oid: i32) -> Option<(i32, i32, i32)> {
    let cfg = &world.cfg.faction;
    if !cfg.enabled || !cfg.respawn_at_base {
        return None;
    }
    if world
        .objects
        .get_component::<Player>(&oid)
        .is_some_and(|p| p.reputation < 0)
    {
        return None;
    }
    match faction_of(world, oid) {
        FACTION_GOOD => Some(cfg.good_base_location),
        FACTION_EVIL => Some(cfg.evil_base_location),
        _ => None,
    }
}

/// `Guard.isAutoAttackable`'s faction arm (and `Player.isAutoAttackable`'s
/// for a guard attacker): with `EnableFactionGuards`, a guard of the other
/// side's clan and a sided player are enemies.
pub(crate) fn guard_is_enemy(world: &World, guard: i32, player: i32) -> bool {
    let cfg = &world.cfg.faction;
    if !cfg.enabled || !cfg.guards_enabled {
        return false;
    }
    let Some(template) = crate::game_loop::npc::npc_template(world, guard) else {
        return false;
    };
    (is_good(world, player) && template.is_clan(&cfg.evil_team_name))
        || (is_evil(world, player) && template.is_clan(&cfg.good_team_name))
}

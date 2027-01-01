use crate::game_loop::space::position::maybe_position;
use crate::game_loop::world::World;

/// A residence destination the player does not have falls through to the town
/// escape.
pub(super) fn escape_to(
    world: &mut World,
    player_oid: i32,
    dest: data::model::skill::effects::EscapeDest,
) {
    use data::model::skill::effects::EscapeDest;

    let flying = world
        .objects
        .get_component::<data::model::Player>(&player_oid)
        .is_some_and(data::model::Player::is_flying);
    if let Some((x, y, z)) = match dest {
        _ if flying => None,
        EscapeDest::Town => None,
        EscapeDest::ClanHall => clan_hall_escape(world, player_oid),
        EscapeDest::Castle => crate::game_loop::death::castle_restart(world, player_oid),
        EscapeDest::Fortress => crate::game_loop::death::fort_restart(world, player_oid),
    } {
        crate::game_loop::space::instances::leave(world, player_oid);
        crate::game_loop::death::teleport_player_scattered(world, player_oid, x, y, z);
        return;
    }

    // Bail before rolling: a caster with no position must not consume a world
    // RNG roll.
    if maybe_position(world, player_oid).is_none() {
        return;
    }
    let pick = if world.cfg.character.random_respawn_in_town {
        world.roll_index(64)
    } else {
        0
    };
    crate::game_loop::death::teleport_to_town(world, player_oid, pick);
}

fn clan_hall_escape(world: &World, player_oid: i32) -> Option<(i32, i32, i32)> {
    let clan_id = world
        .objects
        .get_component::<data::model::Player>(&player_oid)?
        .clan_id;
    if clan_id == 0 {
        return None;
    }
    world
        .clan_halls
        .values()
        .find(|h| h.owner_id == clan_id)
        .map(|h| h.owner_restart)
}

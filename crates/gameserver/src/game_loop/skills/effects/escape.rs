//! The `Escape` effect: where a teleport-out sends the player (town, castle,
//! fortress, clan hall).

use crate::game_loop::space::position::maybe_position;
use crate::game_loop::world::World;

/// `MapRegionManager.getTeleToLocation(player, where)` for the destinations
/// [`SkillEffect::Escape`](data::model::skill::effects::SkillEffect::Escape) can name.
///
/// The structure is Java's, and the important part of it is that the residence
/// branches **fall through**: `getTeleToLocation` only returns early when it
/// resolves a residence, so a Scroll of Escape: Castle used by a clanless
/// player is not a wasted scroll — it is a town escape. Only the *blessed*
/// scrolls refuse, and they refuse in their `OpHome` condition before the
/// effect ever runs.
pub(super) fn escape_to(
    world: &mut World,
    player_oid: i32,
    dest: data::model::skill::effects::EscapeDest,
) {
    use data::model::skill::effects::EscapeDest;

    // `(clan != null) && !isFlyingMounted() && !isFlying()`: a flier skips
    // every residence branch and lands in town.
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
        // `teleToLocation(_escapeType, null)` → `teleToLocation(loc, true,
        // null)`: out of the instance too, the landing scattered.
        crate::game_loop::space::instances::teleport_out_scattered(world, player_oid, x, y, z);
        return;
    }

    // `TeleportWhereType.TOWN`: the enclosing map region's respawn, a random
    // point when `RandomRespawnInTownEnabled`.
    // The position check is `teleport_to_town`'s too, but bailing here keeps a
    // positionless caster from consuming a roll off the world RNG.
    if maybe_position(world, player_oid).is_none() {
        return;
    }
    let pick = if world.cfg.character.random_respawn_in_town {
        world.roll(64) as usize
    } else {
        0
    };
    crate::game_loop::death::teleport_to_town(world, player_oid, pick);
}

/// `ClanHallData.getClanHallByClan(clan).getOwnerLocation()` — the hall's
/// `<ownerRestartPoint>`. `None` (→ town) when the player has no clan or the
/// clan holds no hall.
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

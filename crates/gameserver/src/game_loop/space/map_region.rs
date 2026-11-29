//! `MapRegionData`'s world-side half: `getTeleToLocation`, the nearest town
//! and karma respawns, and the random pick every respawn list goes through.
//!
//! Java picks `Rnd.get(size)` of a list under `RandomRespawnInTownEnabled`
//! and its first entry otherwise, for the map regions and the residence
//! zones alike; [`pick`] is that.
//!
//! Port shape: the instance arm reads the port's instance exit, which knows
//! only Java's `FIXED` and `ORIGIN` types (the `RANDOM`, `TOWN` and `NONE`
//! exits aren't modelled), and reads the origin without removing it. No fort
//! is loaded on Essence, so the fortress arms are left out.

use crate::data::map_region::Loc;
use crate::enums::Race;
use crate::game_loop::helpers;
use crate::model::Player;
use crate::model::siege::SiegeClanType;
use crate::world::World;

/// `TeleportWhereType`, without `FORTRESS`: its one caller, the fortress
/// restart, finds no fort first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TeleportWhereType {
    Castle,
    ClanHall,
    SiegeFlag,
    Town,
}

/// One point of a respawn list: random under `RandomRespawnInTownEnabled`,
/// else the first.
pub(crate) fn pick(world: &mut World, points: &[Loc]) -> Option<Loc> {
    if points.is_empty() {
        return None;
    }
    let index = if world.cfg.character.random_respawn_in_town {
        world.roll(points.len() as i32) as usize
    } else {
        0
    };
    points.get(index).copied()
}

fn race_of(world: &World, oid: i32) -> Option<Race> {
    world
        .objects
        .get_component::<Player>(&oid)
        .map(|p| Race::from_ordinal(p.race).unwrap_or(Race::Human))
}

/// `getNearestTownRespawn(creature)`.
pub(crate) fn nearest_town_respawn(world: &mut World, oid: i32) -> Option<Loc> {
    let pos = crate::game_loop::space::position::maybe_position(world, oid)?;
    let race = race_of(world, oid);
    let points = world
        .data
        .map_region
        .nearest_town_spawn(pos.x, pos.y, pos.z, race)?
        .to_vec();
    pick(world, &points)
}

/// `getNearestKarmaRespawn(player)`.
pub(crate) fn nearest_karma_respawn(world: &mut World, oid: i32) -> Option<Loc> {
    let pos = crate::game_loop::space::position::maybe_position(world, oid)?;
    let race = race_of(world, oid).unwrap_or(Race::Human);
    let flying = world
        .objects
        .get_component::<Player>(&oid)
        .is_some_and(Player::is_flying);
    let points = world
        .data
        .map_region
        .nearest_karma_spawn(pos.x, pos.y, pos.z, race, flying)?
        .to_vec();
    pick(world, &points)
}

/// `CastleManager.getCastle(player)`: the castle whose siege zone holds the
/// player.
fn castle_at(world: &World, oid: i32) -> Option<i32> {
    let pos = crate::game_loop::space::position::maybe_position(world, oid)?;
    world.data.zone_data.siege_castle_at(pos.x, pos.y, pos.z)
}

/// The clan's role in a castle's siege: `checkIsDefender` (the owner
/// included) and `checkIsAttacker`.
pub(crate) fn siege_role(world: &World, castle_id: i32, clan_id: i32) -> (bool, bool) {
    let Some(siege) = world.sieges.get(&castle_id) else {
        return (false, false);
    };
    let role = siege
        .clans
        .iter()
        .find(|c| c.clan_id == clan_id)
        .map(|c| c.kind);
    let defender = world
        .clans
        .get(&clan_id)
        .is_some_and(|c| c.castle_id == castle_id)
        || matches!(role, Some(SiegeClanType::Owner | SiegeClanType::Defender));
    (defender, role == Some(SiegeClanType::Attacker))
}

fn siege_in_progress(world: &World, castle_id: i32) -> bool {
    world.sieges.get(&castle_id).is_some_and(|s| s.in_progress)
}

/// `castle.getResidenceZone()`'s spawn (`getSpawnLoc`), chaotic or other
/// list, each falling back to the spawn list as `ZoneRespawn` does.
fn castle_zone_spawn(world: &mut World, castle_id: i32, list: CastleList) -> Option<Loc> {
    let pts = world.data.castle_restart_points.get(&castle_id)?;
    let chosen = match list {
        CastleList::Chaotic if !pts.chaotic.is_empty() => pts.chaotic.clone(),
        CastleList::Other if !pts.other.is_empty() => pts.other.clone(),
        _ => pts.spawn.clone(),
    };
    pick(world, &chosen)
}

#[derive(Clone, Copy)]
enum CastleList {
    Spawn,
    Chaotic,
    Other,
}

/// `Instance.getExitLocation(player)` on the port's exit model.
fn instance_exit(world: &World, oid: i32) -> Option<Loc> {
    let id = helpers::instance_of(world, oid);
    if id == 0 {
        return None;
    }
    let inst = world.instances.get(id)?;
    match world
        .data
        .instance_templates
        .get(inst.template_id)
        .map(|t| t.exit)
    {
        Some(crate::data::instance_data::ExitType::Fixed(x, y, z)) => Some((x, y, z)),
        _ => inst.members.get(&oid).copied(),
    }
}

/// `MapRegionData.getTeleToLocation(creature, teleportWhere)`.
pub(crate) fn tele_to_location(
    world: &mut World,
    oid: i32,
    where_: TeleportWhereType,
) -> Option<Loc> {
    let Some(player) = world.objects.get_component::<Player>(&oid) else {
        return nearest_town_respawn(world, oid);
    };
    let reputation = player.reputation;
    let flying = player.is_flying();
    let clan = crate::game_loop::clans::clan_of(world, oid);
    if let Some(clan_id) = clan
        && !flying
    {
        match where_ {
            TeleportWhereType::ClanHall => {
                if let Some(h) = world.clan_halls.values().find(|h| h.owner_id == clan_id) {
                    return Some(h.owner_restart);
                }
            }
            TeleportWhereType::Castle => {
                // The owned castle, else the one the player stands in while
                // its siege runs with the clan defending.
                let owned = world
                    .clans
                    .get(&clan_id)
                    .map(|c| c.castle_id)
                    .filter(|&id| id > 0);
                let castle = owned.or_else(|| {
                    castle_at(world, oid).filter(|&id| {
                        siege_in_progress(world, id) && siege_role(world, id, clan_id).0
                    })
                });
                if let Some(castle_id) = castle {
                    let list = if reputation < 0 {
                        CastleList::Chaotic
                    } else {
                        CastleList::Spawn
                    };
                    return castle_zone_spawn(world, castle_id, list);
                }
            }
            TeleportWhereType::SiegeFlag => {
                if let Some(castle_id) = castle_at(world, oid) {
                    if let Some(siege) = world.sieges.get(&castle_id)
                        && siege.in_progress
                        && let Some(flag) = siege.flag_of(clan_id)
                    {
                        return crate::game_loop::space::position::pos_of(world, flag);
                    }
                } else if let Some(flag) =
                    crate::game_loop::siege::orc_fortress::flag_here(world, oid, clan_id)
                {
                    return crate::game_loop::space::position::pos_of(world, flag);
                }
            }
            TeleportWhereType::Town => {}
        }
    }
    if let Some(exit) = crate::game_loop::space::timed_hunting::current_zone(world, oid)
        .and_then(|z| z.exit_location)
    {
        return Some(exit);
    }
    if reputation < 0 {
        return nearest_karma_respawn(world, oid);
    }
    if let (Some(castle_id), Some(clan_id)) = (castle_at(world, oid), clan)
        && siege_in_progress(world, castle_id)
    {
        let (defender, attacker) = siege_role(world, castle_id, clan_id);
        if defender || attacker {
            return castle_zone_spawn(world, castle_id, CastleList::Other);
        }
    }
    if let Some(exit) = instance_exit(world, oid) {
        return Some(exit);
    }
    if let Some(base) = crate::game_loop::character::faction::base_location(world, oid) {
        return Some(base);
    }
    nearest_town_respawn(world, oid)
}

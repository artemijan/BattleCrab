use super::do_revive;
use crate::game_loop::clans::clan_of;
use crate::game_loop::helpers;
use crate::game_loop::net::broadcast;
use crate::game_loop::space::position;
use crate::game_loop::space::position::maybe_position;

use crate::model::Player;
use crate::model::components::space::Position;
use crate::model::components::stats::Vitals;
use crate::network::client_packets as cp;
use crate::network::server_packets;
use crate::world::World;

/// `RequestRestartPoint.portPlayer` case 27: where a jailed corpse gets up.
const JAIL_RESTART_LOC: (i32, i32, i32) = (-114356, -249645, -2984);

/// Port of `clientpackets/RequestRestartPoint`: pick the respawn point for the
/// requested restart type — the clan hall, the siege "to castle"/"to fortress"/
/// "to siege HQ" cases, else the town respawn — and start the teleport; the
/// revive itself lands on `Appearing`.
///
/// As in Java's `portPlayer`, a restart type the player has no right to (no
/// clan hall, no castle, no fortress, no siege camp) does nothing; only the
/// default case is the town. The teleport carries a null instance, so dying
/// inside an instance and going to the village leaves it, and it scatters
/// the landing (`teleToLocation(loc, true, instance)`).
pub(crate) fn handle_request_restart_point(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(pkt) = cp::combat::RequestRestartPoint::read(body) else {
        return;
    };
    let Some(object_id) = world.player_oid(client_id) else {
        return;
    };
    let dead = world
        .objects
        .get_component::<Vitals>(&object_id)
        .is_some_and(|v| v.dead);
    if !dead
        || maybe_position(world, object_id).is_none()
        || crate::game_loop::events::holds_fallen(world, object_id)
    {
        return;
    }
    // An attacker who fell on a running siege waits `AttackerRespawn`
    // (`ThreadPool.schedule(new DeathTask(player), delay)`).
    let delay = world.data.siege_settings.attacker_respawn;
    if delay > 0 && attacks_castle_here(world, object_id) {
        world.scheduler.schedule(
            world.tick + crate::model::ticks::ms_to_ticks(delay as u64).max(1),
            crate::scheduler::ScheduledTask::AttackerRespawn {
                client_id,
                player_oid: object_id,
                point_type: pkt.point_type,
            },
        );
        helpers::send_text(
            world,
            object_id,
            &format!("You will be re-spawned in {} seconds", delay / 1000),
        );
        return;
    }
    port_player(world, client_id, object_id, pkt.point_type);
}

/// `RequestRestartPoint`'s `DeathTask`: the delayed attacker restart. Java
/// runs `portPlayer` without asking again whether they are still dead.
pub(crate) fn handle_attacker_respawn(
    world: &mut World,
    client_id: u32,
    player_oid: i32,
    point_type: i32,
) {
    if world.player_oid(client_id) != Some(player_oid) {
        return;
    }
    port_player(world, client_id, player_oid, point_type);
}

/// `RequestRestartPoint.portPlayer`.
fn port_player(world: &mut World, client_id: u32, object_id: i32, point_type: i32) {
    // "force jail"
    let jailed = world
        .objects
        .get_component::<Player>(&object_id)
        .is_some_and(|p| p.jailed);
    let point_type = if jailed { 27 } else { point_type };
    if point_type == 5 {
        fixed_restart(world, client_id, object_id);
        return;
    }
    let pick = if world.cfg.character.random_respawn_in_town {
        world.roll(64) as usize
    } else {
        0
    };
    let loc = match point_type {
        // "to clanhall": the clan's hall, and the EXP_RESTORE function's
        // share of the exp the death cost.
        1 => {
            let Some(loc) = clanhall_restart_location(world, object_id, point_type) else {
                tracing::warn!(
                    "Player [{}] called RestartPointPacket - To Clanhall and he doesn't have Clanhall!",
                    helpers::player_name_or_empty(world, object_id)
                );
                return;
            };
            restore_clanhall_exp(world, object_id);
            // `getTeleToLocation(CLANHALL)` skips the hall for a flier and
            // falls through to the town (round 23).
            let flying = world
                .objects
                .get_component::<Player>(&object_id)
                .is_some_and(|p| p.is_flying());
            if flying {
                town_location(world, object_id, pick)
            } else {
                Some(loc)
            }
        }
        // "to castle": to whoever attacks the castle they fell at, the town.
        // The clan's own castle gives its exp back either way.
        2 => {
            let loc = if attacks_castle_here(world, object_id) {
                town_location(world, object_id, pick)
            } else {
                let Some(loc) = castle_restart(world, object_id) else {
                    return;
                };
                Some(loc)
            };
            restore_castle_exp(world, object_id);
            loc
        }
        // "to fortress"
        3 => {
            let Some(loc) = fort_restart(world, object_id) else {
                tracing::warn!(
                    "Player [{}] called RestartPointPacket - To Fortress and he doesn't have Fortress!",
                    helpers::player_name_or_empty(world, object_id)
                );
                return;
            };
            restore_fort_exp(world, object_id);
            Some(loc)
        }
        // "to siege HQ"
        4 => {
            let Some(loc) = camp_restart(world, object_id) else {
                tracing::warn!(
                    "Player [{}] called RestartPointPacket - To Siege HQ and he doesn't have Siege HQ!",
                    helpers::player_name_or_empty(world, object_id)
                );
                return;
            };
            Some(loc)
        }
        // Agathion resurrection and Adventurer's Song: nothing in Java either.
        6 | 7 => None,
        // "to jail"; only the forced case gets here with the flag set.
        27 => jailed.then_some(JAIL_RESTART_LOC),
        _ => town_location(world, object_id, pick),
    };
    let Some((x, y, z)) = loc else {
        return;
    };
    if let Some(p) = world.objects.get_component_mut::<Player>(&object_id) {
        p.pending_revive = true;
    }
    // `player.teleToLocation(loc, true, null)`.
    crate::game_loop::space::instances::leave(world, object_id);
    teleport_player_scattered(world, object_id, x, y, z);
}

/// The tail of `MapRegionData.getTeleToLocation`, which every
/// `TeleportWhereType` falls through to and `TOWN` starts at:
///
/// 1. negative reputation — the region's chaotic respawn
///    (`getNearestKarmaRespawn`);
/// 2. a member of a clan that attacks or defends the castle they stand at,
///    while its siege runs — the residence zone's `getOtherSpawnLoc()`;
/// 3. inside an instance — its exit location;
/// 4. with `EnableFactionSystem` and `RespawnAtFactionBase` (the system is
///    off on the dist), a player of a side — its base;
/// 5. the region's town respawn.
///
/// `pick` chooses among the points of whichever list answers (the caller
/// rolls it). `None` without a position or when the region has no point.
pub(crate) fn town_location(
    world: &World,
    player_oid: i32,
    pick: usize,
) -> Option<(i32, i32, i32)> {
    let pos = maybe_position(world, player_oid)?;
    let race = helpers::player_race_or_human(world, player_oid);
    if world
        .objects
        .get_component::<Player>(&player_oid)
        .is_some_and(|p| p.reputation < 0)
    {
        return world
            .data
            .map_region
            .chaotic_respawn(pos.x, pos.y, pos.z, race, pick);
    }
    let clan_id = clan_of(world, player_oid).unwrap_or(0);
    if let Some(castle_id) = world.data.zone_data.siege_castle_at(pos.x, pos.y, pos.z)
        && world
            .sieges
            .get(&castle_id)
            .is_some_and(|s| s.in_progress && (s.is_defender(clan_id) || s.is_attacker(clan_id)))
        && let Some(points) = world.data.residence_restart_points.get(&castle_id)
    {
        // `getOtherSpawnLoc()` answers with `getSpawnLoc()` when the zone
        // lists no other point.
        let list = if points.other.is_empty() {
            &points.spawn
        } else {
            &points.other
        };
        if !list.is_empty() {
            return Some(list[pick % list.len()]);
        }
    }
    if let Some(loc) = crate::game_loop::space::instances::exit_location(world, player_oid) {
        return Some(loc);
    }
    if let Some(loc) = crate::game_loop::character::good_evil::base_location(world, player_oid) {
        return Some(loc);
    }
    world
        .data
        .map_region
        .town_respawn(pos.x, pos.y, pos.z, race, pick)
}

/// Java `RequestRestartPoint.portPlayer` case 1 ("to clanhall"): a player whose
/// clan owns a hall respawns at the hall's owner-restart point
/// (`MapRegionManager.getTeleToLocation(CLANHALL)`, which is the hall's
/// `ownerRestartPoint`). `None` for any other restart type, a clanless player,
/// The items `ItemContainer.haveItemForSelfResurrection` finds (the three
/// templates with `allow_self_resurrection`), in the order
/// `RequestRestartPoint` tries to spend them: Feather of Blessing, its event
/// twin, the Phoenix Feather.
const SELF_RESURRECTION_ITEMS: [i32; 3] = [10649, 13300, 13128];

fn has_self_resurrection_item(world: &World, player_oid: i32) -> bool {
    SELF_RESURRECTION_ITEMS
        .iter()
        .any(|&id| crate::game_loop::character::inventory::count_of(world, player_oid, id) > 0)
}

/// `RequestRestartPoint.portPlayer` case 5, "Fixed": a GM, or a player who
/// spends a feather, rises where they fell with all the lost XP back
/// (`doRevive(100.00)`).
fn fixed_restart(world: &mut World, client_id: u32, object_id: i32) {
    let gm = helpers::is_gm(world, object_id);
    if !gm && !has_self_resurrection_item(world, object_id) {
        tracing::warn!(
            "Player [{}] called RestartPointPacket - Fixed and he isn't festival participant!",
            helpers::player_name_or_empty(world, object_id)
        );
        return;
    }
    let paid = gm
        || SELF_RESURRECTION_ITEMS.iter().any(|&id| {
            crate::game_loop::character::inventory::take_items(world, client_id, object_id, id, 1)
        });
    if !paid {
        return;
    }
    super::resurrect::do_revive_power(world, object_id, 100.0);
}

/// Java `Die`'s constructor: which restart buttons this corpse is offered.
///
/// **The client only sends a `RequestRestartPoint` for a button it was told
/// exists**, so these flags are what makes `clanhall_restart_location` and
/// the siege restarts reachable at all — both were fully implemented and
/// entirely unreachable, because every flag here was a hard-coded 0.
///
/// `to_village` is `canRevive() && !isPendingRevive()`. `isPendingRevive()`
/// is the corpse waiting for its restart teleport to land (`pending_revive`),
/// not a resurrection somebody proposed: a corpse with a dialog on screen —
/// Charm of Courage's and Salvation's own are sent before this packet — still
/// gets the button. `canRevive()` is false only in a match that raises its
/// own fallen.
pub(crate) fn die_options(world: &World, player_oid: i32) -> server_packets::DieOptions {
    use crate::model::siege::SiegeClanType;
    let mut opts = server_packets::DieOptions {
        to_village: world
            .objects
            .get_component::<Player>(&player_oid)
            .is_some_and(|p| !p.pending_revive)
            && !crate::game_loop::events::holds_fallen(world, player_oid),
        use_feather: world
            .objects
            .get_component::<Player>(&player_oid)
            .is_some_and(|p| p.access_level_def(&world.data).allow_fixed_res)
            || has_self_resurrection_item(world, player_oid),
        ..Default::default()
    };
    let Some(clan_id) = clan_of(world, player_oid) else {
        return opts;
    };
    opts.to_clan_hall = world.clan_halls.values().any(|h| h.owner_id == clan_id);
    opts.to_castle = world.clans.get(&clan_id).is_some_and(|c| c.castle_id > 0);
    opts.to_fortress = crate::game_loop::fort::fort_of(world, clan_id) > 0;

    // The siege half needs the corpse to be standing on a battlefield.
    let Some(castle_id) = crate::game_loop::combat::pvp::active_siege_residence(world, player_oid)
    else {
        return opts;
    };
    let Some(siege) = world.sieges.get(&castle_id) else {
        return opts;
    };
    let role = siege
        .clans
        .iter()
        .find(|c| c.clan_id == clan_id)
        .map(|c| c.kind);
    let is_castle_defence = role != Some(SiegeClanType::Attacker)
        && (siege.is_defender(clan_id)
            || world
                .clans
                .get(&clan_id)
                .is_some_and(|c| c.castle_id == castle_id));
    // `_toCastle = (clan.getCastleId() > 0) || isInCastleDefense` — a defender
    // gets the button even for a castle they do not own.
    if crate::data::zone_data::is_fort(castle_id) {
        opts.to_fortress |= is_castle_defence;
    } else {
        opts.to_castle |= is_castle_defence;
    }
    // `_toOutpost` needs an attacker **with a flag still standing**: Java reads
    // `!siegeClan.getFlag().isEmpty()`, so a razed base camp removes the button
    // rather than offering a respawn that would fail.
    opts.to_outpost = role == Some(SiegeClanType::Attacker)
        && !is_castle_defence
        && siege.flag_of(clan_id).is_some();
    opts
}

/// or a clan that owns no hall.
fn clanhall_restart_location(
    world: &World,
    player_oid: i32,
    point_type: i32,
) -> Option<(i32, i32, i32)> {
    if point_type != 1 {
        return None;
    }
    let clan_id = clan_of(world, player_oid)?;
    world
        .clan_halls
        .values()
        .find(|h| h.owner_id == clan_id)
        .map(|h| h.owner_restart)
}

/// Java `Player.restoreExp`: when respawning at the clan hall, the hall's
/// EXP_RESTORE function (if bought) restores that percentage of the exp the
/// death penalty cost. The port pre-computes the lost amount into
/// `lost_exp_on_death` (as the resurrection path does), so this reads it
/// directly rather than `_expBeforeDeath - getExp()`.
fn restore_clanhall_exp(world: &mut World, player_oid: i32) {
    let Some(clan_id) = clan_of(world, player_oid) else {
        return;
    };
    let Some(hall_id) = world
        .clan_halls
        .values()
        .find(|h| h.owner_id == clan_id)
        .map(|h| h.id)
    else {
        return;
    };
    let Some(percent) = crate::game_loop::clans::hall_function::active_function_value(
        world,
        hall_id,
        "EXP_RESTORE",
    ) else {
        return;
    };
    restore_lost_exp(world, player_oid, percent);
}

/// The fortress' `FUNC_RESTORE_EXP`, the twin of [`restore_castle_exp`].
fn restore_fort_exp(world: &mut World, player_oid: i32) {
    let percent = clan_of(world, player_oid)
        .map(|clan| crate::game_loop::fort::fort_of(world, clan))
        .and_then(|id| world.forts.get(&id))
        .and_then(|f| {
            f.functions
                .get(&crate::game_loop::fort::console::FUNC_RESTORE_EXP)
        })
        .map(|f| f64::from(f.level));
    if let Some(percent) = percent {
        restore_lost_exp(world, player_oid, percent);
    }
}

/// Give back `percent` of the exp lost on the last death and push the new total
/// to the client — Java `Player.restoreExp(percent)`. A no-op when nothing was
/// lost.
///
/// Shared by the clan-hall `EXP_RESTORE` function and the castle
/// `FUNC_RESTORE_EXP` one, which differ only in where the percent comes from.
fn restore_lost_exp(world: &mut World, player_oid: i32, percent: f64) {
    let Some(restored) = world
        .objects
        .get_component_mut::<Player>(&player_oid)
        .and_then(|p| super::resurrect::take_lost_exp(p, percent))
    else {
        return;
    };
    super::progression::add_exp(world, player_oid, restored);
}

/// Java `Player.restoreExp` off the castle's `FUNC_RESTORE_EXP` (the levels
/// are the restore *percent*, 45 or 50 on this dist) — the castle twin of
/// [`restore_clanhall_exp`].
fn restore_castle_exp(world: &mut World, player_oid: i32) {
    let Some(clan_id) = clan_of(world, player_oid) else {
        return;
    };
    let Some(castle_id) = world
        .clans
        .get(&clan_id)
        .map(|c| c.castle_id)
        .filter(|&id| id > 0)
    else {
        return;
    };
    let Some(func) = crate::game_loop::siege::treasury::castle_function(
        world,
        castle_id,
        crate::model::castle::FUNC_RESTORE_EXP,
    ) else {
        return;
    };
    let percent = f64::from(func.level);
    restore_lost_exp(world, player_oid, percent);
}

/// Whether the player's clan attacks the castle they stand at.
fn attacks_castle_here(world: &World, player_oid: i32) -> bool {
    let clan_id = clan_of(world, player_oid).unwrap_or(0);
    maybe_position(world, player_oid)
        .and_then(|p| world.data.zone_data.siege_castle_at(p.x, p.y, p.z))
        .and_then(|id| world.sieges.get(&id))
        .is_some_and(|s| s.in_progress && s.is_attacker(clan_id))
}

/// `getTeleToLocation(player, CASTLE)`: the clan's own castle, or the one
/// they stand at and defend. `None` (→ town) for everyone else.
///
/// Not gated on the control-tower count, which has no respawn outcome (see
/// `Siege.control_tower_count`).
pub(crate) fn castle_restart(world: &mut World, player_oid: i32) -> Option<(i32, i32, i32)> {
    let clan_id = clan_of(world, player_oid)?;
    let owned = world.clans.get(&clan_id).map_or(0, |c| c.castle_id);
    let castle_id = if owned > 0 {
        owned
    } else {
        let p = maybe_position(world, player_oid)?;
        let id = world.data.zone_data.siege_castle_at(p.x, p.y, p.z)?;
        let siege = world.sieges.get(&id)?;
        (siege.in_progress && siege.is_defender(clan_id)).then_some(id)?
    };
    residence_point(world, player_oid, castle_id)
}

/// `getTeleToLocation(player, FORTRESS)`: the clan's fortress.
pub(crate) fn fort_restart(world: &mut World, player_oid: i32) -> Option<(i32, i32, i32)> {
    let clan_id = clan_of(world, player_oid)?;
    let fort_id = crate::game_loop::fort::fort_of(world, clan_id);
    (fort_id != 0).then_some(())?;
    residence_point(world, player_oid, fort_id)
}

/// The residence zone's `getSpawnLoc()`, or `getChaoticSpawnLoc()` for a
/// player with negative reputation.
fn residence_point(
    world: &mut World,
    player_oid: i32,
    residence_id: i32,
) -> Option<(i32, i32, i32)> {
    let chaotic = world
        .objects
        .get_component::<Player>(&player_oid)
        .is_some_and(|p| p.reputation < 0);
    let pick = if world.cfg.character.random_respawn_in_town {
        world.roll(64) as usize
    } else {
        0
    };
    world
        .data
        .residence_restart_points
        .get(&residence_id)?
        .pick(chaotic, pick)
}

/// `getTeleToLocation(player, SIEGEFLAG)`: an attacker's camp, if one stands.
pub(crate) fn camp_restart(world: &World, player_oid: i32) -> Option<(i32, i32, i32)> {
    let clan_id = clan_of(world, player_oid)?;
    let id = crate::game_loop::combat::pvp::active_siege_residence(world, player_oid)?;
    let siege = world.sieges.get(&id)?;
    let camp = siege
        .is_attacker(clan_id)
        .then(|| siege.flag_of(clan_id))??;
    position::pos_of(world, camp)
}

/// `teleToLocation(TeleportWhereType.SIEGEFLAG)`: an attacker standing on a
/// running siege goes to its clan's headquarters, anyone without one to
/// [`teleport_to_town`]. Scattered like every typed teleport.
pub(crate) fn teleport_to_siege_flag(world: &mut World, player_oid: i32) {
    match camp_restart(world, player_oid) {
        Some((x, y, z)) => teleport_player_scattered(world, player_oid, x, y, z),
        None => teleport_to_town(world, player_oid, 0),
    }
}

/// Java's `Creature.teleToLocation(ILocational)` overload — send `subject` to
/// wherever `anchor` currently stands.
///
/// "Teleport to another object" was open-coded at six sites, each re-reading
/// `Position` and unpacking the same `x, y, z` triple by hand. The returned
/// `bool` is what the cursed-weapon `//gocw` branches need: they try the holder,
/// then the dropped item, and fall through to a "not in the World" message only
/// if neither had a position — a plain no-op helper could not express that.
///
/// Note this reads the anchor's position *per call*. Callers that recall a whole
/// group to one spot (party recall, `//recall_all`) deliberately read it once up
/// front instead, so every member lands on the same coordinates even if the
/// anchor were to move mid-loop.
pub(crate) fn teleport_to_object(world: &mut World, subject: i32, anchor: i32) -> bool {
    let Some(pos) = maybe_position(world, anchor) else {
        return false;
    };
    teleport_player(world, subject, pos.x, pos.y, pos.z);
    true
}

/// `MapRegionData.getTeleToLocation(player, TeleportWhereType.TOWN)` plus the
/// teleport — the whole "send them back to town" step: the chaotic respawn for
/// a player with negative reputation, the far town for a siege participant,
/// the exit of the instance they are in, else the respawn of the region they
/// stand in for their own race ([`town_location`]). `pick` chooses among the
/// points (the caller rolls it; see [`MapRegion::town_respawn`]).
///
/// The player leaves the instance they are in. Java's `Escape` effect and
/// `Instance.ejectPlayer` pass the null instance that does it; a plain
/// `teleToLocation(TeleportWhereType.TOWN)` keeps the instance and lands the
/// player in an empty copy of the town, a Java bug fixed here.
///
/// The landing is scattered, as every `teleToLocation(TeleportWhereType)` is
/// ([`teleport_player_scattered`]).
///
/// A no-op when the player has no position or the region has no respawn entry,
/// which is the same "leave them put" the open-coded sites all spelled out.
///
/// [`MapRegion::town_respawn`]: crate::data::map_region::MapRegion::town_respawn
pub(crate) fn teleport_to_town(world: &mut World, player_oid: i32, pick: usize) {
    let Some((x, y, z)) = town_location(world, player_oid, pick) else {
        return;
    };
    crate::game_loop::space::instances::leave(world, player_oid);
    // `teleToLocation(getTeleToLocation(this, where), true, instance)`: the
    // arrival is scattered by `MaxOffsetOnTeleport`.
    teleport_player_scattered(world, player_oid, x, y, z);
}

/// `Creature.teleToLocation`: stop moving, vanish from the old neighborhood
/// (`decayMe` → `DeleteObject`), push the new position, and wait for the
/// client's `Appearing` before becoming visible again.
/// `teleToLocation(x, y, z, heading, randomOffset = true)` — the scattering
/// flavour, for the handful of callers that ask not to stack arrivals on one
/// tile. Everything else must use [`teleport_player`], which lands exactly.
pub(crate) fn teleport_player_scattered(
    world: &mut World,
    player_oid: i32,
    x: i32,
    y: i32,
    z: i32,
) {
    let flying = world
        .objects
        .get_component::<Player>(&player_oid)
        .is_some_and(|p| p.is_flying());
    let (x, y, z) = scattered_spot(world, player_oid, (x, y, z), flying);
    teleport_player(world, player_oid, x, y, z);
}

/// `teleToLocation(loc, randomOffset)` with an explicit offset — the
/// `ResidenceTeleportZone` oust's 200.
pub(crate) fn teleport_player_offset(
    world: &mut World,
    player_oid: i32,
    (x, y, z): (i32, i32, i32),
    offset: i32,
) {
    let flying = world
        .objects
        .get_component::<Player>(&player_oid)
        .is_some_and(|p| p.is_flying());
    let (x, y, z) = scattered_spot_by(world, player_oid, (x, y, z), flying, offset);
    teleport_player(world, player_oid, x, y, z);
}

/// `teleToLocation(x, y, z, heading, randomOffset, instance)`'s scatter:
/// `Rnd.get(-o, o)` on x and y, re-rolled (up to 100 times) while the spot is
/// within `min(collisionRadius·2, o)` of the point or the point cannot see or
/// walk to it, then — unless flying — clamped by `getValidLocation`. Java
/// runs the block when `OffsetOnTeleportEnabled` is on or the offset is above
/// 0, so with the flag on an offset of 0 still spends its two rolls and lands
/// on `getValidLocation`'s floor; with it off, the point itself.
pub(crate) fn scattered_spot(
    world: &World,
    oid: i32,
    (x0, y0, z): (i32, i32, i32),
    flying: bool,
) -> (i32, i32, i32) {
    scattered_spot_by(
        world,
        oid,
        (x0, y0, z),
        flying,
        world.cfg.character.teleport_offset(),
    )
}

/// [`scattered_spot_by`] for the tests: the int-offset overload's spot.
#[cfg(test)]
pub(crate) fn teleport_offset_spot_for_test(
    world: &World,
    oid: i32,
    point: (i32, i32, i32),
    offset: i32,
) -> (i32, i32, i32) {
    scattered_spot_by(world, oid, point, false, offset)
}

/// [`scattered_spot`] with the offset given.
fn scattered_spot_by(
    world: &World,
    oid: i32,
    (x0, y0, z): (i32, i32, i32),
    flying: bool,
    offset: i32,
) -> (i32, i32, i32) {
    if !world.cfg.character.offset_on_teleport_enabled && offset <= 0 {
        return (x0, y0, z);
    }
    let offset = offset.max(0);
    let span = offset * 2 + 1;
    let collision = crate::game_loop::combat::combatant(world, oid)
        .map_or(0.0, |c| c.collision_radius * 2.0)
        .min(f64::from(offset));
    let geo = world.geo_of(oid);
    let roll = || {
        (
            x0 - offset + world.roll(span),
            y0 - offset + world.roll(span),
        )
    };
    let unfit = |(x, y): (i32, i32)| {
        f64::from(x - x0).hypot(f64::from(y - y0)) < collision
            || !geo.can_see_target(x0, y0, z, x, y, z)
            || !geo.can_move_to_target(x0, y0, z, x, y, z)
    };
    let mut spot = roll();
    let mut count = 0;
    while count < 100 && unfit(spot) {
        spot = roll();
        count += 1;
    }
    if flying {
        (spot.0, spot.1, z)
    } else {
        geo.get_valid_location(x0, y0, z, spot.0, spot.1, z)
    }
}

pub(crate) fn teleport_player(world: &mut World, player_oid: i32, x: i32, y: i32, z: i32) {
    teleport_player_headed(world, player_oid, x, y, z, 0);
}

/// `teleToLocation(x, y, z, heading)` / `teleToLocation(Location)` with the
/// location's heading: `TeleportToLocation` carries `heading`, and a non-zero
/// one becomes the player's own after the move (`setHeading`, skipped for 0,
/// so [`teleport_player`]'s 0 keeps the current facing).
pub(crate) fn teleport_player_headed(
    world: &mut World,
    player_oid: i32,
    x: i32,
    y: i32,
    z: i32,
    heading: i32,
) {
    let Some(pending_revive) = world
        .objects
        .get_component::<Player>(&player_oid)
        .map(|p| p.pending_revive)
    else {
        return;
    };
    // "Prepare creature for teleport": `if (_isPendingRevive) doRevive()` —
    // a corpse the restart point raised gets up where it lay, before the
    // teleport (the onlookers there see the Revive).
    if pending_revive && helpers::is_dead(world, player_oid) {
        do_revive(world, player_oid);
    }
    // `if ((_vehicle != null) && !_vehicle.isTeleporting()) setVehicle(null)`:
    // a rider teleported by anything but their own ship's jump is off it.
    if let Some(v) = world
        .objects
        .get_component::<crate::model::boat::InVehicle>(&player_oid)
        .map(|v| v.boat_object_id)
        && !crate::game_loop::space::airships::is_teleporting(world, v)
    {
        world
            .objects
            .remove_component::<crate::model::boat::InVehicle>(&player_oid);
    }
    // Java grounds the z on the geodata (`GeoEngine.getHeight`) unless the
    // creature is flying, and then lifts it "a bit" (`z += 5`).
    let flying = world
        .objects
        .get_component::<Player>(&player_oid)
        .is_some_and(|p| p.is_flying());
    let z = if flying {
        z
    } else {
        world.geo.get_height(x, y, z)
    } + 5;
    // Nothing held back is dropped up front: `abortCast()` clears
    // `_queuedSkill` only when it aborted a cast (whose `stopCasting` has
    // already replayed it), `setIntention(ACTIVE)` forgets only a held-back
    // move (`set_player_idle_intention`), and a held-back equip
    // (`NextAction(FINISH_CASTING, CAST)`, or the swing-end task) survives
    // both. A skill queued mid-swing or behind a cast that goes on is kept.
    // The rest of `teleToLocation`'s prologue, in Java's order: cancel the
    // client's pending action, `abortCast()`, then `setTarget(null)` — all
    // before `decayMe`. The abort is what tells the client to stop drawing
    // the cast animation; a skill that teleports on landing (`/unstuck`'s
    // Escape, Recall) would otherwise leave the FX playing at the destination
    // for the client's own skill duration.
    // Java sends one `ActionFailed` per casting bar (NORMAL, NORMAL_SECOND),
    // then `if (isMoving()) stopMove(null)` — the onlookers see the walk stop.
    helpers::send_to_player(world, player_oid, server_packets::action_failed());
    helpers::send_to_player(world, player_oid, server_packets::action_failed_bar(1));
    position::stop_movement(world, player_oid);
    crate::game_loop::skills::cast::abort_cast_when_untargeted(world, player_oid);
    // F47: a summoner's Clone Attack clones do not follow a teleport.
    crate::game_loop::npc::doppelganger::remove_all_of(world, player_oid);
    crate::game_loop::combat::target::drop_target_notify(world, player_oid);
    // `getAI().setIntention(ACTIVE)` after `setTeleporting(true)`: IDLE for a
    // player — the intention goes and a follow (an attack chase's too) stops.
    crate::game_loop::combat::set_player_idle_intention(world, player_oid);
    if !world.objects.has_component::<Position>(&player_oid) {
        return;
    }
    if let Some(p) = world.objects.get_component_mut::<Player>(&player_oid) {
        p.teleporting = true;
    }
    // Java `Player.setTeleporting(true)` arms the watchdog here.
    arm_teleport_watchdog(world, player_oid);
    // `decayMe`: DeleteObject to everyone who could see the old position
    // (also drops their dangling targets) — before the teleport packet, as
    // in Java.
    crate::game_loop::space::visibility::on_leave_world(world, player_oid);
    crate::game_loop::quests::dispatch::forget_seen_creature(world, player_oid);
    // `new TeleportToLocation(this, x, y, z, heading)` carries the call's
    // heading (0 for a plain `teleToLocation(x, y, z)`).
    broadcast::broadcast_including_self(
        world,
        player_oid,
        &server_packets::teleport_to_location(player_oid, x, y, z, heading),
    );
    position::set_position(world, player_oid, (x, y, z));
    // "Also adjust heading": `if (heading != 0) setHeading(heading)`.
    if heading != 0
        && let Some(pos) = world.objects.get_component_mut::<Position>(&player_oid)
    {
        pos.heading = heading;
    }
    let heading = world
        .objects
        .get_component::<Position>(&player_oid)
        .map_or(0, |p| p.heading);
    // Through `World`, not the component directly, so `player_regions` moves
    // with the cell (an untracked teleport would leave the player receiving
    // broadcasts for the region they left).
    world.set_player_region(player_oid, crate::model::region::region_of(x, y, z));
    // "Send teleport finished packet to player" (Java, right after `setXYZ`):
    // the client sits on the black loading screen until this arrives, then
    // loads the destination and answers with `Appearing`.
    helpers::send_to_player(
        world,
        player_oid,
        server_packets::ex_teleport_to_location_activate(player_oid, x, y, z, heading),
    );
    // Java: `if (!isPlayer() || client.isDetached()) onTeleported()` — with no
    // client to answer `Appearing`, the teleport is completed inline. Offline
    // traders are the case that reaches this, and without it they stay
    // `teleporting` for ever: the flag gates position validation and the
    // watchdog cannot clear it either, so a GM-teleported shop was left in a
    // state nothing could resolve short of a relog.
    if helpers::client_for_player(world, player_oid).is_none() {
        on_teleported(world, None, player_oid);
    }
    // `teleToLocation`'s last line, `revalidateZone(true)`: the destination's
    // zones apply at once, not only when the client's `Appearing` comes back.
    crate::game_loop::space::zones::revalidate_zone(world, player_oid, true);
}

/// Port of `clientpackets/Appearing`: the client finished loading after a
/// teleport — `onTeleported` (spawnMe → mutual CharInfo/NpcInfo, pending
/// revive resolves, fresh `UserInfo`). Java's `updateUserInfo()` runs whether
/// or not a teleport was pending, so a stray `Appearing` still gets its
/// `UserInfo`; `on_teleported` sends it on the teleport path.
pub(crate) fn handle_appearing(world: &mut World, client_id: u32) {
    let Some(object_id) = world.player_oid(client_id) else {
        return;
    };
    if !world
        .objects
        .get_component::<Player>(&object_id)
        .is_some_and(|p| p.teleporting)
    {
        if let Some(pkt) =
            crate::game_loop::character::player_info::user_info_packet(world, object_id)
        {
            helpers::send_to_client(world, client_id, pkt);
        }
        return;
    }
    on_teleported(world, Some(client_id), object_id);
}

/// `Creature.onTeleported` + `Player.onTeleported`: leave the teleporting
/// state, become visible again at the destination, and refresh the client.
///
/// Split out of [`handle_appearing`] because the client's packet is not the
/// only way in — [`teleport_watchdog_tick`] calls this too when the client
/// never answers, exactly as Java's `TeleportWatchdogTask` calls the same
/// `onTeleported`. The caller has already checked `teleporting`.
/// `Player.onTeleported`. `client_id` is `None` for a **detached** character —
/// an unattended shop — which Java reaches through the `isDetached()` branch
/// above rather than through `Appearing`.
///
/// The client-facing halves (the visibility exchange and the fresh `UserInfo`)
/// are skipped in that case because there is no session to send to. Onlookers
/// still learn about the move: `set_player_region` has already re-indexed the
/// shop, and every other player's visibility scan reads that index — which is
/// why offline traders are indexed there in the first place.
fn on_teleported(world: &mut World, client_id: Option<u32>, object_id: i32) {
    // Java `setTeleporting(false)` — which also cancels the watchdog.
    world.teleport_watchdog_due.remove(&object_id);
    if let Some(p) = world.objects.get_component_mut::<Player>(&object_id) {
        p.teleporting = false;
    }
    if world
        .objects
        .get_component::<Player>(&object_id)
        .is_some_and(|p| p.pending_revive)
    {
        do_revive(world, object_id);
    }
    // `spawnMe(getX(), getY(), getZ())` pulls a teleport point past a map
    // edge back inside before the object is shown there.
    if let Some((x, y, z)) = crate::game_loop::space::position::pos_of(world, object_id) {
        let (px, py) = crate::model::region::pull_inside_world(x, y);
        if (px, py) != (x, y) {
            position::set_position(world, object_id, (px, py, z));
            world.set_player_region(object_id, crate::model::region::region_of(px, py, z));
        }
    }
    // `spawnMe`-equivalent visibility exchange at the new position.
    if let Some(cid) = client_id {
        crate::game_loop::space::visibility::on_enter_world(world, cid, object_id);
    }
    crate::game_loop::servitor::tamed_beast::despawn_owned_beasts(world, object_id);
    // "Update last player position upon teleport", unless aboard an airship.
    if !crate::game_loop::space::airships::in_air_ship(world, object_id)
        && let Some(pos) = crate::game_loop::space::position::pos_of(world, object_id)
        && let Some(p) = world.objects.get_component_mut::<Player>(&object_id)
    {
        p.last_server_position = pos;
    }
    // Java `onTeleported` → `revalidateZone(true)`. Runs for a detached
    // character too: the destination's zone membership is what later decides
    // whether the shop is still allowed to be there.
    crate::game_loop::space::zones::revalidate_zone(world, object_id, true);
    crate::game_loop::olympiad::stadium::on_arrival(world, object_id);
    // `checkItemRestriction()`, immediately after the revalidation Java pairs
    // it with: this is how the zone- and instance-gated items come off when a
    // teleport takes the wearer out of the place that allowed them.
    crate::game_loop::items::check_item_restriction(world, object_id);
    crate::game_loop::combat::spawn_protection::arm_teleport(world, object_id);
    // "Modify the position of the pet if necessary": the pet and every
    // servitor arrive with their owner.
    crate::game_loop::servitor::on_owner_teleported(world, object_id);
    // "Show movie if available": a movie started while teleporting
    // (`playMovie` holds it back then) plays on arrival; one already running
    // is sent again.
    if let (Some(cid), Some(movie_id)) = (
        client_id,
        world
            .objects
            .get_component::<crate::model::components::space::InMovie>(&object_id)
            .map(|m| m.movie_id),
    ) {
        helpers::send_to_client(
            world,
            cid,
            crate::network::enter_world::ex_start_scene_player(movie_id),
        );
    }
    // "Stop auto play."
    if world.cfg.auto_play.enabled {
        crate::game_loop::automation::play::stop(world, object_id);
    }
    if let (Some(pkt), Some(cid)) = (
        crate::game_loop::character::player_info::user_info_packet(world, object_id),
        client_id,
    ) {
        helpers::send_to_client(world, cid, pkt);
    }
}

/// How often [`teleport_watchdog_tick`] sweeps for expired teleports — 1 s,
/// well under any sane `TeleportWatchdogTimeout` (the ini recommends ≥ 60 s),
/// so the sweep granularity is noise next to the timeout itself.
pub(crate) const TELEPORT_WATCHDOG_PERIOD: u64 = 10;

/// Java `Player.setTeleporting(true)`'s watchdog arm:
///
/// ```java
/// if ((_teleportWatchdog == null) && (Config.TELEPORT_WATCHDOG_TIMEOUT > 0))
///     _teleportWatchdog = ThreadPool.schedule(new TeleportWatchdogTask(this), TIMEOUT * 1000L);
/// ```
///
/// The `== null` guard is why this is `or_insert` and not a plain insert: a
/// second teleport that starts before the first completed keeps the *original*
/// deadline rather than pushing it out. `0` leaves the feature off, in which
/// case a stuck client stays stuck until it relogs — Java's default too.
fn arm_teleport_watchdog(world: &mut World, player_oid: i32) {
    let timeout = world.cfg.character.teleport_watchdog_timeout_ticks;
    if timeout == 0 {
        return;
    }
    let due = world.tick + timeout;
    world.teleport_watchdog_due.entry(player_oid).or_insert(due);
}

/// Java `TeleportWatchdogTask.run()`, swept for every armed player:
///
/// ```java
/// if ((_player == null) || !_player.isTeleporting()) return;
/// _player.onTeleported();
/// ```
///
/// A teleport only ends when the client answers `ExTeleportToLocationActivate`
/// with `Appearing`. If it never does — hung zone load, dropped packet, a
/// client that crashed on the loading screen — the character stays decayed out
/// of the world: invisible to everyone, its `ValidatePosition` reports ignored
/// (`position.rs`), recoverable only by relogging. This forces the teleport
/// through server-side instead.
///
/// The `isTeleporting()` re-check is Java's and it still matters here: an entry
/// can outlive the teleport it was armed for (removal races a same-tick
/// completion), and a fired watchdog must not disturb a player who has already
/// arrived.
pub(crate) fn teleport_watchdog_tick(world: &mut World) {
    if world.teleport_watchdog_due.is_empty() {
        return;
    }
    let due: Vec<i32> = world
        .teleport_watchdog_due
        .iter()
        .filter(|&(_, &at)| world.tick >= at)
        .map(|(&oid, _)| oid)
        .collect();
    for oid in due {
        world.teleport_watchdog_due.remove(&oid);
        if !world
            .objects
            .get_component::<Player>(&oid)
            .is_some_and(|p| p.teleporting)
        {
            continue; // Java's `_player == null || !isTeleporting()` bail.
        }
        // `onTeleported` → `spawnMe` needs a session to send the visibility
        // exchange and `UserInfo` to. A player with no client left (logout
        // raced the sweep) has nothing to be made visible *to*; the logout
        // path despawns them regardless.
        let Some(client_id) = helpers::client_for_player(world, oid) else {
            continue;
        };
        tracing::warn!(
            "TeleportWatchdog: forcing teleport completion for player {} (no Appearing within {} s).",
            oid,
            world.cfg.character.teleport_watchdog_timeout_ticks / 10
        );
        on_teleported(world, Some(client_id), oid);
    }
}

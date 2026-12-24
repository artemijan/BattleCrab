//! Castle doors, the artifact engraving, battlefield despawn and the
//! end-of-siege ousting teleports.

use super::capture;
use super::teleport_all_to_town;
use crate::game_loop::clans::clan_of_or_zero;
use crate::game_loop::space::position::maybe_position;
use crate::model::Player;
use crate::model::castle::CastleSide;
use crate::model::components::space::Position;
use crate::model::door::Door;
use crate::network::server_packets::{SmParam, sm_ids};
use crate::world::World;
/// Despawn every NPC spawned for this siege (Java `removeSiegeGuards` + the
/// control/flame towers — the latter unported yet).
pub(crate) fn despawn_siege_npcs(world: &mut World, castle_id: i32) {
    let oids = world
        .sieges
        .get_mut(&castle_id)
        .map(|s| std::mem::take(&mut s.spawned_npcs))
        .unwrap_or_default();
    for oid in oids {
        crate::game_loop::npc::despawn_npc_by_oid(world, oid);
    }
}

/// The object ids of a castle's doors — the doors standing inside its siege
/// zone (Java `Door.getCastle()` is region-based; the siege-zone polygon is the
/// port's proxy for the castle grounds).
pub(super) fn castle_door_oids(world: &World, castle_id: i32) -> Vec<i32> {
    world
        .door_regions
        .values()
        .flatten()
        .copied()
        .filter(|&oid| {
            world
                .objects
                .get_component::<Position>(&oid)
                .and_then(|p| world.data.zone_data.siege_castle_at(p.x, p.y, p.z))
                == Some(castle_id)
        })
        .collect()
}

/// Java `Castle.spawnDoor(isDoorWeak)`: revive breached doors to full (or half)
/// HP and close any open ones. Called at siege start/end (full) and on capture
/// (weak, 50%).
pub(super) fn spawn_castle_doors(world: &mut World, castle_id: i32, weak: bool) {
    for oid in castle_door_oids(world, castle_id) {
        let (door_id, dead) = match world.objects.get_component::<Door>(&oid) {
            Some(d) => (d.door_id, d.current_hp <= 0),
            None => continue,
        };
        if dead {
            // `door.getMaxHp()`: the template's, times the castle's door
            // upgrade (`DoorStat.getUpgradeHpRatio`). The port revived an
            // upgraded gate at the plain maximum.
            let max_hp = world
                .data
                .door_data
                .get(door_id)
                .map(|t| t.hp_max)
                .unwrap_or(1)
                * super::treasury::door_upgrade_ratio(world, door_id);
            if let Some(d) = world.objects.get_component_mut::<Door>(&oid) {
                d.current_hp = if weak { (max_hp / 2).max(1) } else { max_hp };
            }
        }
        if world.geo.doors.is_open(door_id) {
            crate::game_loop::npc::doors::close_door(world, oid);
        }
    }
}

/// `door.getCurrentHp() < door.getMaxHp()`.
pub(crate) fn is_damaged(world: &World, door_oid: i32) -> bool {
    world
        .objects
        .get_component::<Door>(&door_oid)
        .is_some_and(|d| {
            let template = world.data.door_data.get(d.door_id);
            let ratio = super::treasury::door_upgrade_ratio(world, d.door_id);
            template.is_some_and(|t| d.current_hp < t.hp_max * ratio)
        })
}

/// Whether `door_oid` is a castle door standing in a siege zone whose siege is
/// in progress — i.e. currently attackable/breachable (Java `Door.isAttackable`
/// during a siege) — or one a script has opened to attack.
pub(crate) fn attackable_door(world: &World, door_oid: i32) -> bool {
    if world
        .objects
        .has_component::<crate::model::door::AttackableDoor>(&door_oid)
    {
        return world
            .objects
            .get_component::<Door>(&door_oid)
            .is_some_and(|d| d.current_hp > 0);
    }
    world.objects.has_component::<Door>(&door_oid)
        && crate::game_loop::combat::pvp::active_siege_residence(world, door_oid).is_some()
}

/// `DoorAI.onActionAttacked`: a struck door calls every siege guard
/// (`Defender`, `FortCommander` included) it can see that stands within the
/// guard's own `clanHelpRange` of it, `notifyAction(AGGRESSION, attacker, 15)`
/// each (`AttackableAI.onActionAggression`: 15 hate, run, attack). Java hands
/// this to the thread pool; the port runs it in place.
pub(crate) fn call_defenders(world: &mut World, door_oid: i32, attacker_oid: i32) {
    const AGGRESSION: f64 = 15.0;
    let (Some(region), Some(door)) = (
        crate::game_loop::space::position::region_cell_of(world, door_oid),
        maybe_position(world, door_oid),
    ) else {
        return;
    };
    let instance = crate::game_loop::helpers::instance_of(world, door_oid);
    let guards: Vec<i32> = world
        .npcs_visible_from(region)
        .into_iter()
        .filter(|&guard| {
            let Some(npc) = world
                .objects
                .get_component::<crate::model::npc::Npc>(&guard)
            else {
                return false;
            };
            let (Some(t), Some(g)) = (npc.template(world), maybe_position(world, guard)) else {
                return false;
            };
            let range = f64::from(t.clan_help_range);
            let dist_sq = f64::from(g.x - door.x).powi(2)
                + f64::from(g.y - door.y).powi(2)
                + f64::from(g.z - door.z).powi(2);
            npc.is_defender(world)
                && crate::game_loop::helpers::instance_of(world, guard) == instance
                && !crate::game_loop::helpers::is_dead(world, guard)
                && dist_sq < range * range
        })
        .collect();
    for guard in guards {
        crate::game_loop::npc::minions::add_hate(world, guard, attacker_oid, AGGRESSION);
    }
}

/// Apply siege damage to a castle door; at 0 HP it's breached (opens). Returns
/// whether it broke on this hit. Driven by the melee path against a targeted
/// door (`combat::attack_door`).
pub(crate) fn damage_door(world: &mut World, door_oid: i32, damage: i32) -> bool {
    let breached = {
        let Some(d) = world.objects.get_component_mut::<Door>(&door_oid) else {
            return false;
        };
        if d.current_hp <= 0 {
            return false; // already breached
        }
        d.current_hp = (d.current_hp - damage).max(0);
        d.current_hp == 0
    };
    let instance = crate::game_loop::helpers::instance_of(world, door_oid);
    if breached && instance != 0 {
        let door_id = world.objects.get_component::<Door>(&door_oid);
        if let Some(door_id) = door_id.map(|d| d.door_id) {
            crate::game_loop::space::instances::open_close_door(world, instance, door_id, true);
        }
    } else if breached {
        // `open_door` broadcasts the new state itself, HP included.
        crate::game_loop::npc::doors::open_door(world, door_oid); // breach — the gate swings open
    } else {
        // Java `Door.reduceCurrentHp` → `broadcastStatusUpdate`: the gate's HP
        // and its 0..6 crack grade go out on **every** hit, which is what makes
        // a gate under attack visibly fall apart. Only the breach was announced
        // before, so a besieged gate looked untouched until it burst open.
        crate::game_loop::npc::doors::broadcast_status(world, door_oid);
    }
    breached
}

/// `Castle.engrave(clan, target, side)`, reached from the `TakeCastle` effect
/// of the leader's Imprint skills: the castle the engraver stands in goes to
/// their clan, on `side`, if `artifact_oid` is one of that castle's Holy
/// Artifacts.
///
/// Like Java this checks the artifact and nothing else — that the engraver is
/// an attacking clan's leader is `PossessHolything`'s job, and the cast does
/// not start without it.
pub(crate) fn engrave(world: &mut World, player_oid: i32, artifact_oid: i32, side: CastleSide) {
    // `TakeCastle.instant`: `if (!effector.isPlayer()) return;`.
    if !world.objects.has_component::<Player>(&player_oid) {
        return;
    }
    // `CastleManager.getCastle(effector)`.
    let Some(castle_id) = maybe_position(world, player_oid)
        .and_then(|p| world.data.zone_data.siege_castle_at(p.x, p.y, p.z))
    else {
        return;
    };
    // `if (!_artefacts.contains(target)) return;` — an artifact registers with
    // the castle whose grounds it spawns on.
    let on_this_castle = crate::game_loop::skills::cast::is_artefact(world, artifact_oid)
        && maybe_position(world, artifact_oid)
            .and_then(|p| world.data.zone_data.siege_castle_at(p.x, p.y, p.z))
            == Some(castle_id);
    let clan_id = clan_of_or_zero(world, player_oid);
    if !on_this_castle || clan_id == 0 {
        return;
    }

    // `setSide(side)`.
    super::side::set_side(world, castle_id, side);
    // `setOwner(clan)` → `Siege.midVictory()`.
    capture(world, castle_id, clan_id);

    // `getSiege().announceToPlayer(CLAN_S1_HAS_SUCCEEDED_IN_S2, true)` — both
    // sides of the siege hear it.
    let clan_name = world
        .clans
        .get(&clan_id)
        .map(|c| c.name.clone())
        .unwrap_or_default();
    let castle_name = world
        .castle(castle_id)
        .map(|c| c.name.clone())
        .unwrap_or_default();
    let params = [SmParam::Text(clan_name), SmParam::Text(castle_name)];
    for oid in super::registered_online_members(world, castle_id) {
        crate::game_loop::helpers::send_sm_to_player(
            world,
            oid,
            sm_ids::CLAN_S1_HAS_SUCCEEDED_IN_S2,
            &params,
        );
    }
}

/// `TakeCastleStart.instant`, the Imprint skills' START scope: with the
/// siege of the castle around `artifact_oid` running, its defenders hear
/// `THE_OPPOSING_CLAN_HAS_STARTED_S1` naming the skill
/// (`announceToPlayer(…, false)` — the defender side only).
pub(crate) fn announce_engraving_start(
    world: &mut World,
    player_oid: i32,
    artifact_oid: i32,
    skill_id: i32,
    skill_level: i32,
) {
    if !world.objects.has_component::<Player>(&player_oid) {
        return;
    }
    let Some(castle_id) = maybe_position(world, artifact_oid)
        .and_then(|p| world.data.zone_data.siege_castle_at(p.x, p.y, p.z))
    else {
        return;
    };
    let Some(siege) = world.sieges.get(&castle_id).filter(|s| s.in_progress) else {
        return;
    };
    let defenders: Vec<i32> = siege
        .clans
        .iter()
        .map(|c| c.clan_id)
        .filter(|&clan_id| siege.side_of(clan_id) == 2)
        .collect();
    let params = [SmParam::SkillName {
        id: skill_id,
        level: skill_level,
    }];
    for clan_id in defenders {
        for oid in crate::game_loop::clans::online_members(world, clan_id) {
            crate::game_loop::helpers::send_sm_to_player(
                world,
                oid,
                sm_ids::THE_OPPOSING_CLAN_HAS_STARTED_S1,
                &params,
            );
        }
    }
}

/// `player` stands on the castle's battlefield.
pub(super) fn on_battlefield(world: &World, player: i32, castle_id: i32) -> bool {
    world
        .objects
        .get_component::<Position>(&player)
        .and_then(|pos| world.data.zone_data.siege_castle_at(pos.x, pos.y, pos.z))
        == Some(castle_id)
}

/// `Siege.teleportPlayer`'s loop guard: a GM or a jailed player is never
/// moved, whichever side is being sent away.
pub(super) fn exempt_from_siege_teleport(world: &World, oid: i32) -> bool {
    world
        .objects
        .get_component::<Player>(&oid)
        .is_none_or(|p| p.is_gm(&world.data) || p.jailed)
}

/// `Siege.teleportPlayer(NotOwner, TOWN)`: send every player standing in the
/// castle's siege zone who isn't in the owning clan to their nearest town —
/// except a player in observer mode (dropped from the list) and a GM or a
/// jailed player (skipped by the loop).
pub(super) fn teleport_non_owners(world: &mut World, castle_id: i32) {
    let owner_clan_id = world
        .clans
        .values()
        .find(|c| c.castle_id == castle_id)
        .map(|c| c.id)
        .unwrap_or(0);
    // Collect first — teleporting mutates the world and re-runs visibility.
    let targets: Vec<i32> = world
        .in_game_player_oids()
        .filter(|&oid| {
            let Some(p) = world.objects.get_component::<Player>(&oid) else {
                return false;
            };
            if owner_clan_id != 0 && p.clan_id == owner_clan_id {
                return false;
            }
            // `player.inObserverMode()`.
            if crate::game_loop::space::observation::is_observing(world, oid)
                || crate::game_loop::olympiad::is_observing(world, oid)
            {
                return false;
            }
            !exempt_from_siege_teleport(world, oid) && on_battlefield(world, oid, castle_id)
        })
        .collect();

    teleport_all_to_town(world, targets);
}

/// Java `Castle.oustAllPlayers()` → `getTeleZone().oustAllPlayers()`: every
/// player standing in the castle's `ResidenceTeleportZone` (the owner-restart
/// territory) is dropped on one of the zone's `<spawn>` points — the inner
/// castle. Used by the mass gatekeeper's `MASS_TELEPORT`.
pub(crate) fn oust_all_players(world: &mut World, castle_id: i32) {
    let Some(zone) = world.data.zone_data.residence_teleport_zone(castle_id) else {
        return;
    };
    if world
        .data
        .zone_data
        .residence_teleport_spawns(castle_id)
        .is_empty()
    {
        return;
    }
    let (min_z, max_z) = (zone.territory.min_z, zone.territory.max_z);
    // Collect first — teleporting mutates the world and re-runs visibility.
    let inside: Vec<i32> = world
        .in_game_player_oids()
        .filter(|oid| {
            world
                .objects
                .get_component::<Position>(oid)
                .is_some_and(|p| {
                    p.z >= min_z && p.z <= max_z && zone.territory.contains_2d(p.x, p.y)
                })
        })
        .collect();

    for oid in inside {
        // `ZoneRespawn.getSpawnLoc()`: a random point per player with
        // `RandomRespawnInTownEnabled`, else the first; then
        // `teleToLocation(loc, 200)` scatters the arrival.
        let spawns: Vec<(i32, i32, i32)> = world
            .data
            .zone_data
            .residence_teleport_spawns(castle_id)
            .to_vec();
        let idx = if world.cfg.character.random_respawn_in_town {
            world.roll(spawns.len() as i32) as usize
        } else {
            0
        };
        crate::game_loop::combat::death::restart::teleport_player_offset(
            world,
            oid,
            spawns[idx],
            200,
        );
    }
}

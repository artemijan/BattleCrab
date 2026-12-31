use super::capture;
use super::teleport_all_to_town;
use crate::game_loop::clans::clan_of_or_zero;
use crate::game_loop::space::position::maybe_position;
use crate::game_loop::world::World;
use data::model::Player;
use data::model::castle::CastleSide;
use data::model::components::space::Position;
use data::model::door::Door;
use network::server_packets::{SmParam, sm_ids};
pub(crate) fn despawn_siege_npcs(world: &mut World, castle_id: i32) {
    let oids = world
        .sieges
        .get_mut(&castle_id)
        .map_or_default(|s| std::mem::take(&mut s.spawned_npcs));
    crate::game_loop::npc::death::despawn_npcs(world, oids);
}

pub(super) fn castle_door_oids(world: &World, castle_id: i32) -> Vec<i32> {
    world
        .door_regions
        .values()
        .flatten()
        .copied()
        .filter(|&oid| on_battlefield(world, oid, castle_id))
        .collect()
}

pub(crate) fn castle_grounds_at(world: &World, oid: i32) -> Option<i32> {
    let p = maybe_position(world, oid)?;
    world.data.zone_data.siege_castle_at(p.x, p.y, p.z)
}

pub(crate) fn castle_door(world: &World, castle_id: i32, door_id: i32) -> Option<i32> {
    let oid = crate::game_loop::npc::doors::find_shared_door(world, door_id)?;
    on_battlefield(world, oid, castle_id).then_some(oid)
}

pub(crate) fn open_close_door(world: &mut World, castle_id: i32, door_id: i32, open: bool) {
    let Some(oid) = castle_door(world, castle_id, door_id) else {
        return;
    };
    if open {
        crate::game_loop::npc::doors::open_door(world, oid);
    } else {
        crate::game_loop::npc::doors::close_door(world, oid);
    }
}

pub(super) fn spawn_castle_doors(world: &mut World, castle_id: i32, weak: bool) {
    for oid in castle_door_oids(world, castle_id) {
        let (door_id, dead) = match world.objects.get_component::<Door>(&oid) {
            Some(d) => (d.door_id, d.current_hp <= 0),
            None => continue,
        };
        if dead {
            let max_hp = crate::game_loop::npc::doors::door_max_hp_of(world, oid);
            if let Some(d) = world.objects.get_component_mut::<Door>(&oid) {
                d.current_hp = if weak { (max_hp / 2).max(1) } else { max_hp };
            }
            world.geo.doors.set_dead(door_id, false);
        }
        if world.geo.doors.is_open(door_id) {
            crate::game_loop::npc::doors::close_door(world, oid);
        } else if dead {
            crate::game_loop::npc::doors::broadcast_status(world, oid);
        }
    }
}

pub(crate) fn is_damaged(world: &World, door_oid: i32) -> bool {
    world
        .objects
        .get_component::<Door>(&door_oid)
        .is_some_and(|d| d.current_hp < crate::game_loop::npc::doors::door_max_hp(world, d))
}

/// Never by an NPC; a door a script made attackable by any playable, standing
/// or not (callers test death); else only a door that shows its HP, during its
/// residence's siege, and not by the owning clan.
pub(crate) fn attackable_door(world: &World, attacker_oid: i32, door_oid: i32) -> bool {
    if !crate::game_loop::helpers::is_playable(world, attacker_oid) {
        return false;
    }
    let Some(door) = world.objects.get_component::<Door>(&door_oid) else {
        return false;
    };
    if world
        .objects
        .has_component::<data::model::door::AttackableDoor>(&door_oid)
    {
        return true;
    }
    if !world
        .data
        .door_data
        .get(door.door_id)
        .is_some_and(|t| t.show_hp)
    {
        return false;
    }
    let Some(residence) = crate::game_loop::combat::pvp::active_siege_residence(world, door_oid)
    else {
        return false;
    };
    let player = crate::game_loop::combat::pvp::acting_player(world, attacker_oid);
    let clan_id = clan_of_or_zero(world, player);
    let owner = match world.forts.get(&residence) {
        Some(fort) => Some(fort.owner_id),
        None => super::owner_clan_id_opt(world, residence),
    };
    !(clan_id != 0 && owner == Some(clan_id))
}

pub(crate) fn call_defenders(world: &mut World, door_oid: i32, attacker_oid: i32) {
    const AGGRESSION: f64 = 15.0;
    let Some((region, door, instance)) =
        crate::game_loop::space::position::place_of(world, door_oid)
    else {
        return;
    };
    let guards: Vec<i32> = world
        .npcs_visible_from(region)
        .into_iter()
        .filter(|&guard| {
            let Some(npc) = world.objects.get_component::<data::model::npc::Npc>(&guard) else {
                return false;
            };
            let (Some(t), Some(g)) = (npc.template(&world.data), maybe_position(world, guard))
            else {
                return false;
            };
            let range = f64::from(t.clan_help_range);
            let dist_sq = f64::from(g.x - door.x).powi(2)
                + f64::from(g.y - door.y).powi(2)
                + f64::from(g.z - door.z).powi(2);
            npc.is_defender(&world.data)
                && crate::game_loop::helpers::instance_of(world, guard) == instance
                && !crate::game_loop::helpers::is_dead(world, guard)
                && dist_sq < range * range
        })
        .collect();
    for guard in guards {
        crate::game_loop::npc::minions::add_hate(world, guard, attacker_oid, AGGRESSION);
    }
}

fn mark_dead(world: &mut World, door_oid: i32) {
    if let Some(door_id) = world
        .objects
        .get_component::<Door>(&door_oid)
        .map(|d| d.door_id)
    {
        world.geo.doors.set_dead(door_id, true);
    }
}

/// Returns whether the door broke on this hit.
pub(crate) fn damage_door(world: &mut World, door_object: i32, damage: i32) -> bool {
    let floor = i32::from(crate::game_loop::combat::damage_message::is_undying(
        world,
        door_object,
    ));
    let breached = {
        let Some(d) = world.objects.get_component_mut::<Door>(&door_object) else {
            return false;
        };
        if d.current_hp <= 0 {
            return false;
        }
        d.current_hp = (d.current_hp - damage).max(floor);
        d.current_hp == 0
    };
    let instance = crate::game_loop::helpers::instance_of(world, door_object);
    if breached && instance != 0 {
        let door_id = world.objects.get_component::<Door>(&door_object);
        if let Some(door_id) = door_id.map(|d| d.door_id) {
            // A dead door stops blocking for good, even if a script or the
            // auto-close shuts it again.
            world.geo.doors.set_dead_in(instance, door_id, true);
            crate::game_loop::space::instances::open_close_door(world, instance, door_id, true);
        }
    } else if breached
        && crate::game_loop::combat::pvp::active_siege_residence(world, door_object).is_some()
    {
        // A siege gate that breaks stays closed: the client draws it broken and
        // everyone passes through a dead door.
        mark_dead(world, door_object);
        crate::game_loop::npc::doors::broadcast_status(world, door_object);
        if let Some(region) = crate::game_loop::space::position::region_cell_of(world, door_object)
        {
            let pkt = network::server_packets::system_message_with(
                sm_ids::THE_CASTLE_GATE_HAS_BEEN_DESTROYED,
                &[],
            );
            crate::game_loop::net::broadcast::broadcast_near_region_in(world, region, 0, &pkt);
        }
    } else if breached {
        mark_dead(world, door_object);
        crate::game_loop::npc::doors::open_door(world, door_object);
    } else {
        crate::game_loop::npc::doors::broadcast_status(world, door_object);
    }
    breached
}

/// Checks only that the artifact belongs to the castle; the engraver's right is
/// checked when the cast starts.
pub(crate) fn engrave(world: &mut World, player_oid: i32, artifact_oid: i32, side: CastleSide) {
    if !world.objects.has_component::<Player>(&player_oid) {
        return;
    }
    let Some(castle_id) = castle_grounds_at(world, player_oid) else {
        return;
    };
    let on_this_castle = crate::game_loop::skills::cast::is_artefact(world, artifact_oid)
        && on_battlefield(world, artifact_oid, castle_id);
    let clan_id = clan_of_or_zero(world, player_oid);
    if !on_this_castle || clan_id == 0 {
        return;
    }

    super::side::set_side(world, castle_id, side);
    capture(world, castle_id, clan_id);

    let clan_name = world.clans.get(&clan_id).map_or_default(|c| c.name.clone());
    let castle_name = world.castle(castle_id).map_or_default(|c| c.name.clone());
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

pub(crate) fn announce_engraving_start(
    world: &mut World,
    player_oid: i32,
    artifact_oid: i32,
    skill_id: i32,
) {
    if !world.objects.has_component::<Player>(&player_oid) {
        return;
    }
    let Some(castle_id) = castle_grounds_at(world, artifact_oid) else {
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
        level: 1,
        sub_level: 0,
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

pub(super) fn on_battlefield(world: &World, oid: i32, castle_id: i32) -> bool {
    castle_grounds_at(world, oid) == Some(castle_id)
}

pub(super) fn exempt_from_siege_teleport(world: &World, oid: i32) -> bool {
    world
        .objects
        .get_component::<Player>(&oid)
        .is_none_or(|p| p.is_gm(&world.data) || p.jailed)
}

pub(super) fn teleport_non_owners(world: &mut World, castle_id: i32) {
    let owner_clan_id = world
        .clans
        .values()
        .find(|c| c.castle_id == castle_id)
        .map_or(0, |c| c.id);
    let targets: Vec<i32> = world
        .in_game_player_oids()
        .filter(|&oid| {
            let Some(p) = world.objects.get_component::<Player>(&oid) else {
                return false;
            };
            if owner_clan_id != 0 && p.clan_id == owner_clan_id {
                return false;
            }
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
        let spawns: Vec<(i32, i32, i32)> = world
            .data
            .zone_data
            .residence_teleport_spawns(castle_id)
            .to_vec();
        let idx = if world.cfg.character.random_respawn_in_town {
            world.roll_index(spawns.len())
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

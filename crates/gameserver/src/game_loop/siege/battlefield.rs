use crate::game_loop::helpers::send_sm_bare_to_player;
use crate::game_loop::npc::npc_template;
use crate::game_loop::npc::spawn::spawn_and_show;
use crate::game_loop::space::position::maybe_position;
use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::model::Player;
use data::model::components::player::AdvancedHeadquarter;
use data::model::components::space::Position;
use data::model::siege::SiegeClanType;
use data::model::siege::SiegeSpawn;
use network::server_packets::sm_ids;
pub(crate) fn active_siege_residence_at(world: &World, x: i32, y: i32, z: i32) -> Option<i32> {
    world
        .data
        .zone_data
        .siege_residences_at(x, y, z)
        .find(|id| world.sieges.get(id).is_some_and(|s| s.in_progress))
}

pub(crate) fn attackable_siege_tower(world: &World, npc_oid: i32, attacker_oid: i32) -> bool {
    if !npc_template(world, npc_oid)
        .is_some_and(|t| matches!(t.type_name.as_str(), "ControlTower" | "FlameTower"))
    {
        return false;
    }
    let Some(clan_id) = world
        .objects
        .get_component::<Player>(&attacker_oid)
        .map(|p| p.clan_id)
    else {
        return false;
    };
    let Some(pos) = maybe_position(world, npc_oid) else {
        return false;
    };
    clan_id != 0
        && world
            .data
            .zone_data
            .siege_castle_at(pos.x, pos.y, pos.z)
            .and_then(|castle_id| world.sieges.get(&castle_id))
            .is_some_and(|s| s.in_progress && s.is_attacker(clan_id))
}

pub(crate) fn killed_control_tower(world: &mut World, npc_oid: i32) {
    let is_ct = npc_template(world, npc_oid).is_some_and(|t| t.type_name == "ControlTower");
    if !is_ct {
        return;
    }
    let Some(castle_id) = super::doors::castle_grounds_at(world, npc_oid) else {
        return;
    };
    if let Some(siege) = world.sieges.get_mut(&castle_id)
        && siege.in_progress
    {
        siege.control_tower_count = (siege.control_tower_count - 1).max(0);
        for g in siege.guards.iter_mut().filter(|g| g.tower_oid == npc_oid) {
            g.do_respawn = false;
            g.tower_oid = 0;
        }
        // The tower count only picks the refusal message of a resurrection; it
        // does not gate the restart-point respawn.
    }
}

const HQ_NPC_ID: i32 = 35062;

pub(crate) fn place_siege_flag(world: &mut World, player_oid: i32, advanced: bool) -> bool {
    let Some(clan_id) = world
        .objects
        .get_component::<Player>(&player_oid)
        .map(|p| p.clan_id)
    else {
        return false;
    };
    let Some((x, y, z, heading)) = world
        .objects
        .get_component::<Position>(&player_oid)
        .map(|p| (p.x, p.y, p.z, p.heading))
    else {
        return false;
    };
    if clan_id == 0 || world.clans.get(&clan_id).map(|c| c.leader_id) != Some(player_oid) {
        return false;
    }
    let Some(castle_id) = active_siege_residence_at(world, x, y, z) else {
        return false;
    };
    let max_flags = if data::zone_data::is_fort(castle_id) {
        world.data.fort_siege.max_flags
    } else {
        world.data.siege_settings.max_flags
    };
    let ok = world
        .sieges
        .get(&castle_id)
        .is_some_and(|s| s.is_attacker(clan_id) && s.flag_count(clan_id) < max_flags);
    if !ok {
        return false;
    }
    if !world.data.zone_data.in_hq_zone(x, y, z) {
        send_sm_bare_to_player(world, player_oid, sm_ids::YOU_CANNOT_SET_UP_A_BASE_HERE);
        return false;
    }
    let Some(oid) =
        crate::game_loop::npc::spawn::spawn_npc_at(world, HQ_NPC_ID, x, y, z + 50, heading)
    else {
        return false;
    };
    let clan_name = crate::game_loop::clans::clan_name_or_empty(world, clan_id);
    crate::game_loop::npc::set_npc_title(world, oid, clan_name);
    crate::game_loop::npc::introduce_npc(world, oid);
    if advanced {
        world.objects.add_components(&oid, AdvancedHeadquarter);
    }
    if let Some(siege) = world.sieges.get_mut(&castle_id) {
        siege.add_flag(clan_id, oid);
        siege.spawned_npcs.push(oid);
    }
    true
}

pub(crate) fn is_siege_flag(world: &World, npc_oid: i32) -> bool {
    world
        .sieges
        .values()
        .any(|s| s.flags.iter().any(|&(_, oid)| oid == npc_oid))
}

/// A siege flag is attackable by anyone while it is not invulnerable.
pub(crate) fn attackable_siege_flag(world: &World, npc_oid: i32) -> bool {
    is_siege_flag(world, npc_oid)
        && !crate::game_loop::combat::damage_message::is_invul(world, npc_oid)
}

pub(crate) fn siege_tower_can_be_attacked(world: &World, npc_oid: i32) -> bool {
    maybe_position(world, npc_oid).is_some_and(|pos| {
        world
            .data
            .zone_data
            .siege_castle_at(pos.x, pos.y, pos.z)
            .and_then(|castle_id| world.sieges.get(&castle_id))
            .is_some_and(|s| s.in_progress)
    })
}

/// Warns at most once per 20 s; call after the hit, so the damage message comes
/// first.
pub(crate) fn siege_flag_was_hit(world: &mut World, npc_oid: i32) {
    let now = world.tick;
    let quiet = data::model::ticks::ms_to_ticks(20_000);
    let clan_id = world.sieges.values_mut().find_map(|s| {
        let clan_id = s.flags.iter().find(|&&(_, oid)| oid == npc_oid)?.0;
        if !s.in_progress || s.flag_quiet_until.get(&npc_oid).is_some_and(|&t| now < t) {
            return None;
        }
        s.flag_quiet_until.insert(npc_oid, now + quiet);
        Some(clan_id)
    });
    if let Some(clan_id) = clan_id {
        let pkt =
            network::server_packets::system_message_with(sm_ids::YOUR_BASE_IS_BEING_ATTACKED, &[]);
        crate::game_loop::clans::broadcast_to_clan(world, clan_id, &pkt);
    }
}

pub(crate) fn killed_siege_flag(world: &mut World, npc_oid: i32) {
    for siege in world.sieges.values_mut() {
        if siege.remove_flag(npc_oid) {
            siege.flag_quiet_until.remove(&npc_oid);
            break;
        }
    }
}

pub(crate) fn is_siege_defender(world: &World, castle_id: i32, player_oid: i32) -> bool {
    let Some(clan_id) = world
        .objects
        .get_component::<Player>(&player_oid)
        .map(|p| p.clan_id)
    else {
        return false;
    };
    if clan_id == 0 {
        return false;
    }
    if world
        .clans
        .get(&clan_id)
        .is_some_and(|c| c.castle_id == castle_id)
    {
        return true;
    }
    world.sieges.get(&castle_id).is_some_and(|s| {
        s.clans.iter().any(|c| {
            c.clan_id == clan_id && matches!(c.kind, SiegeClanType::Owner | SiegeClanType::Defender)
        })
    })
}

pub(crate) fn active_siege_guard_residence(world: &World, guard_oid: i32) -> Option<i32> {
    if world.sieges.is_empty() {
        return None;
    }
    let is_guard = world
        .objects
        .get_component::<data::model::npc::Npc>(&guard_oid)
        .is_some_and(|n| n.is_defender(&world.data));
    if !is_guard {
        return None;
    }
    let pos = world.objects.get_component::<Position>(&guard_oid)?;
    active_siege_residence_at(world, pos.x, pos.y, pos.z)
}

/// The attacker is judged by its player (a summon by its owner). The same test
/// decides whom the guard aggros.
pub(crate) fn attackable_siege_guard(world: &World, guard_oid: i32, attacker_oid: i32) -> bool {
    let Some(castle_id) = active_siege_guard_residence(world, guard_oid) else {
        return false;
    };
    let commander = npc_template(world, guard_oid).is_some_and(|t| t.type_name == "FortCommander");
    let player = if commander {
        attacker_oid
    } else {
        crate::game_loop::combat::pvp::acting_player(world, attacker_oid)
    };
    world.objects.has_component::<Player>(&player) && !is_siege_defender(world, castle_id, player)
}

pub(crate) fn defender_refuses_hate(
    world: &World,
    guard_oid: i32,
    attacker_oid: i32,
    damage: f64,
    aggro: f64,
) -> bool {
    let Some(guard) = world
        .objects
        .get_component::<data::model::npc::Npc>(&guard_oid)
    else {
        return false;
    };
    if !guard.is_defender(&world.data) {
        return false;
    }
    if world
        .objects
        .get_component::<data::model::npc::Npc>(&attacker_oid)
        .is_some_and(|n| n.is_defender(&world.data))
    {
        return true;
    }
    if damage != 0.0 || aggro > 1.0 || !crate::game_loop::helpers::is_playable(world, attacker_oid)
    {
        return false;
    }
    let Some(castle_id) = active_siege_guard_residence(world, guard_oid) else {
        return false;
    };
    let player = crate::game_loop::combat::pvp::acting_player(world, attacker_oid);
    world
        .objects
        .get_component::<Player>(&player)
        .is_some_and(|p| p.siege_state == 2)
        && is_siege_defender(world, castle_id, player)
}

/// A castle may list fewer trap zones than the upgrade level pays for; only the
/// existing ones switch on.
pub(crate) fn spawn_towers(world: &mut World, castle_id: i32) {
    let towers = world
        .data
        .siege_towers
        .get(&castle_id)
        .cloned()
        .unwrap_or_default();
    let zone_lists = world
        .data
        .flame_tower_zones
        .get(&castle_id)
        .cloned()
        .unwrap_or_default();
    let mut flame_index = 0;
    for s in &towers {
        let place = (s.x, s.y, s.z);
        let Some(oid) = spawn_and_show(world, s.npc_id, place, s.heading) else {
            continue;
        };
        let type_name = world
            .data
            .npc_data
            .get(s.npc_id)
            .map_or_default(|t| t.type_name.clone());
        let mut enabled = Vec::new();
        if type_name == "FlameTower" {
            let level = super::treasury::trap_upgrade_level(world, castle_id, flame_index);
            if let Some(list) = zone_lists.get(flame_index.to_usize()) {
                enabled = list.iter().copied().take(level.to_usize() * 2).collect();
            }
            flame_index += 1;
            for &zone_id in &enabled {
                set_trap_zone_enabled(world, zone_id, true);
            }
        }
        if let Some(siege) = world.sieges.get_mut(&castle_id) {
            siege.spawned_npcs.push(oid);
            match type_name.as_str() {
                "ControlTower" => siege.control_tower_count += 1,
                "FlameTower" => siege.flame_towers.push((oid, enabled)),
                _ => {}
            }
        }
    }
}

fn set_trap_zone_enabled(world: &mut World, zone_id: i32, on: bool) {
    for z in world
        .data
        .zone_data
        .zones
        .iter_mut()
        .filter(|z| z.id == zone_id)
    {
        if let Some(p) = z.damage.as_mut() {
            p.enabled = on;
        }
        if let Some(p) = z.swamp.as_mut() {
            p.enabled = on;
        }
        if let Some(p) = z.effect.as_mut() {
            p.enabled = on;
        }
    }
}

pub(crate) fn flame_tower_gone(world: &mut World, npc_oid: i32) {
    let zones: Vec<i32> = world
        .sieges
        .values_mut()
        .find_map(|s| {
            let at = s.flame_towers.iter().position(|(oid, _)| *oid == npc_oid)?;
            Some(s.flame_towers.remove(at).1)
        })
        .unwrap_or_default();
    for zone_id in zones {
        set_trap_zone_enabled(world, zone_id, false);
    }
}

pub(super) fn remove_towers(world: &mut World, castle_id: i32) {
    let towers: Vec<i32> = world.sieges.get(&castle_id).map_or_default(|s| {
        s.spawned_npcs
            .iter()
            .copied()
            .filter(|&oid| {
                npc_template(world, oid)
                    .is_some_and(|t| matches!(t.type_name.as_str(), "ControlTower" | "FlameTower"))
            })
            .collect()
    });
    for oid in towers {
        flame_tower_gone(world, oid);
        crate::game_loop::npc::death::despawn_npc_by_oid(world, oid);
        if let Some(siege) = world.sieges.get_mut(&castle_id) {
            siege.spawned_npcs.retain(|&o| o != oid);
        }
    }
}

/// An NPC castle is held by its garrison, which respawns; a player castle only
/// by the owner's mercenaries, which do not.
pub(super) fn spawn_siege_guards(world: &mut World, castle_id: i32) {
    let owned = super::owner_clan_id_opt(world, castle_id).is_some();
    let rows: Vec<data::model::siege::StationedGuard> = if owned {
        world.mercenaries.get(&castle_id).map_or_default(|list| {
            list.iter()
                .map(|m| data::model::siege::StationedGuard {
                    spawn: SiegeSpawn {
                        npc_id: m.npc_id,
                        x: m.x,
                        y: m.y,
                        z: m.z,
                        heading: m.heading,
                    },
                    respawn_delay: 0,
                })
                .collect()
        })
    } else {
        world
            .siege_guards
            .get(&castle_id)
            .cloned()
            .unwrap_or_default()
    };
    let towers: Vec<(i32, (i32, i32, i32))> = world.sieges.get(&castle_id).map_or_default(|s| {
        s.spawned_npcs
            .iter()
            .copied()
            .filter(|&oid| npc_template(world, oid).is_some_and(|t| t.type_name == "ControlTower"))
            .filter_map(|oid| maybe_position(world, oid).map(|p| (oid, (p.x, p.y, p.z))))
            .collect()
    });
    for row in rows {
        let s = row.spawn;
        let tower_oid = towers
            .iter()
            .map(|&(oid, (x, y, z))| {
                let (dx, dy, dz) = (f64::from(x - s.x), f64::from(y - s.y), f64::from(z - s.z));
                (oid, dx * dx + dy * dy + dz * dz)
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map_or(0, |(oid, _)| oid);
        let slot = data::model::siege::GuardSlot {
            spawn: s,
            respawn_delay: row.respawn_delay,
            oid: 0,
            do_respawn: !owned && row.respawn_delay > 0,
            tower_oid,
        };
        let index = match world.sieges.get_mut(&castle_id) {
            Some(siege) => {
                siege.guards.push(slot);
                siege.guards.len() - 1
            }
            None => return,
        };
        spawn_guard(world, castle_id, index, None);
    }
}

fn spawn_guard(world: &mut World, castle_id: i32, index: usize, reuse: Option<i32>) {
    let Some(s) = world
        .sieges
        .get(&castle_id)
        .and_then(|siege| siege.guards.get(index))
        .map(|g| g.spawn)
    else {
        return;
    };
    let Some(oid) = crate::game_loop::npc::spawn::place_npc_at(
        world,
        s.npc_id,
        (s.x, s.y, s.z),
        s.heading,
        None,
        reuse,
    ) else {
        return;
    };
    if world
        .data
        .castle_siege_guards
        .by_npc(castle_id, s.npc_id)
        .is_some_and(|h| h.stationary)
    {
        world
            .objects
            .add_components(&oid, data::model::components::combat::Immobilized);
    }
    crate::game_loop::npc::introduce_npc(world, oid);
    if let Some(siege) = world.sieges.get_mut(&castle_id) {
        siege.spawned_npcs.push(oid);
        if let Some(g) = siege.guards.get_mut(index) {
            g.oid = oid;
        }
    }
}

pub(super) fn unspawn_siege_guards(world: &mut World, castle_id: i32) {
    let oids: Vec<i32> = match world.sieges.get_mut(&castle_id) {
        Some(siege) => {
            siege.guard_epoch = siege.guard_epoch.wrapping_add(1);
            std::mem::take(&mut siege.guards)
                .into_iter()
                .map(|g| g.oid)
                .filter(|&oid| oid != 0)
                .collect()
        }
        None => return,
    };
    for oid in oids {
        crate::game_loop::npc::death::despawn_npc_by_oid(world, oid);
        if let Some(siege) = world.sieges.get_mut(&castle_id) {
            siege.spawned_npcs.retain(|&o| o != oid);
        }
    }
}

pub(crate) fn schedule_guard_respawn(world: &mut World, npc_oid: i32) {
    let found = world.sieges.iter_mut().find_map(|(&castle_id, siege)| {
        let index = siege.guards.iter().position(|g| g.oid == npc_oid)?;
        let g = &mut siege.guards[index];
        g.oid = 0;
        siege.spawned_npcs.retain(|&o| o != npc_oid);
        g.do_respawn
            .then_some((castle_id, siege.guard_epoch, index, g.respawn_delay))
    });
    if let Some((castle_id, epoch, slot, delay)) = found {
        crate::game_loop::time::schedule_in_ms(
            world,
            i64::from(delay) * 1000,
            crate::game_loop::scheduler::ScheduledTask::SiegeGuardRespawn {
                castle_id,
                epoch,
                slot,
                object_id: npc_oid,
            },
        );
    }
}

pub(crate) fn respawn_guard(
    world: &mut World,
    castle_id: i32,
    epoch: u32,
    slot: usize,
    object_id: i32,
) {
    let due = world.sieges.get(&castle_id).is_some_and(|s| {
        s.guard_epoch == epoch
            && s.guards
                .get(slot)
                .is_some_and(|g| g.do_respawn && g.oid == 0)
    });
    if due {
        spawn_guard(world, castle_id, slot, Some(object_id));
    }
}

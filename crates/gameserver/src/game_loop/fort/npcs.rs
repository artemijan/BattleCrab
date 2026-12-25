//! Who stands in a fortress, its doors and the flag on its pole.

use super::{FortTimer, announce, schedule};
use crate::game_loop::fort::is_under_siege;
use crate::game_loop::helpers::object_name;
use crate::game_loop::npc::{death::despawn_npc_by_oid, doors, introduce_npc, spawn::place_npc_at};
use crate::game_loop::space::position::maybe_position;
use crate::game_loop::world::World;
use data::model::door::Door;
use data::model::fort::{FortNpc, FortRole, FortSpawns, STATE_UNDECIDED};
use data::model::siege::SiegeSpawn;
use data::model::static_object::StaticObj;
use network::server_packets::{self, sm_ids};

/// `spawnDat.setRespawnDelay(60)` of everybody but the garrison.
const RESPAWN_SECS: i32 = 60;
/// How long the envoys wait for an answer.
const ENVOY_STAY_MS: i64 = 3_600_000;
/// `ChatType.NPC_SHOUT`.
const NPC_SHOUT: i32 = 23;
/// `ScheduleTalkTask`, in ticks.
const COMMANDER_PAUSE_TICKS: u64 = 100;

mod npc_strings {
    pub const YOU_MAY_HAVE_BROKEN_OUR_ARROWS: i32 = 1300004;
    pub const AT_LAST_THE_MAGIC_CIRCLE_HAS_WEAKENED: i32 = 1300005;
    pub const AIIEEEE_COMMAND_CENTER: i32 = 1300006;
    pub const EVERYONE_CONCENTRATE_YOUR_ATTACKS_ON_S1: i32 = 1300012;
    pub const ATTACKING_THE_ENEMY_S_REINFORCEMENTS_IS_NECESSARY: i32 = 1300013;
    pub const FIRE_SPIRIT_UNLEASH_YOUR_POWER: i32 = 1300014;
    pub const I_FEEL_SO_MUCH_GRIEF: i32 = 1300020;
}

/// `Spawn.doSpawn`, or with `reuse` `Spawn.respawnNpc(oldNpc)`: the decayed
/// NPC comes back under its own object id.
fn spawn(
    world: &mut World,
    fort_id: i32,
    role: FortRole,
    spawn: SiegeSpawn,
    respawn_delay: i32,
    reuse: Option<i32>,
) {
    let there = world
        .forts
        .get(&fort_id)
        .map(|f| f.standing(|r| r == role))
        .unwrap_or_default();
    let taken = there.into_iter().any(|oid| {
        world
            .objects
            .get_component::<FortNpc>(&oid)
            .is_some_and(|n| n.spawn == spawn)
    });
    if taken {
        return;
    }
    let Some(oid) = place_npc_at(
        world,
        spawn.npc_id,
        (spawn.x, spawn.y, spawn.z),
        spawn.heading,
        None,
        reuse,
    ) else {
        return;
    };
    world.objects.add_components(
        &oid,
        FortNpc {
            fort_id,
            role,
            spawn,
            respawn_delay,
            quiet_until: 0,
        },
    );
    if let Some(fort) = world.forts.get_mut(&fort_id) {
        fort.npcs.push((oid, role));
    }
    introduce_npc(world, oid);
}

/// Every spawn of `spawns` gets an NPC that comes back after a minute.
fn spawn_all(
    world: &mut World,
    fort_id: i32,
    role: FortRole,
    spawns: fn(&FortSpawns) -> &Vec<SiegeSpawn>,
) {
    let spawns = world
        .forts
        .get(&fort_id)
        .map(|f| spawns(&f.spawns).clone())
        .unwrap_or_default();
    for s in spawns {
        spawn(world, fort_id, role, s, RESPAWN_SECS, None);
    }
}

/// `Fort.initNpcs`.
pub(super) fn spawn_residents(world: &mut World, fort_id: i32) {
    spawn_all(world, fort_id, FortRole::Resident, |s| &s.residents);
}

/// `Fort.spawnNpcCommanders`.
pub(super) fn spawn_npc_commanders(world: &mut World, fort_id: i32) {
    spawn_all(world, fort_id, FortRole::NpcCommander, |s| &s.commanders);
}

/// `Fort.spawnSuspiciousMerchant`.
pub(super) fn spawn_merchant(world: &mut World, fort_id: i32) {
    if is_under_siege(world, fort_id) {
        return;
    }
    if let Some(fort) = world.forts.get_mut(&fort_id) {
        fort.merchant_there = true;
    }
    spawn_all(world, fort_id, FortRole::Merchant, |s| &s.merchants);
}

/// `Fort.spawnSpecialEnvoys` with `CastleAmbassador.onSpawn`: a castle without
/// a lord sends nobody. While the owner has not answered, such a castle is
/// asked again every minute (Java's respawn); F260: an envoy who was answered
/// does not come back.
pub(super) fn spawn_envoys(world: &mut World, fort_id: i32) {
    let Some(envoys) = world.forts.get(&fort_id).map(|f| f.spawns.envoys.clone()) else {
        return;
    };
    let mut came = false;
    for (s, castle) in envoys {
        if crate::game_loop::siege::owner_clan_id_opt(world, castle).is_some() {
            spawn(world, fort_id, FortRole::Envoy, s, 0, None);
            came = true;
        }
    }
    let Some(fort) = world.forts.get_mut(&fort_id) else {
        return;
    };
    let seq = fort.arm();
    fort.envoy_task = Some(seq);
    if came {
        schedule(
            world,
            fort_id,
            ENVOY_STAY_MS,
            FortTimer::EnvoysLeave { seq },
        );
    } else {
        schedule(
            world,
            fort_id,
            i64::from(RESPAWN_SECS) * 1000,
            FortTimer::Envoys { seq },
        );
    }
}

/// `CastleAmbassador`: the envoys leave three seconds after the answer.
pub(super) fn dismiss_envoys(world: &mut World, fort_id: i32) {
    let Some(fort) = world.forts.get_mut(&fort_id) else {
        return;
    };
    let seq = fort.arm();
    fort.envoy_task = Some(seq);
    schedule(world, fort_id, 3000, FortTimer::EnvoysLeave { seq });
}

/// `FortSiege.spawnCommanders`: they do not come back by themselves.
pub(super) fn spawn_commanders(world: &mut World, fort_id: i32) {
    let Some(name) = world.forts.get(&fort_id).map(|f| f.name.clone()) else {
        return;
    };
    for (s, n) in world.data.fort_siege.commanders(&name) {
        spawn(world, fort_id, FortRole::Commander(n), s, 0, None);
    }
}

/// `FortSiege.spawnSiegeGuard`.
pub(super) fn spawn_guards(world: &mut World, fort_id: i32) {
    let Some(guards) = world.forts.get(&fort_id).map(|f| f.spawns.guards.clone()) else {
        return;
    };
    for g in guards {
        spawn(
            world,
            fort_id,
            FortRole::Guard,
            g.spawn,
            g.respawn_delay,
            None,
        );
    }
}

/// `FortSiege.unspawnSiegeGuard`: each drops where it stands.
pub(super) fn kill_guards(world: &mut World, fort_id: i32) {
    let guards = world
        .forts
        .get(&fort_id)
        .map(|f| f.standing(|r| r == FortRole::Guard))
        .unwrap_or_default();
    for guard in guards {
        crate::game_loop::npc::death::npc_do_die(world, guard, guard);
    }
}

/// `stopRespawn()` + `getLastSpawn().deleteMe()` of those `wanted` accepts.
pub(super) fn despawn(world: &mut World, fort_id: i32, wanted: impl Fn(FortRole) -> bool) {
    let Some(fort) = world.forts.get_mut(&fort_id) else {
        return;
    };
    if wanted(FortRole::Merchant) {
        fort.merchant_there = false;
    }
    let gone = fort.standing(&wanted);
    fort.npcs.retain(|&(_, role)| !wanted(role));
    for oid in gone {
        despawn_npc_by_oid(world, oid);
    }
}

/// `Spawn.decreaseCount`, as the corpse goes.
pub(crate) fn schedule_respawn(world: &mut World, npc_oid: i32) {
    let Some(npc) = world.objects.get_component::<FortNpc>(&npc_oid).copied() else {
        return;
    };
    if let Some(fort) = world.forts.get_mut(&npc.fort_id) {
        fort.npcs.retain(|&(oid, _)| oid != npc_oid);
    }
    if npc.respawn_delay > 0 {
        schedule(
            world,
            npc.fort_id,
            i64::from(npc.respawn_delay) * 1000,
            FortTimer::Respawn {
                npc,
                object_id: npc_oid,
            },
        );
    }
}

/// `RespawnTaskManager` → `Spawn.respawnNpc(oldNpc)`: the decayed NPC
/// `object_id` comes back under its own id.
pub(crate) fn respawn(world: &mut World, npc: FortNpc, object_id: i32) {
    let siege = is_under_siege(world, npc.fort_id);
    let wanted = match npc.role {
        FortRole::Resident => true,
        FortRole::NpcCommander => !siege,
        FortRole::Guard => siege,
        FortRole::Merchant => world
            .forts
            .get(&npc.fort_id)
            .is_some_and(|f| f.merchant_there),
        FortRole::Envoy | FortRole::Commander(_) => false,
    };
    if wanted {
        spawn(
            world,
            npc.fort_id,
            npc.role,
            npc.spawn,
            npc.respawn_delay,
            Some(object_id),
        );
    }
}

fn commander(world: &World, npc_oid: i32) -> Option<(FortNpc, i32)> {
    let npc = *world.objects.get_component::<FortNpc>(&npc_oid)?;
    match npc.role {
        FortRole::Commander(n) => Some((npc, n)),
        _ => None,
    }
}

/// `FortCommander.addDamage`: a shout, then ten seconds of silence.
pub(crate) fn commander_was_hit(world: &mut World, npc_oid: i32, attacker_oid: i32) {
    let Some((npc, number)) = commander(world, npc_oid) else {
        return;
    };
    if world.tick < npc.quiet_until {
        return;
    }
    let attacker = crate::game_loop::combat::pvp::acting_player(world, attacker_oid);
    let (line, name) = match number {
        1 => (
            npc_strings::ATTACKING_THE_ENEMY_S_REINFORCEMENTS_IS_NECESSARY,
            None,
        ),
        2 => (
            npc_strings::EVERYONE_CONCENTRATE_YOUR_ATTACKS_ON_S1,
            Some(object_name(world, attacker)),
        ),
        3 => (npc_strings::FIRE_SPIRIT_UNLEASH_YOUR_POWER, None),
        _ => return,
    };
    match name {
        Some(name) => {
            let pkt = server_packets::npc_say_param_typed(
                npc_oid,
                npc.spawn.npc_id,
                NPC_SHOUT,
                line,
                &name,
            );
            crate::game_loop::net::broadcast::broadcast_from(world, npc_oid, &pkt);
        }
        None => crate::game_loop::npc::say::npc_say_typed(world, npc_oid, NPC_SHOUT, line),
    }
    let quiet_until = world.tick + COMMANDER_PAUSE_TICKS;
    if let Some(n) = world.objects.get_component_mut::<FortNpc>(&npc_oid) {
        n.quiet_until = quiet_until;
    }
}

/// `FortCommander.doDie` → `FortSiege.killedCommander`: one barracks taken, or
/// all of them.
pub(crate) fn killed_commander(world: &mut World, npc_oid: i32) {
    let Some((npc, number)) = commander(world, npc_oid) else {
        return;
    };
    let fort_id = npc.fort_id;
    if !is_under_siege(world, fort_id) {
        return;
    }
    let line = match number {
        1 => npc_strings::YOU_MAY_HAVE_BROKEN_OUR_ARROWS,
        2 => npc_strings::AIIEEEE_COMMAND_CENTER,
        3 => npc_strings::AT_LAST_THE_MAGIC_CIRCLE_HAS_WEAKENED,
        _ => npc_strings::I_FEEL_SO_MUCH_GRIEF,
    };
    crate::game_loop::npc::say::npc_say_typed(world, npc_oid, NPC_SHOUT, line);
    let Some(fort) = world.forts.get_mut(&fort_id) else {
        return;
    };
    fort.npcs.retain(|&(oid, _)| oid != npc_oid);
    if fort.commanders().is_empty() {
        fort.restore_task = None;
        super::flags::spawn(world, fort_id);
        for door in door_oids(world, fort_id) {
            let shows_hp = world
                .objects
                .get_component::<Door>(&door)
                .and_then(|d| world.data.door_data.get(d.door_id))
                .is_some_and(|t| t.show_hp);
            if !shows_hp {
                doors::open_door(world, door);
            }
        }
        announce(world, fort_id, sm_ids::ALL_BARRACKS_ARE_OCCUPIED, &[]);
        return;
    }
    if fort.restore_task.is_none() {
        let seq = fort.arm();
        fort.restore_task = Some(seq);
        let minutes = i64::from(world.data.fort_siege.count_down_length);
        schedule(
            world,
            fort_id,
            minutes * super::MINUTE_MS,
            FortTimer::Restore { seq },
        );
    }
    announce(world, fort_id, sm_ids::THE_BARRACKS_HAVE_BEEN_SEIZED, &[]);
}

/// `Fort.getDoors()`.
fn door_oids(world: &World, fort_id: i32) -> Vec<i32> {
    world
        .door_regions
        .values()
        .flatten()
        .copied()
        .filter(|&oid| {
            crate::game_loop::helpers::instance_of(world, oid) == 0
                && maybe_position(world, oid)
                    .and_then(|p| world.data.zone_data.siege_fort_at(p.x, p.y, p.z))
                    == Some(fort_id)
        })
        .collect()
}

/// `Fort.resetDoors`: shut and whole, with what the owner added.
pub(crate) fn reset_doors(world: &mut World, fort_id: i32) {
    for oid in door_oids(world, fort_id) {
        let Some(door_id) = world.objects.get_component::<Door>(&oid).map(|d| d.door_id) else {
            continue;
        };
        let added = world
            .forts
            .get(&fort_id)
            .and_then(|f| f.door_hp.get(&door_id).copied())
            .unwrap_or(0);
        let full = world.data.door_data.get(door_id).map_or(1, |t| t.hp_max) + added;
        let hurt = world
            .objects
            .get_component_mut::<Door>(&oid)
            .is_some_and(|d| std::mem::replace(&mut d.current_hp, full) != full);
        // `doRevive`: a gate broken in the siege blocks again.
        world.geo.doors.set_dead(door_id, false);
        if world.geo.doors.is_open(door_id) {
            doors::close_door(world, oid);
        } else if hurt {
            doors::broadcast_status(world, oid);
        }
    }
}

/// `Fort.openCloseDoor(player, doorId, open)`: the owner clan, its own doors.
pub(crate) fn open_close_door(
    world: &mut World,
    player_oid: i32,
    fort_id: i32,
    door_id: i32,
    open: bool,
) {
    let clan = crate::game_loop::clans::clan_of_or_zero(world, player_oid);
    if clan == 0 || world.forts.get(&fort_id).is_none_or(|f| f.owner_id != clan) {
        return;
    }
    let Some(door) = doors::find_shared_door(world, door_id) else {
        return;
    };
    if !door_oids(world, fort_id).contains(&door) {
        return;
    }
    if open {
        doors::open_door(world, door);
    } else {
        doors::close_door(world, door);
    }
}

/// `Fort.loadFlagPoles`: the static object of kind 3 named after the fortress.
pub(crate) fn flagpole(world: &World, fort_id: i32) -> Option<i32> {
    /// `StaticObject.getType()` of a flagpole.
    const FLAGPOLE: i32 = 3;
    let name = &world.forts.get(&fort_id)?.name;
    let pole = world
        .data
        .static_object_data
        .objects
        .iter()
        .find(|o| o.kind == FLAGPOLE && o.name.starts_with(name.as_str()))?;
    world
        .static_regions
        .get(&data::model::region::region_of(pole.x, pole.y, pole.z))?
        .iter()
        .copied()
        .find(|oid| {
            world
                .objects
                .get_component::<StaticObj>(oid)
                .is_some_and(|s| s.static_id == pole.id)
        })
}

/// `Fort.setVisibleFlag` → `StaticObject.setMeshIndex`.
pub(crate) fn set_flag_visible(world: &mut World, fort_id: i32, raised: bool) {
    let Some(pole) = flagpole(world, fort_id) else {
        return;
    };
    let Some(object) = world.objects.get_component_mut::<StaticObj>(&pole) else {
        return;
    };
    let mesh = i32::from(raised);
    if object.mesh == mesh {
        return;
    }
    object.mesh = mesh;
    let pkt = server_packets::static_object_info(object);
    crate::game_loop::net::broadcast::broadcast_from(world, pole, &pkt);
}

/// Whether the owner still has to answer the envoys.
pub(super) fn undecided(world: &World, fort_id: i32) -> bool {
    world
        .forts
        .get(&fort_id)
        .is_some_and(|f| f.state == STATE_UNDECIDED)
}

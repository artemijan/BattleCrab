//! The stadiums (Java `OlympiadStadium`, `OlympiadStadiumZone`): their
//! instances, doors and buffers, and who hears what inside.

use crate::game_loop::helpers;
use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::space::instances;
use crate::game_loop::world::World;
use data::model::Player;
use data::model::components::space::InstanceId;
use data::model::olympiad::{CompetitionType, MatchState, OlympiadMatch};
use network::server_packets as sp;
use network::server_packets::sm_ids;

/// One `OlympiadStadiumZone` of `zones/olympiad_stadium.xml`.
pub(super) struct Arena {
    /// `instanceId`: the instance template.
    template_id: i32,
    /// `getSpawns().get(0)` and `.get(size / 2)`.
    pub(super) spawns: [(i32, i32, i32); 2],
    /// `getSpectatorSpawns()`, one in each arena.
    pub(super) spectators: (i32, i32, i32),
}

const ARENAS: [Arena; 4] = [
    // Grassy Arena.
    Arena {
        template_id: 147,
        spawns: [(-89597, -252841, -3320), (-86544, -252846, -3320)],
        spectators: (-88077, -252849, -3020),
    },
    // Three Bridges Arena.
    Arena {
        template_id: 148,
        spawns: [(-76949, -252459, -7720), (-73995, -252460, -7720)],
        spectators: (-75503, -252463, -7400),
    },
    // Heros's Vestiges Arena.
    Arena {
        template_id: 149,
        spawns: [(-89480, -239358, -8450), (-86729, -239349, -8450)],
        spectators: (-88099, -239359, -8150),
    },
    // Orbis Arena.
    Arena {
        template_id: 150,
        spawns: [(-76817, -239184, -8192), (-74086, -239183, -8192)],
        spectators: (-75455, -239607, -7850),
    },
];

/// `STADIUM_COUNT`: the stadiums take the four arenas in turn.
pub(crate) const STADIUM_COUNT: usize = 80;

/// The Olympiad Buffer. Two stand in each arena template.
pub(crate) const OLYMPIAD_BUFFER: i32 = 36402;

/// The announcer's half a second, in ticks.
const ANNOUNCE_PERIOD: u64 = 5;

/// `ChatType.NPC_SHOUT`.
const NPC_SHOUT: i32 = 23;
/// "Olympiad class-free individual match is going to begin in Arena $s1 in a
/// moment."
const CLASS_FREE_MATCH_IN_ARENA_S1: i32 = 1300166;
/// "Olympiad class individual match is going to begin in Arena $s1 in a
/// moment."
const CLASS_MATCH_IN_ARENA_S1: i32 = 1300167;

pub(super) fn arena_of(stadium: usize) -> &'static Arena {
    &ARENAS[stadium % ARENAS.len()]
}

/// The stadium's instance. Java makes all eighty at boot; here each is made
/// the first time somebody needs it, and then kept.
pub(super) fn instance_of_stadium(world: &mut World, stadium: usize) -> i32 {
    if let Some(&id) = world.olympiad.stadiums.get(&stadium)
        && world.instances.get(id).is_some()
    {
        return id;
    }
    let template = arena_of(stadium).template_id;
    let id = instances::create_from_template(world, template)
        .unwrap_or_else(|| world.instances.create(0));
    world.olympiad.stadiums.insert(stadium, id);
    // `_buffers…forEach(Npc::deleteMe)`: they stand only before a battle.
    delete_buffers(world, stadium);
    id
}

/// The stadium whose instance `object_id` stands in.
pub(super) fn stadium_of(world: &World, object_id: i32) -> Option<usize> {
    let instance = helpers::instance_of(world, object_id);
    if instance == 0 {
        return None;
    }
    world
        .olympiad
        .stadiums
        .iter()
        .find(|&(_, &id)| id == instance)
        .map(|(&stadium, _)| stadium)
}

/// `_instance.getPlayers()`.
fn players_inside(world: &World, stadium: usize) -> Vec<i32> {
    let Some(&id) = world.olympiad.stadiums.get(&stadium) else {
        return Vec::new();
    };
    world
        .in_game_player_oids()
        .filter(|&oid| helpers::instance_of(world, oid) == id)
        .collect()
}

/// `OlympiadStadium.broadcastPacket`.
pub(super) fn broadcast(world: &World, stadium: usize, packet: &[u8]) {
    for oid in players_inside(world, stadium) {
        helpers::send_to_player(world, oid, packet.to_vec());
    }
}

/// `openDoors` / `closeDoors`.
pub(super) fn set_doors(world: &mut World, stadium: usize, open: bool) {
    let instance = instance_of_stadium(world, stadium);
    let doors: Vec<i32> = world
        .instances
        .get(instance)
        .map(|i| i.doors.clone())
        .unwrap_or_default()
        .iter()
        .filter_map(|oid| {
            world
                .objects
                .get_component::<data::model::door::Door>(oid)
                .map(|d| d.door_id)
        })
        .collect();
    for door in doors {
        instances::open_close_door(world, instance, door, open);
    }
}

/// `spawnBuffers`.
pub(super) fn spawn_buffers(world: &mut World, stadium: usize) {
    delete_buffers(world, stadium);
    let instance = instance_of_stadium(world, stadium);
    let places: Vec<(usize, usize)> = world
        .data
        .instance_templates
        .get(arena_of(stadium).template_id)
        .map(|t| {
            t.groups
                .iter()
                .enumerate()
                .flat_map(|(g, group)| (0..group.npcs.len()).map(move |n| (g, n)))
                .collect()
        })
        .unwrap_or_default();
    for (group, npc) in places {
        instances::spawn_template_npc(world, instance, group, npc, None);
    }
}

/// `deleteBuffers`.
pub(super) fn delete_buffers(world: &mut World, stadium: usize) {
    let Some(&instance) = world.olympiad.stadiums.get(&stadium) else {
        return;
    };
    let buffers: Vec<i32> = world
        .instances
        .get(instance)
        .map(|i| i.npcs.clone())
        .unwrap_or_default()
        .into_iter()
        .filter(|&oid| crate::game_loop::npc::npc_id_of(world, oid) == Some(OLYMPIAD_BUFFER))
        .collect();
    for oid in buffers {
        crate::game_loop::npc::death::despawn_npc_by_oid(world, oid);
    }
}

/// `OlympiadStadium.updateZoneStatusForCharactersInside`: the arena becomes a
/// combat zone for the fighters, or stops being one. F259: Java gives up at
/// the first spectator it meets and leaves the rest without it.
pub(super) fn update_zone_status(world: &mut World, stadium: usize) {
    let started = battle_started(world, stadium);
    for oid in players_inside(world, stadium) {
        if super::is_observing(world, oid) {
            continue;
        }
        crate::game_loop::space::zones::revalidate_zone(world, oid, true);
        if started {
            helpers::send_sm_bare_to_player(world, oid, sm_ids::YOU_HAVE_ENTERED_A_COMBAT_ZONE);
        } else {
            send_left_combat_zone(world, oid);
        }
    }
}

/// What `onExit` and the end of a battle tell a player.
pub(super) fn send_left_combat_zone(world: &World, object_id: i32) {
    helpers::send_sm_bare_to_player(world, object_id, sm_ids::YOU_HAVE_LEFT_A_COMBAT_ZONE);
    helpers::send_to_player(world, object_id, sp::ex_olympiad_match_end());
}

/// `OlympiadGameTask.isBattleStarted()` of a stadium, idle ones included.
pub(super) fn battle_started(world: &World, stadium: usize) -> bool {
    world
        .olympiad
        .match_in(stadium)
        .is_some_and(OlympiadMatch::is_battle_started)
}

/// `ZoneId.PVP` as the stadium sets it: on from the entry, off for the
/// fighters once the battle is over.
pub(crate) fn is_combat_zone(world: &World, object_id: i32) -> bool {
    stadium_of(world, object_id).is_some_and(|stadium| {
        world
            .olympiad
            .match_in(stadium)
            .is_none_or(|m| m.state < MatchState::GameStopped)
    })
}

/// `OlympiadStadiumZone.onEnter`: a battle under way is announced, and who has
/// no business there is sent to town.
pub(crate) fn on_arrival(world: &mut World, object_id: i32) {
    let Some(stadium) = stadium_of(world, object_id) else {
        return;
    };
    if battle_started(world, stadium) {
        helpers::send_sm_bare_to_player(world, object_id, sm_ids::YOU_HAVE_ENTERED_A_COMBAT_ZONE);
        send_match_info(world, stadium, object_id);
    }
    let allowed = world.olympiad.is_in_mode(object_id)
        || super::is_observing(world, object_id)
        || world
            .objects
            .get_component::<Player>(&object_id)
            .is_some_and(|p| p.is_gm(&world.data));
    if allowed {
        return;
    }
    for summon in crate::game_loop::servitor::servitors_of(world, object_id) {
        crate::game_loop::servitor::unsummon(world, summon);
    }
    world.objects.remove_component::<InstanceId>(&object_id);
    let pick = world.roll(i32::MAX) as usize;
    crate::game_loop::death::teleport_to_town(world, object_id, pick);
}

/// `ExOlympiadUserInfo` of one side. A fighter who is gone shows full.
pub(super) fn user_info(world: &World, m: &OlympiadMatch, side: usize) -> Vec<u8> {
    use data::model::components::stats::{PlayerVitals, Vitals};
    let f = &m.fighters[side];
    let hp = world.objects.get_component::<Vitals>(&f.object_id);
    let cp = world.objects.get_component::<PlayerVitals>(&f.object_id);
    let class = world
        .objects
        .get_component::<Player>(&f.object_id)
        .map_or(f.base_class, |p| p.class_id);
    let (cur_hp, max_hp) = hp.map_or((0, 100), |v| (v.cur_hp as i32, v.max_hp));
    let (cur_cp, max_cp) = cp.map_or((0, 100), |v| (v.cur_cp as i32, v.max_cp));
    sp::ex_olympiad_user_info(
        side as u8 + 1,
        f.object_id,
        &f.name,
        class,
        (cur_hp, max_hp),
        (cur_cp, max_cp),
    )
}

/// `AbstractOlympiadGame.sendOlympiadInfo`.
pub(super) fn send_match_info(world: &World, stadium: usize, to: i32) {
    let Some(m) = world.olympiad.match_in(stadium) else {
        return;
    };
    for side in 0..2 {
        helpers::send_to_player(world, to, user_info(world, m, side));
    }
}

/// `Player.broadcastStatusUpdate`'s Olympiad half: during the battle the
/// spectators and the other side see a fighter's HP and CP move.
pub(crate) fn broadcast_status(world: &World, object_id: i32) {
    if !world.olympiad.is_in_mode(object_id) {
        return;
    }
    let Some(m) = world
        .olympiad
        .match_of(object_id)
        .filter(|m| m.is_battle_started())
    else {
        return;
    };
    let Some(side) = m.side_of(object_id) else {
        return;
    };
    let packet = user_info(world, m, side);
    for oid in players_inside(world, m.arena) {
        if oid != object_id {
            helpers::send_to_player(world, oid, packet.clone());
        }
    }
}

/// `EffectList.updateEffectIcons`: the spectators see a fighter's effects.
pub(crate) fn send_effects_to_observers(world: &World, object_id: i32) {
    if !world.olympiad.is_in_mode(object_id) {
        return;
    }
    let Some(arena) = world
        .olympiad
        .match_of(object_id)
        .filter(|m| m.is_battle_started())
        .map(|m| m.arena)
    else {
        return;
    };
    let Some(buffs) = world
        .objects
        .get_component::<data::model::components::skills::Buffs>(&object_id)
    else {
        return;
    };
    let packet = sp::ex_olympiad_spelled_info(object_id, buffs, world.tick);
    for oid in players_inside(world, arena) {
        if super::is_observing(world, oid) {
            helpers::send_to_player(world, oid, packet.clone());
        }
    }
}

/// The next half second the managers have free is for this stadium.
pub(super) fn announce(world: &mut World, stadium: usize) {
    if world.olympiad.to_announce.is_empty() {
        world.scheduler.schedule(
            world.tick + ANNOUNCE_PERIOD,
            ScheduledTask::OlympiadAnnounce,
        );
    }
    world.olympiad.to_announce.push_back(stadium);
}

/// `OlympiadAnnouncer.run`: every Olympiad Manager shouts the next stadium
/// that has filled.
pub(crate) fn announce_next(world: &mut World) {
    let Some(stadium) = world.olympiad.to_announce.pop_front() else {
        return;
    };
    if !world.olympiad.to_announce.is_empty() {
        world.scheduler.schedule(
            world.tick + ANNOUNCE_PERIOD,
            ScheduledTask::OlympiadAnnounce,
        );
    }
    let Some(m) = world.olympiad.match_in(stadium) else {
        return;
    };
    let line = match m.kind {
        CompetitionType::NonClassed => CLASS_FREE_MATCH_IN_ARENA_S1,
        CompetitionType::Classed => CLASS_MATCH_IN_ARENA_S1,
    };
    let number = (stadium + 1).to_string();
    for &manager in world.npcs_with_id(data::model::olympiad::OLYMPIAD_MANAGER_NPC) {
        let packet = sp::npc_say_param_typed(
            manager,
            data::model::olympiad::OLYMPIAD_MANAGER_NPC,
            NPC_SHOUT,
            line,
            &number,
        );
        crate::game_loop::net::broadcast::broadcast_from(world, manager, &packet);
    }
}

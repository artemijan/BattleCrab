use crate::game_loop::helpers;
use crate::game_loop::space::position::maybe_position;
use commons::number::ToNumber;

use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::space::instances;
use crate::game_loop::world::World;
use data::model::components::space::{Movement, Position};
use data::model::ticks::ms_to_ticks;
use network::server_packets;

pub(crate) mod fight;
pub(crate) mod intro;
pub(crate) mod scarlet_ai;

use intro::begin_intro;

pub(crate) const TEMPLATE_ID: i32 = 136;
pub(crate) const GUIDE: i32 = 32011;
pub(crate) const CUBE: i32 = 29061;
const HALL_ALARM: i32 = 18328;

const FIRST_ROOM_DOORS: &[i32] = &[
    17_130_051, 17_130_052, 17_130_053, 17_130_054, 17_130_055, 17_130_056, 17_130_057, 17_130_058,
];
const SECOND_ROOM_DOORS: &[i32] = &[
    17_130_061, 17_130_062, 17_130_063, 17_130_064, 17_130_065, 17_130_066, 17_130_067, 17_130_068,
    17_130_069, 17_130_070,
];
const FIRST_ROUTE_DOORS: &[i32] = &[17_130_042, 17_130_043];
const SECOND_ROUTE_DOORS: &[i32] = &[17_130_045, 17_130_046];

#[derive(Clone, Copy)]
enum Act {
    Intro,
    Fight,
    Finish,
}

fn schedule_act(world: &mut World, act: Act, instance_id: i32, step: u8, delay_ms: u64) {
    let task = match act {
        Act::Intro => ScheduledTask::FrintezzaIntro { instance_id, step },
        Act::Fight => ScheduledTask::FrintezzaFight { instance_id, step },
        Act::Finish => ScheduledTask::FrintezzaFinish { instance_id, step },
    };
    world.schedule_in(ms_to_ticks(delay_ms).max(1), task);
}

fn open_doors(world: &mut World, instance_id: i32, doors: &[i32]) {
    for &door_id in doors {
        instances::open_close_door(world, instance_id, door_id, true);
    }
}

/// The tests' shortcut into the instance, skipping the template's conditions.
#[cfg(test)]
pub(crate) fn try_enter(world: &mut World, player_oid: i32) -> bool {
    let Some(instance_id) = instances::create_from_template(world, TEMPLATE_ID) else {
        return false;
    };
    instances::enter(world, player_oid, instance_id);
    true
}

pub(crate) fn on_monster_killed(
    world: &mut World,
    killer_oid: i32,
    npc_oid: i32,
    template_id: i32,
) {
    let instance_id = helpers::instance_of(world, killer_oid);
    if instance_id == 0 {
        return;
    }
    let status = world.instances.status(instance_id);

    if template_id == HALL_ALARM && status == 0 {
        world.instances.set_status(instance_id, 1);
        let spawned = instances::spawn_group(world, instance_id, "room1");
        set_monsters_count(world, instance_id, spawned.len());
        open_doors(world, instance_id, FIRST_ROOM_DOORS);
        aggro_room(world, instance_id, &spawned, FIRST_ROOM_CENTER);
        return;
    }

    let kill_count = world.instances.get_var(instance_id, "monstersCount");
    world
        .instances
        .set_var(instance_id, "monstersCount", kill_count - 1);
    if kill_count <= 0 {
        match status {
            1 => {
                world.instances.set_status(instance_id, 2);
                let spawned = instances::spawn_group(world, instance_id, "room2_part1");
                set_monsters_count(world, instance_id, spawned.len());
                open_doors(world, instance_id, FIRST_ROUTE_DOORS);
            }
            2 => {
                world.instances.set_status(instance_id, 3);
                let spawned = instances::spawn_group(world, instance_id, "room2_part2");
                set_monsters_count(world, instance_id, spawned.len());
                open_doors(world, instance_id, SECOND_ROOM_DOORS);
                aggro_room(world, instance_id, &spawned, SECOND_ROOM_CENTER);
            }
            3 => {
                world.instances.set_status(instance_id, 4);
                open_doors(world, instance_id, SECOND_ROUTE_DOORS);
                begin_intro(world, instance_id);
            }
            _ => {}
        }
    }

    if world.roll(100) < 5
        && let Some(pos) = maybe_position(world, npc_oid)
    {
        crate::game_loop::items::ground_items::spawn_ground_item(
            world,
            DEWDROP_ITEM,
            1,
            0,
            pos.x,
            pos.y,
            pos.z,
            npc_oid,
            crate::game_loop::items::ground_items::DropSource::Npc,
        );
    }
}

const FIRST_ROOM_CENTER: (i32, i32, i32) = (-87904, -141_296, -9168);
const SECOND_ROOM_CENTER: (i32, i32, i32) = (-87919, -147_013, -9214);

fn aggro_room(world: &mut World, instance_id: i32, room: &[i32], center: (i32, i32, i32)) {
    for &mob in room {
        let players: Vec<i32> = instance_members(world, instance_id)
            .into_iter()
            .filter(|&p| !helpers::is_dead(world, p) && !world.admin_flags(p).hidden)
            .collect();
        if players.is_empty() {
            crate::game_loop::ai::move_npc_to(world, mob, center.0, center.1, center.2);
            continue;
        }
        let target = *world.pick(&players);
        crate::game_loop::npc::minions::add_hate(world, mob, target, 500.0);
        crate::game_loop::ai::set_attack_intention(world, mob);
        crate::game_loop::ai::set_running(world, mob);
    }
}

const DEWDROP_ITEM: i32 = 8556;

/// Right after a `spawnGroup` the alive NPCs are exactly the group just
/// spawned.
fn set_monsters_count(world: &mut World, instance_id: i32, spawned: usize) {
    let count = (spawned.to_i64() - 1).max(0);
    world.instances.set_var(instance_id, "monstersCount", count);
}

const FRINTEZZA: i32 = 29045;
const PORTRAIT_SPAWNS: [[i32; 9]; 4] = [
    [
        29048, -89381, -153_981, -9168, 3368, -89378, -153_968, -9168, 3368,
    ],
    [
        29048, -86234, -152_467, -9168, 37656, -86261, -152_492, -9168, 37656,
    ],
    [
        29049, -89342, -152_479, -9168, -5152, -89311, -152_491, -9168, -5152,
    ],
    [
        29049, -86189, -153_968, -9168, 29456, -86217, -153_956, -9168, 29456,
    ],
];
const CUBE_POS: (i32, i32, i32) = (-87904, -141_296, -9168);
const DUMMY: i32 = 29052;
const DUMMY2: i32 = 29053;
const FRINTEZZA_DUMMY_POS: (i32, i32, i32, i32) = (-87784, -155_083, -9087, 16048);
const OVERHEAD_DUMMY_POS: (i32, i32, i32, i32) = (-87784, -153_298, -9175, 16384);
const PORTRAIT_DUMMY1_POS: (i32, i32, i32, i32) = (-89566, -153_168, -9165, 16048);
const PORTRAIT_DUMMY3_POS: (i32, i32, i32, i32) = (-86004, -153_168, -9165, 16048);
const PORTRAIT_SPLIT_X: i32 = -87784;
const SCARLET_RISE_SKILL: i32 = 5004;
const FRINTEZZA_POS: (i32, i32, i32, i32) = (-87780, -155_086, -9080, 16384);
const SCARLET_POS: (i32, i32, i32, i32) = (-87789, -153_295, -9176, 16384);
const PRELUDE_SKILL: i32 = 5006;
const MOURNFUL_CHORALE_PRELUDE: i32 = 1_000_526;
const INTRO_WAIT_MS: u64 = 10 * 60 * 1000;

/// Arguments are in wire order: force, two angles, time, duration.
#[allow(clippy::too_many_arguments)]
fn camera(
    world: &World,
    instance_id: i32,
    oid: i32,
    force: i32,
    a1: i32,
    a2: i32,
    time: i32,
    lasts: i32,
) {
    instances::broadcast_to_instance(
        world,
        instance_id,
        &camera_packet(oid, force, a1, a2, time, lasts, 0, 0, 1, 0, 0),
    );
}

#[allow(clippy::too_many_arguments)]
fn camera_packet(
    oid: i32,
    force: i32,
    a1: i32,
    a2: i32,
    time: i32,
    lasts: i32,
    turn: i32,
    rise: i32,
    wide: i32,
    rangle: i32,
    unk: i32,
) -> Vec<u8> {
    server_packets::special_camera(
        oid, force, a1, a2, time, 0, lasts, turn, rise, wide, rangle, unk,
    )
}

fn send_packet_x(world: &World, instance_id: i32, left: &[u8], right: &[u8], x: i32) {
    for member in instance_members(world, instance_id) {
        let Some(client_id) = helpers::client_for_player(world, member) else {
            continue;
        };
        let west = world
            .objects
            .get_component::<Position>(&member)
            .is_some_and(|p| p.x < x);
        helpers::send_to_client(
            world,
            client_id,
            if west { left.to_vec() } else { right.to_vec() },
        );
    }
}

fn delete_dummy(world: &mut World, instance_id: i32, key: &str) {
    let oid = var_oid(world, instance_id, key);
    if oid == 0 {
        return;
    }
    world.instances.set_var(instance_id, key, 0);
    crate::game_loop::npc::death::despawn_npc_by_oid(world, oid);
}

fn social(world: &World, instance_id: i32, oid: i32, action: i32) {
    if oid == 0 {
        return;
    }
    instances::broadcast_to_instance(
        world,
        instance_id,
        &server_packets::social_action(oid, action),
    );
}

fn set_players_frozen(world: &mut World, instance_id: i32, frozen: bool) {
    for member in instance_members(world, instance_id) {
        if frozen {
            world.objects.remove_component::<Movement>(&member);
        }
        set_paralyzed(world, member, frozen);
    }
}

fn instance_members(world: &World, instance_id: i32) -> Vec<i32> {
    world
        .instances
        .get(instance_id)
        .map_or_default(|i| i.members.keys().copied().collect())
}

fn spawn_frozen(
    world: &mut World,
    instance_id: i32,
    npc_id: i32,
    x: i32,
    y: i32,
    z: i32,
    heading: i32,
    invul: bool,
) -> Option<i32> {
    let oid = instances::spawn_npc(world, instance_id, npc_id, x, y, z, heading)?;
    set_frozen(world, oid, true, invul);
    Some(oid)
}

fn set_frozen(world: &mut World, oid: i32, paralyzed: bool, invul: bool) {
    crate::game_loop::helpers::update_admin_flags(world, oid, |flags| {
        flags.paralyzed = paralyzed;
        flags.invul = invul;
    });
}

fn set_paralyzed(world: &mut World, player_oid: i32, on: bool) {
    crate::game_loop::helpers::update_admin_flags(world, player_oid, |f| f.paralyzed = on);
    crate::game_loop::character::player_info::broadcast_user_info(world, player_oid);
}

fn var_oid(world: &World, instance_id: i32, key: &str) -> i32 {
    world.instances.get_var(instance_id, key).to_i32()
}

// At 20% Scarlet1 is replaced by its final form Scarlet2.

pub(crate) const SCARLET1: i32 = 29046;
pub(crate) const SCARLET2: i32 = 29047;
const FIRST_MORPH_SKILL: i32 = 5017;
const INTRO_SKILL: i32 = 5004;
const FIRST_SCARLET_WEAPON: i32 = 8204;
const SECOND_SCARLET_WEAPON: i32 = 7903;
const PORTRAIT_IDS: [i32; 2] = [29048, 29049];
const DEMON_IDS: [i32; 2] = [29050, 29051];

const STEP_FIRST_MORPH: u8 = 1;
const STEP_SECOND_MORPH: u8 = 2;
pub(crate) const MORPH_CAMERA: u8 = 10;

fn alive_in_instance(world: &World, instance_id: i32, ids: &[i32]) -> Vec<i32> {
    world.instances.get(instance_id).map_or_default(|i| {
        i.npcs
            .iter()
            .copied()
            .filter(|&oid| {
                crate::game_loop::npc::npc_id_of(world, oid).is_some_and(|id| ids.contains(&id))
                    && !helpers::is_dead(world, oid)
            })
            .collect()
    })
}

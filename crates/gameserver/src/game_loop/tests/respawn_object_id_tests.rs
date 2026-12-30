//! `Spawn.respawnNpc(oldNpc)`: a decayed NPC comes back as the same object,
//! under its old id, from a spawn line, a fort or a castle's garrison.

use super::*;
use crate::game_loop::scheduler::ScheduledTask;
use data::model::fort::{Fort, FortNpc, FortRole};
use data::model::siege::{GuardSlot, Siege, SiegeSpawn};

const FORT: i32 = 101;
const CASTLE: i32 = 3;
const FOLK: i32 = 90_451;

fn spot() -> SiegeSpawn {
    SiegeSpawn {
        npc_id: FOLK,
        x: 100,
        y: 100,
        z: 0,
        heading: 0,
    }
}

/// `Spawn.respawnNpc(oldNpc)`: the decayed NPC comes back as the same object,
/// under its old id, so a selection kept out of view points at it again.
#[test]
fn a_respawn_keeps_the_object_id() {
    let (mut world, ..) = admin_world();
    register_npc_kind(&mut world, 90_441, "Folk");
    let mut def = spawn_line(90_441);
    def.loc = Some(data::spawn_data::FixedLoc {
        x: 100,
        y: 100,
        z: 0,
        heading: 0,
    });
    world.data.spawn_data.spawns.push(spawn_line_template(def));
    let idx = world.data.spawn_data.spawns.len() - 1;
    let oid = game_loop::npc::spawn::spawn_one(&mut world, idx, 0, 0).expect("spawned");

    game_loop::npc::death::on_decay(&mut world, oid);
    assert!(!world.objects.contains_id(&oid));
    let armed = world
        .scheduler
        .pending_tasks_for_test()
        .into_iter()
        .find_map(|t| match t {
            ScheduledTask::NpcRespawn { object_id, .. } => Some(object_id),
            _ => None,
        });
    assert_eq!(armed, Some(Some(oid)));

    let next_before = world.next_npc_object_id;
    game_loop::npc::death::handle_npc_respawn(&mut world, idx, 0, 0, Some(oid));
    assert!(world.objects.contains_id(&oid), "back under its own id");
    assert_eq!(world.next_npc_object_id, next_before, "no new id drawn");
    assert_eq!(
        world
            .objects
            .get_component::<data::model::npc::Npc>(&oid)
            .map(|n| n.npc_id),
        Some(90_441)
    );
}

/// `Spawn.respawnNpc(oldNpc)` for a fortress NPC: it comes back under its
/// own object id, and no new id is drawn.
#[test]
fn a_fortress_respawn_keeps_the_object_id() {
    let (mut world, ..) = test_world();
    register_npc_kind(&mut world, FOLK, "Folk");
    world.forts.insert(
        FORT,
        Fort {
            id: FORT,
            ..Default::default()
        },
    );
    let s = spot();
    let oid = game_loop::npc::spawn::spawn_npc_at(&mut world, FOLK, s.x, s.y, s.z, s.heading)
        .expect("spawned");
    world.objects.add_components(
        &oid,
        FortNpc {
            fort_id: FORT,
            role: FortRole::Resident,
            spawn: s,
            respawn_delay: 60,
            quiet_until: 0,
        },
    );
    world
        .forts
        .get_mut(&FORT)
        .unwrap()
        .npcs
        .push((oid, FortRole::Resident));

    game_loop::npc::death::on_decay(&mut world, oid);
    assert!(!world.objects.contains_id(&oid));
    let next_before = world.next_npc_object_id;
    advance_ticks(&mut world, 601);

    assert!(world.objects.contains_id(&oid), "back under its own id");
    assert_eq!(world.next_npc_object_id, next_before, "no new id drawn");
    assert_eq!(
        world.forts[&FORT].standing(|r| r == FortRole::Resident),
        vec![oid]
    );
    assert_eq!(
        world
            .objects
            .get_component::<FortNpc>(&oid)
            .map(|n| n.fort_id),
        Some(FORT)
    );
}

/// `Spawn.respawnNpc(oldNpc)` for a castle garrison guard: the slot's guard
/// comes back under its own object id.
#[test]
fn a_siege_guard_respawn_keeps_the_object_id() {
    let (mut world, ..) = test_world();
    register_npc_kind(&mut world, FOLK, "Folk");
    let s = spot();
    let oid = game_loop::npc::spawn::spawn_npc_at(&mut world, FOLK, s.x, s.y, s.z, s.heading)
        .expect("spawned");
    let mut siege = Siege::new(CASTLE);
    siege.guards.push(GuardSlot {
        spawn: s,
        respawn_delay: 60,
        oid,
        do_respawn: true,
        tower_oid: 0,
    });
    siege.spawned_npcs.push(oid);
    world.sieges.insert(CASTLE, siege);

    game_loop::npc::death::on_decay(&mut world, oid);
    assert!(!world.objects.contains_id(&oid));
    let armed = world
        .scheduler
        .pending_tasks_for_test()
        .into_iter()
        .find_map(|t| match t {
            ScheduledTask::SiegeGuardRespawn { object_id, .. } => Some(object_id),
            _ => None,
        });
    assert_eq!(armed, Some(oid));
    let next_before = world.next_npc_object_id;
    advance_ticks(&mut world, 601);

    assert!(world.objects.contains_id(&oid), "back under its own id");
    assert_eq!(world.next_npc_object_id, next_before, "no new id drawn");
    assert_eq!(world.sieges[&CASTLE].guards[0].oid, oid);
    assert!(world.sieges[&CASTLE].spawned_npcs.contains(&oid));
}

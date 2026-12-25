//! Round 45 backlog, respawn and saved-move tail
//! (`parity-audit-2026-12-24-round45-backlog-ai.md`). Deterministic: no roll
//! decides an outcome, and no wall clock is read.

use super::*;
use crate::game_loop::scheduler::ScheduledTask;
use data::model::PlayerIntent;
use data::model::components::combat::{QueuedAction, SkillsDisabled};
use data::model::fort::{Fort, FortNpc, FortRole};
use data::model::siege::{GuardSlot, Siege, SiegeSpawn};
use network::server_packets::opcodes;

const ME: i32 = 4501;
const NEAR: i32 = 4502;
const FORT: i32 = 101;
const CASTLE: i32 = 3;
const FOLK: i32 = 90_451;

fn count(pkts: &[Vec<u8>], opcode: u8) -> usize {
    pkts.iter().filter(|p| p.first() == Some(&opcode)).count()
}

fn spot() -> SiegeSpawn {
    SiegeSpawn {
        npc_id: FOLK,
        x: 100,
        y: 100,
        z: 0,
        heading: 0,
    }
}

/// A move saved outside a swing while skill-disabled (here: saved again at a
/// cast's end) waits in `_nextIntention` with the intention standing: the
/// per-tick think neither replays it nor answers `ActionFailed`, and the next
/// `FINISH_CASTING` (skills free again) walks it.
#[test]
fn a_move_saved_after_a_cast_waits_for_the_next_event() {
    let (mut world, ..) = test_world();
    let mut rx = ingame_player(&mut world, 1, ME, 0, 0, 0);
    let _near = ingame_player(&mut world, 2, NEAR, 10, 0, 0);
    world.objects.add_components(&ME, SkillsDisabled);
    world.objects.add_components(
        &ME,
        Intent(PlayerIntent::Follow {
            target_object_id: NEAR,
        }),
    );
    world
        .objects
        .add_components(&ME, QueuedAction::Move { x: 500, y: 0, z: 0 });
    drain(&mut rx);

    combat::run_queued_action(&mut world, ME, true);
    assert_eq!(count(&drain(&mut rx), opcodes::ACTION_FAIL), 1);

    for _ in 0..20 {
        world.tick += 1;
        combat::player_combat_tick(&mut world);
    }
    assert_eq!(
        count(&drain(&mut rx), opcodes::ACTION_FAIL),
        0,
        "no per-tick replay"
    );
    assert!(matches!(
        world.objects.get_component::<QueuedAction>(&ME),
        Some(QueuedAction::Move { x: 500, .. })
    ));
    assert!(!crate::game_loop::space::position::is_moving(&world, ME));

    world.objects.remove_component::<SkillsDisabled>(&ME);
    combat::run_queued_action(&mut world, ME, true);
    assert!(crate::game_loop::space::position::is_moving(&world, ME));
    assert!(!world.objects.has_component::<QueuedAction>(&ME));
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

//! Round 23, the backlog's bosses/instances lines
//! (`parity-audit-2026-12-24-round23-backlog-bosses.md`). Deterministic:
//! every roll that matters is forced.

use super::tvt_tests::fighting_arena;
use super::*;
use crate::game_loop::combat::duel;
use crate::game_loop::events::tvt;
use crate::game_loop::scheduler::{ScheduledTask, Scheduler};
use data::model::components::social::PartyRef;
use data::model::components::space::{InstanceId, Position};

/// `cancel_where` drops exactly the tasks its predicate picks.
#[test]
fn cancel_where_drops_only_the_picked_tasks() {
    let mut s = Scheduler::new();
    s.schedule(5, ScheduledTask::TvtScoreBoard);
    s.schedule(6, ScheduledTask::DuelTick { duel_id: 9 });
    s.schedule(7, ScheduledTask::TvtTeleportOut);
    s.cancel_where(|t| {
        matches!(
            t,
            ScheduledTask::TvtScoreBoard | ScheduledTask::TvtTeleportOut
        )
    });
    let left = s.pending_tasks_for_test();
    assert_eq!(left.len(), 1);
    assert!(matches!(left[0], ScheduledTask::DuelTick { duel_id: 9 }));
}

fn is_tvt_task(t: &ScheduledTask) -> bool {
    matches!(
        t,
        ScheduledTask::TvtTeleportToArena
            | ScheduledTask::TvtStartFight
            | ScheduledTask::TvtEndFight
            | ScheduledTask::TvtResurrect { .. }
            | ScheduledTask::TvtInactivity { .. }
            | ScheduledTask::TvtCountdown { .. }
            | ScheduledTask::TvtRegistrationWarn { .. }
            | ScheduledTask::TvtScoreBoard
            | ScheduledTask::TvtTeleportOut
    )
}

/// A stopped TvT leaves none of its phase timers behind to fire into the
/// next event (Java cancels them with the event).
#[test]
fn a_stopped_tvt_leaves_no_phase_timer_behind() {
    let (mut world, _oids) = fighting_arena(4);
    assert!(
        world
            .scheduler
            .pending_tasks_for_test()
            .iter()
            .any(is_tvt_task),
        "the fight has its timers queued"
    );
    assert!(tvt::event_stop(&mut world));
    assert!(
        !world
            .scheduler
            .pending_tasks_for_test()
            .iter()
            .any(is_tvt_task),
        "every TvT timer is cancelled"
    );
}

/// Two two-member parties, and a party duel challenged and accepted, at the
/// accept.
fn party_duel_accepted(world: &mut World) {
    let _ra = ingame_caster(world, 1, 2001, 0, 0);
    let _ra2 = ingame_caster(world, 2, 2002, 50, 0);
    let _rb = ingame_caster(world, 3, 2003, 100, 0);
    let _rb2 = ingame_caster(world, 4, 2004, 150, 0);
    for oid in [2001, 2002, 2003, 2004] {
        let v = world.objects.get_component_mut::<Vitals>(&oid).unwrap();
        v.cur_hp = v.max_hp as f64;
        v.cur_mp = v.max_mp as f64;
    }
    for (leader, member) in [(2001, 2002), (2003, 2004)] {
        let pid = world.next_party_id;
        world.next_party_id += 1;
        let seq = world.next_request_seq();
        world.parties.insert(
            pid,
            model::party::Party::new(leader, LootRule::FindersKeepers, seq),
        );
        world.objects.add_components(&leader, PartyRef(pid));
        crate::game_loop::party::add_party_member(world, pid, member);
    }
    let name = world
        .objects
        .get_component::<data::model::Player>(&2003)
        .unwrap()
        .name
        .clone();
    let mut w = PacketWriter::new();
    w.write_string(&name);
    w.write_i32(1);
    duel::handle_request_duel_start(world, 1, &w.into_bytes());
    let mut w = PacketWriter::new();
    w.write_i32(1);
    w.write_i32(0);
    w.write_i32(1);
    duel::handle_request_duel_answer(world, 3, &w.into_bytes());
}

/// `teleportPlayers`: each team lands on a spot of its half of the arena
/// zone's spawn list; the arena closes as the duel is decided, 5 s before
/// the teleport home.
#[test]
fn a_party_duel_spawns_in_each_half_and_closes_its_arena_when_decided() {
    let (mut world, ..) = test_world();
    party_duel_accepted(&mut world);
    // Three Bridges (148); team A spot 2 of 0..3, team B spot 1 of 3..6.
    world.force_rolls([1, 2, 1]);
    advance_ticks(&mut world, 31);
    let inst = world.duels.values().next().unwrap().instance_id;
    assert!(inst != 0);
    for (oid, x) in [
        (2001, -76887),
        (2002, -76887),
        (2003, -74019),
        (2004, -74019),
    ] {
        assert_eq!(
            world.objects.get_component::<Position>(&oid).unwrap().x,
            x,
            "{oid} on its team's spot"
        );
        assert_eq!(
            world.objects.get_component::<InstanceId>(&oid).map(|i| i.0),
            Some(inst)
        );
    }
    advance_ticks(&mut world, 200 + 31);
    let duel_id = *world.duels.keys().next().unwrap();
    assert!(duel::duel_lethal_guard(&mut world, 2004, 1e9));
    assert!(duel::duel_lethal_guard(&mut world, 2003, 1e9));
    // The next condition check decides it: the arena goes at once.
    advance_ticks(&mut world, 10);
    assert!(world.duels.contains_key(&duel_id), "the end is 5 s away");
    assert!(
        !world.instances.contains(inst),
        "the arena closed on the decision"
    );
    advance_ticks(&mut world, 51);
    assert!(world.duels.is_empty());
    assert_eq!(
        world.objects.get_component::<Position>(&2003).unwrap().x,
        100,
        "home again"
    );
}

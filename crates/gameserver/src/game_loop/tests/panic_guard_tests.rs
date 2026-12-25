//! `game_loop::panic_guard`: a panic costs the work it happened in and nothing
//! else, and a stream of them stops the server.

use super::*;
use crate::game_loop::panic_guard;
use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::script_hooks::ScriptHooks;

static BAD_HOOKS: ScriptHooks = ScriptHooks {
    sprigant_trap: |_, _| panic!("a bad script"),
    sin_eater_talk_beat: |world, pet_oid| world.login.max_players = pet_oid,
    ..ScriptHooks::NONE
};

/// A bad timer (here a script hook) must not take the timers due after it in
/// the same tick.
#[test]
fn a_panicking_timer_costs_only_itself() {
    let (mut world, ..) = combat_test_world();
    world.panics.contain_in_tests = true;
    world.script_hooks = &BAD_HOOKS;
    let now = world.tick;
    world
        .scheduler
        .schedule(now, ScheduledTask::SprigantTrap { npc_oid: 1 });
    world
        .scheduler
        .schedule(now, ScheduledTask::SinEaterTalk { pet_oid: 77 });

    crate::game_loop::tasks::apply_due_tasks(&mut world);

    assert_eq!(world.login.max_players, 77, "the second timer ran");
    assert!(!world.panics.tripped());
}

/// In the unit tests a panic stays a failure, or the guards would hide bugs
/// from the whole suite.
#[test]
#[should_panic(expected = "a bad script")]
fn a_contained_panic_still_fails_a_test() {
    let (mut world, ..) = combat_test_world();
    panic_guard::contain(&mut world, String::new, |_| panic!("a bad script"));
}

/// One NPC failing on every 1 s think stays under the limit for good; a step
/// failing every tick reaches it in ten seconds.
#[test]
fn only_a_stream_of_panics_stops_the_server() {
    let fail = |world: &mut World| {
        assert!(!panic_guard::contain(world, String::new, |_| panic!("x")));
    };
    let (mut world, ..) = combat_test_world();
    world.panics.contain_in_tests = true;
    for _ in 0..300 {
        world.tick += 10;
        fail(&mut world);
        assert!(!world.panics.tripped());
    }
    world.tick += 600;
    for _ in 0..99 {
        world.tick += 1;
        fail(&mut world);
    }
    assert!(!world.panics.tripped());
    fail(&mut world);
    assert!(world.panics.tripped());
}

//! Round 37 backlog, cast-intention tail
//! (`parity-audit-2026-12-24-round37-backlog-tail.md`). Deterministic: no
//! roll is drawn, no wall clock is read by what is asserted.

use super::*;
use data::model::components::combat::{Casting, Intent, QueuedAction};
use data::model::components::space::{Movement, PathWait, Position};
use network::server_packets::opcodes;

const ME: i32 = 37_101;

fn count(pkts: &[Vec<u8>], opcode: u8) -> usize {
    pkts.iter().filter(|p| p[0] == opcode).count()
}

/// Puts the walking caster at `x` with the walk over, as if it had arrived,
/// and runs the cast think there.
pub(crate) fn arrive_and_think(world: &mut World, oid: i32, x: i32) {
    world.objects.remove_component::<Movement>(&oid);
    world.objects.remove_component::<PathWait>(&oid);
    world.objects.get_component_mut::<Position>(&oid).unwrap().x = x;
    crate::game_loop::combat::player_cast_think(world, oid);
}

/// `castSkill`'s checks run in `doCast`, after the walk: a far cast short of
/// MP walks first and is refused on arrival, then goes IDLE.
#[test]
fn a_far_cast_short_of_mp_walks_before_the_refusal() {
    let (mut world, _db, _l) = combat_test_world();
    let mut a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let npc_oid = NPC_OID + 3_701;
    spawn_targeted_monster(&mut world, &mut a_rx, npc_oid, 700);
    world
        .objects
        .get_component_mut::<Vitals>(&3001)
        .unwrap()
        .cur_mp = 0.0;

    handle_request_magic_skill_use(&mut world, 1, &magic_skill_use_body(1177, false));

    let pkts = drain(&mut a_rx);
    assert_eq!(count(&pkts, opcodes::SYSTEM_MESSAGE), 0, "no refusal yet");
    assert!(world.objects.has_component::<Intent>(&3001), "walks first");

    arrive_and_think(&mut world, 3001, 600);

    let pkts = drain(&mut a_rx);
    assert_eq!(
        ids_after_opcode(&pkts, opcodes::SYSTEM_MESSAGE),
        vec![server_packets::sm_ids::NOT_ENOUGH_MP]
    );
    assert!(!world.objects.has_component::<Intent>(&3001));
    assert!(!world.objects.has_component::<Casting>(&3001));
}

/// A cast target that dies on the way is walked to; the arrival's `doCast`
/// target handler (`sendMessage == false`) refuses it with a bare
/// `ActionFailed` and IDLE.
#[test]
fn a_cast_target_dead_on_arrival_fails_silently() {
    let (mut world, _db, _l) = combat_test_world();
    let mut a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let npc_oid = NPC_OID + 3_702;
    spawn_targeted_monster(&mut world, &mut a_rx, npc_oid, 700);

    handle_request_magic_skill_use(&mut world, 1, &magic_skill_use_body(1177, false));
    world
        .objects
        .get_component_mut::<Vitals>(&npc_oid)
        .unwrap()
        .dead = true;
    crate::game_loop::combat::player_cast_think(&mut world, 3001);
    assert!(
        world.objects.has_component::<Intent>(&3001),
        "a dead target is walked to"
    );
    drain(&mut a_rx);

    arrive_and_think(&mut world, 3001, 600);

    let pkts = drain(&mut a_rx);
    assert_eq!(count(&pkts, opcodes::SYSTEM_MESSAGE), 0);
    assert_eq!(count(&pkts, opcodes::ACTION_FAIL), 1);
    assert!(!world.objects.has_component::<Intent>(&3001));
    assert!(!world.objects.has_component::<Casting>(&3001));
}

/// `onActionForgetObject`'s `abortCast(sc -> sc.getTarget() == object)`: the
/// cast target leaving sight aborts the cast of a caster with nothing
/// selected (`canAbortCast`).
#[test]
fn a_forgotten_cast_target_aborts_an_unselected_cast() {
    let (mut world, ..) = cast_test_world();
    let mut a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let _b_rx = ingame_caster(&mut world, 2, 3002, 100, 0);
    handle_action(&mut world, 1, &action_body(3002, 0));
    handle_request_magic_skill_use(&mut world, 1, &magic_skill_use_body(1015, false));
    assert!(world.objects.has_component::<Casting>(&3001));
    crate::game_loop::combat::target::drop_target_notify(&mut world, 3001);
    drain(&mut a_rx);

    crate::game_loop::space::visibility::on_leave_world(&mut world, 3002);

    assert!(!world.objects.has_component::<Casting>(&3001));
    assert_eq!(
        count(&drain(&mut a_rx), opcodes::MAGIC_SKILL_CANCELED),
        1,
        "the abort stops the animation"
    );
}

/// The same departure with the target still selected: Java notifies the AI
/// before its `setTarget(null)`, so `canAbortCast` fails and the cast goes on.
#[test]
fn a_forgotten_cast_target_still_selected_keeps_the_cast() {
    let (mut world, ..) = cast_test_world();
    let mut a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let _b_rx = ingame_caster(&mut world, 2, 3002, 100, 0);
    handle_action(&mut world, 1, &action_body(3002, 0));
    handle_request_magic_skill_use(&mut world, 1, &magic_skill_use_body(1015, false));
    drain(&mut a_rx);

    crate::game_loop::space::visibility::on_leave_world(&mut world, 3002);

    assert!(world.objects.has_component::<Casting>(&3001));
    assert_eq!(count(&drain(&mut a_rx), opcodes::MAGIC_SKILL_CANCELED), 0);
}

/// A teleport's `setTarget(null)` runs before `decayMe`, whose forget at the
/// leaver's own AI then aborts a cast aimed at anything it saw, even though
/// `teleToLocation`'s own `abortCast()` found the target still selected.
#[test]
fn a_teleport_aborts_a_cast_at_a_selected_target() {
    let (mut world, ..) = cast_test_world();
    let mut a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let _b_rx = ingame_caster(&mut world, 2, 3002, 100, 0);
    handle_action(&mut world, 1, &action_body(3002, 0));
    handle_request_magic_skill_use(&mut world, 1, &magic_skill_use_body(1015, false));
    assert!(world.objects.has_component::<Casting>(&3001));
    drain(&mut a_rx);

    crate::game_loop::combat::death::restart::teleport_player(&mut world, 3001, 5_000, 5_000, 0);

    assert!(!world.objects.has_component::<Casting>(&3001));
    assert_eq!(count(&drain(&mut a_rx), opcodes::MAGIC_SKILL_CANCELED), 1);
}

/// `teleToLocation` clears `_queuedSkill` only through an abort: a skill
/// queued mid-swing, with no cast running, survives the teleport.
#[test]
fn a_teleport_keeps_a_skill_queued_with_no_cast() {
    let (mut world, _db, _l) = combat_test_world();
    let _rx = ingame_player(&mut world, 1, ME, 0, 0, 0);
    world.objects.add_components(
        &ME,
        QueuedAction::Skill {
            skill_id: 1177,
            ctrl: false,
            shift: false,
        },
    );

    crate::game_loop::combat::death::restart::teleport_player(&mut world, ME, 5_000, 5_000, 0);

    assert!(matches!(
        world.objects.get_component::<QueuedAction>(&ME),
        Some(QueuedAction::Skill { skill_id: 1177, .. })
    ));
}

/// A held-back move is `_nextIntention`, which the teleport's IDLE forgets.
#[test]
fn a_teleport_forgets_a_queued_move() {
    let (mut world, _db, _l) = combat_test_world();
    let _rx = ingame_player(&mut world, 1, ME, 0, 0, 0);
    world
        .objects
        .add_components(&ME, QueuedAction::Move { x: 50, y: 50, z: 0 });

    crate::game_loop::combat::death::restart::teleport_player(&mut world, ME, 5_000, 5_000, 0);

    assert!(!world.objects.has_component::<QueuedAction>(&ME));
}

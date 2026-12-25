//! Round 44 backlog, despawn/stun tail
//! (`parity-audit-2026-12-24-round44-backlog-ai.md`). Deterministic: no roll
//! is drawn that decides an outcome, and no wall clock is read.

use super::*;
use crate::game_loop::scheduler::ScheduledTask;
use data::model::PlayerIntent;
use data::model::components::combat::{AttackState, QueuedAction, SkillsDisabled, TargetRef};
use data::model::skill::Skill;
use data::model::skill::effect_flag;
use data::model::skill::effects::SkillEffect;
use network::server_packets::opcodes;

const ME: i32 = 4401;
const NEAR: i32 = 4402;
/// Region x cells are 2048 wide: `ME` stands in cell 0, the NPC in cell 2
/// (not adjacent), `NEAR` in cell 1 (adjacent to it).
const HOLDER_X: i32 = 2_047;
const NEAR_X: i32 = 3_000;
const NPC_X: i32 = 4_100;
const STUN: i32 = 9_441;

fn count(pkts: &[Vec<u8>], opcode: u8) -> usize {
    pkts.iter().filter(|p| p.first() == Some(&opcode)).count()
}

fn target_of(world: &World, oid: i32) -> Option<i32> {
    world
        .objects
        .get_component::<TargetRef>(&oid)
        .and_then(|t| t.0)
}

fn stun(world: &mut World, oid: i32) {
    world.data.skill_data.insert_for_test(Skill {
        id: STUN,
        level: 1,
        effects: vec![SkillEffect::BlockActions {
            allowed_skills: vec![],
        }],
        ..Default::default()
    });
    give_flag_buff(world, oid, STUN, effect_flag::BLOCK_ACTIONS);
}

fn queued_move(world: &World) -> bool {
    matches!(
        world.objects.get_component::<QueuedAction>(&ME),
        Some(QueuedAction::Move { x: 500, .. })
    )
}

/// A swing in flight with its `READY_TO_ACT` armed, as `doAutoAttack` leaves
/// it.
fn swing(world: &mut World) -> u64 {
    let end = world.tick + 5;
    world.objects.add_components(
        &ME,
        AttackState {
            attack_end_tick: end,
            ..Default::default()
        },
    );
    world.scheduler.schedule(
        end,
        ScheduledTask::AttackFinish {
            object_id: ME,
            swing_seq: 0,
        },
    );
    end
}

/// `removeVisibleObject(object, oldRegion)`: `setTarget(null)` runs only in
/// the surrounding regions. The player beside the NPC's region loses the
/// selection; the one two regions away keeps it.
#[test]
fn a_despawn_releases_only_the_selections_around_it() {
    let (mut world, _db, _l) = combat_test_world();
    let mut rx = ingame_caster(&mut world, 1, ME, HOLDER_X, 0);
    let mut near_rx = ingame_caster(&mut world, 2, NEAR, NEAR_X, 0);
    let npc_oid = NPC_OID + 4_401;
    spawn_targeted_monster(&mut world, &mut rx, npc_oid, NPC_X);
    world
        .objects
        .add_components(&NEAR, TargetRef(Some(npc_oid)));
    assert_eq!(target_of(&world, ME), Some(npc_oid));
    drain(&mut near_rx);

    crate::game_loop::npc::death::despawn_npc_by_oid(&mut world, npc_oid);

    assert_eq!(target_of(&world, ME), Some(npc_oid), "out of view: kept");
    assert_eq!(target_of(&world, NEAR), None, "around: released");
    assert_eq!(count(&drain(&mut near_rx), opcodes::TARGET_UNSELECTED), 1);
}

/// `Spawn.respawnNpc(oldNpc)`: the decayed NPC comes back as the same object,
/// under its old id, so a selection kept out of view points at it again.
#[test]
fn a_respawn_keeps_the_object_id() {
    let (mut world, ..) = admin_world();
    register_npc_kind(&mut world, 90_441, "Folk");
    let mut def = super::npc_tests::spawn_line(90_441);
    def.loc = Some(data::spawn_data::FixedLoc {
        x: 100,
        y: 100,
        z: 0,
        heading: 0,
    });
    world
        .data
        .spawn_data
        .spawns
        .push(super::npc_tests::spawn_line_template(def));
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

/// `abortAttack` (the stun's `startParalyze`) cancels the swing's
/// `READY_TO_ACT`: the held-back action is not replayed at the swing's end.
#[test]
fn an_aborted_swing_sends_no_ready_to_act() {
    let (mut world, ..) = test_world();
    let mut rx = ingame_player(&mut world, 1, ME, 0, 0, 0);
    let end = swing(&mut world);
    world
        .objects
        .add_components(&ME, QueuedAction::Move { x: 500, y: 0, z: 0 });
    combat::abort_attack(&mut world, ME);
    drain(&mut rx);

    world.tick = end;
    crate::game_loop::tasks::apply_due_tasks(&mut world);

    assert!(queued_move(&world), "the move waits");
    assert!(!crate::game_loop::space::position::is_moving(&world, ME));
    assert_eq!(count(&drain(&mut rx), opcodes::ACTION_FAIL), 0);
}

/// Stunned with a saved move and the attack intention standing: no
/// `READY_TO_ACT` comes, so the think replays nothing and sends nothing,
/// tick after tick; the stun's end forgets the move.
#[test]
fn a_stunned_player_s_saved_move_waits_silently() {
    let (mut world, ..) = test_world();
    let mut rx = ingame_player(&mut world, 1, ME, 0, 0, 0);
    stun(&mut world, ME);
    world.objects.add_components(
        &ME,
        Intent(PlayerIntent::Attack {
            target_object_id: NPC_OID,
        }),
    );
    world
        .objects
        .add_components(&ME, QueuedAction::Move { x: 500, y: 0, z: 0 });
    drain(&mut rx);

    for _ in 0..5 {
        world.tick += 1;
        combat::player_combat_tick(&mut world);
    }

    assert!(queued_move(&world));
    assert_eq!(count(&drain(&mut rx), opcodes::ACTION_FAIL), 0);
    crate::game_loop::skills::effects::handle_buff_expire(&mut world, ME, STUN);
    assert!(!world.objects.has_component::<QueuedAction>(&ME));
}

/// Skill-blocked at the swing's end: `onActionReadyToAct` →
/// `onIntentionMoveTo` answers `ActionFailed` and saves the move, then sets
/// `_nextIntention = null` — the move is gone, and nothing repeats.
#[test]
fn a_skill_blocked_ready_to_act_fails_the_move_once_and_drops_it() {
    let (mut world, ..) = test_world();
    let mut rx = ingame_player(&mut world, 1, ME, 0, 0, 0);
    world.objects.add_components(&ME, SkillsDisabled);
    let end = swing(&mut world);
    world
        .objects
        .add_components(&ME, QueuedAction::Move { x: 500, y: 0, z: 0 });
    drain(&mut rx);

    world.tick = end;
    crate::game_loop::tasks::apply_due_tasks(&mut world);
    combat::player_combat_tick(&mut world);
    world.tick += 1;
    combat::player_combat_tick(&mut world);

    assert_eq!(count(&drain(&mut rx), opcodes::ACTION_FAIL), 1);
    assert!(!world.objects.has_component::<QueuedAction>(&ME));
    assert!(!crate::game_loop::space::position::is_moving(&world, ME));
}

/// Skill-blocked at a cast's end: `onActionFinishCasting` →
/// `onIntentionMoveTo` answers `ActionFailed` and the saved move stays.
#[test]
fn a_skill_blocked_cast_end_fails_the_move_and_keeps_it() {
    let (mut world, ..) = test_world();
    let mut rx = ingame_player(&mut world, 1, ME, 0, 0, 0);
    world.objects.add_components(&ME, SkillsDisabled);
    world
        .objects
        .add_components(&ME, QueuedAction::Move { x: 500, y: 0, z: 0 });
    drain(&mut rx);

    combat::run_queued_action(&mut world, ME, true);

    assert_eq!(count(&drain(&mut rx), opcodes::ACTION_FAIL), 1);
    assert!(queued_move(&world));
}

/// `Fear` on a stunned player: `setIntention(MOVE_TO)` →
/// `onIntentionMoveTo`'s `isAllSkillsDisabled` branch — `ActionFailed` and
/// the move saved, where the port used to bail silently.
#[test]
fn fear_on_a_stunned_player_goes_through_on_intention_move_to() {
    let (mut world, ..) = test_world();
    let mut rx = ingame_player(&mut world, 1, ME, 0, 0, 0);
    stun(&mut world, ME);
    drain(&mut rx);

    crate::game_loop::skills::effects::control::fear_action(&mut world, None, ME);

    assert_eq!(count(&drain(&mut rx), opcodes::ACTION_FAIL), 1);
    assert!(matches!(
        world.objects.get_component::<QueuedAction>(&ME),
        Some(QueuedAction::Move { .. })
    ));
    assert!(!crate::game_loop::space::position::is_moving(&world, ME));
}

/// A pull (`Compelling`) on a sitting player: REST → `ActionFailed`, no walk.
#[test]
fn a_pull_on_a_sitting_player_is_refused() {
    let (mut world, ..) = test_world();
    let mut rx = ingame_player(&mut world, 1, ME, 0, 0, 0);
    let _other = ingame_player(&mut world, 2, NEAR, 300, 0, 0);
    world
        .objects
        .get_component_mut::<data::model::Player>(&ME)
        .unwrap()
        .sitting = true;
    drain(&mut rx);

    crate::game_loop::skills::effects::control::compelling_start(&mut world, NEAR, ME);

    assert_eq!(count(&drain(&mut rx), opcodes::ACTION_FAIL), 1);
    assert!(!crate::game_loop::space::position::is_moving(&world, ME));
}

/// `//walk` mid-swing: `onIntentionMoveTo`'s `isAttackingNow` branch saves
/// the move with an `ActionFailed`; the swing is not aborted.
#[test]
fn admin_walk_mid_swing_saves_the_move() {
    let (mut world, ..) = admin_world();
    let mut rx = ingame_player_access(&mut world, 1, ME, 100);
    swing(&mut world);
    drain(&mut rx);

    on_packet(&mut world, 1, build_admin("walk 500 0 0"));

    assert!(
        count(&drain(&mut rx), opcodes::ACTION_FAIL) >= 1,
        "the busy branch's ActionFailed"
    );
    assert!(matches!(
        world.objects.get_component::<QueuedAction>(&ME),
        Some(QueuedAction::Move { x: 500, .. })
    ));
    assert!(!crate::game_loop::space::position::is_moving(&world, ME));
}

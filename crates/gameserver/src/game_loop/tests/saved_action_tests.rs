//! A player's intentions and the action held back behind a swing, a cast or a
//! stun: what saves a move, what replays it, what forgets it, and what sends
//! the player idle. Deterministic: every roll that decides an outcome is
//! forced, no wall clock is read.

use super::melee_variants_tests::{ATTACKER, CID, SWORD_ID, equip, melee_world};
use super::*;
use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::space::position;
use data::model::PlayerIntent;
use data::model::components::combat::{
    AttackDormant, AttackState, Immobilized, Intent, MoveToIntent, QueuedAction, SkillsDisabled,
};
use data::model::components::space::{Following, Movement, PathWait};
use data::model::skill::Skill;
use data::model::skill::effect_flag;
use data::model::skill::effects::SkillEffect;
use network::server_packets::opcodes;

const ME: i32 = 4401;
const NEAR: i32 = 4402;
const FOLK: i32 = NPC_OID + 3_601;
const FOLK_ID: i32 = 93_601;
const STUN: i32 = 9_441;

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

fn cannot_move_body(x: i32, y: i32, z: i32, heading: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_i32(x);
    w.write_i32(y);
    w.write_i32(z);
    w.write_i32(heading);
    w.into_bytes()
}

fn walking(world: &mut World, oid: i32) {
    let seq = world.next_path_seq();
    world.objects.add_components(&oid, PathWait { seq });
}

// --- What ends an intention ---------------------------------------------------------

/// `onActionArrivedBlocked` on a plain walk (MOVE_TO): the player's IDLE stops
/// it at the server's position, and the client's reported point is never
/// applied — one `StopMove`, from where the server has the player.
#[test]
fn a_blocked_plain_walk_stops_at_the_server_position() {
    let (mut world, _db, _l) = combat_test_world();
    let mut rx = ingame_player(&mut world, 1, ME, 0, 0, 0);
    walking(&mut world, ME);
    // The walk a move click ordered (`setIntention(MOVE_TO)`).
    world.objects.add_components(&ME, MoveToIntent);
    drain(&mut rx);

    position::move_to::handle_cannot_move_anymore(&mut world, 1, &cannot_move_body(500, 500, 0, 0));

    assert!(!world.objects.has_component::<PathWait>(&ME));
    assert_eq!(pos(&world, ME), (0, 0));
    assert_eq!(drain_count(&mut rx, opcodes::STOP_MOVE), 1);
}

/// A blocked attack chase keeps its intention (only MOVE_TO and CAST go), so
/// `clientStopMoving(location)` lands the player on the client's point.
#[test]
fn a_blocked_attack_chase_lands_on_the_client_point() {
    let (mut world, _db, _l) = combat_test_world();
    let mut rx = ingame_player(&mut world, 1, ME, 0, 0, 0);
    add_test_npc(&mut world, FOLK, FOLK_ID, "Folk", 900, 900, 0, 0);
    world.objects.add_components(
        &ME,
        Intent(PlayerIntent::Attack {
            target_object_id: FOLK,
        }),
    );
    walking(&mut world, ME);
    drain(&mut rx);

    position::move_to::handle_cannot_move_anymore(&mut world, 1, &cannot_move_body(500, 500, 0, 0));

    assert!(world.objects.has_component::<Intent>(&ME));
    assert_eq!(pos(&world, ME), (500, 500));
    assert_eq!(drain_count(&mut rx, opcodes::STOP_MOVE), 1);
}

/// `teleToLocation`'s `setIntention(ACTIVE)` is IDLE for a player, whose
/// `stopFollow` ends a follow (it only lost its intention before).
#[test]
fn a_teleport_stops_a_follow() {
    let (mut world, _db, _l) = combat_test_world();
    let _rx = ingame_player(&mut world, 1, ME, 0, 0, 0);
    add_test_npc(&mut world, FOLK, FOLK_ID, "Folk", 300, 300, 0, 0);
    world.objects.add_components(
        &ME,
        Following {
            target_object_id: FOLK,
            offset: 0,
        },
    );
    world.objects.add_components(
        &ME,
        Intent(PlayerIntent::Follow {
            target_object_id: FOLK,
        }),
    );

    combat::death::restart::teleport_player(&mut world, ME, 5_000, 5_000, 0);

    assert!(!world.objects.has_component::<Intent>(&ME));
    assert!(!world.objects.has_component::<Following>(&ME));
}

/// `doAutoAttack`'s non-attack weapon refusal keeps the ATTACK intention, and
/// Java's AI thinks again only on its next event: no message every tick, and
/// a second click on the same target is the bare `ActionFailed`.
#[test]
fn a_non_attack_weapon_keeps_the_attack_dormant() {
    let (mut world, _db, _l) = melee_world();
    let mut out = ingame_caster(&mut world, CID, ATTACKER, 0, 0);
    world
        .data
        .item_data
        .insert_side_flags_for_test(SWORD_ID, false, false, None);
    equip(&mut world, SWORD_ID);
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 5, 40, 0, 0);
    drain(&mut out);

    combat::start_attack_intent(&mut world, CID, ATTACKER, NPC_OID);
    // The click walks into reach first; the refusal comes at the swing.
    let mut msgs = Vec::new();
    for _ in 0..30 {
        msgs.extend(ids_after_opcode(&drain(&mut out), opcodes::SYSTEM_MESSAGE));
        if !msgs.is_empty() {
            break;
        }
        advance_world(&mut world, 1);
    }
    assert_eq!(
        msgs,
        vec![server_packets::sm_ids::THAT_WEAPON_CANNOT_PERFORM_ANY_ATTACKS]
    );
    assert!(matches!(
        world.objects.get_component::<Intent>(&ATTACKER).map(|i| i.0),
        Some(PlayerIntent::Attack { target_object_id }) if target_object_id == NPC_OID
    ));
    assert!(world.objects.has_component::<AttackDormant>(&ATTACKER));

    for _ in 0..5 {
        world.tick += 1;
        combat::player_combat_tick(&mut world);
    }
    assert!(ids_after_opcode(&drain(&mut out), opcodes::SYSTEM_MESSAGE).is_empty());

    combat::start_attack_intent(&mut world, CID, ATTACKER, NPC_OID);
    let pkts = drain(&mut out);
    assert!(ids_after_opcode(&pkts, opcodes::SYSTEM_MESSAGE).is_empty());
    assert_eq!(count_opcode(&pkts, opcodes::ACTION_FAIL), 1);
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

    combat::death::restart::teleport_player(&mut world, ME, 5_000, 5_000, 0);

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

    combat::death::restart::teleport_player(&mut world, ME, 5_000, 5_000, 0);

    assert!(!world.objects.has_component::<QueuedAction>(&ME));
}

/// A new intention ends MOVE_TO: an attack set over a walk, then dropped,
/// does not bring the walk's MOVE_TO back.
#[test]
fn another_intention_ends_move_to() {
    let (mut world, _db, _l) = combat_test_world();
    let mut rx = ingame_caster(&mut world, 1, ME, 0, 0);
    let npc_oid = NPC_OID + 4_106;
    spawn_targeted_monster(&mut world, &mut rx, npc_oid, 600);
    let cur = *world.position(ME);
    position::move_to::intention_move_to(&mut world, 1, ME, cur, (-500, 0, 0));
    assert!(position::move_to::is_move_to_intention(&world, ME));

    combat::resume_attack_intent(&mut world, ME, npc_oid);
    assert!(!world.objects.has_component::<MoveToIntent>(&ME));
    world.objects.remove_component::<Intent>(&ME);

    assert!(!position::move_to::is_move_to_intention(&world, ME));
}

/// `//editchar`'s intention name: a move no MOVE_TO ordered is not MOVE_TO,
/// the ordered walk is, and a cast in flight is CAST.
#[test]
fn editchar_intention_name_reads_the_intention_not_the_walk() {
    let (mut world, _db, _l) = combat_test_world();
    let _rx = ingame_caster(&mut world, 1, ME, 0, 0);
    let name = crate::game_loop::admin::editchar::player_intention_name;
    assert_eq!(name(&world, ME), "IDLE");

    // A walk with no MOVE_TO behind it (an AI-made move).
    let mv = data::model::movement::MoveData {
        dest_x: 500,
        ..Default::default()
    };
    world.objects.add_components(&ME, Movement(mv));
    assert_eq!(name(&world, ME), "IDLE");

    world.objects.add_components(&ME, MoveToIntent);
    assert_eq!(name(&world, ME), "MOVE_TO");

    world.objects.remove_component::<Movement>(&ME);
    assert_eq!(
        name(&world, ME),
        "MOVE_TO",
        "the intention outlives the walk"
    );
}

// --- The saved move ------------------------------------------------------------------

/// `onIntentionMoveTo` mid-swing: `saveNextIntention(MOVE_TO)` leaves the
/// ATTACK intention standing, and `onActionReadyToAct` replays the move
/// before thinking — so a swing that kills its target still walks off.
#[test]
fn a_move_clicked_mid_swing_survives_the_swing_killing_its_target() {
    let (mut world, _db, _l) = combat_test_world();
    let mut a_rx = ingame_caster(&mut world, 1, ME, 0, 0);
    let npc_oid = NPC_OID + 4_202;
    let (npc, extra) = model::npc::Npc::for_test(npc_oid, 40001, 30, 0, 0, 1, 30);
    world.npc_regions.insert(extra.1.0, npc_oid);
    world.objects.spawn(npc_oid, (npc, extra));
    let cs = data::model::npc_stats::npc_combat_stats(
        world.data.npc_data.get(40001).unwrap(),
        &world.data.stat_bonus,
    );
    world.objects.add_components(&npc_oid, cs);

    handle_action(&mut world, 1, &action_body(npc_oid, 0));
    world.force_rolls([0, 99, 10]);
    handle_attack_request(&mut world, 1, &attack_request_body(npc_oid));
    drain(&mut a_rx);
    let swing_end = world.comp::<AttackState>(ME).attack_end_tick;

    handle_move_to_location(&mut world, 1, &move_body((500, 0, 0), (0, 0, 0), 1));
    assert!(matches!(
        world.objects.get_component::<Intent>(&ME),
        Some(Intent(PlayerIntent::Attack { .. }))
    ));
    assert!(matches!(
        world.objects.get_component::<QueuedAction>(&ME),
        Some(QueuedAction::Move { .. })
    ));
    assert!(!world.objects.has_component::<Following>(&ME));

    // The think runs ahead of the tasks each tick, the order that would
    // otherwise see the dead target first.
    while world.tick < swing_end {
        world.tick += 1;
        combat::player_combat_tick(&mut world);
        crate::game_loop::tasks::apply_due_tasks(&mut world);
    }

    let mv = world.comp::<Movement>(ME);
    assert_eq!((mv.0.dest_x, mv.0.dest_y), (500, 0));
    assert!(!world.objects.has_component::<Intent>(&ME));
    assert!(world.objects.has_component::<MoveToIntent>(&ME));
}

/// A rooted player's click: `changeIntention(MOVE_TO)` replaces the attack,
/// and `moveTo` refuses with `ActionFailed` alone — no `StopMove`.
#[test]
fn a_rooted_click_changes_the_intention_and_sends_no_stop_move() {
    let (mut world, ..) = test_world();
    let mut rx = ingame_player(&mut world, 1, ME, 0, 0, 0);
    world.objects.add_components(&ME, Immobilized);
    world.objects.add_components(
        &ME,
        Intent(PlayerIntent::Attack {
            target_object_id: NPC_OID,
        }),
    );
    drain(&mut rx);

    handle_move_to_location(&mut world, 1, &move_body((500, 0, 0), (0, 0, 0), 1));

    let pkts = drain(&mut rx);
    assert_eq!(count_opcode(&pkts, opcodes::STOP_MOVE), 0);
    assert_eq!(count_opcode(&pkts, opcodes::ACTION_FAIL), 1);
    assert!(!world.objects.has_component::<Intent>(&ME));
    assert!(world.objects.has_component::<MoveToIntent>(&ME));
    assert!(!position::is_moving(&world, ME));
}

/// A stunned player's click: `isAllSkillsDisabled()` → `ActionFailed` and
/// the move saved, no `StopMove`; the stun's end (`BlockActions.onExit` →
/// ACTIVE) forgets it.
#[test]
fn a_stunned_click_is_saved_and_forgotten_when_the_stun_ends() {
    let (mut world, ..) = test_world();
    let mut rx = ingame_player(&mut world, 1, ME, 0, 0, 0);
    stun(&mut world, ME);
    drain(&mut rx);

    handle_move_to_location(&mut world, 1, &move_body((500, 0, 0), (0, 0, 0), 1));

    let pkts = drain(&mut rx);
    assert_eq!(count_opcode(&pkts, opcodes::STOP_MOVE), 0);
    assert_eq!(count_opcode(&pkts, opcodes::ACTION_FAIL), 1);
    assert!(queued_move(&world));
    assert!(!position::is_moving(&world, ME));

    crate::game_loop::skills::effects::handle_buff_expire(&mut world, ME, STUN);
    assert!(!world.objects.has_component::<QueuedAction>(&ME));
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
    assert!(!position::is_moving(&world, ME));
    assert_eq!(drain_count(&mut rx, opcodes::ACTION_FAIL), 0);
}

/// A player mid-swing, the swing ending three ticks on, with a move saved
/// behind it and a standing follow.
fn swinging_with_saved_move(world: &mut World) -> u64 {
    let end = world.tick + 3;
    world.objects.add_components(
        &ME,
        AttackState {
            attack_end_tick: end,
            ..Default::default()
        },
    );
    world.objects.add_components(
        &ME,
        Intent(PlayerIntent::Follow {
            target_object_id: NEAR,
        }),
    );
    world
        .objects
        .add_components(&ME, QueuedAction::Move { x: 500, y: 0, z: 0 });
    end
}

/// `abortAttack` by something other than an action block (a cast, a duel
/// stop, a script) cancels the swing's `READY_TO_ACT` as well as its hit:
/// the move saved behind it is not replayed on the swing's end tick, and
/// waits for the next event. An untouched swing still replays it there.
#[test]
fn an_aborted_swing_does_not_replay_the_saved_move() {
    for aborted in [false, true] {
        let (mut world, ..) = test_world();
        let _rx = ingame_player(&mut world, 1, ME, 0, 0, 0);
        let _near = ingame_player(&mut world, 2, NEAR, 10, 0, 0);
        let end = swinging_with_saved_move(&mut world);
        if aborted {
            combat::abort_attack(&mut world, ME);
            assert!(
                world
                    .objects
                    .get_component::<AttackState>(&ME)
                    .is_some_and(|st| st.finish_cancelled)
            );
        }
        while world.tick < end {
            world.tick += 1;
            combat::player_combat_tick(&mut world);
        }
        assert_eq!(
            world.objects.has_component::<QueuedAction>(&ME),
            aborted,
            "aborted = {aborted}: the move is kept only when the finish was cancelled"
        );
    }
}

/// A new swing clears the cancel marker of the one before.
#[test]
fn a_new_swing_clears_the_cancel_marker() {
    let (mut world, ..) = combat_test_world();
    let _rx = ingame_caster(&mut world, 1, ME, 0, 0);
    add_test_npc(&mut world, NPC_OID, 20_001, "Monster", 5, 30, 0, 0);
    world.objects.add_components(
        &ME,
        AttackState {
            attack_end_tick: world.tick + 5,
            finish_cancelled: true,
            ..Default::default()
        },
    );
    world.tick += 10;
    combat::do_auto_attack(&mut world, ME, NPC_OID);
    let st = *world.comp::<AttackState>(ME);
    assert!(st.attack_end_tick > world.tick, "a swing started");
    assert!(!st.finish_cancelled);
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
    assert_eq!(drain_count(&mut rx, opcodes::ACTION_FAIL), 0);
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

    assert_eq!(drain_count(&mut rx, opcodes::ACTION_FAIL), 1);
    assert!(!world.objects.has_component::<QueuedAction>(&ME));
    assert!(!position::is_moving(&world, ME));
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
    assert_eq!(drain_count(&mut rx, opcodes::ACTION_FAIL), 1);

    for _ in 0..20 {
        world.tick += 1;
        combat::player_combat_tick(&mut world);
    }
    assert_eq!(
        drain_count(&mut rx, opcodes::ACTION_FAIL),
        0,
        "no per-tick replay"
    );
    assert!(queued_move(&world));
    assert!(!position::is_moving(&world, ME));

    world.objects.remove_component::<SkillsDisabled>(&ME);
    combat::run_queued_action(&mut world, ME, true);
    assert!(position::is_moving(&world, ME));
    assert!(!world.objects.has_component::<QueuedAction>(&ME));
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

    assert_eq!(drain_count(&mut rx, opcodes::ACTION_FAIL), 1);
    assert!(matches!(
        world.objects.get_component::<QueuedAction>(&ME),
        Some(QueuedAction::Move { .. })
    ));
    assert!(!position::is_moving(&world, ME));
}

/// A pull (`Compelling`) on a sitting player: REST → `ActionFailed`, no walk.
#[test]
fn a_pull_on_a_sitting_player_is_refused() {
    let (mut world, ..) = test_world();
    let mut rx = ingame_player(&mut world, 1, ME, 0, 0, 0);
    let _other = ingame_player(&mut world, 2, NEAR, 300, 0, 0);
    world.player_mut(ME).sitting = true;
    drain(&mut rx);

    crate::game_loop::skills::effects::control::compelling_start(&mut world, NEAR, ME);

    assert_eq!(drain_count(&mut rx, opcodes::ACTION_FAIL), 1);
    assert!(!position::is_moving(&world, ME));
}

/// `//walk` mid-swing: `onIntentionMoveTo`'s `isAttackingNow` branch saves
/// the move with an `ActionFailed`; the swing is not aborted.
#[test]
fn admin_walk_mid_swing_saves_the_move() {
    let (mut world, ..) = admin_world();
    let mut rx = ingame_player_access(&mut world, 1, ME, 100);
    swing(&mut world);
    drain(&mut rx);

    gm(&mut world, 1, "walk 500 0 0");

    assert!(
        drain_count(&mut rx, opcodes::ACTION_FAIL) >= 1,
        "the busy branch's ActionFailed"
    );
    assert!(queued_move(&world));
    assert!(!position::is_moving(&world, ME));
}

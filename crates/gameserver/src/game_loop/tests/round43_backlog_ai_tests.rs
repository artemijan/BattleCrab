//! Round 43 backlog, follow tail
//! (`parity-audit-2026-12-24-round43-backlog-ai.md`). Deterministic: no roll
//! is drawn that decides an outcome, and no wall clock is read.

use super::*;
use crate::game_loop::items::ground_items::DropSource;
use data::model::PlayerIntent;
use data::model::components::combat::{
    AiTarget, CastTargetLastSeen, Casting, Immobilized, MoveToIntent, QueuedAction,
};
use data::model::components::space::Position;
use data::model::skill::Skill;
use data::model::skill::effect_flag;
use data::model::skill::effects::SkillEffect;
use network::server_packets::{opcodes, sm_ids};

const ME: i32 = 4301;
/// Region x cells are 2048 wide: the holder stands in cell 0, the NPC in
/// cell 2 (not adjacent), 2053 apart, inside the follow's 3000.
const HOLDER_X: i32 = 2_047;
const NPC_X: i32 = 4_100;

fn count(pkts: &[Vec<u8>], opcode: u8) -> usize {
    pkts.iter().filter(|p| p.first() == Some(&opcode)).count()
}

fn set_x(world: &mut World, oid: i32, x: i32) {
    world.objects.get_component_mut::<Position>(&oid).unwrap().x = x;
}

fn hold(world: &mut World, intent: PlayerIntent, target: i32) {
    world.objects.add_components(&ME, Intent(intent));
    world.objects.add_components(&ME, AiTarget(target));
}

fn kept_at(world: &World, target: i32, x: i32) -> bool {
    world
        .objects
        .get_component::<CastTargetLastSeen>(&ME)
        .is_some_and(|s| s.target_object_id == target && s.x == x)
}

/// Put the holder next to the gone target's spot with its walk ended, and
/// think once on the attack-follow grid. Returns what the think sent.
fn arrive_and_think(
    world: &mut World,
    rx: &mut UnboundedReceiver<bytes::Bytes>,
    x: i32,
) -> Vec<Vec<u8>> {
    crate::game_loop::space::position::stop_movement(world, ME);
    set_x(world, ME, x);
    drain(rx);
    world.tick = (world.tick / 5 + 1) * 5;
    combat::player_combat_tick(world);
    drain(rx)
}

/// An ATTACK aimed at a live NPC deleted out of view: Java's AI keeps it at
/// its last spot, the chase goes on there, and `doAutoAttack` refuses it
/// (`!isInSurroundingRegion`): IDLE + `ActionFailed`.
#[test]
fn an_out_of_view_attacker_walks_to_a_deleted_npc_and_is_refused_there() {
    let (mut world, _db, _l) = combat_test_world();
    let mut rx = ingame_caster(&mut world, 1, ME, HOLDER_X, 0);
    let npc_oid = NPC_OID + 4_301;
    spawn_targeted_monster(&mut world, &mut rx, npc_oid, NPC_X);
    hold(
        &mut world,
        PlayerIntent::Attack {
            target_object_id: npc_oid,
        },
        npc_oid,
    );

    crate::game_loop::npc::death::despawn_npc_by_oid(&mut world, npc_oid);

    assert!(world.objects.has_component::<Intent>(&ME));
    assert!(world.objects.has_component::<AiTarget>(&ME));
    assert!(kept_at(&world, npc_oid, NPC_X));
    combat::player_combat_tick(&mut world);
    assert!(crate::game_loop::space::position::is_moving(&world, ME));

    let pkts = arrive_and_think(&mut world, &mut rx, NPC_X - 40);
    assert!(!world.objects.has_component::<Intent>(&ME));
    assert_eq!(count(&pkts, opcodes::ACTION_FAIL), 1);
}

/// An ATTACK aimed at a dead NPC decaying out of view: Java's next
/// `thinkAttack` drops it (`checkTargetLostOrDead`), which the forget does
/// at once.
#[test]
fn an_out_of_view_attacker_of_a_dead_npc_forgets_it() {
    let (mut world, _db, _l) = combat_test_world();
    let mut rx = ingame_caster(&mut world, 1, ME, HOLDER_X, 0);
    let npc_oid = NPC_OID + 4_302;
    spawn_targeted_monster(&mut world, &mut rx, npc_oid, NPC_X);
    hold(
        &mut world,
        PlayerIntent::Attack {
            target_object_id: npc_oid,
        },
        npc_oid,
    );
    world
        .objects
        .get_component_mut::<Vitals>(&npc_oid)
        .unwrap()
        .dead = true;

    crate::game_loop::npc::death::despawn_npc_by_oid(&mut world, npc_oid);

    assert!(!world.objects.has_component::<Intent>(&ME));
    assert!(!world.objects.has_component::<AiTarget>(&ME));
}

/// A FOLLOW out of view of the NPC that leaves keeps it: the follow task
/// walks on to the last spot.
#[test]
fn an_out_of_view_follower_walks_on_to_the_last_spot() {
    let (mut world, _db, _l) = combat_test_world();
    let mut rx = ingame_caster(&mut world, 1, ME, HOLDER_X, 0);
    let npc_oid = NPC_OID + 4_303;
    spawn_targeted_monster(&mut world, &mut rx, npc_oid, NPC_X);
    combat::start_follow_intent(&mut world, ME, npc_oid);
    assert!(crate::game_loop::space::position::is_moving(&world, ME));

    crate::game_loop::npc::death::despawn_npc_by_oid(&mut world, npc_oid);
    assert!(kept_at(&world, npc_oid, NPC_X));

    crate::game_loop::space::position::stop_movement(&mut world, ME);
    let period = data::model::ticks::ms_to_ticks(combat::NORMAL_FOLLOW_PERIOD_MS);
    world.tick = (world.tick / period + 1) * period;
    combat::player_combat_tick(&mut world);
    assert!(matches!(
        world.objects.get_component::<Intent>(&ME),
        Some(Intent(PlayerIntent::Follow { target_object_id })) if *target_object_id == npc_oid
    ));
    assert!(crate::game_loop::space::position::is_moving(&world, ME));
}

/// An INTERACT out of view of the NPC that leaves walks on, and the arrival
/// does not talk to the gone NPC (J, fixed): `ActionFailed`, IDLE.
#[test]
fn an_out_of_view_interact_is_refused_at_the_last_spot() {
    let (mut world, _db, _l) = combat_test_world();
    let mut rx = ingame_caster(&mut world, 1, ME, HOLDER_X, 0);
    let npc_oid = NPC_OID + 4_304;
    spawn_targeted_monster(&mut world, &mut rx, npc_oid, NPC_X);
    hold(
        &mut world,
        PlayerIntent::Interact {
            target_object_id: npc_oid,
        },
        npc_oid,
    );

    crate::game_loop::npc::death::despawn_npc_by_oid(&mut world, npc_oid);
    assert!(kept_at(&world, npc_oid, NPC_X));
    combat::player_combat_tick(&mut world);
    assert!(crate::game_loop::space::position::is_moving(&world, ME));

    let pkts = arrive_and_think(&mut world, &mut rx, NPC_X - 20);
    assert!(!world.objects.has_component::<Intent>(&ME));
    assert_eq!(count(&pkts, opcodes::ACTION_FAIL), 1);
}

/// A PICK_UP out of view of the item that decays walks on to its spot, and
/// `doPickupItem` refuses it there: `ActionFailed`, `StopMove`,
/// `ActionFailed`.
#[test]
fn an_out_of_view_picker_is_refused_at_the_item_s_spot() {
    let (mut world, _db, _l) = combat_test_world();
    let mut rx = ingame_caster(&mut world, 1, ME, HOLDER_X, 0);
    let item_oid = crate::game_loop::items::ground_items::spawn_ground_item(
        &mut world,
        57,
        1,
        0,
        NPC_X,
        0,
        0,
        0,
        DropSource::Npc,
    );
    hold(
        &mut world,
        PlayerIntent::PickUp {
            item_object_id: item_oid,
        },
        item_oid,
    );

    let region = crate::game_loop::space::position::region_cell_of(&world, item_oid)
        .unwrap_or_else(|| data::model::region::region_of(NPC_X, 0, 0));
    crate::game_loop::items::ground_items::despawn_ground_item(&mut world, item_oid, region);
    assert!(kept_at(&world, item_oid, NPC_X));
    combat::player_combat_tick(&mut world);
    assert!(crate::game_loop::space::position::is_moving(&world, ME));

    let pkts = arrive_and_think(&mut world, &mut rx, NPC_X - 20);
    assert!(!world.objects.has_component::<Intent>(&ME));
    assert_eq!(count(&pkts, opcodes::ACTION_FAIL), 2);
    assert_eq!(count(&pkts, opcodes::STOP_MOVE), 1);
}

/// A running cast aimed at an NPC that leaves out of the caster's view is
/// not aborted; its launch checks `effectRange` against the last spot and
/// stops with SM 748.
#[test]
fn an_out_of_view_running_cast_is_stopped_by_its_launch() {
    let (mut world, _db, _l) = combat_test_world();
    let mut rx = ingame_caster(&mut world, 1, ME, HOLDER_X, 0);
    let npc_oid = NPC_OID + 4_305;
    spawn_targeted_monster(&mut world, &mut rx, npc_oid, NPC_X);
    // Cast from inside the range; the region cell stays cell 0.
    set_x(&mut world, ME, NPC_X - 300);
    handle_request_magic_skill_use(&mut world, 1, &magic_skill_use_body(1177, false));
    let seq = world
        .objects
        .get_component::<Casting>(&ME)
        .expect("the cast started")
        .0
        .seq;
    set_x(&mut world, ME, HOLDER_X);

    crate::game_loop::npc::death::despawn_npc_by_oid(&mut world, npc_oid);
    assert!(world.objects.has_component::<Casting>(&ME));
    assert!(kept_at(&world, npc_oid, NPC_X));

    drain(&mut rx);
    crate::game_loop::skills::cast::handle_skill_launch(&mut world, ME, seq);
    assert!(!world.objects.has_component::<Casting>(&ME));
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::THE_DISTANCE_IS_TOO_FAR_AND_SO_THE_CASTING_HAS_BEEN_STOPPED
    ));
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
    assert_eq!(count(&pkts, opcodes::STOP_MOVE), 0);
    assert_eq!(count(&pkts, opcodes::ACTION_FAIL), 1);
    assert!(!world.objects.has_component::<Intent>(&ME));
    assert!(world.objects.has_component::<MoveToIntent>(&ME));
    assert!(!crate::game_loop::space::position::is_moving(&world, ME));
}

/// A stunned player's click: `isAllSkillsDisabled()` → `ActionFailed` and
/// the move saved, no `StopMove`; the stun's end (`BlockActions.onExit` →
/// ACTIVE) forgets it.
#[test]
fn a_stunned_click_is_saved_and_forgotten_when_the_stun_ends() {
    const STUN: i32 = 9_431;
    let (mut world, ..) = test_world();
    world.data.skill_data.insert_for_test(Skill {
        id: STUN,
        level: 1,
        effects: vec![SkillEffect::BlockActions {
            allowed_skills: vec![],
        }],
        ..Default::default()
    });
    let mut rx = ingame_player(&mut world, 1, ME, 0, 0, 0);
    give_flag_buff(&mut world, ME, STUN, effect_flag::BLOCK_ACTIONS);
    drain(&mut rx);

    handle_move_to_location(&mut world, 1, &move_body((500, 0, 0), (0, 0, 0), 1));

    let pkts = drain(&mut rx);
    assert_eq!(count(&pkts, opcodes::STOP_MOVE), 0);
    assert_eq!(count(&pkts, opcodes::ACTION_FAIL), 1);
    assert!(matches!(
        world.objects.get_component::<QueuedAction>(&ME),
        Some(QueuedAction::Move { x: 500, .. })
    ));
    assert!(!crate::game_loop::space::position::is_moving(&world, ME));

    crate::game_loop::skills::effects::handle_buff_expire(&mut world, ME, STUN);
    assert!(!world.objects.has_component::<QueuedAction>(&ME));
}

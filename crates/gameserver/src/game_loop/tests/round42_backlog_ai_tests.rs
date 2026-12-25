//! Round 42 backlog, follow tail
//! (`parity-audit-2026-12-24-round42-backlog-ai.md`). Deterministic: rolls
//! are forced where a swing draws them, no wall clock is read.

use super::*;
use crate::model::PlayerIntent;
use crate::model::components::combat::{AiTarget, CastTargetLastSeen, MoveToIntent, QueuedAction};
use crate::model::components::space::{Following, Movement, Position};

const CASTER: i32 = 4201;
const OTHER: i32 = 4202;

fn cast_intent_at(world: &World, oid: i32, target: i32) -> bool {
    matches!(
        world.objects.get_component::<Intent>(&oid),
        Some(Intent(PlayerIntent::Cast { target_object_id, .. })) if *target_object_id == target
    )
}

/// `World.removeVisibleObject` notifies only the surrounding regions: a
/// walk-to-cast out of view of the NPC when it despawns keeps its CAST and
/// walks on to the NPC's last spot; one in view forgets it and goes IDLE.
#[test]
fn a_despawned_npc_is_forgotten_only_by_casters_in_view() {
    let (mut world, _db, _l) = combat_test_world();
    // Region x cells (2048 wide): the NPC in cell 2, CASTER in cell 0 (not
    // adjacent), OTHER in cell 1 (adjacent).
    let mut a_rx = ingame_caster(&mut world, 1, CASTER, 2_047, 0);
    let mut b_rx = ingame_caster(&mut world, 2, OTHER, 3_000, 0);
    let npc_oid = NPC_OID + 4_201;
    spawn_targeted_monster(&mut world, &mut a_rx, npc_oid, 4_100);
    handle_action(&mut world, 2, &action_body(npc_oid, 0));
    handle_request_magic_skill_use(&mut world, 1, &magic_skill_use_body(1177, false));
    handle_request_magic_skill_use(&mut world, 2, &magic_skill_use_body(1177, false));
    assert!(cast_intent_at(&world, CASTER, npc_oid));
    assert!(cast_intent_at(&world, OTHER, npc_oid));
    drain(&mut a_rx);
    drain(&mut b_rx);

    crate::game_loop::npc::despawn_npc_by_oid(&mut world, npc_oid);

    // Out of view: the CAST stands, with the last spot.
    assert!(cast_intent_at(&world, CASTER, npc_oid));
    assert!(
        world
            .objects
            .get_component::<CastTargetLastSeen>(&CASTER)
            .is_some_and(|s| s.target_object_id == npc_oid && s.x == 4_100)
    );
    // In view: FORGET_OBJECT, IDLE.
    assert!(!world.objects.has_component::<Intent>(&OTHER));
    assert!(!world.objects.has_component::<AiTarget>(&OTHER));

    // The out-of-view caster's next think walks on to the spot.
    combat::player_cast_think(&mut world, CASTER);
    assert!(cast_intent_at(&world, CASTER, npc_oid));
    assert!(crate::game_loop::space::position::is_moving(&world, CASTER));
}

/// `CreatureFollowTaskManager.follow`: the FOLLOW target more than 3000 away
/// is `setIntention(IDLE)`, which stops the walk too.
#[test]
fn a_follow_given_up_past_3000_stops_the_walk() {
    let (mut world, _db, _l) = combat_test_world();
    let _a_rx = ingame_caster(&mut world, 1, CASTER, 0, 0);
    let _b_rx = ingame_caster(&mut world, 2, OTHER, 1_000, 0);
    combat::start_follow_intent(&mut world, CASTER, OTHER);
    assert!(crate::game_loop::space::position::is_moving(&world, CASTER));

    world
        .objects
        .get_component_mut::<Position>(&OTHER)
        .unwrap()
        .x = 6_000;
    // The next pass of the 1 s follow grid.
    let period = crate::model::ticks::ms_to_ticks(combat::NORMAL_FOLLOW_PERIOD_MS);
    world.tick = (world.tick / period + 1) * period;
    combat::player_combat_tick(&mut world);

    assert!(!world.objects.has_component::<Intent>(&CASTER));
    assert!(!crate::game_loop::space::position::is_moving(
        &world, CASTER
    ));
}

/// The FOLLOW target gone gives the follow up the same way.
#[test]
fn a_follow_whose_target_left_stops_the_walk() {
    let (mut world, _db, _l) = combat_test_world();
    let _a_rx = ingame_caster(&mut world, 1, CASTER, 0, 0);
    let _b_rx = ingame_caster(&mut world, 2, OTHER, 1_000, 0);
    combat::start_follow_intent(&mut world, CASTER, OTHER);
    assert!(crate::game_loop::space::position::is_moving(&world, CASTER));

    world.objects.remove_component::<Position>(&OTHER);
    let period = crate::model::ticks::ms_to_ticks(combat::NORMAL_FOLLOW_PERIOD_MS);
    world.tick = (world.tick / period + 1) * period;
    combat::player_combat_tick(&mut world);

    assert!(!world.objects.has_component::<Intent>(&CASTER));
    assert!(!crate::game_loop::space::position::is_moving(
        &world, CASTER
    ));
}

/// `//editchar`'s intention name: a move no MOVE_TO ordered is not MOVE_TO,
/// the ordered walk is, and a cast in flight is CAST.
#[test]
fn editchar_intention_name_reads_the_intention_not_the_walk() {
    let (mut world, _db, _l) = combat_test_world();
    let _rx = ingame_caster(&mut world, 1, CASTER, 0, 0);
    let name = crate::game_loop::admin::editchar::player_intention_name;
    assert_eq!(name(&world, CASTER), "IDLE");

    // A walk with no MOVE_TO behind it (an AI-made move).
    let mv = crate::model::movement::MoveData {
        dest_x: 500,
        ..Default::default()
    };
    world.objects.add_components(&CASTER, Movement(mv));
    assert_eq!(name(&world, CASTER), "IDLE");

    world.objects.add_components(&CASTER, MoveToIntent);
    assert_eq!(name(&world, CASTER), "MOVE_TO");

    world.objects.remove_component::<Movement>(&CASTER);
    assert_eq!(
        name(&world, CASTER),
        "MOVE_TO",
        "the intention outlives the walk"
    );
}

/// `onIntentionMoveTo` mid-swing: `saveNextIntention(MOVE_TO)` leaves the
/// ATTACK intention standing, and `onActionReadyToAct` replays the move
/// before thinking — so a swing that kills its target still walks off.
#[test]
fn a_move_clicked_mid_swing_survives_the_swing_killing_its_target() {
    let (mut world, _db, _l) = combat_test_world();
    let mut a_rx = ingame_caster(&mut world, 1, CASTER, 0, 0);
    let npc_oid = NPC_OID + 4_202;
    let (npc, extra) = model::npc::Npc::for_test(npc_oid, 40001, 30, 0, 0, 1, 30);
    world.npc_regions.insert(extra.1.0, npc_oid);
    world.objects.spawn(npc_oid, (npc, extra));
    let cs = crate::model::npc_stats::npc_combat_stats(
        world.data.npc_data.get(40001).unwrap(),
        &world.data.stat_bonus,
    );
    world.objects.add_components(&npc_oid, cs);

    handle_action(&mut world, 1, &action_body(npc_oid, 0));
    world.force_rolls([0, 99, 10]);
    handle_attack_request(&mut world, 1, &attack_request_body(npc_oid));
    drain(&mut a_rx);
    let swing_end = world
        .objects
        .get_component::<model::components::combat::AttackState>(&CASTER)
        .unwrap()
        .attack_end_tick;

    handle_move_to_location(&mut world, 1, &move_body((500, 0, 0), (0, 0, 0), 1));
    assert!(matches!(
        world.objects.get_component::<Intent>(&CASTER),
        Some(Intent(PlayerIntent::Attack { .. }))
    ));
    assert!(matches!(
        world.objects.get_component::<QueuedAction>(&CASTER),
        Some(QueuedAction::Move { .. })
    ));
    assert!(!world.objects.has_component::<Following>(&CASTER));

    // The think runs ahead of the tasks each tick, the order that would
    // otherwise see the dead target first.
    while world.tick < swing_end {
        world.tick += 1;
        combat::player_combat_tick(&mut world);
        crate::game_loop::tasks::apply_due_tasks(&mut world);
    }

    let mv = world
        .objects
        .get_component::<Movement>(&CASTER)
        .expect("the saved move replayed at swing end");
    assert_eq!((mv.0.dest_x, mv.0.dest_y), (500, 0));
    assert!(!world.objects.has_component::<Intent>(&CASTER));
    assert!(world.objects.has_component::<MoveToIntent>(&CASTER));
}

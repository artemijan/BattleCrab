use super::*;
use data::npc_data::AiType;

use data::model::components::combat::AttackState;
use data::model::components::space::{Movement, PathWait, Position};
use data::model::components::stats::Vitals;
use data::model::npc::{NpcAi, NpcIntention};
use geo::worker::PathRequest;

const MOB_ID: i32 = 46000;
const PLAYER: i32 = 3001;
const CID: u32 = 1;

fn aggressive_template(world: &mut World, aggro_range: i32) {
    register_npc_with(world, MOB_ID, "Monster", 20, 500.0, |t| {
        t.name = "Cliff Stalker".into();
        t.is_aggressive = true;
        t.aggro_range = aggro_range;
    });
}

fn force_attack(world: &mut World, npc: i32, target: i32) {
    add_hate(world, npc, target, 100.0, 0.0);
    ai_intention_test(world, npc, NpcIntention::Attack);
}

fn attack_packets(packets: &[Vec<u8>], attacker: i32) -> usize {
    packets
        .iter()
        .filter(|p| is_for(p, server_packets::opcodes::ATTACK, attacker))
        .count()
}

fn cell_world(g: &geo::GeoEngine, cx: i32, cy: i32) -> (i32, i32) {
    (
        g.get_world_x(11 * geo::region::REGION_CELLS_X + cx),
        g.get_world_y(10 * geo::region::REGION_CELLS_Y + cy),
    )
}

/// Stands in for the path worker: requests pile up and no reply comes.
pub(crate) fn observe_paths(world: &mut World) -> std::sync::mpsc::Receiver<PathRequest> {
    let (tx, rx) = std::sync::mpsc::channel();
    world.path = tx;
    rx
}

fn think_across(
    barrier: impl Fn(i32, i32) -> (i16, u8),
) -> (World, Vec<Vec<u8>>, Vec<PathRequest>) {
    let (mut world, _db, _l) = combat_test_world();
    aggressive_template(&mut world, 300);

    let mut engine = geo::GeoEngine::empty();
    engine.set_region(11, 10, geo::synthetic_region(barrier));
    let engine = Arc::new(engine);
    world.geo = engine.clone();
    let prx = observe_paths(&mut world);

    let (mx, my) = cell_world(&engine, 5, 5);
    let (px, py) = cell_world(&engine, 15, 5);
    let mut rx = ingame_player(&mut world, CID, PLAYER, px, py, 0);
    add_test_npc(&mut world, NPC_OID, MOB_ID, "Monster", 20, mx, my, 0);
    force_attack(&mut world, NPC_OID, PLAYER);
    drain(&mut rx);

    advance_world(&mut world, 10);
    (world, drain(&mut rx), requests(&prx))
}

#[test]
fn the_aggro_range_is_a_3d_sphere_not_a_cylinder() {
    let (mut world, _db, _l) = combat_test_world();
    aggressive_template(&mut world, 300);
    let mut rx = ingame_player(&mut world, CID, PLAYER, 0, 0, 0);
    if let Some(v) = world.objects.get_component_mut::<Vitals>(&PLAYER) {
        v.max_hp = 5000;
        v.cur_hp = 5000.0;
    }
    add_test_npc(&mut world, NPC_OID, MOB_ID, "Monster", 20, 150, 0, 380);
    drain(&mut rx);

    advance_world(&mut world, 140);
    assert_eq!(
        intention(&world, NPC_OID),
        NpcIntention::Active,
        "a target outside the 3D sphere must not aggro"
    );
    assert_eq!(hate_on(&world, NPC_OID, PLAYER), 0.0);

    add_test_npc(&mut world, NPC_OID + 1, MOB_ID, "Monster", 20, 150, 0, 0);
    advance_world(&mut world, 140);
    assert_eq!(
        intention(&world, NPC_OID + 1),
        NpcIntention::Attack,
        "the same offset in-plane is inside the sphere"
    );
}

#[track_caller]
fn assert_waits_for_a_route(world: &World, reqs: &[PathRequest]) {
    assert!(
        world.objects.get_component::<Movement>(&NPC_OID).is_none(),
        "no straight-line walk into the barrier"
    );
    assert!(
        world.objects.has_component::<PathWait>(&NPC_OID),
        "the mob asked the path worker for a route instead"
    );
    assert_eq!(reqs.len(), 1);
}

#[test]
fn a_mob_refuses_to_engage_a_target_it_cannot_see() {
    let (world, packets, reqs) = think_across(geo::wall_column);
    assert_eq!(
        attack_packets(&packets, NPC_OID),
        0,
        "no swing through the wall"
    );
    assert_waits_for_a_route(&world, &reqs);
    assert_eq!(
        reqs[0].to,
        at(&world, PLAYER),
        "the route is aimed at the target itself (`moveTo(target)`)"
    );
}

#[test]
fn a_chase_with_sight_but_no_walkable_line_asks_for_a_route() {
    let (world, packets, reqs) = think_across(geo::fence_column);
    assert_eq!(attack_packets(&packets, NPC_OID), 0, "out of reach");
    assert_eq!(
        count_opcode(&packets, server_packets::opcodes::MOVE_TO_PAWN),
        0,
        "the client must not be told to chase through the fence"
    );
    assert_waits_for_a_route(&world, &reqs);
}

#[test]
fn hate_zeroes_for_a_target_that_left_the_neighbourhood() {
    let (mut world, _db, _l) = combat_test_world();
    aggressive_template(&mut world, 300);
    // An observer outside aggro range keeps the mob's region active after the
    // victim is gone.
    let _obs = ingame_player(&mut world, 2, 3002, 900, 0, 0);
    let mut rx = ingame_player(&mut world, CID, PLAYER, 100, 0, 0);
    add_test_npc(&mut world, NPC_OID, MOB_ID, "Monster", 20, 0, 0, 0);
    force_attack(&mut world, NPC_OID, PLAYER);
    drain(&mut rx);

    if let Some(p) = world.objects.get_component_mut::<Position>(&PLAYER) {
        p.x = 40_000;
    }
    world.set_player_region(PLAYER, data::model::region::region_of(40_000, 0, 0));

    advance_world(&mut world, 10);
    assert_eq!(
        hate_on(&world, NPC_OID, PLAYER),
        0.0,
        "checkHate zeroes a departed target"
    );
    assert_eq!(
        intention(&world, NPC_OID),
        NpcIntention::Active,
        "and the mob leaves the attack loop"
    );
}

#[test]
fn a_timed_out_swinging_monster_in_view_does_not_teleport() {
    let (mut world, _db, _l) = combat_test_world();
    aggressive_template(&mut world, 300);
    let mut rx = ingame_player(&mut world, CID, PLAYER, 200, 0, 0);
    add_test_npc(&mut world, NPC_OID, MOB_ID, "Monster", 20, 0, 0, 0);
    // Still within the `AggroDistanceCheck` leash (1500), so the timeout fires
    // here, not the leash.
    world
        .objects
        .get_component_mut::<model::npc::Npc>(&NPC_OID)
        .unwrap()
        .spawn_loc = (800, 800, 0);
    force_attack(&mut world, NPC_OID, PLAYER);
    let tick = world.tick;
    world.comp_mut::<NpcAi>(NPC_OID).attack_timeout_tick = tick;
    {
        let st = world.comp_mut::<AttackState>(NPC_OID);
        st.stance_until_tick = tick + 150;
        st.auto_attacking = true;
    }
    drain(&mut rx);

    advance_world(&mut world, 10);
    let pos = world.position(NPC_OID);
    assert_ne!(
        (pos.x, pos.y),
        (800, 800),
        "no teleport: the ACTIVE switch dropped `isInCombat()` first"
    );
    assert_ne!(intention(&world, NPC_OID), NpcIntention::Attack);
}

#[test]
fn a_timed_out_idle_monster_with_company_stays_put() {
    let (mut world, _db, _l) = combat_test_world();
    aggressive_template(&mut world, 300);
    let mut rx = ingame_player(&mut world, CID, PLAYER, 900, 0, 0);
    add_test_npc(&mut world, NPC_OID, MOB_ID, "Monster", 20, 0, 0, 0);
    world.comp_mut::<model::npc::Npc>(NPC_OID).spawn_loc = (800, 800, 0);
    force_attack(&mut world, NPC_OID, PLAYER);
    let tick = world.tick;
    world.comp_mut::<NpcAi>(NPC_OID).attack_timeout_tick = tick;
    drain(&mut rx);

    advance_world(&mut world, 10);
    let pos = world.position(NPC_OID);
    assert_eq!(
        (pos.x, pos.y),
        (0, 0),
        "no teleport while visible and out of combat"
    );
    assert_eq!(intention(&world, NPC_OID), NpcIntention::Active);
}

fn test_ai_type(world: &mut World, ai_type: AiType) {
    let mut t = world.data.npc_data.get(MOB_ID).unwrap().clone();
    t.ai_type = ai_type;
    t.base_atk_range = 40;
    world.data.npc_data.insert_for_test(t);
}

#[test]
fn an_archer_mob_shoots_from_bow_range_instead_of_closing() {
    for (label, ai_type, shoots) in [
        ("archer", AiType::Archer, true),
        ("fighter", AiType::Fighter, false),
    ] {
        let (mut world, _db, _l) = combat_test_world();
        aggressive_template(&mut world, 300);
        test_ai_type(&mut world, ai_type);
        let mut rx = ingame_player(&mut world, CID, PLAYER, 400, 0, 0);
        add_test_npc(&mut world, NPC_OID, MOB_ID, "Monster", 20, 0, 0, 0);
        force_attack(&mut world, NPC_OID, PLAYER);
        drain(&mut rx);

        advance_world(&mut world, 10);

        assert_eq!(
            attack_packets(&drain(&mut rx), NPC_OID) > 0,
            shoots,
            "{label}: swings from where it stands"
        );
        assert_eq!(
            world.objects.has_component::<Movement>(&NPC_OID),
            !shoots,
            "{label}: walks in"
        );
    }
}

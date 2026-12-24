//! Round 27 backlog, NPC/combat slice
//! (`parity-audit-2026-12-24-round27-backlog-npc-combat.md`). Deterministic:
//! no roll is left unpinned, no wall clock.

use super::*;
use crate::geo::worker::PathEvent;
use crate::model::components::combat::{AttackState, RangedReload};
use crate::model::components::space::{MoveToPawnState, PathWait};
use crate::model::movement::{GeoPath, MoveData};
use crate::network::server_packets::opcodes;

const ME: i32 = 27_101;
const MOB: i32 = 27_301;
const PET: i32 = 27_401;
const ARCHER_NPC: i32 = 92_701;
const SUMMON_NPC: i32 = 92_702;
const BOW: i32 = 92_711;

fn player_at(world: &mut World, x: i32, y: i32) -> UnboundedReceiver<bytes::Bytes> {
    let rx = ingame_player(world, 1, ME, x, y, 0);
    let s = world.objects.get_component_mut::<Speeds>(&ME).unwrap();
    s.run_spd = 100.0;
    s.running = true;
    rx
}

fn action_failed_count(packets: &[Vec<u8>]) -> usize {
    packets
        .iter()
        .filter(|p| p.first() == Some(&opcodes::ACTION_FAIL))
        .count()
}

// --- §1: Npc.getActiveWeaponItem() is null -----------------------------------

/// An NPC archer (`<attack type="BOW">`, a bow in its template's right hand)
/// never waits out a reload: Java's reload gate sits under `weaponItem !=
/// null`, and `Npc.getActiveWeaponItem()` is null. Past its swing it swings
/// again.
#[test]
fn an_npc_archer_never_waits_out_a_reload() {
    let (mut world, _db, _l) = cast_test_world();
    world
        .data
        .item_data
        .set_weapon_type_for_test(BOW, crate::data::item_data::kinds::WeaponType::Bow);
    let _out = ingame_caster(&mut world, 1, ME, 0, 0);
    add_test_npc(&mut world, MOB, ARCHER_NPC, "Monster", 5, 100, 0, 0);
    let mut t = world.data.npc_data.get(ARCHER_NPC).unwrap().clone();
    t.rhand = BOW;
    t.base_attack_type = "BOW".into();
    world.data.npc_data.insert_for_test(t);

    combat::do_auto_attack(&mut world, MOB, ME);
    assert!(
        !world.objects.has_component::<RangedReload>(&MOB),
        "no weapon item, no reload armed"
    );
    let swing_end = world
        .objects
        .get_component::<AttackState>(&MOB)
        .expect("swung")
        .attack_end_tick;

    world.tick = swing_end;
    combat::do_auto_attack(&mut world, MOB, ME);
    assert!(
        world
            .objects
            .get_component::<AttackState>(&MOB)
            .unwrap()
            .attack_end_tick
            > swing_end,
        "the next swing starts at once"
    );
}

// --- §2: a summon thinks on its untransform -----------------------------------

/// `stopTransformation`'s `notifyAction(THINK)` for a summon: it thinks at
/// once — here its follow leg toward an owner who walked off starts on the
/// untransform itself, not on the next AI tick.
#[test]
fn an_untransformed_summon_thinks_at_once() {
    use crate::model::components::summons::{ServitorOf, SummonTransform};
    let (mut world, ..) = test_world();
    world.data.transforms = crate::data::TransformData::load_from(crate::data::DIST_GAME);
    let _rx = player_at(&mut world, 1000, 1000);
    // A test template of the AI subtree the think entry serves.
    add_test_npc(&mut world, PET, SUMMON_NPC, "Monster", 5, 1050, 1000, 0);
    world.objects.add_components(
        &PET,
        ServitorOf {
            owner_object_id: ME,
            reference_skill: 0,
            expires_at_tick: u64::MAX,
            life_time_secs: 0,
            following: true,
            defending: false,
            consume_item_id: 0,
            consume_item_count: 0,
            next_consume_tick: u64::MAX,
            summon_points: 0,
        },
    );
    crate::game_loop::admin::transforms::apply_transform_state(&mut world, PET, 111, true);
    assert!(world.objects.has_component::<SummonTransform>(&PET));
    // The owner walks 700 away while the summon stands.
    world.objects.get_component_mut::<Position>(&ME).unwrap().x = 1750;
    assert!(!world.objects.has_component::<Movement>(&PET));

    crate::game_loop::admin::transforms::remove_transform_state(&mut world, PET);

    assert!(!world.objects.has_component::<SummonTransform>(&PET));
    assert!(
        world.objects.has_component::<Movement>(&PET),
        "the think ran: the summon heads for its owner"
    );
}

// --- §3: a routed plain chase re-aims only at Java's think moments ------------

/// A pick-up chase walking its route does not re-aim on the per-tick think
/// once the 2 s window is over: no `ActionFailed` for the route's own cell.
/// The 2 s `ARRIVED_REVALIDATE` is a think moment, and that re-aim answers
/// `ActionFailed` as Java's does.
#[test]
fn a_routed_pick_up_chase_re_aims_only_on_the_revalidate() {
    let (mut world, ..) = test_world();
    // Region 20_18 with a fence at world x 160..176: the line to the item is
    // cut, so the chase asks for a route.
    Arc::get_mut(&mut world.geo)
        .expect("geo Arc not shared yet")
        .set_region(
            20,
            18,
            crate::geo::synthetic_region(crate::geo::fence_column),
        );
    let (tx, paths) = std::sync::mpsc::channel();
    world.path = tx;
    let mut rx = player_at(&mut world, 8, 16008);
    let item = crate::game_loop::items::ground_items::spawn_ground_item(
        &mut world,
        57,
        5,
        0,
        400,
        16008,
        0,
        0,
        crate::game_loop::items::ground_items::DropSource::Player,
    );
    combat::start_pickup_intent(&mut world, ME, item);
    let request = paths.try_recv().expect("the fence cut the line: a search");
    let seq = world.objects.get_component::<PathWait>(&ME).unwrap().seq;
    handle_path_result(
        &mut world,
        PathEvent {
            seq,
            client_id: 1,
            object_id: ME,
            to: request.to,
            path: Some(vec![
                (8, 16200, 0),
                (300, 16200, 0),
                (request.to.0, request.to.1, 0),
            ]),
        },
    );
    assert_eq!(
        world
            .objects
            .get_component::<MoveToPawnState>(&ME)
            .unwrap()
            .offset,
        0
    );
    drain(&mut rx);

    // Past `_moveToPawnTimeout + 10`: the port's think would re-aim now.
    world.tick += 25;
    combat::player_combat_tick(&mut world);
    assert_eq!(action_failed_count(&drain(&mut rx)), 0, "no think moment");
    assert!(world.objects.has_component::<Movement>(&ME));

    combat::arrived_revalidate(&mut world, ME);
    combat::player_combat_tick(&mut world);
    assert_eq!(
        action_failed_count(&drain(&mut rx)),
        1,
        "the revalidate's re-aim onto the route's own cell is refused"
    );
}

// --- §4: the heal rung points the AI target at the healed ---------------------

/// `setTarget(healTarget)` ahead of `doCast`: a mob healing itself holds
/// itself as its AI target until the next `thinkAttack`.
#[test]
fn the_heal_rung_points_the_ai_target_at_the_healed() {
    use crate::model::skill::effects::SkillEffect;
    use crate::model::skill::target::TargetType;
    let mut heal = super::npc_cast_tests::nuke();
    heal.id = 92_721;
    heal.name = "Mob Heal".into();
    heal.effects = vec![SkillEffect::Heal { power: 100.0 }];
    heal.effect_point = 100;
    heal.is_debuff = false;
    heal.target_type = TargetType::Self_;
    heal.cast_range = -1;
    let (mut world, _db, _l) = super::npc_cast_tests::mob_world(&[heal]);
    let _out = ingame_caster(
        &mut world,
        super::npc_cast_tests::CID,
        super::npc_cast_tests::PLAYER,
        0,
        0,
    );
    let mob = super::npc_cast_tests::engage(&mut world);
    world
        .objects
        .get_component_mut::<NpcAi>(&mob)
        .unwrap()
        .target = super::npc_cast_tests::PLAYER;
    {
        let v = world
            .objects
            .get_component_mut::<crate::model::components::stats::Vitals>(&mob)
            .unwrap();
        v.cur_hp = v.max_hp as f64 * 0.1;
    }

    // At 10 % HP the heal chance is 135 %: certain.
    assert!(crate::game_loop::npc::cast::try_cast(
        &mut world,
        mob,
        super::npc_cast_tests::PLAYER
    ));
    assert_eq!(
        world.objects.get_component::<NpcAi>(&mob).unwrap().target,
        mob
    );
}

// --- §5: the NPC move's geodata block ----------------------------------------

fn routed_mob(world: &mut World) {
    let gtx = world.geo.get_geo_x(400);
    let gty = world.geo.get_geo_y(0);
    world.objects.add_components(
        &MOB,
        Movement(MoveData {
            start_x: 100,
            start_y: 0,
            dest_x: 200,
            dest_y: 0,
            start_tick: world.tick,
            total_ticks: 10,
            speed: 100.0,
            geo_path: Some(GeoPath {
                points: vec![(200, 0, 0), (400, 0, 0)],
                index: 0,
                accurate_tx: 400,
                accurate_ty: 0,
                gtx,
                gty,
            }),
            last_broadcast_tick: Some(world.tick),
            ..Default::default()
        }),
    );
}

/// `isOnGeodataPath`: a re-path onto the cell the route already heads for is
/// refused and the route walks on; another cell leaves the route for the new
/// move.
#[test]
fn an_npc_on_a_route_ignores_a_re_path_to_the_same_cell() {
    let (mut world, ..) = test_world();
    let _rx = player_at(&mut world, 0, 0);
    add_test_npc(&mut world, MOB, 99_364, "Monster", 20, 100, 0, 0);
    routed_mob(&mut world);

    ai::move_npc_to(&mut world, MOB, 405, 3, 0);
    let Some(Movement(m)) = world.objects.get_component::<Movement>(&MOB) else {
        panic!("still moving");
    };
    assert_eq!(m.dest_x, 200, "the route's segment walks on");
    assert!(m.geo_path.is_some());

    ai::move_npc_to(&mut world, MOB, 900, 0, 0);
    let Some(Movement(m)) = world.objects.get_component::<Movement>(&MOB) else {
        panic!("moving");
    };
    assert_eq!(m.dest_x, 900, "a new move, off the route");
    assert!(m.geo_path.is_none());
}

/// "If no distance to go through, the movement is canceled": inside the
/// geodata block the NPC goes IDLE — for an attackable with players around,
/// `changeIntention` makes that ACTIVE, so the attack intention is dropped.
#[test]
fn an_npc_move_with_nothing_to_walk_goes_idle() {
    let (mut world, ..) = test_world();
    let _rx = player_at(&mut world, 0, 0);
    add_test_npc(&mut world, MOB, 99_364, "Monster", 20, 100, 0, 0);
    if let Some(ai) = world.objects.get_component_mut::<NpcAi>(&MOB) {
        ai.intention = NpcIntention::Attack;
        ai.target = ME;
    }

    ai::move_npc_to(&mut world, MOB, 100, 0, 0);

    assert_eq!(
        world
            .objects
            .get_component::<NpcAi>(&MOB)
            .unwrap()
            .intention,
        NpcIntention::Active
    );
    assert!(!world.objects.has_component::<Movement>(&MOB));
}

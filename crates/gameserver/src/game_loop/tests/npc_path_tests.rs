//! NPC pathfinding (G21 slice 7): the geodata half of `Creature.moveToLocation`
//! for mobs, which until now moved in straight lines through walls.

use super::*;

use crate::geo::worker::PathRequest;
use crate::model::components::space::{Movement, Position};

const NPC_ID: i32 = 44000;

/// Giran town square — real geodata, and the probe below is anchored on it.
const GIRAN: (i32, i32, i32) = (82698, 148638, -3473);
/// +600 on x from `GIRAN` is fully blocked (the clamp cuts the whole 600).
const BLOCKED_DELTA: (i32, i32) = (600, 0);
/// +600 on y is open ground (clamp shortfall 0).
const CLEAR_DELTA: (i32, i32) = (0, 600);

/// The real geodata, loaded once for the whole test module — it's ~seconds to
/// parse and several tests need it.
fn geo() -> Arc<crate::geo::GeoEngine> {
    static GEO: std::sync::OnceLock<Arc<crate::geo::GeoEngine>> = std::sync::OnceLock::new();
    GEO.get_or_init(|| {
        Arc::new(crate::geo::GeoEngine::load(std::path::Path::new(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../dist/game/data/geodata"
        ))))
    })
    .clone()
}

/// A world with real geodata and an observable path channel.
fn path_world() -> (World, std::sync::mpsc::Receiver<PathRequest>, i32) {
    let (mut world, _db, _l) = combat_test_world();
    world.geo = geo();
    let (tx, rx) = std::sync::mpsc::channel();
    world.path = tx;

    let mut t = crate::data::npc_data::default_template(NPC_ID);
    t.type_name = "Monster".into();
    t.name = "Pathing Mob".into();
    t.level = 20;
    t.base_hp_max = 500.0;
    t.base_run_spd = 120.0;
    world.data.npc_data.insert_for_test(t);
    add_test_npc(
        &mut world, NPC_OID, NPC_ID, "Monster", 20, GIRAN.0, GIRAN.1, GIRAN.2,
    );
    (world, rx, NPC_OID)
}

/// The destination every routed test walks toward: +600 x from Giran, which the
/// clamp cuts entirely, so the move has to go out to the path worker.
fn blocked_target() -> (i32, i32, i32) {
    (
        GIRAN.0 + BLOCKED_DELTA.0,
        GIRAN.1 + BLOCKED_DELTA.1,
        GIRAN.2,
    )
}

// ---------------------------------------------------------------------------

#[test]
fn a_clear_line_moves_straight_without_asking_the_path_worker() {
    let (mut world, rx, oid) = path_world();

    ai::move_npc_to(
        &mut world,
        oid,
        GIRAN.0 + CLEAR_DELTA.0,
        GIRAN.1 + CLEAR_DELTA.1,
        GIRAN.2,
    );

    assert!(requests(&rx).is_empty(), "open ground needs no pathfinding");
    let mv = world
        .objects
        .get_component::<Movement>(&oid)
        .expect("straight move started");
    assert!(mv.0.geo_path.is_none(), "and no route attached");
}

#[test]
fn pathfinding_disabled_falls_back_to_the_old_straight_move() {
    let (mut world, rx, oid) = path_world();
    world.path_finding = 0;
    let target = blocked_target();

    ai::move_npc_to(&mut world, oid, target.0, target.1, target.2);

    assert!(
        requests(&rx).is_empty(),
        "PathFinding=0 never consults the worker"
    );
    let mv = world
        .objects
        .get_component::<Movement>(&oid)
        .expect("straight move");
    assert_eq!(
        (mv.0.dest_x, mv.0.dest_y),
        (target.0, target.1),
        "unclamped, exactly as before"
    );
}

#[test]
fn a_rooted_mob_still_refuses_to_move() {
    // The geodata work sits after the movement-disabled gate; make sure the
    // new code didn't move that check.
    let (mut world, rx, oid) = path_world();
    let pos = world
        .objects
        .get_component::<Position>(&oid)
        .copied()
        .unwrap();
    assert_eq!((pos.x, pos.y), (GIRAN.0, GIRAN.1));
    // Root the mob via a buff carrying the movement-disabled flag.
    world.objects.add_components(
        &oid,
        Buffs(vec![model::skill::active_buff::ActiveBuff {
            skill_id: 1,
            abnormal_type: "ROOT".into(),
            abnormal_level: 1,
            slot: model::skill::BuffSlot::Uncapped,
            effect_flags: model::skill::effect_flag::ROOTED,
            item_potion: false,
            toggle: false,
            aura: false,
            ..test_buff()
        }]),
    );

    ai::move_npc_to(
        &mut world,
        oid,
        GIRAN.0 + CLEAR_DELTA.0,
        GIRAN.1 + CLEAR_DELTA.1,
        GIRAN.2,
    );

    assert!(requests(&rx).is_empty());
    assert!(
        world.objects.get_component::<Movement>(&oid).is_none(),
        "a rooted mob stays put"
    );
}

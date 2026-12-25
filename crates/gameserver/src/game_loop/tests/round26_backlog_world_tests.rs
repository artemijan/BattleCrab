//! Round 26 (world/instances): the 3D world regions, `MinionRespawnTask`
//! reviving the same minion, a ground-item target released when the item
//! leaves, `TradeStart`'s available byte, the instance enter heading and
//! Balok's cell for a dead player.

use super::balok_tests::{balok, inside};
use super::round13_npc_world_tests::{
    LEADER_OID, RAID_LEADER_ID, minions_of, npc_world, place_leader,
};
use super::tauti_tests::{RAID, strike};
use super::*;
use crate::game_loop::npc::minions;
use crate::game_loop::space::position::{pos_of, region_cell_of, set_position};
use crate::model::components::stats::Vitals;
use crate::model::npc::Npc;
use crate::model::region::{region_of, region_z, regions_adjacent};

/// `World.calculateRegionZ`: 2000-unit layers from -16000, the ends clamped.
/// z = 16000 is the top layer (J, fixed: Java indexes one past its array).
#[test]
fn world_regions_have_two_thousand_unit_z_layers() {
    assert_eq!(region_z(-16_000), 0);
    assert_eq!(region_z(-20_000), 0);
    assert_eq!(region_z(-1), 7);
    assert_eq!(region_z(0), 8);
    assert_eq!(region_z(1_999), 8);
    assert_eq!(region_z(2_000), 9);
    assert_eq!(region_z(16_000), 15);
    assert_eq!(region_z(30_000), 15);
    assert_eq!(region_of(4096, -1, -3_600), (2, -1, 6));

    // `isSurroundingRegion`: ±1 on z as on x and y.
    let here = region_of(0, 0, 0);
    assert!(regions_adjacent(here, region_of(0, 0, -1_500)));
    assert!(!regions_adjacent(here, region_of(0, 0, -4_500)));
}

/// A creature two layers below stands outside the surrounding block, so it
/// is not in the player's visible set; one layer below still is.
#[test]
fn an_npc_two_layers_below_is_out_of_sight() {
    let (mut world, ..) = combat_test_world();
    let _rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 10, 100, 0, -1_500);
    add_test_npc(
        &mut world,
        NPC_OID + 1,
        20001,
        "Monster",
        10,
        100,
        0,
        -4_500,
    );

    let seen = world.npcs_visible_from(region_cell_of(&world, 3001).unwrap());
    assert!(seen.contains(&NPC_OID), "the next layer down is in sight");
    assert!(!seen.contains(&(NPC_OID + 1)), "two layers down is not");
}

fn kill(world: &mut World, oid: i32) {
    let v = world.objects.get_component_mut::<Vitals>(&oid).unwrap();
    v.cur_hp = 0.0;
    v.dead = true;
}

/// `MinionRespawnTask` holds the minion object: its corpse decays out of the
/// world (no region, not indexed) and the very same minion comes back beside
/// its leader at full HP.
#[test]
fn a_decayed_minion_is_revived_as_the_same_object() {
    let (mut world, _db, _l) = npc_world();
    world.cfg.npc.raid_minion_respawn_time = 300_000;
    place_leader(&mut world, RAID_LEADER_ID);
    let gone = minions_of(&mut world, LEADER_OID)[0];
    kill(&mut world, gone);
    minions::on_minion_die(&mut world, gone);
    crate::game_loop::npc::on_decay(&mut world, gone);

    assert!(
        world.objects.has_component::<Npc>(&gone),
        "the object is kept"
    );
    assert!(region_cell_of(&world, gone).is_none(), "outside the world");
    assert!(!world.npc_regions.values().any(|ids| ids.contains(&gone)));

    advance_ticks(&mut world, 3001);

    assert!(minions_of(&mut world, LEADER_OID).contains(&gone));
    let region = region_cell_of(&world, gone).expect("back in the world");
    assert!(
        world
            .npc_regions
            .get(&region)
            .is_some_and(|ids| ids.contains(&gone))
    );
    let v = world.objects.get_component::<Vitals>(&gone).unwrap();
    assert_eq!(v.cur_hp, f64::from(v.max_hp));
}

/// A task that finds the corpse still lying there does nothing ("Minion can
/// be already spawned"); the corpse then decays for good.
#[test]
fn a_respawn_task_leaves_a_corpse_that_is_still_spawned() {
    let (mut world, _db, _l) = npc_world();
    place_leader(&mut world, RAID_LEADER_ID);
    let gone = minions_of(&mut world, LEADER_OID)[0];
    kill(&mut world, gone);
    minions::on_minion_die(&mut world, gone);

    minions::handle_minion_respawn(&mut world, LEADER_OID, gone);
    assert!(
        !minions_of(&mut world, LEADER_OID).contains(&gone),
        "still a corpse"
    );

    crate::game_loop::npc::on_decay(&mut world, gone);
    assert!(
        !world.objects.has_component::<Npc>(&gone),
        "no task holds it now"
    );
}

/// Java `World.removeVisibleObject`'s sweep: a player holding a ground item as
/// the target is released (`TargetUnselected`) when the item leaves.
#[test]
fn a_ground_item_target_is_released_when_the_item_leaves() {
    let (mut world, _db, _l) = combat_test_world();
    let mut rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let item = crate::game_loop::items::ground_items::spawn_ground_item(
        &mut world,
        57,
        5,
        0,
        100,
        0,
        0,
        0,
        crate::game_loop::items::ground_items::DropSource::Player,
    );
    world
        .objects
        .add_components(&3001, crate::model::components::combat::ItemTargetRef(item));
    drain(&mut rx);

    let region = region_cell_of(&world, item).unwrap();
    crate::game_loop::items::ground_items::despawn_ground_item(&mut world, item, region);

    assert!(
        !world
            .objects
            .has_component::<crate::model::components::combat::ItemTargetRef>(&3001)
    );
    assert!(
        drain(&mut rx)
            .iter()
            .any(|p| p[0] == server_packets::opcodes::TARGET_UNSELECTED)
    );
}

/// `TradeStart`'s rows write the viewer's `isAvailable()`, not a constant 1.
#[test]
fn trade_start_rows_carry_the_available_byte() {
    let item = crate::model::inventory::ItemInstance::detached(700, 57, 1, 0);
    let template = crate::data::item_data::template::ItemTemplate::default();
    let rows = [(item, &template)];
    let open = crate::network::enter_world::OwnerRows::default();
    let red = crate::network::enter_world::OwnerRows {
        unavailable: vec![700],
        hidden_visuals: Vec::new(),
    };
    let a = server_packets::trade_start(2, 0, 0, 0, &rows, &open);
    let b = server_packets::trade_start(2, 0, 0, 0, &rows, &red);
    let diff: Vec<(u8, u8)> = a
        .iter()
        .zip(&b)
        .filter(|(x, y)| x != y)
        .map(|(x, y)| (*x, *y))
        .collect();
    assert_eq!(diff, [(1, 0)]);
}

/// `parseLocation` keeps an enter location's heading: Memory of Disaster's
/// 52800.
#[test]
fn an_instance_enter_location_keeps_its_heading() {
    let data = crate::data::instance_data::InstanceData::load_from(crate::data::DIST_GAME);
    let t = data
        .get(200) // `MemoryOfDisaster.xml`
        .expect("Memory of Disaster");
    assert_eq!(t.enter_locations, [(119_667, -181_970, -1_864, 52_800)]);
}

/// `imprission_minions` teleports the player even when dead by then.
#[test]
fn balok_locks_up_a_player_dead_by_then() {
    let (mut world, _rx, id) = inside();
    let balok = balok(&mut world, id);
    let at = pos_of(&world, balok).unwrap();
    for member in &RAID[..7] {
        set_position(&mut world, *member, (at.0 + 250, at.1, at.2));
    }
    strike(&mut world, balok, 0.84);
    world.clear_forced_rolls();
    world.force_rolls([0; 8]);
    strike(&mut world, balok, 0.49);
    world.clear_forced_rolls();
    for member in &RAID[..7] {
        kill(&mut world, *member);
    }
    advance_ticks(&mut world, 50);
    let moved = RAID[..7]
        .iter()
        .filter(|m| pos_of(&world, **m).is_some_and(|p| (p.0, p.1) != (at.0 + 250, at.1)))
        .count();
    assert_eq!(moved, 1, "the one he took is in a cell");
}

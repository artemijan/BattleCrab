//! `World::summons_visible_from`: the summon index behind the aggro scans
//! follows a summon through every way of moving or leaving.

use super::*;
use data::model::components::space::RegionCell;

const OWNER: i32 = 3001;
const SUMMON: i32 = 9_100;

fn cell_of(world: &World, oid: i32) -> data::model::region::RegionKey {
    world.objects.get_component::<RegionCell>(&oid).unwrap().0
}

fn seen_from(world: &World, cell: data::model::region::RegionKey) -> Vec<i32> {
    world.summons_visible_from(cell).collect()
}

#[test]
fn the_summon_index_follows_the_summon() {
    let (mut world, ..) = combat_test_world();
    let _rx = ingame_caster(&mut world, 1, OWNER, 0, 0);
    add_test_npc(&mut world, SUMMON, 12077, "Servitor", 5, 0, 0, 0);
    let start = cell_of(&world, SUMMON);
    assert!(seen_from(&world, start).is_empty(), "a plain NPC so far");

    let link = data::model::components::summons::ServitorOf {
        owner_object_id: OWNER,
        reference_skill: 0,
        expires_at_tick: u64::MAX,
        life_time_secs: 0,
        following: false,
        defending: false,
        consume_item_id: 0,
        consume_item_count: 0,
        next_consume_tick: u64::MAX,
        summon_points: 0,
    };
    world.set_summon_owner(SUMMON, link);
    assert_eq!(seen_from(&world, start), [SUMMON]);

    // A teleport (`relocate_npc`).
    crate::game_loop::npc::relocate_npc(&mut world, SUMMON, 20_000, 0, 0, 0);
    let far = cell_of(&world, SUMMON);
    assert_ne!(far, start);
    assert!(seen_from(&world, start).is_empty());
    assert_eq!(seen_from(&world, far), [SUMMON]);
    world.debug_check_summon_regions();

    // A walk over a cell border (`update_npc_region`).
    world
        .objects
        .get_component_mut::<data::model::components::space::Position>(&SUMMON)
        .unwrap()
        .x = 0;
    crate::game_loop::space::visibility::update_npc_region(&mut world, SUMMON);
    assert_eq!(seen_from(&world, start), [SUMMON]);
    world.debug_check_summon_regions();

    crate::game_loop::npc::death::despawn_npc_by_oid(&mut world, SUMMON);
    assert!(seen_from(&world, start).is_empty());
    world.debug_check_summon_regions();
}

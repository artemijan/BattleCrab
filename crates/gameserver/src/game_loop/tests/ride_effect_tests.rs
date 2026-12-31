use super::*;

const PLAYER: i32 = 3001;

#[test]
fn ride_mounts_without_a_feed_clock() {
    let (mut world, ..) = combat_test_world();
    world.data.pet_data = dist::pets_owned();
    world.data.categories = data::CategoryData::load_from(data::DIST_GAME).into();
    let _rx = ingame_caster(&mut world, 1, PLAYER, 0, 0);
    let skill = dist::skills().get(49991, 1).unwrap().clone();
    effects::apply_skill_effects(&mut world, PLAYER, PLAYER, &skill);
    let p = world.player(PLAYER);
    assert_eq!((p.mount_type, p.mount_npc_id), (1, 12526), "a strider");
    assert_eq!(p.mount_feed, 0, "no feed clock");
}

#[test]
fn a_pet_ride_starts_the_feed_clock() {
    let (mut world, ..) = combat_test_world();
    world.data.pet_data = dist::pets_owned();
    let _rx = ingame_caster(&mut world, 1, PLAYER, 0, 0);
    assert!(crate::game_loop::admin::mounts::mount_player(
        &mut world, PLAYER, 12526, 1
    ));
    assert!(world.player(PLAYER).mount_feed > 0);
}

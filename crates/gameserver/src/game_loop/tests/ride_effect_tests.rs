//! `Ride` (the custom mount skills 49991/49992), from the Essence branch, and
//! the `mount` split it needs: only a pet ride and the wyvern manager start
//! the feed clock, and only a pet ride checks the siege zone.

use super::*;
use crate::model::Player;
use crate::model::skill::effects::SkillEffect;

const PLAYER: i32 = 3001;

#[test]
fn the_carriers_parse() {
    let skills = dist::skills();
    assert!(
        skills
            .get(49991, 1)
            .unwrap()
            .effects
            .iter()
            .any(|e| matches!(e, SkillEffect::Ride { npc_id: 12526 }))
    );
    assert!(
        skills
            .get(49992, 1)
            .unwrap()
            .effects
            .iter()
            .any(|e| matches!(e, SkillEffect::Ride { npc_id: 12621 }))
    );
}

/// Twilight Dragon: the caster rides a strider, with no feed clock.
#[test]
fn ride_mounts_without_a_feed_clock() {
    let (mut world, ..) = combat_test_world();
    world.data.pet_data = dist::pets_owned();
    world.data.categories = crate::data::CategoryData::load_from(crate::data::DIST_GAME).into();
    let _rx = ingame_caster(&mut world, 1, PLAYER, 0, 0);
    let skill = dist::skills().get(49991, 1).unwrap().clone();
    effects::apply_skill_effects(&mut world, PLAYER, PLAYER, &skill);
    let p = world.objects.get_component::<Player>(&PLAYER).unwrap();
    assert_eq!((p.mount_type, p.mount_npc_id), (1, 12526), "a strider");
    assert_eq!(p.mount_feed, 0, "no feed clock");
}

/// A pet-style mount (`mount_player`) does start the clock, at the full bar.
#[test]
fn a_pet_ride_starts_the_feed_clock() {
    let (mut world, ..) = combat_test_world();
    world.data.pet_data = dist::pets_owned();
    let _rx = ingame_caster(&mut world, 1, PLAYER, 0, 0);
    assert!(crate::game_loop::admin::mounts::mount_player(
        &mut world, PLAYER, 12526, 1
    ));
    assert!(
        world
            .objects
            .get_component::<Player>(&PLAYER)
            .unwrap()
            .mount_feed
            > 0
    );
}

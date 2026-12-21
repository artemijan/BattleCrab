//! `TrackLimitedSkill` and `LimitSkill`, from Salvation's Java.

use super::*;
use crate::game_loop::skills::limits::*;
use crate::model::components::skills::Buffs;
use crate::model::skill::effects::SkillEffect;

const PLAYER: i32 = 3001;

fn world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = combat_test_world();
    let rx = ingame_caster(&mut world, 1, PLAYER, 0, 0);
    for id in [
        CELESTIAL_PROTECTION,
        PROTECTION_OF_FAITH,
        NINE_AEGIS,
        BATTLE_RHAPSODY,
    ] {
        let skill = dist::skills().get(id, 1).unwrap().clone();
        world.data.skill_data.insert_for_test(skill);
    }
    for id in [LIMIT_OF_AEORE, LIMIT_OF_SIGEL, LIMIT_OF_ISS] {
        for level in 1..=3 {
            let skill = dist::skills().get(id, level).unwrap().clone();
            world.data.skill_data.insert_for_test(skill);
        }
    }
    (world, rx)
}

fn held(world: &World, skill_id: i32) -> Option<(i32, u64)> {
    world
        .objects
        .get_component::<Buffs>(&PLAYER)
        .and_then(|b| b.0.iter().find(|b| b.skill_id == skill_id))
        .map(|b| (b.skill_level, b.expires_at_tick - world.tick))
}

fn cast(world: &mut World, skill_id: i32) {
    let skill = world.data.skill_data.get(skill_id, 1).unwrap().clone();
    effects::apply_skill_effects(world, PLAYER, PLAYER, &skill);
}

#[test]
fn the_carriers_parse() {
    let has = |id: i32, f: fn(&SkillEffect) -> bool| {
        dist::skills().get(id, 1).unwrap().effects.iter().any(f)
    };
    assert!(has(CELESTIAL_PROTECTION, |e| matches!(
        e,
        SkillEffect::TrackLimitedSkill
    )));
    assert!(has(LIMIT_OF_AEORE, |e| matches!(
        e,
        SkillEffect::LimitSkill
    )));
}

/// Celestial Protection back to back: 10 s, then 5 s at Aeore 1 and 2, and
/// none at all once the Limit reaches 3.
#[test]
fn celestial_protection_wears_down_to_nothing() {
    let (mut world, _rx) = world();
    cast(&mut world, CELESTIAL_PROTECTION);
    assert_eq!(held(&world, CELESTIAL_PROTECTION), Some((1, 100)));
    assert_eq!(held(&world, LIMIT_OF_AEORE), None);

    effects::handle_buff_expire(&mut world, PLAYER, CELESTIAL_PROTECTION);
    assert_eq!(held(&world, LIMIT_OF_AEORE).map(|h| h.0), Some(1));

    world.tick += 100;
    cast(&mut world, CELESTIAL_PROTECTION);
    assert_eq!(held(&world, CELESTIAL_PROTECTION), Some((1, 50)));
    assert_eq!(held(&world, LIMIT_OF_AEORE), Some((1, 600)), "re-applied");
    effects::handle_buff_expire(&mut world, PLAYER, CELESTIAL_PROTECTION);
    assert_eq!(held(&world, LIMIT_OF_AEORE).map(|h| h.0), Some(2));

    cast(&mut world, CELESTIAL_PROTECTION);
    assert_eq!(held(&world, CELESTIAL_PROTECTION), Some((1, 50)));
    effects::handle_buff_expire(&mut world, PLAYER, CELESTIAL_PROTECTION);
    assert_eq!(held(&world, LIMIT_OF_AEORE).map(|h| h.0), Some(3));

    cast(&mut world, CELESTIAL_PROTECTION);
    assert_eq!(
        held(&world, CELESTIAL_PROTECTION),
        None,
        "removed at Limit 3"
    );
    assert_eq!(held(&world, LIMIT_OF_AEORE).map(|h| h.0), Some(3));
}

/// Nine Aegis raises Limit of Sigel. Level 1's 24 s "cut" leaves the 15 s
/// buff alone (F37); level 2 cuts it to 6 s. Protection of Faith's own tracker
/// is END-scope, so its ending raises nothing.
#[test]
fn sigel_cuts_nine_aegis() {
    let (mut world, _rx) = world();
    cast(&mut world, PROTECTION_OF_FAITH);
    effects::handle_buff_expire(&mut world, PLAYER, PROTECTION_OF_FAITH);
    assert_eq!(
        held(&world, PROTECTION_OF_FAITH),
        None,
        "the END scope lands nothing"
    );
    assert_eq!(held(&world, LIMIT_OF_SIGEL), None);

    cast(&mut world, NINE_AEGIS);
    effects::handle_buff_expire(&mut world, PLAYER, NINE_AEGIS);
    assert_eq!(held(&world, LIMIT_OF_SIGEL).map(|h| h.0), Some(1));
    assert_eq!(held(&world, LIMIT_OF_AEORE), None);
    assert_eq!(held(&world, LIMIT_OF_ISS), None);

    cast(&mut world, NINE_AEGIS);
    assert_eq!(held(&world, NINE_AEGIS).map(|h| h.1), Some(150));
    effects::handle_buff_expire(&mut world, PLAYER, NINE_AEGIS);
    cast(&mut world, NINE_AEGIS);
    assert_eq!(held(&world, NINE_AEGIS).map(|h| h.1), Some(60));
}

/// F35: the Limit level is the bearer's own, not whatever another bearer
/// last started with.
#[test]
fn the_limit_is_per_bearer() {
    let (mut world, _rx) = world();
    let other = 3002;
    let _rx2 = ingame_caster(&mut world, 2, other, 100, 0);
    // The other player is at Iss 2.
    let iss2 = world.data.skill_data.get(LIMIT_OF_ISS, 2).unwrap().clone();
    effects::apply_skill_effects(&mut world, other, other, &iss2);
    let rhapsody = world
        .data
        .skill_data
        .get(BATTLE_RHAPSODY, 1)
        .unwrap()
        .clone();
    effects::apply_skill_effects(&mut world, other, other, &rhapsody);

    cast(&mut world, BATTLE_RHAPSODY);
    effects::handle_buff_expire(&mut world, PLAYER, BATTLE_RHAPSODY);
    assert_eq!(held(&world, LIMIT_OF_ISS).map(|h| h.0), Some(1));
}

//! `TrackLimitedSkill` and `LimitSkill`, from Salvation's Java.

use super::*;
use crate::game_loop::skills::limits::*;
use data::model::components::skills::Buffs;
use data::model::skill::effects::SkillEffect;

const PLAYER: i32 = 3001;
/// How long the fixture's Limits last, in seconds.
const LIMIT_SECS: i32 = 70;

/// The pair buffs and the Limits under the ids `skills::limits` names, with
/// durations of the test's own. Protection of Faith has no tracker among its
/// `<effects>`: its one sits in `<endEffects>`, where the loader drops it.
fn world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = combat_test_world();
    let rx = ingame_caster(&mut world, 1, PLAYER, 0, 0);
    let timed = |id, level, abnormal_time, effect| Skill {
        id,
        level,
        is_continuous: true,
        abnormal_time,
        abnormal_level: 1,
        effects: vec![effect],
        ..Default::default()
    };
    let plain = SkillEffect::StatModifier(test_stat_modifier_effect());
    for (id, seconds, effect) in [
        (CELESTIAL_PROTECTION, 12, SkillEffect::TrackLimitedSkill),
        (PROTECTION_OF_FAITH, 20, plain),
        (NINE_AEGIS, 20, SkillEffect::TrackLimitedSkill),
        (BATTLE_RHAPSODY, 40, SkillEffect::TrackLimitedSkill),
    ] {
        world.data.skill_data.insert_for_test(Skill {
            abnormal_type: format!("TEST_{id}"),
            ..timed(id, 1, seconds, effect)
        });
    }
    for id in [LIMIT_OF_AEORE, LIMIT_OF_SIGEL, LIMIT_OF_ISS] {
        for level in 1..=3 {
            world.data.skill_data.insert_for_test(Skill {
                is_debuff: true,
                ..timed(id, level, LIMIT_SECS, SkillEffect::LimitSkill)
            });
        }
    }
    (world, rx)
}

/// The level `skill_id` is held at and the ticks it has left (10 a second).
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

/// Celestial Protection back to back: its full time, then 5 s at Aeore 1 and
/// 2, and none at all once the Limit reaches 3.
#[test]
fn celestial_protection_wears_down_to_nothing() {
    let (mut world, _rx) = world();
    cast(&mut world, CELESTIAL_PROTECTION);
    assert_eq!(held(&world, CELESTIAL_PROTECTION), Some((1, 120)));
    assert_eq!(held(&world, LIMIT_OF_AEORE), None);

    effects::handle_buff_expire(&mut world, PLAYER, CELESTIAL_PROTECTION);
    assert_eq!(held(&world, LIMIT_OF_AEORE).map(|h| h.0), Some(1));

    world.tick += 100;
    cast(&mut world, CELESTIAL_PROTECTION);
    assert_eq!(held(&world, CELESTIAL_PROTECTION), Some((1, 50)));
    assert_eq!(
        held(&world, LIMIT_OF_AEORE),
        Some((1, LIMIT_SECS as u64 * 10)),
        "re-applied"
    );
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

/// Nine Aegis raises Limit of Sigel. Level 1's 24 s "cut" leaves the 20 s
/// buff alone (F37); level 2 cuts it to 6 s. Protection of Faith never started
/// a tracker, so its ending raises nothing.
#[test]
fn sigel_cuts_nine_aegis() {
    let (mut world, _rx) = world();
    cast(&mut world, PROTECTION_OF_FAITH);
    assert_eq!(held(&world, PROTECTION_OF_FAITH), Some((1, 200)));
    effects::handle_buff_expire(&mut world, PLAYER, PROTECTION_OF_FAITH);
    assert_eq!(held(&world, PROTECTION_OF_FAITH), None);
    assert_eq!(held(&world, LIMIT_OF_SIGEL), None);

    cast(&mut world, NINE_AEGIS);
    effects::handle_buff_expire(&mut world, PLAYER, NINE_AEGIS);
    assert_eq!(held(&world, LIMIT_OF_SIGEL).map(|h| h.0), Some(1));
    assert_eq!(held(&world, LIMIT_OF_AEORE), None);
    assert_eq!(held(&world, LIMIT_OF_ISS), None);

    cast(&mut world, NINE_AEGIS);
    assert_eq!(held(&world, NINE_AEGIS).map(|h| h.1), Some(200));
    effects::handle_buff_expire(&mut world, PLAYER, NINE_AEGIS);
    cast(&mut world, NINE_AEGIS);
    assert_eq!(held(&world, NINE_AEGIS).map(|h| h.1), Some(60));
}

/// The other side of F37: a buff longer than 24 s is cut to 24 s at level 1.
#[test]
fn iss_cuts_a_longer_battle_rhapsody() {
    let (mut world, _rx) = world();
    cast(&mut world, BATTLE_RHAPSODY);
    assert_eq!(held(&world, BATTLE_RHAPSODY), Some((1, 400)));
    effects::handle_buff_expire(&mut world, PLAYER, BATTLE_RHAPSODY);
    assert_eq!(held(&world, LIMIT_OF_ISS).map(|h| h.0), Some(1));

    cast(&mut world, BATTLE_RHAPSODY);
    assert_eq!(held(&world, BATTLE_RHAPSODY), Some((1, 240)));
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

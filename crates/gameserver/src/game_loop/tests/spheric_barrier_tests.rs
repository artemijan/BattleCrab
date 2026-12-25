//! `SphericBarrier` (Spallation), from Salvation's Java (Essence has none).

use super::*;
use crate::model::skill::effects::SkillEffect;
use crate::network::server_packets::sm_ids;

const BEARER: i32 = 3001;
const NEAR: i32 = 3002;
const FAR: i32 = 3003;

/// Spallation (range 150) on the bearer, a player 100 away and one 400 away.
fn barrier_world() -> (
    World,
    UnboundedReceiver<bytes::Bytes>,
    UnboundedReceiver<bytes::Bytes>,
) {
    let (mut world, ..) = combat_test_world();
    let _b = ingame_caster(&mut world, 1, BEARER, 0, 0);
    let near = ingame_caster(&mut world, 2, NEAR, 100, 0);
    let far = ingame_caster(&mut world, 3, FAR, 400, 0);
    let spallation = dist::skills().get(30515, 1).unwrap().clone();
    assert!(
        spallation
            .effects
            .iter()
            .any(|e| matches!(e, SkillEffect::SphericBarrier { amount } if *amount == 150.0))
    );
    world.data.skill_data.insert_for_test(spallation);
    land_skill_on_target(&mut world, 30515, BEARER);
    (world, near, far)
}

/// A hit from beyond the range is zeroed; one from inside is left alone.
#[test]
fn damage_from_outside_the_barrier_is_zeroed() {
    let (mut world, _near, _far) = barrier_world();
    let hit = crate::game_loop::combat::DamageHit::default();
    assert_eq!(
        crate::game_loop::combat::fire_damage_events(&mut world, FAR, BEARER, 500.0, hit),
        Some(crate::game_loop::quests::DamageReturn::Override(0.0))
    );
    assert_eq!(
        crate::game_loop::combat::fire_damage_events(&mut world, NEAR, BEARER, 500.0, hit),
        None
    );
    let dot = crate::game_loop::combat::DamageHit { dot: true, ..hit };
    assert_eq!(
        crate::game_loop::combat::fire_damage_events(&mut world, FAR, BEARER, 50.0, dot),
        Some(crate::game_loop::quests::DamageReturn::Override(0.0)),
        "a DoT tick too"
    );
}

/// A debuff cast from beyond the range is resisted, and the caster told so.
#[test]
fn a_debuff_from_outside_the_barrier_is_resisted() {
    let (mut world, mut near, mut far) = barrier_world();
    // An always-landing debuff: Eva's Breath under another id.
    let debuff = model::skill::Skill {
        id: 9972,
        ..dist::skills().get(14577, 1).unwrap().clone()
    };
    world.data.skill_data.insert_for_test(debuff.clone());
    drain(&mut far);
    effects::apply_skill_effects(&mut world, FAR, BEARER, &debuff);
    assert!(!crate::game_loop::skills::abnormal::has_buff(
        &world, BEARER, 9972
    ));
    assert!(
        drain(&mut far)
            .iter()
            .any(|p| p.first() == Some(&0x62) && sm_id(p) == sm_ids::C1_HAS_RESISTED_YOUR_S2)
    );
    drain(&mut near);
    effects::apply_skill_effects(&mut world, NEAR, BEARER, &debuff);
    assert!(crate::game_loop::skills::abnormal::has_buff(
        &world, BEARER, 9972
    ));
}

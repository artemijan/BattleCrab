//! Parity round 11: a passive pumps the typed stat effects as a buff does,
//! checked against L2J_Mobius 368d1d560b0.

use super::*;
use data::model::stats::Stat;

/// A passive pumps its `VampiricAttack` like a buff does. The passive path
/// kept only plain `StatModifier` effects, so the 69 passives carrying
/// `VampiricAttack` (and the `DamageShield`, `ReflectSkill`,
/// `ReduceDropPenalty` ones) gave nothing. Two-handed Sword of Vampiric Rage
/// (3842): `amount` 3, `chance` 30, no weapon condition on the effect itself.
#[test]
fn a_passive_vampiric_attack_reaches_the_stats() {
    const OID: i32 = 7811;
    let (mut world, ..) = test_world();
    world.data = dist::game_data_owned();
    let _rx = ingame_player_access(&mut world, 1, OID, 0);
    let absorb = |w: &World| crate::game_loop::helpers::stat_add(w, OID, Stat::AbsorbDamagePercent);
    let before = absorb(&world);

    world
        .objects
        .get_component_mut::<SkillBook>(&OID)
        .unwrap()
        .0
        .insert(3842, 1);
    crate::game_loop::stats::passive_skills::refresh_conditioned_passives(&mut world, OID);
    assert!(
        (absorb(&world) - before - 0.03).abs() < 1e-9,
        "3 % absorb from the passive: {} -> {}",
        before,
        absorb(&world)
    );
    assert!(
        (crate::game_loop::helpers::stat_add(&world, OID, Stat::VampiricSum) - 90.0).abs() < 1e-9,
        "and its 3 x 30 chance sum"
    );
}

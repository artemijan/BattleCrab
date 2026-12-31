use super::*;
use data::model::stats::Stat;

#[test]
fn a_passive_vampiric_attack_reaches_the_stats() {
    const OID: i32 = 7811;
    let (mut world, ..) = test_world();
    world.data = dist::game_data_owned();
    let _rx = ingame_player_access(&mut world, 1, OID, 0);
    let absorb = |w: &World| crate::game_loop::helpers::stat_add(w, OID, Stat::AbsorbDamagePercent);
    let before = absorb(&world);

    world.comp_mut::<SkillBook>(OID).0.insert(3842, 1);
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

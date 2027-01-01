//! `BONUS_EXP` and `BONUS_SP` are added on top of the vitality bonus.

use super::*;
use crate::game_loop::character::vitality::bonus_multipliers;

const PLAYER: i32 = 3001;

#[test]
fn bonus_exp_and_sp_feed_their_own_multipliers() {
    let (mut world, ..) = cast_test_world();
    let _rx = ingame_caster(&mut world, 1, PLAYER, 0, 0);
    let (exp0, sp0) = bonus_multipliers(&world, PLAYER);
    set_add_modifier(&mut world, PLAYER, Stat::BonusExp, 30.0);
    let (exp, sp) = bonus_multipliers(&world, PLAYER);
    assert!((exp - (exp0 + 0.3)).abs() < 1e-12);
    assert_eq!(sp, sp0);
    set_add_modifier(&mut world, PLAYER, Stat::BonusSp, 50.0);
    assert!((bonus_multipliers(&world, PLAYER).1 - (sp0 + 0.5)).abs() < 1e-12);
    world.cfg.character.max_bonus_exp = 1.1;
    assert_eq!(bonus_multipliers(&world, PLAYER).0, 1.1);
}

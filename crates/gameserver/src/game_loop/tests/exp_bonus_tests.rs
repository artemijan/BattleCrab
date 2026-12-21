//! `ExpModify` and `SpModify`, from the Essence branch.
//!
//! Both are `AbstractStatAddEffect`s on `BONUS_EXP` / `BONUS_SP`, which
//! `PlayerStat.getExpBonusMultiplier` / `getSpBonusMultiplier` add on top of
//! the vitality bonus.

use super::*;
use crate::game_loop::character::vitality::{exp_bonus_multiplier, sp_bonus_multiplier};
use crate::model::skill::effects::SkillEffect;
use crate::model::stats::{Stat, StatModifierType};

const PLAYER: i32 = 3001;

/// Mentor's Guidance (9233): 50 % exp and 50 % sp, additive.
#[test]
fn mentors_guidance_adds_to_both_bonus_stats() {
    let skills = dist::skills();
    for stat in [Stat::BonusExp, Stat::BonusSp] {
        assert!(
            skills
                .get(9233, 1)
                .unwrap()
                .effects
                .iter()
                .any(|e| matches!(
                    e,
                    SkillEffect::StatModifier(m)
                        if m.stat == stat && m.amount == 50.0 && m.mode == StatModifierType::Diff
                )),
            "{stat:?}"
        );
    }
}

/// Each multiplier reads its own stat, and `MaxExpBonus` clamps when
/// positive.
#[test]
fn bonus_exp_and_sp_feed_their_own_multipliers() {
    let (mut world, ..) = cast_test_world();
    let _rx = ingame_caster(&mut world, 1, PLAYER, 0, 0);
    let (exp0, sp0) = (
        exp_bonus_multiplier(&world, PLAYER),
        sp_bonus_multiplier(&world, PLAYER),
    );
    set_add_modifier(&mut world, PLAYER, Stat::BonusExp, 30.0);
    assert!((exp_bonus_multiplier(&world, PLAYER) - (exp0 + 0.3)).abs() < 1e-12);
    assert_eq!(sp_bonus_multiplier(&world, PLAYER), sp0);
    set_add_modifier(&mut world, PLAYER, Stat::BonusSp, 50.0);
    assert!((sp_bonus_multiplier(&world, PLAYER) - (sp0 + 0.5)).abs() < 1e-12);
    world.cfg.character.max_bonus_exp = 1.1;
    assert_eq!(exp_bonus_multiplier(&world, PLAYER), 1.1);
}

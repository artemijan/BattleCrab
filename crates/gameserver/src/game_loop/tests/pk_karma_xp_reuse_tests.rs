//! `PkCount`, `KarmaCount`, `GiveXp` and `ReuseSkillById`: PkCount, GiveXp
//! and ReuseSkillById from the Essence branch, KarmaCount from Salvation's
//! Java.

use super::*;
use crate::model::components::skills::{DisabledSkills, Reuses};
use crate::model::skill::Skill;
use crate::model::skill::effects::SkillEffect;

const PLAYER: i32 = 3001;
const CID: u32 = 1;

fn effects_of(id: i32) -> Vec<SkillEffect> {
    dist::skills().get(id, 1).unwrap().effects.clone()
}

fn instant(effects: Vec<SkillEffect>) -> Skill {
    Skill {
        id: 9794,
        level: 1,
        effects,
        ..Default::default()
    }
}

fn player(world: &World) -> &crate::model::Player {
    world
        .objects
        .get_component::<crate::model::Player>(&PLAYER)
        .unwrap()
}

fn player_mut(world: &mut World) -> &mut crate::model::Player {
    world
        .objects
        .get_component_mut::<crate::model::Player>(&PLAYER)
        .unwrap()
}

#[test]
fn the_carriers_parse() {
    assert!(
        effects_of(9504)
            .iter()
            .any(|e| matches!(e, SkillEffect::PkCount { amount: -1 }))
    );
    assert!(effects_of(9508).iter().any(|e| matches!(
        e,
        SkillEffect::KarmaCount {
            amount: 1000,
            reset: false
        }
    )));
    assert!(
        effects_of(9511)
            .iter()
            .any(|e| matches!(e, SkillEffect::KarmaCount { reset: true, .. }))
    );
    assert!(effects_of(18798).iter().any(|e| matches!(
        e,
        SkillEffect::GiveXp { xp: 1_000_000_000, level: 99, percentage }
            if *percentage == 20.0
    )));
    assert!(effects_of(19304).iter().any(|e| matches!(
        e,
        SkillEffect::ReuseSkillById {
            skill_id: 19303,
            amount: 0
        }
    )));
}

/// A PK scroll takes one off, never below 0, and leaves a clean record alone.
#[test]
fn pk_count_moves_only_a_record_with_kills() {
    let (mut world, ..) = combat_test_world();
    let _rx = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    let scroll = instant(vec![SkillEffect::PkCount { amount: -3 }]);
    player_mut(&mut world).pk_kills = 5;
    effects::apply_skill_effects(&mut world, PLAYER, PLAYER, &scroll);
    assert_eq!(player(&world).pk_kills, 2);
    effects::apply_skill_effects(&mut world, PLAYER, PLAYER, &scroll);
    assert_eq!(player(&world).pk_kills, 0);
    let raise = instant(vec![SkillEffect::PkCount { amount: 1 }]);
    effects::apply_skill_effects(&mut world, PLAYER, PLAYER, &raise);
    assert_eq!(player(&world).pk_kills, 0, "a clean record stays clean");
}

/// `DIFF` raises negative reputation, capped at 0, and says so; `RESET`
/// clears it; a non-negative reputation is untouched.
#[test]
fn karma_count_works_off_negative_reputation() {
    let (mut world, ..) = combat_test_world();
    let mut rx = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    let diff = instant(vec![SkillEffect::KarmaCount {
        amount: 1000,
        reset: false,
    }]);
    player_mut(&mut world).reputation = -1500;
    drain(&mut rx);
    effects::apply_skill_effects(&mut world, PLAYER, PLAYER, &diff);
    assert_eq!(player(&world).reputation, -500);
    assert!(has_sm(
        &drain(&mut rx),
        server_packets::sm_ids::YOUR_REPUTATION_HAS_BEEN_CHANGED_TO_S1
    ));
    effects::apply_skill_effects(&mut world, PLAYER, PLAYER, &diff);
    assert_eq!(player(&world).reputation, 0, "capped at 0");

    player_mut(&mut world).reputation = 300;
    effects::apply_skill_effects(&mut world, PLAYER, PLAYER, &diff);
    assert_eq!(player(&world).reputation, 300);

    player_mut(&mut world).reputation = -9000;
    let reset = instant(vec![SkillEffect::KarmaCount {
        amount: 0,
        reset: true,
    }]);
    effects::apply_skill_effects(&mut world, PLAYER, PLAYER, &reset);
    assert_eq!(player(&world).reputation, 0);
}

/// Below `level` only `percentage` of the xp; at or above it, all of it.
#[test]
fn give_xp_pays_a_share_below_the_level() {
    let (mut world, ..) = combat_test_world();
    let _rx = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    let exp = |w: &World| player(w).exp;
    let scroll = |level| {
        instant(vec![SkillEffect::GiveXp {
            xp: 10_000,
            level,
            percentage: 20.0,
        }])
    };
    let before = exp(&world);
    effects::apply_skill_effects(&mut world, PLAYER, PLAYER, &scroll(99));
    assert_eq!(exp(&world) - before, 2_000);
    let before = exp(&world);
    effects::apply_skill_effects(&mut world, PLAYER, PLAYER, &scroll(1));
    assert_eq!(exp(&world) - before, 10_000);
}

/// A positive amount trims a running cooldown; 0 clears it and its lock.
#[test]
fn reuse_skill_by_id_trims_or_clears_the_cooldown() {
    let (mut world, ..) = combat_test_world();
    let _rx = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    let target = Skill {
        id: 9795,
        level: 1,
        reuse_delay: 10_000,
        ..Default::default()
    };
    world.data.skill_data.insert_for_test(target.clone());
    learn_skill(&mut world, PLAYER, &target);
    crate::game_loop::skills::cast::set_skill_reuse(&mut world, PLAYER, &target);
    let key = target.reuse_key();
    let until = |w: &World| {
        w.objects
            .get_component::<Reuses>(&PLAYER)
            .and_then(|r| r.0.get(&key).map(|r| r.until_tick))
    };
    let start = until(&world).expect("on cooldown");

    let trim = instant(vec![SkillEffect::ReuseSkillById {
        skill_id: 9795,
        amount: 4_000,
    }]);
    effects::apply_skill_effects(&mut world, PLAYER, PLAYER, &trim);
    assert_eq!(until(&world), Some(start - 40));

    if let Some(d) = world.objects.get_component_mut::<DisabledSkills>(&PLAYER) {
        d.0.insert(key, u64::MAX);
    }
    let clear = instant(vec![SkillEffect::ReuseSkillById {
        skill_id: 9795,
        amount: 0,
    }]);
    effects::apply_skill_effects(&mut world, PLAYER, PLAYER, &clear);
    assert_eq!(until(&world), None);
    assert!(
        world
            .objects
            .get_component::<DisabledSkills>(&PLAYER)
            .is_none_or(|d| !d.0.contains_key(&key))
    );
}

/// `<mode>` now reaches the handlers that read it from the params. Found
/// with `KarmaCount`'s `RESET`: `AbsorbDamage`'s `PER` (13339) had been
/// parsed as flat, while a `<mode>`-less one (11621) stays flat.
#[test]
fn the_mode_param_reaches_the_builders() {
    assert!(
        effects_of(13339)
            .iter()
            .any(|e| matches!(e, SkillEffect::AbsorbDamage { per: true, .. }))
    );
    assert!(
        effects_of(11621)
            .iter()
            .any(|e| matches!(e, SkillEffect::AbsorbDamage { per: false, .. }))
    );
}

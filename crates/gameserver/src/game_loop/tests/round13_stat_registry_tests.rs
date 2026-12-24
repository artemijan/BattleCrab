//! Round 13's plain stat effects and registries: `MaxHp`/`MaxMp`/`MaxCp`'s
//! `heal`, and the `amount` default that keeps an amount-less stat buff alive.

use super::*;
use crate::model::components::skills::Buffs;
use crate::model::skill::Skill;
use crate::model::skill::effects::{SkillEffect, StatModifierEffect};
use crate::model::stats::{Stat, StatModifierType};

const PLAYER: i32 = 3001;
const CID: u32 = 1;

/// A timed `MaxHp`/`MaxCp` buff built the way the parser builds a
/// `<heal>true</heal>` carrier: the stat half plus the heal.
fn max_vital_buff(id: i32, stat: Stat, amount: f64) -> Skill {
    Skill {
        id,
        level: 1,
        operate_type: crate::model::skill::target::OperateType::Active,
        is_continuous: true,
        abnormal_time: 600,
        abnormal_type: format!("TEST_MAX_VITAL_{id}"),
        effects: vec![
            SkillEffect::StatModifier(StatModifierEffect {
                stat,
                amount,
                mode: StatModifierType::Per,
                ..Default::default()
            }),
            SkillEffect::MaxVitalHeal {
                stat,
                per: true,
                amount,
            },
        ],
        ..Default::default()
    }
}

fn hp(world: &World) -> (f64, i32) {
    let v = world.objects.get_component::<Vitals>(&PLAYER).unwrap();
    (v.cur_hp, v.max_hp)
}

fn set_hp(world: &mut World, cur: f64) {
    world
        .objects
        .get_component_mut::<Vitals>(&PLAYER)
        .unwrap()
        .cur_hp = cur;
}

/// Battle Roar 121 and the other `heal` carriers parse into the stat half and
/// the heal; a `MaxHp` without `<heal>` builds no heal.
#[test]
fn the_heal_carriers_parse() {
    let skills = dist::skills();
    let heal_of = |id: i32| {
        skills
            .get(id, 1)
            .unwrap_or_else(|| panic!("skill {id}"))
            .effects
            .iter()
            .find_map(|e| match e {
                SkillEffect::MaxVitalHeal { stat, per, amount } => Some((*stat, *per, *amount)),
                _ => None,
            })
    };
    // Battle Roar 121 Lv. 1: `MaxHp` +10 % PER, heal.
    let (stat, per, amount) = heal_of(121).expect("Battle Roar heals");
    assert_eq!((stat, per), (Stat::MaxHp, true));
    assert!(amount > 0.0);
    // Insane Crusher 762: `MaxCp` −90 % PER, heal.
    assert_eq!(heal_of(762), Some((Stat::MaxCp, true, -90.0)));
    // Might 1068 has no `MaxHp` heal.
    assert_eq!(heal_of(1068), None);
}

/// `MaxHp.continuousInstant`: a cast lands the buff, raises the max, then
/// adds `max × amount / 100` of the raised max to the current HP.
#[test]
fn a_max_hp_heal_buff_tops_up_by_a_share_of_the_raised_max() {
    let (mut world, ..) = combat_test_world();
    let _rx = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    let buff = max_vital_buff(9831, Stat::MaxHp, 20.0);
    world.data.skill_data.insert_for_test(buff.clone());
    set_hp(&mut world, 10.0);

    assert!(effects::apply_continuous_effects(
        &mut world, PLAYER, PLAYER, &buff, None
    ));
    assert_eq!(hp(&world).0, 10.0, "the heal waits Java's 100 ms");
    advance_ticks(&mut world, 1);

    let (cur, max) = hp(&world);
    assert!(max > 0);
    let expected = (10.0 + f64::from(max) * 0.2).min(f64::from(max));
    assert!(
        (cur - expected).abs() < 1e-6,
        "healed by 20 % of the raised max: {cur} vs {expected}"
    );
}

/// A buff restored with its stored time (login, servitor resummon) is
/// `applyEffects(…, instant = false, …)`: no `continuousInstant`, no heal.
#[test]
fn a_restored_max_hp_buff_does_not_heal() {
    let (mut world, ..) = combat_test_world();
    let _rx = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    let buff = max_vital_buff(9832, Stat::MaxHp, 20.0);
    world.data.skill_data.insert_for_test(buff.clone());
    set_hp(&mut world, 10.0);

    assert!(effects::apply_continuous_effects(
        &mut world,
        PLAYER,
        PLAYER,
        &buff,
        Some(300)
    ));
    advance_ticks(&mut world, 1);

    assert_eq!(hp(&world).0, 10.0, "a restore leaves the HP alone");
}

/// `isHpBlocked()` (here: invulnerable) skips the HP write.
#[test]
fn an_hp_blocked_bearer_is_not_healed() {
    let (mut world, ..) = combat_test_world();
    let _rx = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    game_loop::helpers::update_admin_flags(&mut world, PLAYER, |f| f.invul = true);
    let buff = max_vital_buff(9833, Stat::MaxHp, 20.0);
    world.data.skill_data.insert_for_test(buff.clone());
    set_hp(&mut world, 10.0);

    effects::apply_continuous_effects(&mut world, PLAYER, PLAYER, &buff, None);
    advance_ticks(&mut world, 1);

    assert_eq!(hp(&world).0, 10.0);
}

/// A negative `MaxCp` heal takes CP away (Insane Crusher's `-90` PER), floored
/// at zero.
#[test]
fn a_negative_max_cp_heal_takes_cp_away() {
    use crate::model::components::stats::PlayerVitals;
    let (mut world, ..) = combat_test_world();
    let _rx = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    let buff = max_vital_buff(9834, Stat::MaxCp, -50.0);
    world.data.skill_data.insert_for_test(buff.clone());
    // Above any max, so the recompute clamps it to the new (halved) one.
    world
        .objects
        .get_component_mut::<PlayerVitals>(&PLAYER)
        .unwrap()
        .cur_cp = 1e9;

    effects::apply_continuous_effects(&mut world, PLAYER, PLAYER, &buff, None);
    advance_ticks(&mut world, 1);

    let pv = world
        .objects
        .get_component::<PlayerVitals>(&PLAYER)
        .unwrap();
    assert!(pv.max_cp > 0);
    // Halved max, then half of that taken from what is left.
    let expected = (f64::from(pv.max_cp) - f64::from(pv.max_cp) * 0.5).max(0.0);
    assert!(
        (pv.cur_cp - expected).abs() < 1.0,
        "CP {} vs {expected} (max {})",
        pv.cur_cp,
        pv.max_cp
    );
}

/// Single Note 19442 writes bare `<value>` rows where `<amount>` belongs.
/// Java reads `getDouble("amount", 0)` — three zero pumps — and the `TRIAD`
/// buff lands, which is what the Triad-state skills check. The port dropped
/// the amount-less effects and with them the whole buff.
#[test]
fn an_amount_less_stat_buff_still_lands() {
    let skills = dist::skills();
    let note = skills.get(19442, 1).expect("Single Note").clone();
    let pumps: Vec<_> = note
        .effects
        .iter()
        .filter_map(|e| match e {
            SkillEffect::StatModifier(m) => Some((m.stat, m.amount)),
            _ => None,
        })
        .collect();
    assert_eq!(
        pumps,
        vec![
            (Stat::PhysicalAttack, 0.0),
            (Stat::PhysicalAttackSpeed, 0.0),
            (Stat::MagicAttackSpeed, 0.0),
        ]
    );

    let (mut world, ..) = combat_test_world();
    let _rx = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    world.data.skill_data.insert_for_test(note.clone());
    assert!(effects::apply_continuous_effects(
        &mut world, PLAYER, PLAYER, &note, None
    ));
    assert!(
        world
            .objects
            .get_component::<Buffs>(&PLAYER)
            .is_some_and(|b| b.0.iter().any(|x| x.skill_id == 19442)),
        "the TRIAD buff is on"
    );
}

//! Plain stat effects and registries: `MaxHp`/`MaxMp`/`MaxCp`'s
//! `heal`, and the `amount` default that keeps an amount-less stat buff alive.

use super::*;
use data::model::components::skills::Buffs;
use data::model::skill::Skill;
use data::model::skill::effects::{SkillEffect, StatModifierEffect};
use data::model::stats::{Stat, StatModifierType};

const PLAYER: i32 = 3001;
const CID: u32 = 1;

/// A timed `MaxHp`/`MaxCp` buff built the way the parser builds a
/// `<heal>true</heal>` carrier: the stat half plus the heal.
fn max_vital_buff(id: i32, stat: Stat, amount: f64) -> Skill {
    Skill {
        id,
        level: 1,
        operate_type: data::model::skill::target::OperateType::Active,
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

/// `MaxHp.continuousInstant`: a cast lands the buff, raises the max, then
/// adds `max × amount / 100` of the raised max to the current HP. A buff
/// restored with its stored time (login, servitor resummon) is
/// `applyEffects(…, instant = false, …)`, and `isHpBlocked()` (here:
/// invulnerable) skips the HP write: neither heals.
#[test]
fn a_max_hp_heal_buff_tops_up_by_a_share_of_the_raised_max() {
    let buff = max_vital_buff(9831, Stat::MaxHp, 20.0);
    for (case, invul, restored, heals) in [
        ("cast", false, None, true),
        ("restored", false, Some(300), false),
        ("hp blocked", true, None, false),
    ] {
        let (mut world, ..) = combat_test_world();
        let _rx = ingame_caster(&mut world, CID, PLAYER, 0, 0);
        world.data.skill_data.insert_for_test(buff.clone());
        game_loop::helpers::update_admin_flags(&mut world, PLAYER, |f| f.invul = invul);
        world.vitals_mut(PLAYER).cur_hp = 10.0;

        assert!(
            effects::apply_continuous_effects(&mut world, PLAYER, PLAYER, &buff, restored),
            "{case}"
        );
        assert_eq!(
            hp(&world, PLAYER),
            10.0,
            "{case}: the heal waits Java's 100 ms"
        );
        advance_ticks(&mut world, 1);

        let max = f64::from(world.vitals(PLAYER).max_hp);
        assert!(max > 0.0, "{case}");
        let expected = if heals {
            (10.0 + max * 0.2).min(max)
        } else {
            10.0
        };
        let cur = hp(&world, PLAYER);
        assert!(
            (cur - expected).abs() < 1e-6,
            "{case}: {cur} vs {expected}, 20 % of the raised max"
        );
    }
}

/// A negative `MaxCp` heal takes CP away (Insane Crusher's `-90` PER), floored
/// at zero.
#[test]
fn a_negative_max_cp_heal_takes_cp_away() {
    use data::model::components::stats::PlayerVitals;
    let (mut world, ..) = combat_test_world();
    let _rx = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    let buff = max_vital_buff(9834, Stat::MaxCp, -50.0);
    world.data.skill_data.insert_for_test(buff.clone());
    // Above any max, so the recompute clamps it to the new (halved) one.
    world.comp_mut::<PlayerVitals>(PLAYER).cur_cp = 1e9;

    effects::apply_continuous_effects(&mut world, PLAYER, PLAYER, &buff, None);
    advance_ticks(&mut world, 1);

    let pv = world.comp::<PlayerVitals>(PLAYER);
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
/// Java reads `getDouble("amount", 0)`, a zero pump, and the `TRIAD` buff
/// lands, which is what the Triad-state skills check. The port dropped the
/// amount-less effects and with them the whole buff.
#[test]
fn an_amount_less_stat_buff_still_lands() {
    const NOTE: i32 = 9835;
    let skills = crate::game_loop::testutils::skills_from_xml(
        r#"<list><skill id="9835" toLevel="1" name="Note">
            <operateType>A2</operateType>
            <abnormalTime>4</abnormalTime>
            <abnormalType>TRIAD</abnormalType>
            <effects>
                <effect name="PhysicalAttack"><value level="1">3</value><mode>PER</mode></effect>
            </effects>
        </skill></list>"#,
    );
    let note = skills.get(NOTE, 1).expect("the note loads").clone();
    assert_eq!(note.effects.len(), 1, "an effect without an amount is one");

    let (mut world, ..) = combat_test_world();
    let _rx = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    world.data.skill_data.insert_for_test(note.clone());
    let p_atk = |w: &World| w.comp::<CombatStats>(PLAYER).p_atk;
    let before = p_atk(&world);

    assert!(effects::apply_continuous_effects(
        &mut world, PLAYER, PLAYER, &note, None
    ));
    assert!(
        world
            .objects
            .get_component::<Buffs>(&PLAYER)
            .is_some_and(|b| b.0.iter().any(|x| x.skill_id == NOTE)),
        "the TRIAD buff is on"
    );
    assert_eq!(p_atk(&world), before, "a zero pump changes nothing");
}

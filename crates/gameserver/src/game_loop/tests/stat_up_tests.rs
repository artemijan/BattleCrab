//! `StatUp` and the `BaseStatFinalizer` (back-ported from the Essence branch).
//!
//! Salvation's `handlers/skill/effects/StatUp.java` merges a flat add onto
//! `STAT_<stat>` for each listed stat, whatever the `<mode>`. The eight base
//! stats then finalize as `mul × base + add`, validated to `1..=200`.

use super::*;
use crate::model::components::stats::{BaseStats, CombatStats, StatModifiers};
use crate::model::skill::Skill;
use crate::model::skill::effects::SkillEffect;
use crate::model::stats::{Stat, StatModifierType};

const CASTER: i32 = 3001;
const CID: u32 = 1;

fn added(s: &Skill) -> Vec<(Stat, f64)> {
    s.effects
        .iter()
        .filter_map(|e| match e {
            SkillEffect::StatModifier(m)
                if m.mode == StatModifierType::Diff
                    && matches!(
                        m.stat,
                        Stat::StatStr
                            | Stat::StatDex
                            | Stat::StatCon
                            | Stat::StatInt
                            | Stat::StatWit
                            | Stat::StatMen
                            | Stat::StatLuc
                            | Stat::StatCha
                    ) =>
            {
                Some((m.stat, m.amount))
            }
            _ => None,
        })
        .collect()
}

fn base_of(world: &World, oid: i32) -> BaseStats {
    *world.objects.get_component::<BaseStats>(&oid).unwrap()
}

/// Gludio Territory Benefaction (848), a territory residence skill: STR +1
/// and INT +1.
#[test]
fn territory_benefaction_adds_str_and_int() {
    let skills = dist::skills();
    assert_eq!(
        added(skills.get(848, 1).unwrap()),
        vec![(Stat::StatStr, 1.0), (Stat::StatInt, 1.0)]
    );
}

/// A `StatUp` buff moves the finalized base stats, and what they feed, and
/// they fall back when it ends. LUC and CHA are Salvation's own two. The
/// test template gets a real CHA: at 0 the finalizer's floor of 1 would itself
/// move P. Atk, which multiplies by the CHA bonus.
#[test]
fn a_stat_up_buff_raises_the_base_stats_while_it_is_on() {
    let (mut world, _db, _l) = cast_test_world();
    world.data.stat_bonus =
        crate::data::stat_bonus::StatBonus::load_from(crate::data::DIST_GAME).into();
    let mut t = world.data.player_templates.get(0).unwrap().clone();
    (t.base_luc, t.base_cha) = (34, 41);
    world.data.player_templates = crate::data::PlayerTemplateData::from_vec(vec![t]).into();
    let _c = ingame_caster(&mut world, CID, CASTER, 0, 0);
    let mut buff = dist::skills().get(848, 1).unwrap().clone();
    buff.id = 9710;
    buff.operate_type = crate::model::skill::target::OperateType::Active;
    buff.abnormal_time = 60;
    buff.abnormal_type = "STAT_UP_TEST".into();
    if let Some(SkillEffect::StatModifier(m)) = buff.effects.get(1).cloned() {
        for stat in [Stat::StatLuc, Stat::StatCha] {
            let mut extra = m;
            extra.stat = stat;
            buff.effects.push(SkillEffect::StatModifier(extra));
        }
    }
    world.data.skill_data.insert_for_test(buff.clone());

    let before = base_of(&world, CASTER);
    let p_atk = |w: &World| {
        w.objects
            .get_component::<CombatStats>(&CASTER)
            .unwrap()
            .p_atk
    };
    let atk_before = p_atk(&world);

    effects::apply_skill_effects(&mut world, CASTER, CASTER, &buff);
    let during = base_of(&world, CASTER);
    assert_eq!(during.str_, before.str_ + 1);
    assert_eq!(during.int_, before.int_ + 1);
    assert_eq!((during.luc, during.cha), (before.luc + 1, before.cha + 1));
    assert!(p_atk(&world) > atk_before, "STR and CHA feed P. Atk");

    crate::game_loop::skills::effects::expire_buffs_where(&mut world, CASTER, |_, b| {
        b.skill_id == 9710
    });
    assert_eq!(base_of(&world, CASTER), before);
    assert_eq!(p_atk(&world), atk_before);
}

/// `BaseStatFinalizer` validates to `1..=MAX_STAT_VALUE - 1` (200).
#[test]
fn base_stats_are_clamped_once_modified() {
    let mut mods = StatModifiers::default();
    mods.add.insert(Stat::StatStr, 500.0);
    mods.add.insert(Stat::StatDex, -500.0);
    let mut base = BaseStats::composed([40, 30, 40, 20, 10, 20, 30, 40]);
    base.refinalize(&mods);
    assert_eq!((base.str_, base.dex, base.con, base.cha), (200, 1, 40, 40));
}

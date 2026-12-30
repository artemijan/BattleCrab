//! `StatUp` and the `BaseStatFinalizer` (back-ported from the Essence branch).
//!
//! Salvation's `handlers/skill/effects/StatUp.java` merges a flat add onto
//! `STAT_<stat>` for each listed stat, whatever the `<mode>`. The eight base
//! stats then finalize as `mul × base + add`, validated to `1..=200`.

use super::*;
use data::model::components::stats::{BaseStats, CombatStats, StatModifiers};
use data::model::skill::Skill;
use data::model::skill::effects::{SkillEffect, StatModifierEffect};
use data::model::skill::target::OperateType;
use data::model::stats::{Stat, StatModifierType};

const CASTER: i32 = 3001;
const CID: u32 = 1;

fn base_of(world: &World, oid: i32) -> BaseStats {
    *world.objects.get_component::<BaseStats>(&oid).unwrap()
}

/// STR 40 → 43 doubles its bonus, CHA 41 → 47 makes it half as much again.
fn made_up_stat_bonus() -> data::stat_bonus::StatBonus {
    let root = std::env::temp_dir().join(format!("l2r_stat_up_{}", std::process::id()));
    let file = root.join(data::stat_bonus::STAT_BONUS_FILE);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(
        &file,
        r#"<list>
        <STR><stat value="40" bonus="1.0"/><stat value="43" bonus="2.0"/></STR>
        <CHA><stat value="41" bonus="1.0"/><stat value="47" bonus="1.5"/></CHA>
        </list>"#,
    )
    .unwrap();
    let bonus = data::stat_bonus::StatBonus::load_from(&format!("{}/", root.display()));
    let _ = std::fs::remove_dir_all(&root);
    bonus
}

/// A `StatUp` buff moves the finalized base stats, and what they feed, and
/// they fall back when it ends. LUC and CHA are Salvation's own two. The
/// test template gets a real CHA: at 0 the finalizer's floor of 1 would itself
/// move P. Atk, which multiplies by the CHA bonus.
#[test]
fn a_stat_up_buff_raises_the_base_stats_while_it_is_on() {
    const BUFF: i32 = 9710;
    let (mut world, _db, _l) = cast_test_world();
    world.data.stat_bonus = made_up_stat_bonus().into();
    let mut t = world.data.player_templates.get(0).unwrap().clone();
    (t.base_str, t.base_luc, t.base_cha) = (40, 34, 41);
    world.data.player_templates = data::PlayerTemplateData::from_vec(vec![t]).into();
    let _c = ingame_caster(&mut world, CID, CASTER, 0, 0);
    let stat_up = |stat: Stat, amount: f64| {
        SkillEffect::StatModifier(StatModifierEffect {
            stat,
            amount,
            mode: StatModifierType::Diff,
            ..Default::default()
        })
    };
    let buff = Skill {
        id: BUFF,
        level: 1,
        operate_type: OperateType::Active,
        is_continuous: true,
        abnormal_time: 60,
        abnormal_type: "STAT_UP_TEST".into(),
        activate_rate: -1,
        effects: vec![
            stat_up(Stat::StatStr, 3.0),
            stat_up(Stat::StatInt, 4.0),
            stat_up(Stat::StatLuc, 5.0),
            stat_up(Stat::StatCha, 6.0),
        ],
        ..Default::default()
    };
    world.data.skill_data.insert_for_test(buff.clone());

    let before = base_of(&world, CASTER);
    let p_atk = |w: &World| {
        w.objects
            .get_component::<CombatStats>(&CASTER)
            .unwrap()
            .p_atk
    };
    let atk_before = p_atk(&world);
    assert!(atk_before > 0.0);

    effects::apply_skill_effects(&mut world, CASTER, CASTER, &buff);
    let during = base_of(&world, CASTER);
    assert_eq!(during.str_, before.str_ + 3);
    assert_eq!(during.int_, before.int_ + 4);
    assert_eq!((during.luc, during.cha), (before.luc + 5, before.cha + 6));
    assert_eq!((during.dex, during.con), (before.dex, before.con));
    let ratio = p_atk(&world) / atk_before;
    assert!(
        (ratio - 3.0).abs() < 1e-9,
        "STR (x2) and CHA (x1.5) feed P. Atk: x{ratio}"
    );

    crate::game_loop::skills::effects::expire_buffs_where(&mut world, CASTER, |_, b| {
        b.skill_id == BUFF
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

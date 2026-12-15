//! `AdditionalPotionHp`/`Mp`/`Cp`, from the Essence branch: a heal whose
//! skill came from a potion or elixir adds the drinker's bonus.

use super::*;
use crate::model::components::skills::Buffs;
use crate::model::skill::Skill;
use crate::model::skill::effects::SkillEffect;
use crate::model::stats::{Stat, StatModifierType};

const PLAYER: i32 = 3001;
const CID: u32 = 1;
const POTION_OID: i32 = 0x4000_0001;

#[test]
fn the_carriers_parse() {
    let skills = dist::skills();
    for (id, stat) in [
        (19271, Stat::AdditionalPotionHp),
        (27787, Stat::AdditionalPotionMp),
        (27787, Stat::AdditionalPotionCp),
    ] {
        assert!(
            skills.get(id, 1).unwrap().effects.iter().any(|e| matches!(
                e,
                SkillEffect::StatModifier(m)
                    if m.stat == stat && m.mode == StatModifierType::Diff
            )),
            "{id} {stat:?}"
        );
    }
    // Major Healing Potion is a `POTION`.
    assert_eq!(
        dist::items().get(1539).unwrap().etc_item_type,
        crate::data::item_data::kinds::EtcItemType::Potion
    );
}

/// A timed buff granting `stat` +`amount`, so the bonus survives the stat
/// rebuild a landing buff triggers.
fn grant(world: &mut World, stat: Stat, amount: f64) {
    let buff = Skill {
        id: 9791,
        level: 1,
        operate_type: crate::model::skill::target::OperateType::Active,
        is_continuous: true,
        abnormal_time: 600,
        abnormal_type: "TEST_POTION_BONUS".into(),
        effects: vec![SkillEffect::StatModifier(
            crate::model::skill::effects::StatModifierEffect {
                stat,
                amount,
                mode: StatModifierType::Diff,
                ..Default::default()
            },
        )],
        ..Default::default()
    };
    world.data.skill_data.insert_for_test(buff.clone());
    effects::apply_continuous_effects(world, PLAYER, PLAYER, &buff, None);
}

fn low_hp(world: &mut World) {
    let v = world.objects.get_component_mut::<Vitals>(&PLAYER).unwrap();
    (v.max_hp, v.cur_hp) = (100_000, 10.0);
}

/// `HealPercent` adds the bonus only when the skill came from a potion.
#[test]
fn an_instant_heal_adds_the_bonus_only_from_a_potion() {
    let (mut world, ..) = combat_test_world();
    let _rx = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    grant(&mut world, Stat::AdditionalPotionHp, 25.0);
    let heal = Skill {
        id: 9790,
        level: 1,
        effects: vec![SkillEffect::HealPercent { power: 1.0 }],
        ..Default::default()
    };
    low_hp(&mut world);
    effects::apply_skill_effects(&mut world, PLAYER, PLAYER, &heal);
    let hp = |w: &World| w.objects.get_component::<Vitals>(&PLAYER).unwrap().cur_hp;
    assert_eq!(hp(&world), 10.0 + 1000.0);

    low_hp(&mut world);
    world.skill_item_potion = true;
    effects::apply_skill_effects(&mut world, PLAYER, PLAYER, &heal);
    world.skill_item_potion = false;
    assert_eq!(hp(&world), 10.0 + 1000.0 + 25.0);
}

/// Drinking Major Healing Potion: the regeneration buff remembers the potion,
/// `ExRegenMax` shows `power + bonus / ticks`, and each tick heals that much
/// more.
#[test]
fn a_healing_potion_regenerates_with_the_bonus() {
    let (mut world, ..) = combat_test_world();
    world.data.item_data = dist::items_owned();
    let mut rx = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    world
        .data
        .skill_data
        .insert_for_test(dist::skills().get(2037, 1).unwrap().clone());
    give_item(&mut world, PLAYER, POTION_OID, 1539, 5);
    grant(&mut world, Stat::AdditionalPotionHp, 30.0);
    low_hp(&mut world);
    drain(&mut rx);

    items::handle_use_item(&mut world, CID, &use_item_body(POTION_OID));
    let buff_potion = |w: &World| {
        w.objects.get_component::<Buffs>(&PLAYER).and_then(|b| {
            b.0.iter()
                .find(|x| x.skill_id == 2037)
                .map(|x| x.item_potion)
        })
    };
    assert_eq!(buff_potion(&world), Some(true));
    // `ExRegenMax(15, 3, 50 + 30 / 3)`.
    let regen = drain(&mut rx)
        .into_iter()
        .find(|p| p[0] == 0xFE && i16::from_le_bytes([p[1], p[2]]) == 0x01)
        .expect("ExRegenMax");
    assert_eq!(&regen[3..7], &1i32.to_le_bytes());
    assert_eq!(&regen[7..11], &15i32.to_le_bytes());
    assert_eq!(&regen[11..15], &3i32.to_le_bytes());
    assert_eq!(f64::from_le_bytes(regen[15..23].try_into().unwrap()), 60.0);

    // One tick with the potion's bonus, one without: 60 against 50.
    let hp = |w: &World| w.objects.get_component::<Vitals>(&PLAYER).unwrap().cur_hp;
    low_hp(&mut world);
    let before = hp(&world);
    let chain = effects::damage::tick_chain(&world, PLAYER, 2037);
    effects::handle_dam_over_time_tick(&mut world, PLAYER, PLAYER, 2037, 1, chain);
    let with_bonus = hp(&world) - before;
    for b in &mut world.objects.get_component_mut::<Buffs>(&PLAYER).unwrap().0 {
        b.item_potion = false;
    }
    low_hp(&mut world);
    let before = hp(&world);
    let chain = effects::damage::tick_chain(&world, PLAYER, 2037);
    effects::handle_dam_over_time_tick(&mut world, PLAYER, PLAYER, 2037, 1, chain);
    let without = hp(&world) - before;
    assert!(without > 0.0);
    assert!(
        (with_bonus / without - 1.2).abs() < 1e-9,
        "{with_bonus} {without}"
    );
}

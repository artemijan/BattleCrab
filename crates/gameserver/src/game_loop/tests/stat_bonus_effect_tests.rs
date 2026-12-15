//! The drop, raid-point, fishing, rear-damage, reflect-resist and
//! enchant-rate stat effects, from the Essence branch, with Salvation's
//! consumers.

use super::*;
use crate::model::skill::effects::SkillEffect;
use crate::model::stats::{Stat, StatModifierType};

const PLAYER: i32 = 3001;
const OTHER: i32 = 3002;

fn pump(id: i32, level: i32, stat: Stat) -> Option<(StatModifierType, f64)> {
    dist::skills()
        .get(id, level)
        .unwrap()
        .effects
        .iter()
        .find_map(|e| match e {
            SkillEffect::StatModifier(m) if m.stat == stat => Some((m.mode, m.amount)),
            _ => None,
        })
}

#[test]
fn the_carriers_parse() {
    use StatModifierType::{Diff, Per};
    for (id, stat, mode) in [
        (8415, Stat::BonusDropRate, Per),
        (22588, Stat::BonusDropAmount, Per),
        (28172, Stat::BonusDropAdena, Per),
        (22588, Stat::BonusSpoilRate, Per),
        (39177, Stat::BonusRaidPoints, Per),
        (28185, Stat::FishingExpSpBonus, Per),
        (19144, Stat::RearDamageRate, Per),
        (1985, Stat::ReflectDamagePercentDefense, Diff),
        (9369, Stat::EnchantRate, Diff),
    ] {
        let got = pump(id, 1, stat);
        assert!(
            got.is_some_and(|(m, a)| m == mode && a != 0.0),
            "{id} {stat:?}: {got:?}"
        );
    }
}

/// `RearDamage` multiplies a hit from behind only, and never a DoT tick.
#[test]
fn rear_damage_counts_from_behind() {
    use crate::game_loop::combat::do_attack_multipliers;
    use crate::model::components::space::Position;
    let (mut world, ..) = combat_test_world();
    let _a = ingame_caster(&mut world, 1, PLAYER, 0, 0);
    let _b = ingame_caster(&mut world, 2, OTHER, 50, 0);
    set_mul_modifier(&mut world, PLAYER, Stat::RearDamageRate, 1.5);
    let face = |world: &mut World, heading| {
        world
            .objects
            .get_component_mut::<Position>(&OTHER)
            .unwrap()
            .heading = heading;
    };
    // Facing away from the attacker (+x): the attacker is behind.
    face(&mut world, 0);
    assert_eq!(
        do_attack_multipliers(&world, PLAYER, OTHER, 100.0, false),
        150.0
    );
    assert_eq!(
        do_attack_multipliers(&world, PLAYER, OTHER, 100.0, true),
        100.0
    );
    // Facing the attacker: no bonus.
    face(&mut world, 0x8000);
    assert_eq!(
        do_attack_multipliers(&world, PLAYER, OTHER, 100.0, false),
        100.0
    );
}

/// The drop views fold in the viewer's bonuses: chance and amount on a
/// death drop, the adena one on adena only, the spoil one on spoil.
#[test]
fn the_drop_views_show_the_players_bonuses() {
    use crate::game_loop::npc::view::drop_view_rates;
    let (mut world, ..) = combat_test_world();
    let _a = ingame_caster(&mut world, 1, PLAYER, 0, 0);
    world.cfg.rates.drop_chance_by_id.clear();
    world.cfg.rates.drop_amount_by_id.clear();
    let (base_chance, base_amount) = drop_view_rates(&world, PLAYER, false, false, 1864);
    let (base_adena_chance, base_adena) = drop_view_rates(&world, PLAYER, false, false, 57);
    let (base_spoil, base_spoil_amount) = drop_view_rates(&world, PLAYER, false, true, 1864);
    set_mul_modifier(&mut world, PLAYER, Stat::BonusDropRate, 2.0);
    set_mul_modifier(&mut world, PLAYER, Stat::BonusDropAmount, 3.0);
    set_mul_modifier(&mut world, PLAYER, Stat::BonusDropAdena, 5.0);
    set_mul_modifier(&mut world, PLAYER, Stat::BonusSpoilRate, 7.0);
    assert_eq!(
        drop_view_rates(&world, PLAYER, false, false, 1864),
        (base_chance * 2.0, base_amount * 3.0)
    );
    assert_eq!(
        drop_view_rates(&world, PLAYER, false, false, 57),
        (base_adena_chance * 2.0, base_adena * 15.0)
    );
    assert_eq!(
        drop_view_rates(&world, PLAYER, false, true, 1864),
        (base_spoil * 7.0, base_spoil_amount)
    );
}

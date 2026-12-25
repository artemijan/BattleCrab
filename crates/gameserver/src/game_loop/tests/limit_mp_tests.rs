//! `LimitMp` and `WorldChatPoints`, from the Essence branch.
//!
//! Seal of Limit (1509) lowers `MAX_RECOVERABLE_MP`, the ceiling every MP
//! restore stops at; Dignity of the Exalted (19222) adds to the world chat
//! quota.

use super::*;
use data::model::components::stats::Vitals;
use data::model::skill::effects::SkillEffect;
use data::model::stats::{Stat, StatModifierType};

const PLAYER: i32 = 3001;

fn carries(id: i32, stat: Stat, amount: f64, mode: StatModifierType) -> bool {
    dist::skills()
        .get(id, 1)
        .unwrap()
        .effects
        .iter()
        .any(|e| matches!(e, SkillEffect::StatModifier(m) if m.stat == stat && m.amount == amount && m.mode == mode))
}

#[test]
fn the_carriers_parse_onto_their_stats() {
    assert!(carries(
        1509,
        Stat::MaxRecoverableMp,
        -20.0,
        StatModifierType::Per
    ));
    assert!(carries(
        19222,
        Stat::WorldChatPoints,
        10.0,
        StatModifierType::Diff
    ));
}

/// A mana heal stops at `MAX_RECOVERABLE_MP`.
#[test]
fn an_mp_restore_stops_at_the_recoverable_cap() {
    let (mut world, ..) = cast_test_world();
    let _rx = ingame_caster(&mut world, 1, PLAYER, 0, 0);
    {
        let v = world.objects.get_component_mut::<Vitals>(&PLAYER).unwrap();
        (v.max_mp, v.cur_mp) = (1000, 100.0);
    }
    set_mul_modifier(&mut world, PLAYER, Stat::MaxRecoverableMp, 0.5);
    let heal = data::model::skill::Skill {
        id: 9720,
        level: 1,
        effects: vec![SkillEffect::ManaHeal { power: 900.0 }],
        ..Default::default()
    };
    effects::apply_skill_effects(&mut world, PLAYER, PLAYER, &heal);
    assert_eq!(
        world
            .objects
            .get_component::<Vitals>(&PLAYER)
            .unwrap()
            .cur_mp,
        500.0
    );
}

/// `getWorldChatPoints`: `(WorldChatPointsPerDay + add) × mul`.
#[test]
fn world_chat_points_add_to_the_daily_quota() {
    let (mut world, ..) = cast_test_world();
    let _rx = ingame_caster(&mut world, 1, PLAYER, 0, 0);
    let base = world.cfg.general.world_chat_points_per_day;
    assert_eq!(
        crate::game_loop::social::chat::channels::world_chat_points(&world, PLAYER),
        base
    );
    set_add_modifier(&mut world, PLAYER, Stat::WorldChatPoints, 10.0);
    assert_eq!(
        crate::game_loop::social::chat::channels::world_chat_points(&world, PLAYER),
        base + 10
    );
}

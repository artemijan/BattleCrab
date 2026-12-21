//! `ReplaceSkillBySkill` and `AddMaxMagicCriticalRate`, from the Essence
//! branch, Salvation's handlers.

use super::*;
use crate::model::components::player::Shortcuts;
use crate::model::components::skills::{ReplacedSkills, SkillBook};
use crate::model::shortcut::{Shortcut, ShortcutType};
use crate::model::skill::effects::{SkillEffect, StatModifierEffect};
use crate::model::stats::Stat;

const PLAYER: i32 = 3001;

#[test]
fn the_carriers_parse() {
    let skills = dist::skills();
    // Resonant Halo: Radiant Crash and Resolving Bash go AoE.
    let pairs: Vec<_> = skills
        .get(19430, 1)
        .unwrap()
        .effects
        .iter()
        .filter_map(|e| match e {
            SkillEffect::ReplaceSkillBySkill {
                existing_id,
                existing_level: -1,
                replacement_id,
                replacement_level: -1,
            } => Some((*existing_id, *replacement_id)),
            _ => None,
        })
        .collect();
    assert_eq!(pairs, [(11509, 11513), (11510, 11514)]);
    assert!(skills.get(30031, 1).unwrap().effects.iter().any(|e| matches!(
        e,
        SkillEffect::StatModifier(m) if m.stat == Stat::AddMaxMagicCriticalRate && m.amount == 350.0
    )));
}

fn book(world: &World) -> std::collections::HashMap<i32, i32> {
    world
        .objects
        .get_component::<SkillBook>(&PLAYER)
        .unwrap()
        .0
        .clone()
}

fn panel(world: &World) -> (i32, i32) {
    let sc = world
        .objects
        .get_component::<Shortcuts>(&PLAYER)
        .unwrap()
        .0
        .values()
        .next()
        .copied()
        .unwrap();
    (sc.id, sc.level)
}

/// Resonant Halo: while it lasts, Radiant Crash is Radiant Crash (AoE), in
/// the book and on the panel; the save keeps the original; at the end it all
/// comes back.
#[test]
fn resonant_halo_swaps_the_skills_while_it_lasts() {
    let (mut world, ..) = combat_test_world();
    let mut rx = ingame_caster(&mut world, 1, PLAYER, 0, 0);
    let skills = dist::skills();
    for id in [11509, 11513] {
        world
            .data
            .skill_data
            .insert_for_test(skills.get(id, 3).unwrap().clone());
    }
    let halo = skills.get(19430, 1).unwrap().clone();
    world.data.skill_data.insert_for_test(halo.clone());
    world
        .objects
        .get_component_mut::<SkillBook>(&PLAYER)
        .unwrap()
        .0
        .insert(11509, 3);
    let sc = Shortcut {
        slot: 0,
        page: 0,
        kind: ShortcutType::Skill,
        id: 11509,
        level: 3,
        sub_level: 0,
        character_type: 1,
        shared_reuse_group: -1,
    };
    let mut panel_map = Shortcuts::default();
    panel_map.0.insert(sc.client_slot(), sc);
    world.objects.add_components(&PLAYER, panel_map);
    drain(&mut rx);

    effects::apply_skill_effects(&mut world, PLAYER, PLAYER, &halo);
    let b = book(&world);
    assert_eq!((b.get(&11509), b.get(&11513)), (None, Some(&3)));
    assert_eq!(panel(&world), (11513, 3));
    assert!(
        world
            .objects
            .get_component::<ReplacedSkills>(&PLAYER)
            .is_some_and(|r| r.replaced.get(&11509) == Some(&11513))
    );
    // Not learned: the save writes the original's row.
    let saved = build_save_data(&world, PLAYER).unwrap();
    assert!(
        saved
            .skills
            .iter()
            .any(|&(id, lvl, _)| (id, lvl) == (11509, 3))
    );
    assert!(!saved.skills.iter().any(|&(id, ..)| id == 11513));
    // Resolving Bash is not known, so its half does nothing.
    assert!(!b.contains_key(&11514));

    effects::handle_buff_expire(&mut world, PLAYER, 19430);
    let b = book(&world);
    assert_eq!((b.get(&11509), b.get(&11513)), (Some(&3), None));
    assert_eq!(panel(&world), (11509, 3));
}

/// Magic Potential lifts a player's m.crit cap by its amount.
#[test]
fn add_max_magic_critical_rate_lifts_the_cap() {
    let (mut world, ..) = combat_test_world();
    let _rx = ingame_caster(&mut world, 1, PLAYER, 0, 0);
    let cap = world.data.combat_caps.max_m_crit_rate;
    let pump = |stat, amount| StatModifierEffect {
        stat,
        amount,
        ..Default::default()
    };
    let m_crit = |w: &World| {
        w.objects
            .get_component::<model::components::stats::CombatStats>(&PLAYER)
            .unwrap()
            .m_crit_hit
    };
    crate::game_loop::stats::context::with_stat_ctx(&mut world, PLAYER, |ctx| {
        ctx.apply(crate::model::skill::active_buff::ActiveBuff::passive_pump(
            9750,
            1,
            vec![pump(Stat::MagicCriticalRate, 100_000.0)],
        ))
    });
    assert_eq!(m_crit(&world), cap);
    crate::game_loop::stats::context::with_stat_ctx(&mut world, PLAYER, |ctx| {
        ctx.apply(crate::model::skill::active_buff::ActiveBuff::passive_pump(
            9751,
            1,
            vec![pump(Stat::AddMaxMagicCriticalRate, 350.0)],
        ))
    });
    assert_eq!(m_crit(&world), cap + 350.0);
}

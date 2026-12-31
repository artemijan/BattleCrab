//! Set skills are applied as a diff, which is only safe because no armor-set
//! skill is learnable: re-check before putting one into a skill tree.

use crate::game_loop::admin::refresh_skill_list;
use crate::game_loop::world::World;
use data::armor_set_data::ArmorSetStats;
use data::model::armor_sets::{granted_skills_for, max_set_enchant_for, set_stat_sums_for};
use data::model::components::skills::SkillBook;
use data::model::inventory::Inventory;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct SetSkillChange {
    pub changed: bool,
    pub lost: bool,
}

/// Touches no stat maps and sends nothing; see [`refresh_armor_sets`].
pub(crate) fn recompute_armor_set_skills(world: &mut World, oid: i32) -> SetSkillChange {
    let desired = match world.objects.get_component::<Inventory>(&oid) {
        Some(inv) => granted_skills_for(
            &world.data.armor_sets,
            inv,
            &world.data.appearance,
            world
                .objects
                .get_component::<data::model::Player>(&oid)
                .map_or(0, |p| p.race),
        ),
        None => Vec::new(),
    };
    let Some(book) = world.objects.get_component::<SkillBook>(&oid) else {
        return SetSkillChange::default();
    };
    let sets = &world.data.armor_sets;
    let mut current: Vec<(i32, i32)> = book
        .0
        .iter()
        .filter(|(id, _)| sets.is_armor_set_skill(**id))
        .map(|(&id, &lvl)| (id, lvl))
        .collect();
    current.sort_unstable();
    if current == desired {
        return SetSkillChange::default();
    }
    let lost = current
        .iter()
        .any(|&(id, lvl)| !desired.iter().any(|&(d, dl)| d == id && dl >= lvl));
    let Some(book) = world.objects.get_component_mut::<SkillBook>(&oid) else {
        return SetSkillChange::default();
    };
    for (id, _) in &current {
        book.0.remove(id);
    }
    for &(id, level) in &desired {
        book.0.insert(id, level);
    }
    // A newly granted active skill starts on reuse, or completing a set or
    // re-equipping a piece would hand out a ready one.
    let newly_granted: Vec<(i32, i32)> = desired
        .iter()
        .filter(|entry| !current.contains(entry))
        .copied()
        .collect();
    stamp_equip_reuse(world, oid, &newly_granted);
    SetSkillChange {
        changed: true,
        lost,
    }
}

#[cfg(test)]
pub(crate) fn stamp_equip_reuse_for_test(world: &mut World, oid: i32, granted: &[(i32, i32)]) {
    stamp_equip_reuse(world, oid, granted);
}

fn stamp_equip_reuse(world: &mut World, oid: i32, granted: &[(i32, i32)]) {
    let fallback_ms = world.cfg.character.armor_set_equip_active_skill_reuse_ms;
    if fallback_ms <= 0 || granted.is_empty() {
        return;
    }
    let stamps: Vec<(i32, i32, i32)> = granted
        .iter()
        .filter_map(|&(id, level)| {
            let skill = world.data.skill_data.get(id, level)?;
            if skill.is_bad()
                || skill.effects.iter().any(|e| {
                    matches!(
                        e,
                        data::model::skill::effects::SkillEffect::Transform { .. }
                    )
                })
            {
                return None;
            }
            let delay = if skill.reuse_delay > 0 {
                skill.reuse_delay
            } else {
                fallback_ms
            };
            Some((skill.reuse_key(), level, delay))
        })
        .collect();
    if stamps.is_empty() {
        return;
    }
    let now = world.tick;
    if let Some(reuses) = crate::game_loop::helpers::reuses_mut(world, oid) {
        for (key, level, delay_ms) in stamps {
            reuses.0.insert(
                key,
                data::model::SkillReuse {
                    skill_level: level,
                    until_tick: now + data::model::ticks::ms_to_ticks(delay_ms),
                    total_ms: delay_ms,
                },
            );
        }
    }
}

/// The skills must change first, so the passive re-pump sees the new book.
pub(crate) fn refresh_armor_sets(world: &mut World, oid: i32) {
    let change = recompute_armor_set_skills(world, oid);
    let skills_changed = change.changed;
    // Base stats follow the pieces, not the skills, so re-compose even when no
    // skill changed.
    let stats_changed = refresh_set_base_stats(world, oid);
    if !skills_changed && !stats_changed {
        return;
    }
    crate::game_loop::stats::passive_skills::refresh_conditioned_passives(world, oid);
    // A set that lost skills must check item restrictions: a cloak comes off
    // once the `EnableCloak` passive is gone.
    if change.lost {
        crate::game_loop::items::check_item_restriction(world, oid);
    }
    if skills_changed {
        refresh_skill_list(world, oid);
    }
}

fn refresh_set_base_stats(world: &mut World, oid: i32) -> bool {
    let Some(new_base) = crate::game_loop::stats::base_stats::compose_base_stats(world, oid) else {
        return false;
    };
    let changed = world
        .objects
        .get_component::<data::model::components::stats::BaseStats>(&oid)
        .is_some_and(|b| *b != new_base);
    if changed {
        world.objects.add_components(&oid, new_base);
    }
    changed
}

pub(crate) fn set_stat_sums(world: &World, oid: i32) -> ArmorSetStats {
    let Some(inv) = world.objects.get_component::<Inventory>(&oid) else {
        return ArmorSetStats::default();
    };
    set_stat_sums_for(&world.data.armor_sets, inv)
}

/// The highest of the per-set minimum enchants across worn sets, despite the
/// client's "armor min enchant"; drives the set glow.
pub(crate) fn max_set_enchant(world: &World, oid: i32) -> i32 {
    world
        .objects
        .get_component::<Inventory>(&oid)
        .map_or(0, |inv| max_set_enchant_for(&world.data.armor_sets, inv))
}

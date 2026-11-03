//! `ReplaceSkillBySkill` — Java's skill replacement (`Playable.addReplacedSkill`
//! and friends). While the effect is on, the bearer's original skill leaves
//! the book and the replacement takes its place; the client keeps seeing the
//! original's id (`sendSkillList` writes it back) and every cast of that id is
//! redirected to the replacement (`RequestMagicSkillUse`).
//!
//! The skill trees and the acquire packets look through the swap too
//! (`data::skill_tree::Learner`, `RequestAcquireSkill`, `AcquireSkillList`,
//! `ExAcquireSkillInfo`).
//!
//! A long buff of the swapped-out skill (over 2000 s) passes to the one
//! swapped in, with its full duration ([`carry_over`]).
//!
//! Not ported, as nothing on this dist reaches them:
//! - `Skill.applyEffects`' buff-id swap (a playable applying an original
//!   that is replaced lands under the replacement's id). Casts are
//!   redirected before they get there, and no trigger, item or other path
//!   applies one of the 235 originals.
//! - Pets and servitors: no summon template holds an original.

use crate::game_loop::admin::refresh_skill_list;
use crate::model::components::player::AutoUseSettings;
use crate::model::components::skills::{ReplacedSkills, SkillBook};
use crate::model::skill::effects::SkillEffect;
use crate::world::World;

/// [`ReplacedSkills::replacement_of`] for `object_id`, the id itself when
/// nothing is replaced.
pub(crate) fn replacement_skill(world: &World, object_id: i32, skill_id: i32) -> i32 {
    world
        .objects
        .get_component::<ReplacedSkills>(&object_id)
        .map_or(skill_id, |r| r.replacement_of(skill_id))
}

/// [`ReplacedSkills::original_of`] for `object_id`, the id itself when
/// nothing is replaced.
pub(crate) fn original_skill(world: &World, object_id: i32, skill_id: i32) -> i32 {
    world
        .objects
        .get_component::<ReplacedSkills>(&object_id)
        .map_or(skill_id, |r| r.original_of(skill_id))
}

/// `canStart` / `canPump`'s shared half: a playable that is not transformed,
/// or whose transform is a stance (`MODE_CHANGE`), or that is under a
/// `KAMAEL_TRANSFORM` abnormal. Only players are ported.
fn can_replace(world: &World, object_id: i32) -> bool {
    let Some(p) = world
        .objects
        .get_component::<crate::model::Player>(&object_id)
    else {
        return false;
    };
    p.transform_id == 0
        || world
            .data
            .transforms
            .get(p.transform_id)
            .is_some_and(|t| t.kind.is_stance())
        || crate::game_loop::skills::effects::damage::has_any_abnormal(
            world,
            object_id,
            &["KAMAEL_TRANSFORM".to_string()],
        )
}

/// The level `SkillData.getSkill(id, level)` resolves to: the level itself,
/// or the skill's highest one when `level` is past it, or nothing.
fn resolved_level(world: &World, skill_id: i32, level: i32) -> Option<i32> {
    let data = &world.data.skill_data;
    if data.get(skill_id, level).is_some() {
        return Some(level);
    }
    let max = data.max_level(skill_id);
    (max > 0 && level > max && data.get(skill_id, max).is_some()).then_some(max)
}

/// `getKnownSkill(skill_id)`'s level, `None` for a skill not in the book.
pub(crate) fn known_level(world: &World, object_id: i32, skill_id: i32) -> Option<i32> {
    world
        .objects
        .get_component::<SkillBook>(&object_id)
        .and_then(|b| b.0.get(&skill_id).copied())
}

/// `ReplaceSkillBySkill.onStart` (a buff landing) and `pump` (a passive),
/// past their `canStart` / `canPump` gates.
pub(crate) fn start(world: &mut World, object_id: i32, effect: &SkillEffect) {
    if can_replace(world, object_id) {
        apply(world, object_id, effect);
    }
}

/// `ReplaceSkillBySkill.applyEffect`.
fn apply(world: &mut World, object_id: i32, effect: &SkillEffect) {
    let &SkillEffect::ReplaceSkillBySkill {
        existing_id,
        existing_level,
        replacement_id,
        replacement_level,
    } = effect
    else {
        return;
    };
    let Some(known) = known_level(world, object_id, existing_id) else {
        return;
    };
    if known < existing_level {
        return;
    }
    let level = if replacement_level < 1 {
        known
    } else {
        replacement_level
    };
    // `player.addSkill(addedSkill, false)`: Java adds whatever
    // `SkillData.getSkill` returned, so a missing level adds nothing and the
    // swap below still removes the original.
    if let Some(level) = resolved_level(world, replacement_id, level)
        && let Some(book) = world.objects.get_component_mut::<SkillBook>(&object_id)
    {
        book.0.insert(replacement_id, level);
    }
    add_replaced_skill(world, object_id, existing_id, replacement_id);
}

/// `ReplaceSkillBySkill.onExit`.
pub(crate) fn exit(world: &mut World, object_id: i32, effect: &SkillEffect) {
    let &SkillEffect::ReplaceSkillBySkill {
        existing_id,
        replacement_id,
        ..
    } = effect
    else {
        return;
    };
    if replacement_skill(world, object_id, existing_id) == existing_id {
        return;
    }
    let Some(known) = known_level(world, object_id, replacement_id) else {
        return;
    };
    if let Some(level) = resolved_level(world, existing_id, known)
        && let Some(book) = world.objects.get_component_mut::<SkillBook>(&object_id)
    {
        book.0.insert(existing_id, level);
    }
    remove_replaced_skill(world, object_id, existing_id);
}

/// A script's own swap (`TimedHunting.replaceNormalSkills`): when the player
/// knows `original`, `player.addSkill(getSkill(replacement, knownLevel),
/// false)` then `addReplacedSkill(original, replacement)`.
pub(crate) fn replace_known(world: &mut World, object_id: i32, original: i32, replacement: i32) {
    let Some(known) = known_level(world, object_id, original) else {
        return;
    };
    if let Some(level) = resolved_level(world, replacement, known)
        && let Some(book) = world.objects.get_component_mut::<SkillBook>(&object_id)
    {
        book.0.insert(replacement, level);
    }
    add_replaced_skill(world, object_id, original, replacement);
}

/// The mirror (`TimedHunting.onInstanceLeave`): when the player knows
/// `replacement`, the original comes back at its level and the swap ends.
pub(crate) fn restore_known(world: &mut World, object_id: i32, original: i32, replacement: i32) {
    let Some(known) = known_level(world, object_id, replacement) else {
        return;
    };
    if let Some(level) = resolved_level(world, original, known)
        && let Some(book) = world.objects.get_component_mut::<SkillBook>(&object_id)
    {
        book.0.insert(original, level);
    }
    remove_replaced_skill(world, object_id, original);
}

/// Java `Playable.addReplacedSkill`: record the swap, move the auto-use
/// entry over, take the original out of the book (`removeSkill(knownSkill,
/// false)`, which also stops what it landed) and resend the skill list.
fn add_replaced_skill(world: &mut World, object_id: i32, original: i32, replacement: i32) {
    let mut r = world
        .objects
        .get_component::<ReplacedSkills>(&object_id)
        .cloned()
        .unwrap_or_default();
    r.replaced.insert(original, replacement);
    r.original.insert(replacement, original);
    world.objects.add_components(&object_id, r);
    if known_level(world, object_id, original).is_none() {
        return;
    }
    swap_auto_use(world, object_id, original, replacement);
    carry_over(world, object_id, original, replacement);
    super::remove_player_skill(world, object_id, original);
    refresh_skill_list(world, object_id);
}

/// Java `Playable.removeReplacedSkill`, the mirror of [`add_replaced_skill`].
fn remove_replaced_skill(world: &mut World, object_id: i32, original: i32) {
    let Some(replacement) = world
        .objects
        .get_component_mut::<ReplacedSkills>(&object_id)
        .and_then(|r| {
            let replacement = r.replaced.remove(&original)?;
            r.original.remove(&replacement);
            Some(replacement)
        })
    else {
        return;
    };
    if known_level(world, object_id, replacement).is_none() {
        return;
    }
    swap_auto_use(world, object_id, replacement, original);
    carry_over(world, object_id, replacement, original);
    super::remove_player_skill(world, object_id, replacement);
    refresh_skill_list(world, object_id);
}

/// `add/removeReplacedSkill`'s "Replace continuous effects": when the skill
/// going out of the book is continuous and its buff is on the bearer with a
/// duration over 2000 s (a 1200 s buff doubled by Skill Mastery, say), the
/// skill coming in is self-applied and its buff restarts at that full
/// duration. The outgoing buff then stops with its skill.
fn carry_over(world: &mut World, object_id: i32, from: i32, to: i32) {
    use crate::model::components::skills::Buffs;
    let continuous = known_level(world, object_id, from)
        .and_then(|level| world.data.skill_data.get(from, level))
        .is_some_and(|s| s.is_continuous);
    if !continuous {
        return;
    }
    let Some(abnormal_time) = world
        .objects
        .get_component::<Buffs>(&object_id)
        .and_then(|b| b.0.iter().find(|b| b.skill_id == from))
        .map(|b| b.abnormal_time)
    else {
        return;
    };
    if abnormal_time <= 2000 {
        return;
    }
    let Some(skill) = known_level(world, object_id, to)
        .and_then(|level| world.data.skill_data.get(to, level))
        .cloned()
    else {
        return;
    };
    crate::game_loop::skills::effects::apply_skill_effects(world, object_id, object_id, &skill);
    // `resetAbnormalTime`: only a timed buff restarts.
    let now = world.tick;
    let expires_at_tick = world
        .objects
        .get_component_mut::<Buffs>(&object_id)
        .and_then(|b| {
            b.0.iter_mut()
                .find(|b| b.skill_id == to && b.abnormal_time > 0)
        })
        .map(|b| {
            b.abnormal_time = abnormal_time;
            b.expires_at_tick =
                now + abnormal_time as u64 * crate::game_loop::time::TICKS_PER_SECOND;
            b.expires_at_tick
        });
    let Some(expires_at_tick) = expires_at_tick else {
        return;
    };
    world.scheduler.schedule(
        expires_at_tick,
        crate::scheduler::ScheduledTask::BuffExpire {
            player_object_id: object_id,
            skill_id: to,
        },
    );
    if let Some(buffs) = world.objects.get_component::<Buffs>(&object_id) {
        let pkt = crate::network::enter_world::abnormal_status_update(buffs, now);
        crate::game_loop::helpers::send_to_player(world, object_id, pkt);
    }
}

/// The auto-use half of `add/removeReplacedSkill`: an attack skill
/// (`hasNegativeEffect`, read off the skill being swapped out) moves in the
/// skills list, anything else in the buffs list. Java appends the new id and
/// drops the old one.
fn swap_auto_use(world: &mut World, object_id: i32, from: i32, to: i32) {
    let negative = known_level(world, object_id, from)
        .and_then(|level| world.data.skill_data.get(from, level))
        .is_some_and(|s| s.is_bad());
    let Some(settings) = world
        .objects
        .get_component_mut::<AutoUseSettings>(&object_id)
    else {
        return;
    };
    let list = if negative {
        &mut settings.skills
    } else {
        &mut settings.buffs
    };
    if list.contains(&from) {
        list.push(to);
        list.retain(|&id| id != from);
    }
}

/// The `ReplaceSkillBySkill` effects of `skill_id` at `level`.
pub(crate) fn effects_of(world: &World, skill_id: i32, level: i32) -> Vec<SkillEffect> {
    world
        .data
        .skill_data
        .get(skill_id, level)
        .map(|s| {
            s.effects
                .iter()
                .filter(|e| matches!(e, SkillEffect::ReplaceSkillBySkill { .. }))
                .cloned()
                .collect()
        })
        .unwrap_or_default()
}

/// The passive `pump`: Java re-runs it on every stat recompute, and
/// [`apply`] is idempotent once the original has left the book.
pub(crate) fn pump_passives(world: &mut World, object_id: i32) {
    if !can_replace(world, object_id) {
        return;
    }
    let passives: Vec<SkillEffect> = world
        .objects
        .get_component::<SkillBook>(&object_id)
        .map(|b| {
            b.0.iter()
                .filter_map(|(&id, &level)| world.data.skill_data.get(id, level))
                .filter(|s| s.operate_type == crate::model::skill::target::OperateType::Passive)
                .flat_map(|s| {
                    s.effects
                        .iter()
                        .filter(|e| matches!(e, SkillEffect::ReplaceSkillBySkill { .. }))
                        .cloned()
                        .collect::<Vec<_>>()
                })
                .collect()
        })
        .unwrap_or_default();
    for effect in &passives {
        apply(world, object_id, effect);
    }
}

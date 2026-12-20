//! `ReplaceSkillBySkill` — while the effect is on, the bearer's original
//! skill leaves the book and the replacement takes its place
//! (`Player.addReplacedSkill`). Salvation's handler does the whole swap
//! itself: the book, the panel shortcuts, a running buff of the original,
//! the skill list and a late `ShortCutInit`.
//!
//! Only the buff path (`onStart` / `onExit`) is ported: no passive skill on
//! this dist carries the effect, so its `pump` has nothing to run.

use crate::model::components::skills::{Buffs, ReplacedSkills, SkillBook};
use crate::model::skill::effects::SkillEffect;
use crate::world::World;

/// Follow the replacement → original map back, or the id itself — what the
/// save writes for a book entry.
pub(crate) fn original_skill(world: &World, object_id: i32, skill_id: i32) -> i32 {
    world
        .objects
        .get_component::<ReplacedSkills>(&object_id)
        .and_then(|r| r.original.get(&skill_id).copied())
        .unwrap_or(skill_id)
}

fn known_level(world: &World, object_id: i32, skill_id: i32) -> Option<i32> {
    world
        .objects
        .get_component::<SkillBook>(&object_id)
        .and_then(|b| b.0.get(&skill_id).copied())
}

/// `ReplaceSkillBySkill.onStart`, past `canStart`: a player, not
/// transformed.
pub(crate) fn start(world: &mut World, object_id: i32, effect: &SkillEffect) {
    let &SkillEffect::ReplaceSkillBySkill {
        existing_id,
        existing_level,
        replacement_id,
        replacement_level,
    } = effect
    else {
        return;
    };
    if world
        .objects
        .get_component::<crate::model::Player>(&object_id)
        .is_none_or(|p| p.transform_id != 0)
    {
        return;
    }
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
    let mut r = world
        .objects
        .get_component::<ReplacedSkills>(&object_id)
        .cloned()
        .unwrap_or_default();
    r.replaced.insert(existing_id, replacement_id);
    r.original.insert(replacement_id, existing_id);
    world.objects.add_components(&object_id, r);
    swap(
        world,
        object_id,
        (existing_id, known),
        (replacement_id, level),
    );
}

/// `ReplaceSkillBySkill.onExit`: the replacement gives the original back.
/// Java asks nothing of the swap having happened — only that the
/// replacement is known.
pub(crate) fn exit(world: &mut World, object_id: i32, effect: &SkillEffect) {
    let &SkillEffect::ReplaceSkillBySkill {
        existing_id,
        existing_level,
        replacement_id,
        ..
    } = effect
    else {
        return;
    };
    let Some(known) = known_level(world, object_id, replacement_id) else {
        return;
    };
    let level = if existing_level < 1 {
        known
    } else {
        existing_level
    };
    if let Some(r) = world
        .objects
        .get_component_mut::<ReplacedSkills>(&object_id)
    {
        r.replaced.remove(&existing_id);
        r.original.remove(&replacement_id);
    }
    swap(
        world,
        object_id,
        (replacement_id, known),
        (existing_id, level),
    );
}

/// The body `applyEffect` and `onExit` share, `known` going out and `added`
/// coming in: `addSkill(added, false)`, the shortcut pass, the buff
/// carry-over, `removeSkill(known, false)`, `sendSkillList` and the
/// `ShortCutInit` 1.1 s later.
fn swap(world: &mut World, object_id: i32, known: (i32, i32), added: (i32, i32)) {
    // `SkillData.getSkill` returns null for a level that does not exist, and
    // `addSkill(null)` adds nothing; the rest still runs.
    let added_skill = world.data.skill_data.get(added.0, added.1).cloned();
    if added_skill.is_some()
        && let Some(book) = world.objects.get_component_mut::<SkillBook>(&object_id)
    {
        book.0.insert(added.0, added.1);
    }
    crate::game_loop::client::shortcuts::replace_skill_shortcuts(world, object_id, known, added);
    // "Replace continuous effects": Java compares the buff's whole
    // `getAbnormalTime()` — seconds — against 2000, so only a buff of more
    // than 2000 s is carried over; kept as written.
    let carried = world
        .data
        .skill_data
        .get(known.0, known.1)
        .is_some_and(|s| s.is_continuous)
        .then(|| {
            world
                .objects
                .get_component::<Buffs>(&object_id)
                .and_then(|b| b.0.iter().find(|b| b.skill_id == known.0))
                .map(|b| b.abnormal_time)
        })
        .flatten()
        .filter(|&t| t > 2000);
    if let (Some(time), Some(skill)) = (carried, &added_skill) {
        super::effects::apply_continuous_effects(world, object_id, object_id, skill, None);
        carry_abnormal_time(world, object_id, skill.id, time);
    }
    super::remove_player_skill(world, object_id, known.0);
    crate::game_loop::admin::refresh_skill_list(world, object_id);
    world.scheduler.schedule(
        world.tick + crate::scheduler::ms_to_ticks(1100),
        crate::scheduler::ScheduledTask::ShortcutInit { player: object_id },
    );
}

/// `info.resetAbnormalTime(abnormalTime)` on the freshly landed buff (a
/// no-op for one without a timer), then the `AbnormalStatusUpdate`.
fn carry_abnormal_time(world: &mut World, object_id: i32, skill_id: i32, time: i32) {
    let now = world.tick;
    let expires = world
        .objects
        .get_component_mut::<Buffs>(&object_id)
        .and_then(|b| b.0.iter_mut().find(|b| b.skill_id == skill_id))
        .filter(|b| b.abnormal_time > 0)
        .map(|b| {
            b.abnormal_time = time;
            b.expires_at_tick = now + time as u64 * 10;
            b.expires_at_tick
        });
    if let Some(expires_at_tick) = expires {
        world.scheduler.schedule(
            expires_at_tick,
            crate::scheduler::ScheduledTask::BuffExpire {
                player_object_id: object_id,
                skill_id,
            },
        );
    }
    if let Some(buffs) = world.objects.get_component::<Buffs>(&object_id) {
        let pkt = crate::network::enter_world::abnormal_status_update(buffs, now);
        crate::game_loop::helpers::send_to_player(world, object_id, pkt);
        crate::game_loop::olympiad::stadium::send_effects_to_observers(world, object_id);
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

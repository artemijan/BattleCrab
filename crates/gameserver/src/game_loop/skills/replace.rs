use crate::game_loop::skills::known_level;
use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::model::components::skills::{Buffs, ReplacedSkills, SkillBook};
use data::model::skill::effects::SkillEffect;

/// The save writes the original skill, not the replacement.
pub(crate) fn original_skill(world: &World, object_id: i32, skill_id: i32) -> i32 {
    world.comp_or(object_id, skill_id, |r: &ReplacedSkills| {
        r.original_of(skill_id)
    })
}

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
        .get_component::<data::model::Player>(&object_id)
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

fn swap(world: &mut World, object_id: i32, known: (i32, i32), added: (i32, i32)) {
    let added_skill = world.data.skill_data.get(added.0, added.1).cloned();
    if added_skill.is_some()
        && let Some(book) = world.objects.get_component_mut::<SkillBook>(&object_id)
    {
        book.0.insert(added.0, added.1);
    }
    crate::game_loop::client::shortcuts::replace_skill_shortcuts(world, object_id, known, added);
    // The whole abnormal time in seconds is compared with 2000, so only buffs
    // longer than that are carried over.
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
        world.tick + data::model::ticks::ms_to_ticks(1100),
        crate::game_loop::scheduler::ScheduledTask::ShortcutInit { player: object_id },
    );
}

fn carry_abnormal_time(world: &mut World, object_id: i32, skill_id: i32, time: i32) {
    let now = world.tick;
    let expires = world
        .objects
        .get_component_mut::<Buffs>(&object_id)
        .and_then(|b| b.0.iter_mut().find(|b| b.skill_id == skill_id))
        .filter(|b| b.abnormal_time > 0)
        .map(|b| {
            b.abnormal_time = time;
            b.expires_at_tick = now + time.to_u64() * 10;
            (b.expires_at_tick, b.effector_oid)
        });
    if let Some((expires_at_tick, effector_oid)) = expires {
        world.scheduler.schedule(
            expires_at_tick,
            crate::game_loop::scheduler::ScheduledTask::BuffExpire {
                player_object_id: object_id,
                skill_id,
                effector_oid,
            },
        );
    }
    crate::game_loop::skills::effects::icons::update_effect_icons(world, object_id);
}

pub(crate) fn effects_of(world: &World, skill_id: i32, level: i32) -> Vec<SkillEffect> {
    world
        .data
        .skill_data
        .get(skill_id, level)
        .map_or_default(|s| {
            s.effects
                .iter()
                .filter(|e| matches!(e, SkillEffect::ReplaceSkillBySkill { .. }))
                .cloned()
                .collect()
        })
}

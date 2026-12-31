//! The raises are not saved, and removing the passive restores the level the
//! skill had before, undoing only a raise made here.

use crate::game_loop::world::World;
use data::model::components::skills::{AddedSkill, SkillBook, SkillsAddedBySkill};
use data::model::skill::effects::SkillEffect;

pub(crate) fn refresh(world: &mut World, object_id: i32) -> bool {
    let Some(transformed) = world
        .objects
        .get_component::<data::model::Player>(&object_id)
        .map(|p| p.transform_id != 0)
    else {
        return false;
    };
    let had = world
        .objects
        .get_component::<SkillsAddedBySkill>(&object_id)
        .is_some_and(|a| !a.0.is_empty());
    // (carrier id, existing id, existing level, added id, added level)
    let carriers: Vec<(i32, i32, i32, i32, i32)> =
        crate::game_loop::skills::effects::started_skills(world, object_id)
            .iter()
            .flat_map(|s| {
                s.effects.iter().filter_map(move |e| match *e {
                    SkillEffect::AddSkillBySkill {
                        existing_id,
                        existing_level,
                        added_id,
                        added_level,
                    } => Some((s.id, existing_id, existing_level, added_id, added_level)),
                    _ => None,
                })
            })
            .collect();
    if carriers.is_empty() && !had {
        return false;
    }
    let mut added = world
        .objects
        .get_component::<SkillsAddedBySkill>(&object_id)
        .cloned()
        .unwrap_or_default();
    let mut book = world
        .objects
        .get_component::<SkillBook>(&object_id)
        .cloned()
        .unwrap_or_default();
    let mut changed = false;

    added.0.retain(|a| {
        if carriers
            .iter()
            .any(|c| c.0 == a.carrier && c.3 == a.skill_id)
        {
            return true;
        }
        if book.0.get(&a.skill_id) == Some(&a.level) {
            match a.previous {
                Some(level) => book.0.insert(a.skill_id, level),
                None => book.0.remove(&a.skill_id),
            };
            changed = true;
        }
        false
    });

    if !transformed {
        for &(carrier, existing_id, existing_level, added_id, added_level) in &carriers {
            if book.0.get(&existing_id) != Some(&existing_level)
                || world.data.skill_data.get(added_id, added_level).is_none()
            {
                continue;
            }
            let previous = book.0.insert(added_id, added_level);
            added.0.push(AddedSkill {
                carrier,
                skill_id: added_id,
                level: added_level,
                previous,
            });
            changed = true;
        }
    }

    if changed {
        world.objects.add_components(&object_id, (book, added));
        if let Some(packet) = crate::game_loop::helpers::skill_list_packet(world, object_id) {
            crate::game_loop::helpers::send_to_player(world, object_id, packet);
        }
    }
    changed
}

/// The level the save writes: the level before a raise, or `None` (no row) for
/// a skill the raise brought in.
pub(crate) fn saved_level(world: &World, object_id: i32, skill_id: i32, level: i32) -> Option<i32> {
    match world
        .objects
        .get_component::<SkillsAddedBySkill>(&object_id)
        .and_then(|a| {
            a.0.iter()
                .find(|a| a.skill_id == skill_id && a.level == level)
        }) {
        Some(a) => a.previous,
        None => Some(level),
    }
}

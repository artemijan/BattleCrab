use crate::game_loop::combat::target;
use crate::game_loop::helpers::{send_message, send_sm_bare_to_client};
use crate::game_loop::world::World;
use data::model::Player;
use data::model::components::skills::SkillBook;
use network::server_packets::sm_ids;

fn hero_target(world: &World, gm_object_id: i32) -> Option<i32> {
    let target = target::current(world, gm_object_id)?;
    Some(if world.objects.has_component::<Player>(&target) {
        target
    } else {
        gm_object_id
    })
}

pub(super) fn admin_sethero(world: &mut World, client_id: u32, gm_object_id: i32) {
    let Some(target) = hero_target(world, gm_object_id) else {
        send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
        return;
    };
    let now = world
        .objects
        .get_component::<Player>(&target)
        .is_some_and(|p| p.is_hero);
    set_hero(world, target, !now);
}

pub(super) fn admin_settruehero(world: &mut World, client_id: u32, gm_object_id: i32) {
    let Some(target) = hero_target(world, gm_object_id) else {
        send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
        return;
    };
    let Some(p) = world.objects.get_component_mut::<Player>(&target) else {
        return;
    };
    p.true_hero = !p.true_hero;
    crate::game_loop::character::player_info::broadcast_user_info(world, target);
}

pub(super) fn admin_givehero(world: &mut World, client_id: u32, gm_object_id: i32) {
    let Some(target) = hero_target(world, gm_object_id) else {
        send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
        return;
    };
    if world
        .objects
        .get_component::<Player>(&target)
        .is_some_and(|p| p.is_hero)
    {
        send_message(
            world,
            client_id,
            "This player has already claimed the hero status.",
        );
        return;
    }
    if !world.olympiad.is_unclaimed_hero(target) {
        send_message(
            world,
            client_id,
            "This player cannot claim the hero status.",
        );
        return;
    }
    crate::game_loop::olympiad::claim_hero(world, target);
}

fn known_ids(world: &World, target: i32, skills: &[(i32, i32)]) -> Vec<i32> {
    world
        .objects
        .get_component::<SkillBook>(&target)
        .map_or_default(|b| {
            skills
                .iter()
                .map(|(id, _)| *id)
                .filter(|id| b.0.contains_key(id))
                .collect()
        })
}

pub(crate) fn set_hero(world: &mut World, target: i32, hero: bool) {
    let on_base = world
        .objects
        .get_component::<Player>(&target)
        .is_some_and(|p| p.base_class_id == p.class_id);
    let hero_skills: Vec<(i32, i32)> = world.data.skill_trees.hero_skills().to_vec();
    if hero && on_base {
        if let Some(book) = world.objects.get_component_mut::<SkillBook>(&target) {
            for (id, level) in &hero_skills {
                book.0.insert(*id, *level);
            }
        }
    } else {
        // Removing a skill also stops its running effects.
        let known = known_ids(world, target, &hero_skills);
        for id in known {
            crate::game_loop::skills::remove_player_skill(world, target, id);
        }
    }
    let gm_aura = world.data.gm.hero_aura;
    let is_gm = world
        .objects
        .get_component::<Player>(&target)
        .is_some_and(|p| p.is_gm(&world.data));
    if let Some(p) = world.objects.get_component_mut::<Player>(&target) {
        p.is_hero = hero;
        p.hero_aura = hero || (is_gm && gm_aura);
    }
    super::skills::refresh_skill_list(world, target);
    crate::game_loop::character::player_info::broadcast_user_info(world, target);
}

pub(super) fn admin_setnoble(world: &mut World, client_id: u32, gm_object_id: i32) {
    let target = super::lookup::target_player(world, gm_object_id);
    let Some((noble, exalted)) = world
        .objects
        .get_component::<Player>(&target)
        .map(|p| (p.is_noble, p.is_exalted))
    else {
        return;
    };
    let msg = match (noble, exalted) {
        (true, true) => {
            set_noble(world, target, false);
            "A GM removed your nobless status!"
        }
        (true, false) => {
            if let Some(p) = world.objects.get_component_mut::<Player>(&target) {
                p.is_exalted = true;
            }
            crate::game_loop::character::player_info::broadcast_user_info(world, target);
            "A GM changed your nobless status to exalted!"
        }
        _ => {
            set_noble(world, target, true);
            "A GM added you nobless status!"
        }
    };
    if let Some(cid) = crate::game_loop::helpers::client_for_player(world, target) {
        send_message(world, cid, msg);
    }
    if target != gm_object_id {
        let name = crate::game_loop::helpers::player_name_or_empty(world, target);
        send_message(
            world,
            client_id,
            &format!("You've changed nobless status of: {name}"),
        );
    }
}

/// Only the noble tree's `autoGet` rows are granted; the others are Exalted
/// skills, learned one by one. Unlike hero, nobless is kept on a subclass.
pub(crate) fn set_noble(world: &mut World, target: i32, noble: bool) {
    let noble_skills: Vec<(i32, i32)> = world.data.skill_trees.noble_skills().to_vec();
    if noble {
        if let Some(book) = world.objects.get_component_mut::<SkillBook>(&target) {
            for (id, level) in &noble_skills {
                if data::model::DUAL_CLASS_SKILLS.contains(id) {
                    continue;
                }
                book.0.insert(*id, *level);
            }
        }
    } else {
        // Removing the skills also stops their running effects.
        let known = known_ids(world, target, &noble_skills);
        for id in known {
            crate::game_loop::skills::remove_player_skill(world, target, id);
        }
    }
    if let Some(p) = world.objects.get_component_mut::<Player>(&target) {
        p.is_noble = noble;
        p.is_exalted &= noble;
    }
    super::skills::refresh_skill_list(world, target);
    crate::game_loop::character::player_info::broadcast_user_info(world, target);
}

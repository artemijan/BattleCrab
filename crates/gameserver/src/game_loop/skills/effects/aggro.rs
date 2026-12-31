use super::control::{confuse_chance_passes, random_bystander};
use crate::game_loop::helpers;
use crate::game_loop::world::World;
use data::model::skill::Skill;

/// Servitors and pets have an `AggroList` too (their attack order), so the
/// template's class decides.
fn is_attackable(world: &World, oid: i32) -> bool {
    crate::game_loop::npc::npc_template(world, oid)
        .is_some_and(data::npc_data::NpcTemplate::is_attackable_class)
}

pub(crate) fn randomize_hate(
    world: &mut World,
    caster_oid: i32,
    target_oid: i32,
    skill: &Skill,
    chance: i32,
) {
    if !confuse_chance_passes(world, caster_oid, target_oid, skill, chance) {
        return;
    }
    if target_oid == caster_oid || !is_attackable(world, target_oid) {
        return;
    }
    let Some(victim) = random_bystander(world, target_oid, caster_oid, true) else {
        return;
    };
    // The hate is moved, not duplicated.
    let hate = crate::game_loop::npc::ai::hate::get_hating(world, target_oid, caster_oid);
    crate::game_loop::npc::ai::hate::stop_hating(world, target_oid, caster_oid);
    crate::game_loop::npc::minions::add_hate(world, target_oid, victim, hate.max(1.0));
}

pub(crate) fn target_me(
    world: &mut World,
    caster_oid: i32,
    target_oid: i32,
    skill: &Skill,
    chance: Option<i32>,
) {
    // A summon is turned and locked too.
    if !world
        .objects
        .has_component::<data::model::Player>(&target_oid)
        && crate::game_loop::servitor::owner_of(world, target_oid).is_none()
    {
        return;
    }
    if let Some(chance) = chance
        && !confuse_chance_passes(world, caster_oid, target_oid, skill, chance)
    {
        return;
    }
    let already = crate::game_loop::combat::target::current(world, target_oid);
    if already != Some(caster_oid)
        && let Some(client_id) = helpers::client_for_player(world, target_oid)
    {
        crate::game_loop::combat::target::set_target(
            world,
            client_id,
            target_oid,
            Some(caster_oid),
        );
    }
    if chance.is_none() {
        world.objects.add_components(
            &target_oid,
            data::model::components::combat::LockedTarget(caster_oid),
        );
    }
}

/// A negative `power` lowers hate, possibly below zero; a mob left hating
/// nobody stands down.
pub(crate) fn add_hate(world: &mut World, caster_oid: i32, target_oid: i32, power: f64) {
    if caster_oid == target_oid || !is_attackable(world, target_oid) {
        return;
    }
    if power > 0.0 {
        crate::game_loop::npc::minions::add_hate(world, target_oid, caster_oid, power.trunc());
        crate::game_loop::npc::ai::set_running(world, target_oid);
        return;
    }
    if power == 0.0 {
        return;
    }
    let calm = {
        let Some(aggro) = world
            .objects
            .get_component_mut::<data::model::npc::AggroList>(&target_oid)
        else {
            return;
        };
        let Some(entry) = aggro.0.get_mut(&caster_oid) else {
            return;
        };
        entry.hate += power.trunc();
        entry.hate >= 0.0 && aggro.most_hated().is_none()
    };
    if calm {
        crate::game_loop::npc::ai::go_calm(world, target_oid);
    }
}

#[derive(Clone, Copy)]
pub(crate) enum HateOf {
    Everyone,
    Caster,
}

/// The chance is a base chance that level difference, abnormal resistance,
/// element and trait move.
pub(crate) fn delete_hate(
    world: &mut World,
    caster_oid: i32,
    target_oid: i32,
    skill: &Skill,
    chance: i32,
    whose: HateOf,
) {
    if !confuse_chance_passes(world, caster_oid, target_oid, skill, chance)
        || !is_attackable(world, target_oid)
    {
        return;
    }
    match whose {
        HateOf::Everyone => crate::game_loop::npc::ai::clear_aggro(world, target_oid),
        HateOf::Caster => {
            crate::game_loop::npc::ai::hate::stop_hating(world, target_oid, caster_oid);
        }
    }
    crate::game_loop::npc::ai::set_active(world, target_oid);
}

pub(crate) fn delete_top_agro(
    world: &mut World,
    caster_oid: i32,
    target_oid: i32,
    skill: &Skill,
    chance: i32,
) {
    if !confuse_chance_passes(world, caster_oid, target_oid, skill, chance)
        || !is_attackable(world, target_oid)
    {
        return;
    }
    let Some(aggro) = world
        .objects
        .get_component_mut::<data::model::npc::AggroList>(&target_oid)
    else {
        return;
    };
    if let Some(top) = aggro.most_hated()
        && let Some(entry) = aggro.0.get_mut(&top)
    {
        entry.hate = 0.0;
    }
    crate::game_loop::npc::ai::set_active(world, target_oid);
}

/// A dead clan-mate is skipped.
pub(crate) fn get_agro(world: &mut World, caster_oid: i32, target_oid: i32) {
    if !is_attackable(world, target_oid) {
        return;
    }
    crate::game_loop::npc::ai::force_attack_target(world, target_oid, caster_oid);
    let Some((clans, help_range)) = crate::game_loop::npc::npc_template(world, target_oid)
        .filter(|t| !t.clans.is_empty())
        .map(|t| (t.clans.clone(), f64::from(t.clan_help_range)))
    else {
        return;
    };
    let Some(region) = crate::game_loop::space::position::region_cell_of(world, target_oid) else {
        return;
    };
    let instance = helpers::instance_of(world, target_oid);
    for nearby in world.npcs_visible_from(region) {
        if nearby == target_oid
            || helpers::instance_of(world, nearby) != instance
            || helpers::is_dead(world, nearby)
            || !crate::game_loop::npc::npc_template(world, nearby)
                .is_some_and(|t| t.is_attackable_class() && t.is_clan(&clans))
            || !crate::game_loop::space::distance::within_3d(world, target_oid, nearby, help_range)
            || crate::game_loop::skills::abnormal::is_movement_disabled(world, nearby)
        {
            continue;
        }
        crate::game_loop::npc::minions::add_hate(world, nearby, caster_oid, 200.0);
        let holder = crate::game_loop::npc::ai::hate::hate_holder(world, caster_oid);
        if let Some(entry) = world
            .objects
            .get_component_mut::<data::model::npc::AggroList>(&nearby)
            .and_then(|a| a.0.get_mut(&holder))
        {
            entry.damage += 1.0;
        }
        crate::game_loop::npc::ai::set_attack_intention(world, nearby);
        crate::game_loop::npc::ai::set_running(world, nearby);
    }
}

/// The reach is around the caster, and `effectRange` is never asked.
pub(crate) fn transfer_hate(
    world: &mut World,
    caster_oid: i32,
    target_oid: i32,
    skill: &Skill,
    chance: i32,
) {
    if !confuse_chance_passes(world, caster_oid, target_oid, skill, chance) {
        return;
    }
    let Some(region) = crate::game_loop::space::position::region_cell_of(world, caster_oid) else {
        return;
    };
    let instance = helpers::instance_of(world, caster_oid);
    for hater in world.npcs_visible_from(region) {
        if hater == caster_oid
            || helpers::instance_of(world, hater) != instance
            || !crate::game_loop::npc::npc_template(world, hater)
                .is_some_and(data::npc_data::NpcTemplate::is_attackable_class)
            || !crate::game_loop::space::distance::within_3d(
                world,
                caster_oid,
                hater,
                f64::from(skill.affect_range),
            )
            || helpers::is_dead(world, hater)
        {
            continue;
        }
        let hate = crate::game_loop::npc::ai::hate::hate_for(world, hater, caster_oid);
        if hate <= 0.0 {
            continue;
        }
        let calm = {
            let Some(aggro) = world
                .objects
                .get_component_mut::<data::model::npc::AggroList>(&hater)
            else {
                continue;
            };
            if let Some(entry) = aggro.0.get_mut(&caster_oid) {
                entry.hate -= hate;
            }
            aggro.most_hated().is_none()
        };
        if calm {
            crate::game_loop::ai::go_calm(world, hater);
        }
        crate::game_loop::npc::minions::add_hate(world, hater, target_oid, hate);
    }
}

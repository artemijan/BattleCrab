//! Augment option bonuses of equipped items, carried as passive buffs under
//! synthetic negative skill ids. Option skills live in [`OptionSkills`] /
//! [`OptionTriggers`], not the persisted skill book, or they would outlive the
//! item.

use crate::game_loop::admin::refresh_skill_list;
use crate::game_loop::skills::effects::{
    merge_attack_traits, merge_defence_traits, remove_attack_traits, remove_defence_traits,
};
use crate::game_loop::stats::context::with_stat_ctx;
use crate::game_loop::world::World;
use data::model::components::skills::{Buffs, OptionSkills, OptionTriggers};
use data::model::inventory::Inventory;
use data::model::skill::BuffSlot;
use data::model::skill::active_buff::ActiveBuff;
use data::option_data::OptionEntry;

const OPTION_BUFF_ID_BASE: i32 = -1_000_000;

fn option_buff_id(option_id: i32) -> i32 {
    OPTION_BUFF_ID_BASE - option_id
}

pub(crate) fn apply_item_options(world: &mut World, player_oid: i32, item_object_id: i32) {
    for option_id in option_ids_of(world, player_oid, item_object_id) {
        apply_option(world, player_oid, option_id);
    }
}

pub(crate) fn apply_equipped_item_options(world: &mut World, player_oid: i32) {
    let equipped: Vec<i32> = world
        .objects
        .get_component::<Inventory>(&player_oid)
        .map_or_default(|inv| {
            inv.items()
                .iter()
                .filter(|it| it.is_augmented() && inv.paperdoll_slot_of(it.object_id).is_some())
                .map(|it| it.object_id)
                .collect()
        });
    for item_oid in equipped {
        apply_item_options(world, player_oid, item_oid);
    }
}

/// Reads the option ids off the item in the bag; for a destroyed item use
/// [`remove_option_ids`] with ids captured beforehand.
pub(crate) fn remove_item_options(world: &mut World, player_oid: i32, item_object_id: i32) {
    remove_option_ids(
        world,
        player_oid,
        &option_ids_of(world, player_oid, item_object_id),
    );
}

pub(crate) fn remove_option_ids(world: &mut World, player_oid: i32, option_ids: &[i32]) {
    for &option_id in option_ids.iter().filter(|&&id| id != 0) {
        let before = crate::game_loop::character::player_info::stat_snapshot(world, player_oid);
        remove_option_skills(world, player_oid, option_id);
        drop_option_buff(world, player_oid, option_id);
        crate::game_loop::skills::effects::recompute_max_vitals(world, player_oid);
        close_recalculation(world, player_oid, option_id, before);
    }
}

pub(crate) fn apply_option_id(world: &mut World, player_oid: i32, option_id: i32) {
    if world.data.options.get(option_id).is_some() {
        apply_option(world, player_oid, option_id);
    }
}

fn option_ids_of(world: &World, player_oid: i32, item_object_id: i32) -> Vec<i32> {
    world
        .objects
        .get_component::<Inventory>(&player_oid)
        .and_then(|inv| {
            inv.by_object_id(item_object_id)
                .map(|it| (it.augment_option1, it.augment_option2))
        })
        .map_or_default(|(a, b)| [a, b].into_iter().filter(|&id| id != 0).collect())
}

/// One copy per option id: a second apply replaces the first, unmerging its
/// traits before the new ones are merged.
fn apply_option(world: &mut World, player_oid: i32, option_id: i32) {
    let before = crate::game_loop::character::player_info::stat_snapshot(world, player_oid);
    apply_option_effects(world, player_oid, option_id);
    close_recalculation(world, player_oid, option_id, before);
}

fn close_recalculation(
    world: &mut World,
    player_oid: i32,
    option_id: i32,
    before: Option<crate::game_loop::character::player_info::StatSnapshot>,
) {
    let pumps = world
        .data
        .options
        .get(option_id)
        .is_some_and(|e| !e.passive_skills.is_empty());
    if pumps {
        crate::game_loop::stats::passive_skills::refresh_conditioned_passives_since(
            world, player_oid, before,
        );
    } else {
        crate::game_loop::character::player_info::broadcast_modified_stats(
            world, player_oid, before,
        );
    }
}

fn apply_option_effects(world: &mut World, player_oid: i32, option_id: i32) {
    // Must run before the `has_effects` bail: many options carry only skills.
    apply_option_skills(world, player_oid, option_id);

    let Some(entry) = world.data.options.get(option_id) else {
        return;
    };
    if !entry.has_effects() {
        return;
    }
    let effects = entry.effects.clone();
    let attack_traits = entry.attack_traits.clone();
    let defence_traits = entry.defence_traits.clone();
    drop_option_buff(world, player_oid, option_id);
    let buff = ActiveBuff {
        displayed: true,
        skill_id: option_buff_id(option_id),
        skill_level: 1,
        abnormal_type_client_id: 0,
        abnormal_type: String::new(),
        abnormal_level: 0,
        slot: BuffSlot::Uncapped,
        expires_at_tick: 0,
        abnormal_time: 0,
        passive: true,
        effect_flags: 0,
        item_potion: false,
        abnormal_visuals: Vec::new(),
        blocked_abnormals: Vec::new(),
        effector_oid: 0,
        in_use: true,
        hide_start_message: false,
        sub_level: 0,
        aura: false,
        effects,
    };
    with_stat_ctx(world, player_oid, |ctx| ctx.apply(buff));
    merge_attack_traits(world, player_oid, &attack_traits);
    merge_defence_traits(world, player_oid, &defence_traits);
    crate::game_loop::skills::effects::recompute_max_vitals(world, player_oid);
}

/// A no-op when the option is not on, so traits are never unmerged without
/// having been merged.
fn drop_option_buff(world: &mut World, player_oid: i32, option_id: i32) {
    let skill_id = option_buff_id(option_id);
    let on = world
        .objects
        .get_component::<Buffs>(&player_oid)
        .is_some_and(|b| b.0.iter().any(|x| x.skill_id == skill_id));
    if !on {
        return;
    }
    if let Some(entry) = world.data.options.get(option_id) {
        let attack_traits = entry.attack_traits.clone();
        let defence_traits = entry.defence_traits.clone();
        remove_attack_traits(world, player_oid, &attack_traits);
        remove_defence_traits(world, player_oid, &defence_traits);
    }
    with_stat_ctx(world, player_oid, |ctx| ctx.remove(skill_id));
}

fn option_with_skills(world: &World, option_id: i32) -> Option<OptionEntry> {
    let entry = world.data.options.get(option_id)?;
    let skills = !entry.active_skills.is_empty()
        || !entry.passive_skills.is_empty()
        || !entry.triggers.is_empty();
    skills.then(|| entry.clone())
}

fn apply_option_skills(world: &mut World, player_oid: i32, option_id: i32) {
    let Some(OptionEntry {
        active_skills: actives,
        passive_skills: passives,
        triggers,
        ..
    }) = option_with_skills(world, option_id)
    else {
        return;
    };
    if let Some(skills) = world.objects.get_component_mut::<OptionSkills>(&player_oid) {
        for &(skill_id, level) in actives.iter().chain(&passives) {
            skills.grant(skill_id, level, 0);
        }
    }
    let update_timestamp = actives.iter().chain(&passives).any(|&(id, level)| {
        world
            .data
            .skill_data
            .get(id, level)
            .is_some_and(crate::game_loop::items::item_skills::is_active)
    });
    if let Some(reg) = world
        .objects
        .get_component_mut::<OptionTriggers>(&player_oid)
    {
        // Triggers are keyed by the triggered skill, so a second option with
        // the same proc replaces it.
        for trigger in &triggers {
            reg.0.insert(trigger.skill_id, *trigger);
        }
    }
    if update_timestamp {
        crate::game_loop::items::item_skills::send_cool_time(world, player_oid);
    }
    refresh_skill_list(world, player_oid);
}

/// Removal is unconditional on purpose: unequipping one of two items granting
/// the same skill takes it away.
fn remove_option_skills(world: &mut World, player_oid: i32, option_id: i32) {
    let Some(OptionEntry {
        active_skills: actives,
        passive_skills: passives,
        triggers,
        ..
    }) = option_with_skills(world, option_id)
    else {
        return;
    };
    if let Some(skills) = world.objects.get_component_mut::<OptionSkills>(&player_oid) {
        for (skill_id, _) in actives.iter().chain(&passives) {
            skills.0.remove(skill_id);
        }
    }
    if !passives.is_empty() {
        with_stat_ctx(world, player_oid, |ctx| {
            for (skill_id, _) in &passives {
                ctx.remove(*skill_id);
            }
        });
    }
    if let Some(reg) = world
        .objects
        .get_component_mut::<OptionTriggers>(&player_oid)
    {
        for trigger in &triggers {
            reg.0.remove(&trigger.skill_id);
        }
    }
    refresh_skill_list(world, player_oid);
}

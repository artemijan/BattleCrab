//! `ItemSkillsTemplate.onItemUse` with a **pet** as the playable: the pet
//! window's potions and scrolls (274 `for_npc` items on this dist). The pet
//! casts the item's skills itself; the owner is told which.

use crate::game_loop::helpers;
use crate::game_loop::skills;
use crate::game_loop::world::World;
use data::item_data::kinds::{EtcItemType, ItemHandler};
use data::model::components::combat::Casting;
use data::model::inventory::PetInventory;
use data::model::skill::target::TargetType;
use network::server_packets::sm_ids;

/// The handler's answer for a pet: `true` when a skill was used, which is
/// what stamps the item's reuse and refreshes the pet window.
#[expect(
    clippy::match_same_arms,
    reason = "each arm names the Java item handler it ports"
)]
pub(super) fn use_item(
    world: &mut World,
    owner: i32,
    pet_oid: i32,
    item_object_id: i32,
    handler: ItemHandler,
) -> bool {
    match handler {
        // `Elixir`: `if (!playable.isPlayer())`.
        ItemHandler::Elixir => {
            helpers::send_sm_to_player(world, owner, sm_ids::YOUR_PET_CANNOT_CARRY_THIS_ITEM, &[]);
            false
        }
        // `ItemSkills`: `playable.asPlayer()` is the owner for a pet, so the
        // owner's Olympiad match refuses the pet's item too.
        ItemHandler::ItemSkills => {
            if crate::game_loop::olympiad::in_match(world, owner) {
                helpers::send_sm_to_player(
                    world,
                    owner,
                    sm_ids::YOU_CANNOT_USE_THAT_ITEM_IN_A_OLYMPIAD_MATCH,
                    &[],
                );
                return false;
            }
            use_item_skills(world, owner, pet_oid, item_object_id)
        }
        // The handlers that open with `if (!playable.isPlayer())` and the
        // "cannot carry" line. Harvester checks `ALLOW_MANOR` first.
        ItemHandler::Harvester if !world.cfg.general.allow_manor => false,
        ItemHandler::FatedSupportBox
        | ItemHandler::PaulinasSupportBox
        | ItemHandler::Harvester
        | ItemHandler::Maps
        | ItemHandler::Calculator
        | ItemHandler::SpecialXMas => {
            helpers::send_sm_to_player(world, owner, sm_ids::YOUR_PET_CANNOT_CARRY_THIS_ITEM, &[]);
            false
        }
        // `CharmOfCourage`: `if (!playable.isPlayer()) return false;`, silent.
        ItemHandler::CharmOfCourage => false,
        _ => use_item_skills(world, owner, pet_oid, item_object_id),
    }
}

/// `ItemSkillsTemplate.onItemUse(pet, item)`.
fn use_item_skills(world: &mut World, owner: i32, pet_oid: i32, item_object_id: i32) -> bool {
    let Some(item) = world
        .objects
        .get_component::<PetInventory>(&owner)
        .and_then(|pi| pi.0.by_object_id(item_object_id).copied())
    else {
        return false;
    };
    let Some(template) = world.data.item_data.get(item.item_id).cloned() else {
        return false;
    };
    // "Pets can use items only when they are tradable."
    if !crate::game_loop::items::item_lock::is_tradeable(world, &item, &template) {
        helpers::send_sm_to_player(world, owner, sm_ids::YOUR_PET_CANNOT_CARRY_THIS_ITEM, &[]);
        return false;
    }
    // `checkReuse(playable, null, item)`: silent for a pet.
    if crate::game_loop::items::item_reuse::remaining_ms(world, pet_oid, item_object_id) > 0 {
        return false;
    }
    if template.item_skills.is_empty() {
        return false;
    }
    let immediate = template.immediate_effect || template.ex_immediate_effect;
    let usable_mid_cast = matches!(
        template.etc_item_type,
        EtcItemType::Potion | EtcItemType::Elixir | EtcItemType::Scroll
    );
    let potion = matches!(
        template.etc_item_type,
        EtcItemType::Potion | EtcItemType::Elixir
    );

    let mut has_consume_skill = false;
    let mut used = false;
    for &(skill_id, skill_level) in &template.item_skills {
        let Some(skill) = skills::skill_by_id(world, skill_id, skill_level) else {
            continue;
        };
        // `EXTRACT_ITEM`: `playable.asPlayer()` is the owner, whose bag the
        // reward would go to.
        if skill.has_extract_item_effect()
            && !crate::game_loop::stats::weight::is_inventory_under_80(world, owner)
        {
            helpers::send_sm_to_player(
                world,
                owner,
                sm_ids::YOU_VE_EXCEEDED_THE_LIMIT_AND_CANNOT_RETRIEVE_THE_ITEM_PLEASE_CHECK_YOUR_LIMIT_IN_THE_INVENTORY,
                &[],
            );
            return false;
        }
        if skill.item_consume_id > 0 {
            has_consume_skill = true;
        }
        let pet_target = crate::game_loop::combat::target::current(world, pet_oid);
        let summons_pet = skill
            .effects
            .iter()
            .any(|e| matches!(e, data::model::skill::effects::SkillEffect::SummonPet));
        if !summons_pet
            && crate::game_loop::skills::conditions::check_cast(
                world,
                pet_oid,
                &skill,
                pet_target.unwrap_or(0),
            )
            .is_err()
        {
            continue;
        }
        // `checkReuse(pet, skill, item)` is silent for a pet, and
        // `isSkillDisabled` covers the same stamp.
        if skills::cast::is_skill_disabled(world, pet_oid, &skill) {
            continue;
        }
        if !usable_mid_cast && world.objects.has_component::<Casting>(&pet_oid) {
            continue;
        }
        helpers::send_sm_to_player(
            world,
            owner,
            sm_ids::YOUR_PET_USES_S1,
            &[skill.name_param()],
        );
        if skill.without_action || skill.abnormal_instant || immediate {
            // `SkillCaster.triggerCast(pet, OTHERS ? pet.getTarget() : null,
            // …)`: a null target resolves onto the pet itself.
            let target = if skill.target_type == TargetType::Others {
                pet_target
            } else {
                Some(pet_oid)
            };
            if let Some(target) = target {
                world.skill_item_potion = potion;
                crate::game_loop::skills::effects::apply_skill_effects(
                    world, pet_oid, target, &skill,
                );
                world.skill_item_potion = false;
            }
        } else {
            // `getAI().setIntention(IDLE)` then `useMagic`.
            crate::game_loop::npc::ai::set_active_intention(world, pet_oid);
            let target = match skill.target_type {
                TargetType::Self_ | TargetType::None_ => Some(pet_oid),
                TargetType::OwnerPet => Some(owner),
                _ => pet_target,
            };
            let Some(target) = target else {
                continue;
            };
            if !crate::game_loop::npc::cast::cast_ordered_by_owner(world, pet_oid, target, &skill) {
                continue;
            }
        }
        // `addTimeStamp(itemSkill, reuse)` (the cast path stamps its own).
        if skill.reuse_delay > 0 {
            skills::cast::set_skill_reuse(world, pet_oid, &skill);
        }
        used = true;
    }

    // `checkConsume`, then `pet.destroyItem(…, 1)`.
    if used
        && crate::game_loop::items::etc_item::check_consume(
            template.default_action,
            has_consume_skill,
            template.immediate_effect,
        )
    {
        let removed = world
            .objects
            .get_component_mut::<PetInventory>(&owner)
            .and_then(|pi| pi.0.remove_by_object_id(item_object_id, 1));
        if removed.is_none() {
            helpers::send_sm_to_player(world, owner, sm_ids::INCORRECT_ITEM_COUNT_2, &[]);
            return false;
        }
    }
    used
}

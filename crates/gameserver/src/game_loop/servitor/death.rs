//! Pet death: the death penalty, exp restore, and corpse decay.

use super::PetInfoKind;
use super::notify_owner;
use super::npc_template_id;
use super::send_pet_info;
use super::send_pet_item_list;
use super::set_pet_link;
use super::sync_pet_row;
use crate::game_loop::character::inventory;
use crate::model;
use crate::world::World;
/// Java `Pet.doDie` — the pet-specific half, called from the NPC death path
/// once a dying NPC turns out to be a pet.
///
/// Returns the owner so the caller can finish its own bookkeeping.
pub(crate) fn pet_do_die(world: &mut World, pet_oid: i32) -> Option<i32> {
    use crate::network::server_packets::sm_ids;
    let owner = super::owner_of(world, pet_oid)?;
    world
        .objects
        .get_component::<crate::model::components::summons::PetOf>(&pet_oid)?;

    // `if (owner != null && !owner.isInDuel() && (!isInsideZone(PVP) || isInsideZone(SIEGE)))`
    // — no exp is lost to a duel or an arena death.
    let in_arena = crate::game_loop::space::zones::in_zone(
        world,
        pet_oid,
        crate::data::zone_data::ZoneKind::Pvp,
    );
    let in_siege = crate::game_loop::combat::pvp::active_siege_residence(world, pet_oid).is_some();
    if !crate::game_loop::combat::duel::is_in_duel(world, owner) && (!in_arena || in_siege) {
        // `SinEater`'s `ON_CREATURE_DEATH` bark, before the penalty maths.
        crate::scripts::sin_eater::on_death(world, pet_oid);
        pet_death_penalty(world, owner, pet_oid);
    }

    // `stopFeed()` — the food clock stops with the pet. The scheduled tick
    // checks `dead` and ends its own chain, so there is nothing to cancel.
    notify_owner(world, owner, sm_ids::THE_PET_HAS_BEEN_KILLED_IF_YOU_DON_T_RESURRECT_IT_WITHIN_24_HR_THE_PET_S_BODY_WILL_DISAPPEAR_ALONG_WITH_ALL_THE_PET_S_ITEMS, &[]);
    // The pet's state is captured now: the corpse can decay or be resurrected,
    // but either way the exp penalty is already what should persist.
    sync_pet_row(world, owner);
    send_pet_info(world, owner, pet_oid, PetInfoKind::Default);
    Some(owner)
}

/// Java `Pet.deathPenalty`, whose own comment admits the penalty is a guess
/// ("Need Correct Penalty") — ported as written.
///
/// `percentLost = -0.07 × level + 6.5`, applied to the size of the pet's
/// *current* level band — so the loss is a share of one level's worth of exp,
/// and it shrinks as the pet levels.
fn pet_death_penalty(world: &mut World, owner: i32, pet_oid: i32) {
    let Some(pet) = world
        .objects
        .get_component::<crate::model::components::summons::PetOf>(&pet_oid)
        .copied()
    else {
        return;
    };
    let Some(npc_id) = npc_template_id(world, pet_oid) else {
        return;
    };
    let (this_level, next_level) = {
        let Some(t) = world.data.pet_data.get(npc_id) else {
            return;
        };
        (t.exp_for_level(pet.level), t.exp_for_level(pet.level + 1))
    };
    let band = (next_level - this_level).max(0) as f64;
    let percent_lost = (-0.07 * pet.level as f64) + 6.5;
    let lost = ((band * percent_lost) / 100.0).round() as i64;

    if let Some(p) = world
        .objects
        .get_component_mut::<crate::model::components::summons::PetOf>(&pet_oid)
    {
        // Captured *before* the penalty — `restoreExp` gives back a share of
        // the gap between this and the post-penalty total.
        p.exp_before_death = p.exp;
    }
    // `getStat().addExp(-lostExp)`: the level follows the exp down, as far
    // as the species' first row.
    super::exp::add_exp(world, owner, pet_oid, -lost);
}

/// Java `Pet.restoreExp(restorePercent)` — hand back a share of what the death
/// penalty took. Called from the resurrection path with the skill's power.
pub(crate) fn pet_restore_exp(world: &mut World, pet_oid: i32, restore_percent: f64) {
    let Some(pet) = world
        .objects
        .get_component::<crate::model::components::summons::PetOf>(&pet_oid)
        .copied()
    else {
        return;
    };
    if pet.exp_before_death <= 0 {
        return;
    }
    let regained =
        (((pet.exp_before_death - pet.exp) as f64 * restore_percent) / 100.0).round() as i64;
    // `getStat().addExp(...)`: a level lost to the penalty comes back with
    // the exp.
    if let Some(owner) = super::owner_of(world, pet_oid) {
        super::exp::add_exp(world, owner, pet_oid, regained);
    }
    if let Some(p) = world
        .objects
        .get_component_mut::<crate::model::components::summons::PetOf>(&pet_oid)
    {
        // One resurrection consumes the record — a second revive restores
        // nothing, as in Java.
        p.exp_before_death = 0;
    }
}

/// `Summon.onDecay` → `unSummon(owner)` + `Pet.deleteMe(owner)` for a pet whose
/// corpse has decayed.
///
/// **This destroys the pet permanently.** Java's `deleteMe` is:
///
/// ```java
/// _inventory.transferItemsToOwner();
/// super.deleteMe(owner);
/// destroyControlItem(owner, false); // "this should also delete the pet from the db"
/// ```
///
/// So letting a dead pet rot costs the player the collar *and* everything the
/// pet was carrying stays only because the inventory is handed back first. The
/// corpse lasts `DefaultCorpseTime` — **7 seconds** on this dist, since no pet
/// NPC template overrides `corpseTime` and `DecayTaskManager` has no pet
/// branch. (The "24 hours" in the death message is flavour text that does not
/// match the mechanic; checked against the datapack rather than trusted.)
pub(crate) fn pet_decay(world: &mut World, pet_oid: i32) {
    let Some(owner) = super::owner_of(world, pet_oid) else {
        return;
    };
    let Some(pet) = world
        .objects
        .get_component::<crate::model::components::summons::PetOf>(&pet_oid)
        .copied()
    else {
        return;
    };

    // `_inventory.transferItemsToOwner()` — the pet's bag is handed back
    // before the collar goes, so its contents are not lost with it. The
    // instances themselves move (`Pet.transferItem`), enchant and all.
    let carried: Vec<model::inventory::ItemInstance> = world
        .objects
        .get_component::<crate::model::inventory::PetInventory>(&owner)
        .map(|pi| pi.0.items().to_vec())
        .unwrap_or_default();
    if let Some(pi) = world
        .objects
        .get_component_mut::<crate::model::inventory::PetInventory>(&owner)
    {
        pi.0 = Default::default();
    }
    let mut changes = Vec::new();
    for item in carried {
        let Some(oid) = world.alloc_object_id() else {
            break;
        };
        let World { data, objects, .. } = world;
        // As `RequestGetItemFromPet` (F131): the owner is always told.
        if let Some(inv) = objects.get_component_mut::<model::inventory::Inventory>(&owner) {
            let merged = inv.count_of(item.item_id) > 0
                && data
                    .item_data
                    .get(item.item_id)
                    .is_some_and(|t| t.is_stackable);
            inv.insert_moved(&data.item_data, oid, &item, item.count);
            let change = if merged {
                inv.first_of_item(item.item_id)
                    .copied()
                    .map(model::inventory::ItemChange::Modified)
            } else {
                inv.by_object_id(oid)
                    .copied()
                    .map(model::inventory::ItemChange::Added)
            };
            changes.extend(change);
        }
        crate::game_loop::character::inventory::record_item_change(
            world,
            owner,
            item.item_id,
            item.count,
            "pet_death",
        );
    }
    if !changes.is_empty() {
        inventory::send_inventory_update(world, owner, changes);
    }

    // `destroyControlItem` — the collar is consumed, and with it the pet's
    // identity: the saved row is keyed by that object id. The owner is told
    // (`S1_DISAPPEARED`), then `InventoryUpdate` and `broadcastUserInfo`.
    let collar = pet.collar_object_id;
    let collar_item_id = inventory::item_id_of(world, owner, collar);
    let removed = inventory::remove_inventory_item_change(world, owner, collar, 1);
    if let Some(change) = removed {
        if let Some(item_id) = collar_item_id {
            notify_owner(
                world,
                owner,
                crate::network::server_packets::sm_ids::S1_DISAPPEARED,
                &[crate::network::server_packets::SmParam::ItemName(item_id)],
            );
        }
        inventory::send_inventory_update(world, owner, vec![change]);
        crate::game_loop::space::visibility::refresh_char_info(world, owner);
    }
    world
        .objects
        .get_component_mut::<crate::model::components::summons::PlayerPets>(&owner)
        .map(|p| p.0.remove(&collar));
    let _ = world.db.send(crate::db::DbCommand::DeletePetRow {
        collar_object_id: collar,
    });

    // The owner has no pet any more.
    set_pet_link(world, owner, None);
    send_pet_item_list(world, owner);
}

/// Java `Summon.doDie`'s head and `Playable.doDie`'s effect block: a summon
/// under Noblesse Blessing loses only that buff and is remembered with the
/// rest (`storeEffect(true)`); any other death leaves it remembered with
/// nothing (`storeEffect(false)`). Then the death itself stops its buffs.
pub(crate) fn store_effects_on_death(world: &mut World, summon_oid: i32) {
    use crate::model::skill::effect_flag;
    if !world
        .objects
        .has_component::<crate::model::components::summons::ServitorOf>(&summon_oid)
        || world
            .objects
            .get_component::<crate::model::components::stats::Vitals>(&summon_oid)
            .is_none_or(|v| v.dead)
    {
        return;
    }
    let blessed = crate::game_loop::abnormal::flags_of(world, summon_oid)
        & effect_flag::NOBLESS_BLESSING
        != 0;
    if blessed {
        // `stopEffects(EffectFlag.NOBLESS_BLESSING)`.
        crate::game_loop::skills::effects::expire_buffs_where(world, summon_oid, |_, buff| {
            !buff.passive && buff.effect_flags & effect_flag::NOBLESS_BLESSING != 0
        });
    }
    super::restore::store_effects(world, summon_oid, blessed);
    // `Playable.doDie`: the blessing is already gone, so only Resurrection
    // Special still spares the buffs (`stopEffects(RESURRECTION_SPECIAL)`);
    // otherwise everything but the effects that outlast death stops
    // (`stopAllEffectsExceptThoseThatLastThroughDeath`). What survives is what
    // the decay's `unSummon` → `storeEffect(true)` records next.
    let special = crate::game_loop::abnormal::flags_of(world, summon_oid)
        & effect_flag::RESURRECTION_SPECIAL
        != 0;
    crate::game_loop::skills::effects::expire_buffs_where(world, summon_oid, |world, buff| {
        !buff.passive
            && if special {
                buff.effect_flags & effect_flag::RESURRECTION_SPECIAL != 0
            } else {
                !world
                    .data
                    .skill_data
                    .get(buff.skill_id, buff.skill_level)
                    .is_some_and(|s| s.stay_after_death)
            }
    });
}

/// Java `Summon.doDie`'s tail: every live `Attackable` that can see the dead
/// summon and has it on its aggro list adds that entry's damage and hate to
/// the owner (`addDamageHate(_owner, info.getDamage(), info.getHate())`), so
/// the monsters the summon was tanking turn on its master instead of
/// forgetting the fight.
pub(crate) fn hand_hate_to_owner(world: &mut World, summon_oid: i32) {
    use crate::model::npc::AggroList;
    let Some(owner) = super::owner_of(world, summon_oid) else {
        return;
    };
    let Some(region) = crate::game_loop::space::position::region_cell_of(world, summon_oid) else {
        return;
    };
    let instance = crate::game_loop::helpers::instance_of(world, summon_oid);
    for npc in world.npcs_visible_from(region) {
        if npc == summon_oid || crate::game_loop::helpers::instance_of(world, npc) != instance {
            continue;
        }
        if world
            .objects
            .get_component::<crate::model::components::stats::Vitals>(&npc)
            .is_none_or(|v| v.dead)
        {
            continue;
        }
        let Some(aggro) = world.objects.get_component_mut::<AggroList>(&npc) else {
            continue;
        };
        let Some(info) = aggro.0.get(&summon_oid).copied() else {
            continue;
        };
        let entry = aggro.0.entry(owner).or_default();
        entry.damage += info.damage;
        entry.hate += info.hate;
    }
}

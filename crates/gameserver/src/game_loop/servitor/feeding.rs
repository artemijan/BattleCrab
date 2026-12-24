//! Pet feeding: hunger state, the feed tick, and the give/get/use
//! pet-inventory packets.

use super::PetInfoKind;
use super::equip_pet_item;
use super::notify_owner;
use super::pet_of;
use super::send_pet_info;
use super::sync_pet_row;
use super::unsummon;
use crate::game_loop::character::inventory;
use crate::game_loop::helpers::is_dead;
use crate::game_loop::helpers::send_to_player;
use crate::game_loop::npc::npc_id_of;
use crate::game_loop::skills::item_skills;
use crate::game_loop::time::TICKS_PER_SECOND;
use crate::network::server_packets;
use crate::world::World;
/// Java `Pet.FeedTask`'s fixed period: `scheduleAtFixedRate(..., 10000, 10000)`.
const FEED_TICK_SECS: u64 = 10;

/// Arm the feed chain for a freshly summoned pet (Java `startFeed`).
pub(crate) fn start_feed(world: &mut World, pet_oid: i32) {
    world.scheduler.schedule(
        world.tick + FEED_TICK_SECS * TICKS_PER_SECOND,
        crate::scheduler::ScheduledTask::PetFeedTick { pet_oid },
    );
}

/// Java `Pet.isHungry()` — below `hungryLimit`% of the level's `maxMeal`.
/// A hungry pet is what triggers auto-eating; it is *not* the same as
/// [`is_uncontrollable`].
pub(crate) fn is_hungry(world: &World, pet_oid: i32) -> bool {
    let Some(pet) = world
        .objects
        .get_component::<crate::model::components::summons::PetOf>(&pet_oid)
    else {
        return false;
    };
    let limit = npc_template_id(world, pet_oid)
        .and_then(|id| world.data.pet_data.get(id))
        .map(|t| t.hungry_limit)
        .unwrap_or(0);
    (pet.fed as f64) < (limit as f64 / 100.0) * pet.max_fed as f64
}

/// Java `Pet.isUncontrollable()` — a starving (empty-bar) pet stops obeying.
pub(crate) fn is_uncontrollable(world: &World, pet_oid: i32) -> bool {
    world
        .objects
        .get_component::<crate::model::components::summons::PetOf>(&pet_oid)
        .is_some_and(|p| p.fed <= 0)
}

pub(super) fn npc_template_id(world: &World, oid: i32) -> Option<i32> {
    npc_id_of(world, oid)
}

/// `ExChangeNpcState` states `Pet.setCurrentFed` sends: the starving look
/// when the bar reaches 0, and its removal when the bar leaves 0.
const NPC_STATE_STARVING: i32 = 0x64;
const NPC_STATE_FED: i32 = 0x65;

/// Java `Pet.setCurrentFed(num)`: `ExChangeNpcState` to the owner when the
/// bar reaches or leaves 0, then the value clamped at `getMaxFed()`.
///
/// The hunger penalties are read at use in Java (`Pet.getRunSpeed`,
/// `PetStat.getPAtkSpd`); here they are folded into the stored stats, so a
/// change of the hungry or the starving state recomputes them.
pub(crate) fn set_current_fed(world: &mut World, pet_oid: i32, num: i32) {
    let Some(old_fed) = world
        .objects
        .get_component::<crate::model::components::summons::PetOf>(&pet_oid)
        .map(|p| p.fed)
    else {
        return;
    };
    let was_hungry = is_hungry(world, pet_oid);
    if let Some(owner) = super::owner_of(world, pet_oid) {
        if num <= 0 {
            send_to_player(
                world,
                owner,
                crate::network::enter_world::ex_change_npc_state(pet_oid, NPC_STATE_STARVING),
            );
        } else if old_fed <= 0 {
            send_to_player(
                world,
                owner,
                crate::network::enter_world::ex_change_npc_state(pet_oid, NPC_STATE_FED),
            );
        }
    }
    if let Some(pet) = world
        .objects
        .get_component_mut::<crate::model::components::summons::PetOf>(&pet_oid)
    {
        pet.fed = num.min(pet.max_fed);
    }
    let starving_changed = (old_fed <= 0) != is_uncontrollable(world, pet_oid);
    if starving_changed || was_hungry != is_hungry(world, pet_oid) {
        super::recalculate_pet_stats(world, pet_oid);
    }
    if starving_changed {
        // The halved speed is what other players see the pet move at.
        super::broadcast_summon_info(world, pet_oid, false);
    }
}

/// `effecthandlers/Feed.instant` for a pet: `setCurrentFed(fed + normal * rate)`.
///
/// `setCurrentFed` clamps at `getMaxFed()`, so over-feeding is capped rather
/// than banked — that clamp is why a "feeding restores N" test must measure
/// from a bar with room in it.
pub(crate) fn apply_feed(world: &mut World, pet_oid: i32, normal: i32) {
    let rate = world.cfg.rates.pet_food_rate;
    let Some(fed) = world
        .objects
        .get_component::<crate::model::components::summons::PetOf>(&pet_oid)
        .map(|p| p.fed)
    else {
        return;
    };
    set_current_fed(world, pet_oid, fed + normal * rate);
}

/// The Owl Monk: when it leaves its starving owner it takes `Rnd.get(1, 6)`
/// off their PK count.
const OWL_MONK_NPC_ID: i32 = 16050;

/// Java `Pet.FeedTask.run()` — burn one interval's food, then let the pet eat
/// from its own inventory if it's hungry.
pub(crate) fn handle_feed_tick(world: &mut World, pet_oid: i32) {
    use crate::network::server_packets::{SmParam, sm_ids};

    // "dead or gone → the chain ends", the same contract the life tick uses.
    let Some(pet) = world
        .objects
        .get_component::<crate::model::components::summons::PetOf>(&pet_oid)
        .copied()
    else {
        return;
    };
    if is_dead(world, pet_oid) {
        return;
    }
    let Some(owner) = super::owner_of(world, pet_oid) else {
        return;
    };

    // `_curFed > getFeedConsume() ? fed - consume : 0` — note Java burns the
    // *battle* rate while attacking.
    let (normal_cost, battle_cost) = npc_template_id(world, pet_oid)
        .and_then(|id| world.data.pet_data.get(id))
        .and_then(|t| t.levels.get(&pet.level))
        .map(|l| (l.consume_meal_in_normal, l.consume_meal_in_battle))
        .unwrap_or((0, 0));
    // Java's `isAttackingNow()` — the battle rate applies mid-swing.
    let attacking = world
        .objects
        .get_component::<crate::model::components::combat::AttackState>(&pet_oid)
        .is_some_and(|a| world.tick < a.attack_end_tick);
    let cost = if attacking { battle_cost } else { normal_cost };
    set_current_fed(
        world,
        pet_oid,
        if pet.fed > cost { pet.fed - cost } else { 0 },
    );
    // `broadcastStatusUpdate()`.
    send_pet_info(world, owner, pet_oid, PetInfoKind::Default);

    // A pet at 0 leaves on 30 % of the ticks and otherwise only sulks: it
    // never eats on its own from here.
    if is_uncontrollable(world, pet_oid) {
        if world.roll(100) < 30 {
            if npc_template_id(world, pet_oid) == Some(OWL_MONK_NPC_ID) {
                let forgiven = 1 + world.roll(6);
                if let Some(p) = world
                    .objects
                    .get_component_mut::<crate::model::Player>(&owner)
                {
                    p.pk_kills = (p.pk_kills - forgiven).max(0);
                }
            }
            notify_owner(
                world,
                owner,
                sm_ids::YOUR_PET_IS_TIRED_OF_STARVING_AND_HAS_LEFT_YOU,
                &[],
            );
            // `unSummon(getOwner())` + `stopFeed()`: the chain ends here.
            sync_pet_row(world, owner);
            unsummon(world, pet_oid);
            return;
        }
        notify_owner(
            world,
            owner,
            sm_ids::YOUR_PET_SERVITOR_IS_UNRESPONSIVE_AND_WILL_NOT_OBEY_ANY_ORDERS,
            &[],
        );
        start_feed(world, pet_oid);
        return;
    }

    let foods = npc_template_id(world, pet_oid)
        .and_then(|id| world.data.pet_data.get(id))
        .map(|t| t.food.clone())
        .unwrap_or_default();
    if foods.is_empty() {
        if is_hungry(world, pet_oid) {
            notify_owner(
                world,
                owner,
                sm_ids::YOUR_PET_IS_VERY_HUNGRY_PLEASE_BE_CAREFUL,
                &[],
            );
        }
        start_feed(world, pet_oid);
        return;
    }

    // "Try to find food in pet inventory." — the food lives in the *pet's*
    // inventory, not the owner's.
    let food = world
        .objects
        .get_component::<crate::model::inventory::PetInventory>(&owner)
        .and_then(|pi| foods.iter().copied().find(|&id| pi.0.count_of(id) > 0));

    if let Some(food_id) = food
        && is_hungry(world, pet_oid)
    {
        notify_owner(
            world,
            owner,
            sm_ids::YOUR_PET_WAS_HUNGRY_SO_IT_ATE_S1,
            &[SmParam::ItemName(food_id)],
        );
        // `handler.onItemUse(pet, food, false)` → destroy one, apply the skill.
        eat_food(world, owner, pet_oid, food_id);
        send_pet_item_list(world, owner);
    }

    if is_uncontrollable(world, pet_oid) {
        notify_owner(
            world,
            owner,
            sm_ids::YOUR_PET_IS_STARVING_AND_WILL_NOT_OBEY_UNTIL_IT_GETS_IT_S_FOOD_FEED_YOUR_PET,
            &[],
        );
    }

    start_feed(world, pet_oid);
}

/// `PetItemList` for the owner — the pet's inventory is only ever shown to the
/// player who owns it.
pub(crate) fn send_pet_item_list(world: &World, owner_oid: i32) {
    let Some(pi) = world
        .objects
        .get_component::<crate::model::inventory::PetInventory>(&owner_oid)
    else {
        return;
    };
    let rows = crate::game_loop::items::conditions::pet_owner_rows(world, owner_oid, pi.0.items());
    send_to_player(
        world,
        owner_oid,
        server_packets::pet_item_list(&pi.0, &world.data, &rows),
    );
}

/// `PetInventoryUpdate` for the owner: `Pet.destroyItem`,
/// `destroyItemByItemId` and `transferItem` send what changed in the pet's bag
/// (`Pet.sendPacket` reaches the owner). Nothing goes out when nothing moved,
/// as Java returns before building the packet.
fn send_pet_inventory_update(
    world: &World,
    owner_oid: i32,
    changes: &[crate::model::inventory::ItemChange],
) {
    if changes.is_empty() {
        return;
    }
    let pet_inventory = world
        .objects
        .get_component::<crate::model::inventory::PetInventory>(&owner_oid)
        .map(|pi| &pi.0);
    let rows = crate::game_loop::items::conditions::pet_owner_rows(
        world,
        owner_oid,
        changes
            .iter()
            .map(crate::model::inventory::ItemChange::instance),
    );
    send_to_player(
        world,
        owner_oid,
        crate::network::enter_world::pet_inventory_update_changes(
            &world.data,
            pet_inventory,
            changes,
            &rows,
        ),
    );
}

/// `PetFood.useFood` for a pet: one item is destroyed, the skill's animation
/// is shown and its effects applied, the status is refreshed, and a pet that
/// is still hungry says so.
fn eat_food(world: &mut World, owner: i32, pet_oid: i32, food_id: i32) {
    use crate::network::server_packets::sm_ids;
    // `pet.destroyItem(…)`, which sends the `PetInventoryUpdate`.
    let changes = world
        .objects
        .get_component_mut::<crate::model::inventory::PetInventory>(&owner)
        .map(|pi| pi.0.remove_item(food_id, 1))
        .unwrap_or_default();
    send_pet_inventory_update(world, owner, &changes);
    crate::game_loop::stats::weight::refresh_pet_weight_penalty(world, pet_oid);
    for (skill_id, skill_level) in item_skills(world, food_id) {
        apply_food_skill(world, pet_oid, skill_id, skill_level);
    }
    // `pet.broadcastStatusUpdate()`.
    send_pet_info(world, owner, pet_oid, PetInfoKind::Default);
    if is_hungry(world, pet_oid) {
        notify_owner(
            world,
            owner,
            sm_ids::YOUR_PET_ATE_A_LITTLE_BUT_IS_STILL_HUNGRY,
            &[],
        );
    }
}

/// Run one food skill's effects on the pet. Only `Feed` is meaningful today;
/// going through the skill (rather than hard-coding a bar bump) is what lets a
/// food item that also heals work when those effects land.
fn apply_food_skill(world: &mut World, pet_oid: i32, skill_id: i32, skill_level: i32) {
    let Some(skill) = world.data.skill_data.get(skill_id, skill_level) else {
        return;
    };
    // `pet.broadcastSkillPacket(new MagicSkillUse(pet, pet, skillId,
    // skillLevel, 0, 0), pet)`.
    if let Some(pos) = crate::game_loop::space::position::maybe_position(world, pet_oid) {
        let at = (pet_oid, pos.x, pos.y, pos.z);
        let pkt = server_packets::magic_skill_use_raw(at, at, skill_id, skill_level, 0, 0, None);
        crate::game_loop::net::broadcast::broadcast_from(world, pet_oid, &pkt);
    }
    for effect in skill.effects.clone() {
        if let crate::model::skill::effects::SkillEffect::Feed { normal, .. } = effect {
            apply_feed(world, pet_oid, normal);
        }
    }
}

/// `RequestGiveItemToPet` (0x95) — move an item from the owner's inventory into
/// the pet's. This is how food reaches the pet at all: Java's `PetFood` handler
/// refuses an unmounted *player*, so the owner cannot eat it on the pet's
/// behalf.
pub(crate) fn handle_give_item_to_pet(world: &mut World, client_id: u32, body: &[u8]) {
    use crate::network::server_packets::sm_ids;
    let Some((object_id, amount)) = read_oid_and_count(body) else {
        return;
    };
    let Some(owner) = player_for_client(world, client_id) else {
        return;
    };
    let Some(pet_oid) = pet_of(world, owner) else {
        return;
    };
    if amount <= 0 {
        return;
    }
    if !crate::game_loop::client::flood::gate(
        world,
        client_id,
        crate::config::flood_protector::FloodAction::Transaction,
    ) {
        crate::game_loop::helpers::send_message(
            world,
            client_id,
            "You are giving items to pet too fast.",
        );
        return;
    }
    if crate::game_loop::helpers::has_item_request(world, owner) {
        return;
    }
    let Some((reputation, store_type)) = world
        .objects
        .get_component::<crate::model::Player>(&owner)
        .map(|p| (p.reputation, p.store_type))
    else {
        return;
    };
    if !world.cfg.character.alt_karma_player_can_trade && reputation < 0 {
        return;
    }
    if store_type != 0 {
        crate::game_loop::helpers::send_message(
            world,
            client_id,
            "You cannot give items while trading.",
        );
        return;
    }
    let Some(item) = world
        .objects
        .get_component::<crate::model::inventory::Inventory>(&owner)
        .and_then(|inv| inv.by_object_id(object_id).copied())
    else {
        return;
    };
    if amount > item.count {
        crate::game_loop::moderation::punishment::illegal_action(
            world,
            owner,
            &format!(
                "RequestGiveItemToPet: player {owner} tried to give item with oid {object_id} to pet but has invalid count {amount} item count: {}",
                item.count
            ),
        );
        return;
    }
    if item.is_augmented() {
        return;
    }
    let Some(template) = world.data.item_data.get(item.item_id).cloned() else {
        return;
    };
    if template.is_hero_item()
        || !template.is_dropable()
        || !template.is_destroyable()
        || !crate::game_loop::items::item_lock::is_tradeable(world, &item, &template)
    {
        notify_owner(world, owner, sm_ids::YOUR_PET_CANNOT_CARRY_THIS_ITEM, &[]);
        return;
    }
    if crate::game_loop::helpers::is_dead(world, pet_oid) {
        notify_owner(
            world,
            owner,
            sm_ids::YOUR_PET_IS_DEAD_AND_ANY_ATTEMPT_YOU_MAKE_TO_GIVE_IT_SOMETHING_GOES_UNRECOGNIZED,
            &[],
        );
        return;
    }
    // `PetInventory.validateCapacity(item)` and `validateWeight(item, count)`.
    let Some(pet_load) = world
        .objects
        .get_component::<crate::model::inventory::PetInventory>(&owner)
        .map(|pi| crate::game_loop::stats::weight::total_load(&pi.0, &world.data))
    else {
        return;
    };
    if !crate::game_loop::servitor::pet::pet_inventory_has_room(world, owner, item.item_id) {
        notify_owner(
            world,
            owner,
            sm_ids::YOUR_PET_CANNOT_CARRY_ANY_MORE_ITEMS,
            &[],
        );
        return;
    }
    let weight = amount.saturating_mul(i64::from(template.weight));
    if pet_load + weight > i64::from(crate::game_loop::stats::weight::max_load(world, pet_oid)) {
        notify_owner(
            world,
            owner,
            sm_ids::YOUR_PET_CANNOT_CARRY_ANY_MORE_ITEMS_2,
            &[],
        );
        return;
    }
    // `player.transferItem`: `checkItemManipulation(objectId, count,
    // "transfer")`, then the inventory's transfer, which takes a worn item
    // off first (`Inventory.removeItem`).
    if crate::game_loop::items::item_lock::check_item_manipulation(world, owner, object_id, amount)
        .is_none()
    {
        tracing::warn!("Invalid item transfer request: pet {pet_oid} --> player {owner}");
        return;
    }
    crate::game_loop::items::unequip_if_worn(world, client_id, owner, object_id);
    let Some(change) = inventory::remove_inventory_item_change(world, owner, object_id, amount)
    else {
        return;
    };
    let Some(next_oid) = world.alloc_object_id() else {
        return;
    };
    let World { data, objects, .. } = world;
    if let Some(pi) = objects.get_component_mut::<crate::model::inventory::PetInventory>(&owner) {
        pi.0.insert_moved(&data.item_data, next_oid, &item, amount);
    }
    inventory::send_inventory_update(world, owner, vec![change]);
    send_pet_item_list(world, owner);
    crate::game_loop::stats::weight::refresh_pet_weight_penalty(world, pet_oid);
}

/// `RequestGetItemFromPet` (0x2C) — the reverse transfer. Java's
/// `Pet.transferItem` makes no weight or slot check on the owner.
pub(crate) fn handle_get_item_from_pet(world: &mut World, client_id: u32, body: &[u8]) {
    let Some((object_id, amount)) = read_oid_and_count(body) else {
        return;
    };
    let Some(owner) = player_for_client(world, client_id) else {
        return;
    };
    let Some(pet_oid) = pet_of(world, owner) else {
        return;
    };
    if amount <= 0 {
        return;
    }
    if !crate::game_loop::client::flood::gate(
        world,
        client_id,
        crate::config::flood_protector::FloodAction::Transaction,
    ) {
        crate::game_loop::helpers::send_message(
            world,
            client_id,
            "You get items from pet too fast.",
        );
        return;
    }
    if crate::game_loop::helpers::has_item_request(world, owner) {
        return;
    }
    let Some((item, worn)) = world
        .objects
        .get_component::<crate::model::inventory::PetInventory>(&owner)
        .and_then(|pi| {
            pi.0.by_object_id(object_id)
                .map(|it| (*it, pi.0.paperdoll_slot_of(object_id).is_some()))
        })
    else {
        return;
    };
    if amount > item.count {
        crate::game_loop::moderation::punishment::illegal_action(
            world,
            owner,
            &format!(
                "RequestGetItemFromPet: player {owner} tried to get item with oid {object_id} from pet but has invalid count {amount} item count: {}",
                item.count
            ),
        );
        return;
    }
    // The pet inventory's transfer takes a worn item off first.
    if worn {
        equip_pet_item(world, owner, pet_oid, object_id);
    }
    // `Pet.transferItem`: the pet's stack is modified, or removed when it all
    // left — exactly what `remove_by_object_id` reports.
    let pet_change = world
        .objects
        .get_component_mut::<crate::model::inventory::PetInventory>(&owner)
        .and_then(|pi| pi.0.remove_by_object_id(object_id, amount));
    let Some(next_oid) = world.alloc_object_id() else {
        return;
    };
    let World { data, objects, .. } = world;
    // F131: Java sends the owner an `InventoryUpdate` only when the item
    // merged into a stack they already held, so a new item stays out of the
    // client's bag until the next full list. The port always sends it.
    let changes = objects
        .get_component_mut::<crate::model::inventory::Inventory>(&owner)
        .and_then(|inv| {
            let merged = inv.count_of(item.item_id) > 0
                && data
                    .item_data
                    .get(item.item_id)
                    .is_some_and(|t| t.is_stackable);
            inv.insert_moved(&data.item_data, next_oid, &item, amount);
            if merged {
                inv.first_of_item(item.item_id)
                    .copied()
                    .map(crate::model::inventory::ItemChange::Modified)
            } else {
                inv.by_object_id(next_oid)
                    .copied()
                    .map(crate::model::inventory::ItemChange::Added)
            }
        })
        .into_iter()
        .collect::<Vec<_>>();
    // `transferItem` sends the pet's update ahead of the owner's.
    send_pet_inventory_update(world, owner, pet_change.as_slice());
    inventory::send_inventory_update(world, owner, changes);
    send_pet_item_list(world, owner);
    crate::game_loop::stats::weight::refresh_pet_weight_penalty(world, pet_oid);
}

/// `RequestPetUseItem` (0x94) — the owner clicks an item in the pet's window.
/// Only the `PetFood` handler is ported; anything else is ignored rather than
/// silently consumed.
pub(crate) fn handle_pet_use_item(world: &mut World, client_id: u32, body: &[u8]) {
    use crate::network::server_packets::sm_ids;
    if body.len() < 4 {
        return;
    }
    let object_id = i32::from_le_bytes([body[0], body[1], body[2], body[3]]);
    let Some(owner) = player_for_client(world, client_id) else {
        return;
    };
    let Some(pet_oid) = pet_of(world, owner) else {
        return;
    };
    // `canUseItem()`, after the no-pet return.
    if !crate::game_loop::client::flood::gate(
        world,
        client_id,
        crate::config::flood_protector::FloodAction::UseItem,
    ) {
        return;
    }
    let Some(item_id) = world
        .objects
        .get_component::<crate::model::inventory::PetInventory>(&owner)
        .and_then(|pi| pi.0.by_object_id(object_id).map(|i| i.item_id))
    else {
        return;
    };

    // `if (!item.getTemplate().isForNpc())` — Java's first gate on this
    // packet, and the reason the pet window cannot be used to feed a pet
    // anything at all: 508 items on this dist declare `for_npc`, and nothing
    // else may be handed over.
    if !world.data.item_data.get(item_id).is_some_and(|t| t.for_npc) {
        notify_owner(world, owner, sm_ids::THIS_PET_CANNOT_USE_THIS_ITEM, &[]);
        return;
    }

    // `player.isAlikeDead() || pet.isDead()`.
    if crate::game_loop::helpers::is_alike_dead(world, owner)
        || crate::game_loop::helpers::is_dead(world, pet_oid)
    {
        notify_owner(
            world,
            owner,
            sm_ids::S1_CANNOT_BE_USED_DUE_TO_UNSUITABLE_TERMS,
            &[crate::network::server_packets::SmParam::ItemName(item_id)],
        );
        return;
    }
    // The pet's own stamp: a use still cooling down is dropped silently.
    let reuse = world
        .data
        .item_data
        .get(item_id)
        .map_or(0, |t| t.reuse_delay);
    if reuse > 0 && crate::game_loop::items::item_reuse::remaining_ms(world, pet_oid, object_id) > 0
    {
        return;
    }

    // `if (!item.isEquipped() && !item.getTemplate().checkCondition(pet, pet,
    // true))` — evaluated against the **pet**, which is what makes
    // `categoryType="STRIDER"` on a saddle mean the wearer and not the owner.
    // A failing block answers with `THIS_PET_CANNOT_USE_THIS_ITEM` rather than
    // its own message (`checkCondition`'s `isSummon` arm).
    let worn = world
        .objects
        .get_component::<crate::model::inventory::PetInventory>(&owner)
        .is_some_and(|pi| pi.0.paperdoll_slot_of(object_id).is_some());
    let template = world.data.item_data.get(item_id).cloned();
    if let Some(template) = template.as_ref()
        && !worn
        && !crate::game_loop::items::check_condition(world, pet_oid, template, true)
    {
        return;
    }

    // Java `RequestPetUseItem`: an **equippable** item is worn rather than
    // consumed (`useEquippableItem`), which is how a battle pet gets its
    // armour. 96 pet-armour items ship on this dist.
    if template.as_ref().is_some_and(|t| t.is_equipable()) {
        // `useItem`'s own gate: pet gear is *defined* by carrying conditions,
        // so an equippable item with none is refused outright — the port had
        // been equipping any equippable item the pet window offered.
        if !template
            .as_ref()
            .is_some_and(crate::game_loop::items::is_condition_attached)
        {
            notify_owner(world, owner, sm_ids::THIS_PET_CANNOT_USE_THIS_ITEM, &[]);
            return;
        }
        // `YOUR_PET_TOOK_OFF_S1` / `YOUR_PET_PUT_ON_S1`, ahead of the
        // `PetItemList` the equip sends.
        notify_owner(
            world,
            owner,
            if worn {
                sm_ids::YOUR_PET_TOOK_OFF_S1
            } else {
                sm_ids::YOUR_PET_PUT_ON_S1
            },
            &[crate::network::server_packets::SmParam::ItemName(item_id)],
        );
        equip_pet_item(world, owner, pet_oid, object_id);
        return;
    }

    // The handler, as Java's `useItem` dispatches it for a pet: food, the
    // item-skill family, and the player-only shot handlers, which answer
    // "cannot carry". An item with no handler "cannot use".
    use crate::data::item_data::kinds::ItemHandler;
    match template.as_ref().map(|t| t.handler) {
        Some(ItemHandler::PetFood) => {}
        Some(
            h @ (ItemHandler::ItemSkills | ItemHandler::ItemSkillsTemplate | ItemHandler::Elixir),
        ) => {
            let before = world
                .objects
                .get_component::<crate::model::inventory::PetInventory>(&owner)
                .and_then(|pi| pi.0.by_object_id(object_id).copied());
            if super::pet_items::use_item(world, owner, pet_oid, object_id, h) {
                // The handler's `pet.destroyItem(…, 1)` sends the pet's update.
                let after = world
                    .objects
                    .get_component::<crate::model::inventory::PetInventory>(&owner)
                    .and_then(|pi| pi.0.by_object_id(object_id).copied());
                let change = match (before, after) {
                    (Some(b), None) => Some(crate::model::inventory::ItemChange::Removed(b)),
                    (Some(b), Some(a)) if a.count < b.count => {
                        Some(crate::model::inventory::ItemChange::Modified(a))
                    }
                    _ => None,
                };
                send_pet_inventory_update(world, owner, change.as_slice());
                finish_pet_use(world, owner, pet_oid, object_id, item_id, reuse);
            }
            return;
        }
        Some(ItemHandler::None) | None => {
            notify_owner(world, owner, sm_ids::THIS_PET_CANNOT_USE_THIS_ITEM, &[]);
            return;
        }
        Some(_) => {
            notify_owner(world, owner, sm_ids::YOUR_PET_CANNOT_CARRY_THIS_ITEM, &[]);
            return;
        }
    }

    // `if (playable.isPet() && !canEatFoodId(item.getId()))` → refuse.
    let eats = npc_template_id(world, pet_oid)
        .and_then(|id| world.data.pet_data.get(id))
        .is_some_and(|t| t.food.contains(&item_id));
    if !eats {
        notify_owner(world, owner, sm_ids::THIS_PET_CANNOT_USE_THIS_ITEM, &[]);
        return;
    }

    eat_food(world, owner, pet_oid, item_id);
    finish_pet_use(world, owner, pet_oid, object_id, item_id, reuse);
}

/// `useItem` after a handler answered `true`: the reuse stamp, `PetItemList`
/// and `updateAndBroadcastStatus`.
fn finish_pet_use(
    world: &mut World,
    owner: i32,
    pet_oid: i32,
    object_id: i32,
    item_id: i32,
    reuse: i32,
) {
    // Fixed (F134): Java stamps the owner, while the check above reads the
    // pet, so a pet's item reuse never held. The stamp goes on the pet.
    if reuse > 0 {
        crate::game_loop::items::item_reuse::stamp(
            world,
            pet_oid,
            object_id,
            item_id,
            reuse,
            i64::from(reuse),
        );
    }
    send_pet_item_list(world, owner);
    send_pet_info(world, owner, pet_oid, PetInfoKind::Default);
}

/// `(objectId: i32, count: i64)` — the layout both transfer packets share.
fn read_oid_and_count(body: &[u8]) -> Option<(i32, i64)> {
    if body.len() < 12 {
        return None;
    }
    let oid = i32::from_le_bytes([body[0], body[1], body[2], body[3]]);
    let count = i64::from_le_bytes(body[4..12].try_into().ok()?);
    Some((oid, count))
}

fn player_for_client(world: &World, client_id: u32) -> Option<i32> {
    match world.clients.get(&client_id) {
        Some(crate::session::ClientSession::InGame(s)) => Some(s.player_object_id()),
        _ => None,
    }
}

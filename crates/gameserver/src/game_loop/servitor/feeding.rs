//! Pet feeding: hunger state, the feed tick, and the give/get/use
//! pet-inventory packets.

use super::PetInfoKind;
use super::equip_pet_item;
use super::notify_owner;
use super::pet_of;
use super::send_pet_info;
use super::sync_pet_row;
use super::unsummon_servitor;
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

/// `effecthandlers/Feed.instant` for a pet: `setCurrentFed(fed + normal *
/// rate + feedEffect * (normal / 100))`, where `feedEffect` is the pet's
/// `(int) getValue(FEED_MODIFY, 0)` and `normal / 100` is integer division —
/// so the modifier only counts per whole hundred of `normal`.
///
/// `setCurrentFed` clamps at `getMaxFed()`, so over-feeding is capped rather
/// than banked — that clamp is why a "feeding restores N" test must measure
/// from a bar with room in it.
pub(crate) fn apply_feed(world: &mut World, pet_oid: i32, normal: i32) {
    let rate = world.cfg.rates.pet_food_rate;
    let feed_effect = crate::game_loop::helpers::stat_value(
        world,
        pet_oid,
        crate::model::stats::Stat::FeedModify,
        0.0,
    ) as i32;
    if let Some(pet) = world
        .objects
        .get_component_mut::<crate::model::components::summons::PetOf>(&pet_oid)
    {
        pet.fed = (pet.fed + normal * rate + feed_effect * (normal / 100)).min(pet.max_fed);
    }
}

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
    if let Some(p) = world
        .objects
        .get_component_mut::<crate::model::components::summons::PetOf>(&pet_oid)
    {
        p.fed = if p.fed > cost { p.fed - cost } else { 0 };
    }

    // Auto-eat: the food lives in the *pet's* inventory, not the owner's.
    let food_id = npc_template_id(world, pet_oid)
        .and_then(|id| world.data.pet_data.get(id))
        .map(|t| t.food_item_id)
        .unwrap_or(0);
    let has_food = food_id > 0
        && world
            .objects
            .get_component::<crate::model::inventory::PetInventory>(&owner)
            .is_some_and(|pi| pi.0.count_of(food_id) > 0);

    if is_hungry(world, pet_oid) && has_food {
        // `handler.useItem(pet, food, false)` → destroy one, apply the skill.
        // `Pet.destroyItem` — its own `PetInventoryUpdate`.
        let eaten = world
            .objects
            .get_component_mut::<crate::model::inventory::PetInventory>(&owner)
            .map(|pi| pi.0.remove_item(food_id, 1))
            .unwrap_or_default();
        send_pet_inventory_update(world, owner, &eaten);
        for (skill_id, skill_level) in item_skills(world, food_id) {
            apply_food_skill(world, pet_oid, skill_id, skill_level);
        }
        notify_owner(
            world,
            owner,
            sm_ids::YOUR_PET_WAS_HUNGRY_SO_IT_ATE_S1,
            &[SmParam::ItemName(food_id)],
        );
        send_pet_item_list(world, owner);
        // Still hungry after one helping — Java says so explicitly.
        if is_hungry(world, pet_oid) {
            notify_owner(
                world,
                owner,
                sm_ids::YOUR_PET_ATE_A_LITTLE_BUT_IS_STILL_HUNGRY,
                &[],
            );
        }
    } else if is_uncontrollable(world, pet_oid) {
        // Java `deleteMe` only when the species has *no* food ids at all;
        // otherwise it nags. A starving pet with a defined food item keeps
        // sulking until fed rather than vanishing.
        if food_id == 0 {
            notify_owner(world, owner, sm_ids::THE_PET_IS_NOW_LEAVING, &[]);
            sync_pet_row(world, owner);
            unsummon_servitor(world, owner);
            return;
        }
        notify_owner(world, owner, sm_ids::YOUR_PET_IS_STARVING, &[]);
    } else if is_hungry(world, pet_oid) {
        notify_owner(
            world,
            owner,
            sm_ids::THERE_IS_NOT_MUCH_TIME_REMAINING_UNTIL_THE_PET_LEAVES,
            &[],
        );
    }

    send_pet_info(world, owner, pet_oid, PetInfoKind::Default);
    world.scheduler.schedule(
        world.tick + FEED_TICK_SECS * TICKS_PER_SECOND,
        crate::scheduler::ScheduledTask::PetFeedTick { pet_oid },
    );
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
    send_to_player(
        world,
        owner_oid,
        server_packets::pet_item_list(&pi.0, &world.data),
    );
}

/// `new PetInventoryUpdate(...)` to the owner alone — what `Pet.destroyItem`
/// sends.
pub(crate) fn send_pet_inventory_update(
    world: &World,
    owner_oid: i32,
    changes: &[crate::model::inventory::ItemChange],
) {
    if changes.is_empty() {
        return;
    }
    let inventory = world
        .objects
        .get_component::<crate::model::inventory::PetInventory>(&owner_oid)
        .map(|pi| &pi.0);
    send_to_player(
        world,
        owner_oid,
        crate::network::enter_world::pet_inventory_update(&world.data, inventory, changes),
    );
}

/// `Summon.sendInventoryUpdate(iu)`: the update, `PetItemList`, then
/// `PetSummonInfo(pet, 1)`.
pub(crate) fn send_pet_inventory_changes(
    world: &World,
    owner_oid: i32,
    pet_oid: i32,
    changes: &[crate::model::inventory::ItemChange],
) {
    send_pet_inventory_update(world, owner_oid, changes);
    send_pet_item_list(world, owner_oid);
    send_pet_info(world, owner_oid, pet_oid, PetInfoKind::Default);
}

/// Run one food skill's effects on the pet. Only `Feed` is meaningful today;
/// going through the skill (rather than hard-coding a bar bump) is what lets a
/// food item that also heals work when those effects land.
fn apply_food_skill(world: &mut World, pet_oid: i32, skill_id: i32, skill_level: i32) {
    let Some(skill) = world.data.skill_data.get(skill_id, skill_level) else {
        return;
    };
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
///
/// Java's gates in order (the transaction flood protector runs at
/// dispatch), then `Player.transferItem` into the pet's
/// bag: the owner's update (modified while some is left, removed
/// otherwise) and `PetItemList`.
///
/// `checkItemManipulation` refuses silently: a non-stackable count above 1,
/// the summoned pet's own collar, the ridden mount's collar, and an augmented
/// item mid-cast. (`isProcessingItem` has no state in the port.) Removing a
/// worn item takes it off first, as `Inventory.removeItem` does.
pub(crate) fn handle_give_item_to_pet(world: &mut World, client_id: u32, body: &[u8]) {
    use crate::network::server_packets::sm_ids;
    let Some((object_id, amount)) = read_oid_and_count(body) else {
        return;
    };
    let Some(owner) = player_for_client(world, client_id) else {
        return;
    };
    let Some(pet) = pet_of(world, owner) else {
        return;
    };
    if amount <= 0 {
        return;
    }
    if crate::game_loop::helpers::has_item_request(world, owner) {
        return;
    }
    // Alt game - Karma punishment.
    let reputation = world
        .objects
        .get_component::<crate::model::Player>(&owner)
        .map_or(0, |p| p.reputation);
    if !world.cfg.character.alt_karma_player_can_trade && reputation < 0 {
        return;
    }
    if crate::game_loop::helpers::is_in_store_mode(world, owner) {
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
    let Some(t) = world.data.item_data.get(item.item_id) else {
        return;
    };
    let dropable = item.is_dropable(
        t,
        world.cfg.transmog.enabled,
        world.cfg.character.alt_allow_augment_trade,
        false,
    );
    if t.is_hero_item() || !dropable || !t.is_destroyable() || !t.trade_flags.tradable {
        crate::game_loop::helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::THIS_ITEM_CANNOT_BE_TRANSFERRED_TO_A_GUARDIAN,
        );
        return;
    }
    if is_dead(world, pet) {
        crate::game_loop::helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::YOU_CANNOT_TRANSFER_AN_ITEM_TO_A_DEAD_GUARDIAN,
        );
        return;
    }
    if !super::pet::pet_inventory_has_room(world, owner, item.item_id) {
        crate::game_loop::helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::YOUR_PET_CANNOT_CARRY_ANY_MORE_ITEMS,
        );
        return;
    }
    // `PetInventory.validateWeight(item, count)` against the pet's own load.
    let pet_load = world
        .objects
        .get_component::<crate::model::inventory::PetInventory>(&owner)
        .map_or(0, |pi| {
            crate::game_loop::stats::weight::total_load(&pi.0, &world.data)
        });
    let added_weight = amount * i64::from(t.weight);
    if pet_load + added_weight > i64::from(crate::game_loop::stats::weight::max_load(world, pet)) {
        crate::game_loop::helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::THE_GUARDIAN_S_INVENTORY_IS_FULL,
        );
        return;
    }
    // `checkItemManipulation`.
    let stackable = t.is_stackable;
    let pet_collar = world
        .objects
        .get_component::<crate::model::components::summons::PetOf>(&pet)
        .map_or(0, |p| p.collar_object_id);
    let mount_collar = world
        .objects
        .get_component::<crate::model::Player>(&owner)
        .map_or(0, |p| p.mount_collar_object_id);
    let casting = world
        .objects
        .has_component::<crate::model::components::combat::Casting>(&owner);
    if (amount > 1 && !stackable)
        || object_id == pet_collar
        || object_id == mount_collar
        || (item.is_augmented() && casting)
    {
        tracing::warn!("Invalid item transfer request: pet --> {owner}");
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
        pi.0.add_item(&data.item_data, next_oid, item.item_id, amount);
    }
    inventory::send_inventory_update(world, owner, vec![change]);
    send_pet_item_list(world, owner);
}

/// `RequestGetItemFromPet` (0x2C) — the reverse transfer.
pub(crate) fn handle_get_item_from_pet(world: &mut World, client_id: u32, body: &[u8]) {
    let Some((object_id, amount)) = read_oid_and_count(body) else {
        return;
    };
    let Some(owner) = player_for_client(world, client_id) else {
        return;
    };
    if amount <= 0 || pet_of(world, owner).is_none() {
        return;
    }
    // `if (player.hasItemRequest()) return;`
    if crate::game_loop::helpers::has_item_request(world, owner) {
        return;
    }
    let Some((item_id, held)) = world
        .objects
        .get_component::<crate::model::inventory::PetInventory>(&owner)
        .and_then(|pi| pi.0.by_object_id(object_id).map(|i| (i.item_id, i.count)))
    else {
        return;
    };
    // Java: asking for more than the stack holds punishes.
    if amount > held {
        crate::game_loop::moderation::punishment::illegal_action(
            world,
            owner,
            &format!(
                "RequestGetItemFromPet: player {owner} tried to get item with oid {object_id} from pet but has invalid count {amount} item count: {held}"
            ),
        );
        return;
    }
    let count = amount.min(held);
    // `Pet.transferItem`: the pet's line goes out modified while some is
    // left, removed otherwise.
    let pet_changes: Vec<_> = world
        .objects
        .get_component_mut::<crate::model::inventory::PetInventory>(&owner)
        .and_then(|pi| pi.0.remove_by_object_id(object_id, count))
        .into_iter()
        .collect();
    let Some(next_oid) = world.alloc_object_id() else {
        return;
    };
    // A stack the owner already holds only changes count, and
    // `Pet.transferItem` reports it after the pet's update; a new line is
    // `PlayerInventory.addItem`'s own `InventoryUpdate`, before it.
    let stacks = world
        .data
        .item_data
        .get(item_id)
        .is_some_and(|t| t.is_stackable)
        && world
            .objects
            .get_component::<crate::model::inventory::Inventory>(&owner)
            .is_some_and(|inv| inv.count_of(item_id) > 0);
    let World { data, objects, .. } = world;
    let landed = objects
        .get_component_mut::<crate::model::inventory::Inventory>(&owner)
        .and_then(|inv| {
            let oid = inv.add_item(&data.item_data, next_oid, item_id, count);
            inv.by_object_id(oid).cloned()
        });
    let Some(pet_oid) = pet_of(world, owner) else {
        return;
    };
    match landed {
        Some(item) if stacks => {
            send_pet_inventory_changes(world, owner, pet_oid, &pet_changes);
            inventory::send_inventory_update(
                world,
                owner,
                vec![crate::model::inventory::ItemChange::Modified(item)],
            );
        }
        Some(item) => {
            inventory::send_inventory_update(
                world,
                owner,
                vec![crate::model::inventory::ItemChange::Added(item)],
            );
            send_pet_inventory_changes(world, owner, pet_oid, &pet_changes);
        }
        None => send_pet_inventory_changes(world, owner, pet_oid, &pet_changes),
    }
    // `RequestGetItemFromPet`'s own `PetItemList` after the transfer.
    send_pet_item_list(world, owner);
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

    // `if (player.isAlikeDead() || pet.isDead())`: S1 cannot be used.
    if crate::game_loop::helpers::is_alike_dead(world, owner) || is_dead(world, pet_oid) {
        notify_owner(
            world,
            owner,
            sm_ids::S1_CANNOT_BE_USED_DUE_TO_UNSUITABLE_TERMS,
            &[crate::network::server_packets::SmParam::ItemName(item_id)],
        );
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
        equip_pet_item(world, owner, pet_oid, object_id);
        return;
    }

    // `if (playable.isPet() && !canEatFoodId(item.getId()))` → refuse.
    let eats = npc_template_id(world, pet_oid)
        .and_then(|id| world.data.pet_data.get(id))
        .is_some_and(|t| t.food_item_id == item_id);
    if !eats {
        notify_owner(world, owner, sm_ids::THIS_PET_CANNOT_USE_THIS_ITEM, &[]);
        return;
    }

    // `Pet.destroyItem` — its own `PetInventoryUpdate`.
    let eaten = world
        .objects
        .get_component_mut::<crate::model::inventory::PetInventory>(&owner)
        .map(|pi| pi.0.remove_item(item_id, 1))
        .unwrap_or_default();
    send_pet_inventory_update(world, owner, &eaten);
    for (skill_id, skill_level) in item_skills(world, item_id) {
        apply_food_skill(world, pet_oid, skill_id, skill_level);
    }
    if is_hungry(world, pet_oid) {
        notify_owner(
            world,
            owner,
            sm_ids::YOUR_PET_ATE_A_LITTLE_BUT_IS_STILL_HUNGRY,
            &[],
        );
    }
    // `onItemUse` answered true: Java stamps the **owner**, while its reuse
    // gate above reads the pet's own (always empty) map.
    let reuse_delay = template.as_ref().map_or(0, |t| t.reuse_delay);
    if reuse_delay > 0 {
        crate::game_loop::items::item_reuse::add_stamp(
            world,
            owner,
            object_id,
            item_id,
            reuse_delay,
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

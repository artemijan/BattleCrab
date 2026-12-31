//! Java's item lock: the items an open request holds (`AbstractRequest
//! .isUsing`, `Player.isProcessingItem`), and the two gates every item move
//! runs through, `Player.checkItemManipulation` and
//! `Player.validateItemManipulation`.
//!
//! The requests that hold items, as Java's `isUsing` reads them:
//! - the adena split holds the distributor's adena stack;
//! - an enchant holds its scroll, item and support item;
//! - an attribute enchant holds its stone (Java never sets its item);
//! - the compound window holds its two slots;
//! - the appearance window holds its stone and the borrowed item, once both
//!   are set.
//!
//! Java's `PlayerInventory.removeItem` drops every request using an item
//! that leaves the bag. The inventory notes those ids and
//! [`drop_requests_of_removed`] drops the requests: after each of the
//! player's own packets and once a tick for everyone.

use crate::game_loop::world::World;
use data::item_data::template::ItemTemplate;
use data::item_data::{ADENA_ID, TYPE1_SHIELD_ARMOR, TYPE2_MONEY};
use data::model::components::commerce::{
    CompoundRequest, EnchantItemAttributeRequest, EnchantRequest, ShapeShiftRequest, StoreItem,
};
use data::model::components::social::AdenaDistribution;
use data::model::inventory::{Inventory, ItemInstance, PetInventory};

/// The requests of `player` using `object_id`, as (adena, enchant,
/// attribute, compound, appearance).
fn using(world: &World, player: i32, object_id: i32) -> [bool; 5] {
    let held = |ids: &[i32]| object_id > 0 && ids.contains(&object_id);
    let o = &world.objects;
    [
        o.get_component::<AdenaDistribution>(&player)
            .is_some_and(|r| r.adena_oid == object_id),
        o.get_component::<EnchantRequest>(&player)
            .is_some_and(|r| held(&[r.scroll_oid, r.item_oid, r.support_oid])),
        o.get_component::<EnchantItemAttributeRequest>(&player)
            .is_some_and(|r| held(&[r.stone_oid])),
        o.get_component::<CompoundRequest>(&player)
            .is_some_and(|r| held(&[r.item_one, r.item_two])),
        o.get_component::<ShapeShiftRequest>(&player)
            .is_some_and(|r| r.extract_oid != 0 && held(&[r.stone_oid, r.extract_oid])),
    ]
}

/// Java `Player.isProcessingItem`.
pub(crate) fn is_processing_item(world: &World, player: i32, object_id: i32) -> bool {
    using(world, player, object_id).contains(&true)
}

/// Java `Player.removeRequestsThatProcessesItem`.
pub(crate) fn remove_requests_using(world: &mut World, player: i32, object_id: i32) {
    let [adena, enchant, attribute, compound, appearance] = using(world, player, object_id);
    let o = &mut world.objects;
    if adena {
        o.remove_component::<AdenaDistribution>(&player);
    }
    if enchant {
        o.remove_component::<EnchantRequest>(&player);
    }
    if attribute {
        o.remove_component::<EnchantItemAttributeRequest>(&player);
    }
    if compound {
        o.remove_component::<CompoundRequest>(&player);
    }
    if appearance {
        o.remove_component::<ShapeShiftRequest>(&player);
    }
}

/// The removal half of Java's `PlayerInventory.removeItem` for `player`: the
/// item's panel slot, then the requests using it.
pub(crate) fn drop_requests_of_removed(world: &mut World, player: i32) {
    let Some(removed) = world
        .objects
        .get_component_mut::<Inventory>(&player)
        .filter(|inv| inv.has_removed_objects())
        .map(data::model::inventory::Inventory::take_removed_objects)
    else {
        return;
    };
    for (object_id, item_id) in removed {
        // `removeItemFromShortcut` first, as Java's `removeItem` orders them.
        crate::game_loop::client::shortcuts::remove_item_from_shortcut(
            world, player, object_id, item_id,
        );
        remove_requests_using(world, player, object_id);
    }
}

/// The per-tick pass of [`drop_requests_of_removed`], for removals no packet
/// of the owner made. A pet's bag has no requests; its notes are cleared.
pub(crate) fn drop_requests_of_removed_sweep(world: &mut World) {
    let players: Vec<i32> = world.in_game_player_oids().collect();
    for player in players {
        drop_requests_of_removed(world, player);
    }
    world.objects.for_each_mut::<&mut PetInventory>(|mut inv| {
        if inv.0.has_removed_objects() {
            inv.0.take_removed_objects();
        }
    });
}

/// The summoned pet's collar or the mount's: Java's
/// `(_pet != null && _pet.getControlObjectId() == objectId) ||
/// _mountObjectID == objectId`.
fn is_summon_item(world: &World, player: i32, object_id: i32) -> bool {
    crate::game_loop::servitor::active_pet_collar(world, player) == Some(object_id)
        || world
            .objects
            .get_component::<data::model::Player>(&player)
            .is_some_and(|p| p.mount_collar_object_id == object_id)
}

/// Java `TradeList.validate()`'s line check: `player` still holds the item and
/// may move `count` of it.
pub(crate) fn is_still_offered(world: &World, player: i32, line: &StoreItem) -> bool {
    check_item_manipulation(world, player, line.object_id, line.count)
        .is_some_and(|it| it.count >= 1)
}

/// Java `Player.checkItemManipulation(objectId, count, action)`: the item,
/// if `player` may move `count` of it.
pub(crate) fn check_item_manipulation(
    world: &World,
    player: i32,
    object_id: i32,
    count: i64,
) -> Option<ItemInstance> {
    let item = *world
        .objects
        .get_component::<Inventory>(&player)?
        .by_object_id(object_id)?;
    let stackable = world
        .data
        .item_data
        .get(item.item_id)
        .is_some_and(|t| t.is_stackable);
    if count < 0 || (count > 1 && !stackable) || count > item.count {
        return None;
    }
    if is_summon_item(world, player, object_id) || is_processing_item(world, player, object_id) {
        return None;
    }
    let casting = world
        .objects
        .has_component::<data::model::components::combat::Casting>(&player);
    if item.is_augmented() && casting {
        return None;
    }
    Some(item)
}

/// Whether a packet names one item instance on two lines. The per-line checks
/// all read the untouched stack, so a repeat passes each of them and is then
/// paid out for more than the stack held.
pub(crate) fn names_an_item_twice(object_ids: impl IntoIterator<Item = i32>) -> bool {
    let mut seen = rustc_hash::FxHashSet::default();
    object_ids.into_iter().any(|id| !seen.insert(id))
}

/// Java `Player.validateItemManipulation(objectId, process)`.
pub(crate) fn validate_item_manipulation(world: &World, player: i32, object_id: i32) -> bool {
    let Some(item) = world
        .objects
        .get_component::<Inventory>(&player)
        .and_then(|inv| inv.by_object_id(object_id))
    else {
        return false;
    };
    !is_summon_item(world, player, object_id)
        && !is_processing_item(world, player, object_id)
        && !crate::game_loop::items::cursed_weapon::is_cursed_item(world, item.item_id)
}

/// Java `PlayerInventory.canManipulateWithItemId` on the player's bag: `false`
/// only while a transformation's item block keeps the id from them.
pub(crate) fn can_manipulate(world: &World, player: i32, item_id: i32) -> bool {
    world
        .comp_opt::<Inventory>(player)
        .is_none_or(|inv| inv.can_manipulate_with_item_id(item_id))
}

/// The filter of Java `PlayerInventory.getAvailableItems(allowAdena,
/// allowNonTradeable, …)`: [`is_available`] and the transformation's item
/// block. (`getAvailableItems(TradeList)`, the private store's list, reads
/// `isAvailable` alone.)
pub(crate) fn in_available_items(
    world: &World,
    player: i32,
    item: &ItemInstance,
    template: &ItemTemplate,
    allow_adena: bool,
    allow_non_tradeable: bool,
) -> bool {
    is_available(
        world,
        player,
        item,
        template,
        allow_adena,
        allow_non_tradeable,
    ) && can_manipulate(world, player, item.item_id)
}

/// Java `PlayerInventory.getAvailableItems(true, allowNonTradeable)`: the
/// unequipped items, adena among them, that pass [`in_available_items`].
pub(crate) fn available_items(
    world: &World,
    player: i32,
    allow_non_tradeable: bool,
) -> Vec<(&ItemInstance, &ItemTemplate)> {
    let Some(inv) = world.comp_opt::<Inventory>(player) else {
        return Vec::new();
    };
    inv.unequipped_with_templates(&world.data.item_data)
        .filter(|(it, t)| in_available_items(world, player, it, t, true, allow_non_tradeable))
        .collect()
}

/// Java `Item.isAvailable(player, allowAdena, allowNonTradeable)` for an
/// unequipped item. The casting test is the reverse of Java's (F114): an item
/// is held back only while a cast consumes it.
pub(crate) fn is_available(
    world: &World,
    player: i32,
    item: &ItemInstance,
    template: &ItemTemplate,
    allow_adena: bool,
    allow_non_tradeable: bool,
) -> bool {
    let collar = crate::game_loop::servitor::active_pet_collar(world, player);
    let loaded_collar = world.data.pet_data.is_pet_collar(item.item_id)
        && world
            .objects
            .get_component::<data::model::inventory::PetInventory>(&player)
            .is_some_and(|inv| !inv.0.items().is_empty());
    !template.is_quest_item
        && (template.type2 != TYPE2_MONEY || template.type1 != TYPE1_SHIELD_ARMOR)
        && collar != Some(item.object_id)
        && !is_processing_item(world, player, item.object_id)
        && (allow_adena || item.item_id != ADENA_ID)
        && !consumed_by_cast(world, player, item.item_id)
        && (allow_non_tradeable || (is_tradeable(world, item, template) && !loaded_collar))
}

/// "Cannot discard item that the skill is consuming": the player's running cast
/// spends this item.
pub(crate) fn consumed_by_cast(world: &World, player: i32, item_id: i32) -> bool {
    crate::game_loop::skills::cast::skill_being_cast(world, player)
        .is_some_and(|s| s.item_consume_id == item_id)
}

/// The item gate of Java `TradeList.addItem`:
/// `!(item.isTradeable() || (isGM() && GM_TRADE_RESTRICTED_ITEMS)) ||
/// item.isQuestItem()` — the GM exemption does not reach quest items — then
/// the transformation's item block.
pub(crate) fn may_be_offered(
    world: &World,
    owner: i32,
    item: &ItemInstance,
    template: &ItemTemplate,
) -> bool {
    let gm_exempt = world.cfg.general.gm_trade_restricted_items
        && crate::game_loop::helpers::is_gm(world, owner);
    (is_tradeable(world, item, template) || gm_exempt)
        && !template.is_quest_item
        && can_manipulate(world, owner, item.item_id)
}

/// Java `Item.isTradeable`: the template's flag, refused for an augmented
/// item unless `AltAllowAugmentTrade`.
/// (`getTransmogId()` is 0 with the custom transmog feature off.)
pub(crate) fn is_tradeable(world: &World, item: &ItemInstance, template: &ItemTemplate) -> bool {
    template.is_tradable() && (!item.is_augmented() || world.cfg.character.alt_allow_augment_trade)
}

/// Java `Item.isDropable` for an item `owner` holds: the template's flag;
/// then an augmented item follows `AltAllowAugmentTrade`, and any other item
/// is refused while it has a visual id (`getVisualId() == 0`).
/// (`getTransmogId()` is 0 with the custom transmog feature off.)
pub(crate) fn is_dropable(
    world: &World,
    owner: i32,
    item: &ItemInstance,
    template: &ItemTemplate,
) -> bool {
    if !template.is_dropable() {
        return false;
    }
    if item.is_augmented() {
        return world.cfg.character.alt_allow_augment_trade;
    }
    let race = world
        .objects
        .get_component::<data::model::Player>(&owner)
        .map_or(0, |p| p.race);
    world.data.appearance.visual_id(&item.appearance, race) == 0
}

/// Java `Item.isDestroyable`: the template's flag, refused for an augmented
/// item unless `AltAllowAugmentDestroy`.
pub(crate) fn is_destroyable(world: &World, item: &ItemInstance, template: &ItemTemplate) -> bool {
    template.is_destroyable()
        && (!item.is_augmented() || world.cfg.character.alt_allow_augment_destroy)
}

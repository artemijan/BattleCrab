//! Everything done to an item instance once it exists: the item packet
//! handlers and the equip/paperdoll lifecycle (`equip`, `handlers`), the
//! `EtcItem` "use" dispatch (`etc_item`), shots, and the item systems layered
//! on gear — enchanting, attributes, augments, soul crystals, appearance,
//! sets, item skills, mana and life time, ground items, cursed weapons, the
//! item auction.
//!
//! Engine code: uses the rest of `game_loop` and the lower crates; never
//! names `crate::scripts`.

use crate::game_loop::world::World;
use data::item_data::template::ItemTemplate;
use data::model::inventory::{Inventory, ItemInstance};

pub(crate) mod agathion;
pub(crate) mod alchemy;
pub(crate) mod appearance;
pub(crate) mod armor_sets;
pub(crate) mod attributes;
pub(crate) mod augment;
pub(crate) mod compound;
pub(crate) mod conditions;
pub(crate) mod crystallize;
pub(crate) mod cursed_weapon;
pub(crate) mod delivery;
pub mod enchant;
pub(crate) mod enchant_options;
pub(crate) mod ensoul;
mod equip;
pub(crate) mod etc_item;
pub(crate) mod ground_items;
mod handlers;
pub(crate) mod item_auction;
pub(crate) mod item_lock;
pub(crate) mod item_mana;
pub(crate) mod item_reuse;
pub(crate) mod item_skills;
pub(crate) mod life_time;
pub(crate) mod premium_items;
mod shots;
mod support_boxes;

pub(crate) use conditions::{check_condition, check_item_restriction, is_condition_attached};

pub(crate) use equip::{
    convert_weapon, destroy_item_by_id, destroy_item_by_object_id, destroy_with_message,
    disarm_exit, disarm_start, disarmor_exit, disarmor_start, finish_equip_change,
    finish_equipped_item_destroyed, open_slots, reequip_at_enchant, reequip_with,
    refresh_after_paperdoll_change, refresh_equip_state, reload_equipped_items, send_equip_line,
    send_equip_slot_snapshot, unequip_if_worn, unequip_recording, unequipped_by_removal,
    unwear_hero_items_at_restore, use_equipable_item, use_equippable_item_now,
};
pub(crate) use etc_item::use_etc_item;

pub(crate) use etc_item::use_item_by_object_id;

pub(crate) use handlers::{
    handle_request_destroy_item, handle_request_item_list, handle_request_save_inventory_order,
    handle_request_un_equip_item, handle_use_item, send_item_message,
};
pub(crate) use shots::{
    auto_shots, broadcast_shot_visual, charge_fish_shot, charge_shot, disable_auto_shot,
    disable_auto_shots_all, handle_request_auto_soul_shot, recharge_shots, remove_auto_shot,
    summon_shot_charged, use_beast_shot, weapon_template,
};

/// The item `item_object_id` in `owner`'s inventory, with its template.
fn held_item(
    world: &World,
    owner: i32,
    item_object_id: i32,
) -> Option<(&ItemInstance, &ItemTemplate)> {
    let item = world
        .comp_opt::<Inventory>(owner)?
        .by_object_id(item_object_id)?;
    Some((item, world.data.item_data.get(item.item_id)?))
}

/// `Item.isEquipped()`: whether `item_object_id` sits in a paperdoll slot of
/// `owner`'s inventory.
pub(crate) fn item_is_equipped(world: &World, owner: i32, item_object_id: i32) -> bool {
    world.comp_is::<Inventory>(owner, |inv| inv.paperdoll_slot_of(item_object_id).is_some())
}

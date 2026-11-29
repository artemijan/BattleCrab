//! Gear equip/unequip handlers (`UseItem`, `RequestUnEquipItem`) and the
//! `EtcItem` "use" dispatch (`ExtractableItems` for pack/box items).

pub(crate) mod agathion;
pub(crate) mod appearance;
pub(crate) mod armor_sets;
pub(crate) mod attribute;
pub(crate) mod augment;
pub(crate) mod auto_peel;
pub(crate) mod blessing;
pub(crate) mod compound;
mod conditions;
pub(crate) mod crystallize;
pub(crate) mod cursed_weapon;
pub mod enchant;
pub(crate) mod ensoul;
mod equip;
pub(crate) mod equipment_upgrade;
pub(crate) mod etc_item;
pub(crate) mod ground_items;
mod handlers;
pub(crate) mod item_auction;
pub(crate) mod item_lifetime;
pub(crate) mod item_mana;
pub(crate) mod item_reuse;
pub(crate) mod item_skills;
pub(crate) mod multi_enchant;
pub(crate) mod nickname_emote;
pub(crate) mod penalty_items;
pub(crate) mod prob_lists;
mod shots;
pub(crate) mod variation;

pub(crate) use conditions::{check_condition, check_item_restriction, is_condition_attached};

use equip::{cursed_weapon_blocks_equip, hand_slot_blocked};

pub(crate) use equip::{
    convert_weapon, destroy_item_by_id, destroy_item_by_object_id, disarm_exit, disarm_hands,
    disarm_shield, disarm_start, disarmor_exit, disarmor_start, finish_equip_change,
    finish_equipped_item_destroyed, open_slots, refresh_after_paperdoll_change,
    refresh_equip_state, refresh_worn_item, send_equip_slot_now, unequip_if_worn,
    unequipped_by_removal, use_equipable_item, use_equippable_item,
};
use etc_item::use_etc_item;

pub(crate) use etc_item::{auto_use_item, use_item_handler};

pub(crate) use handlers::{
    handle_request_destroy_item, handle_request_item_list, handle_request_save_inventory_order,
    handle_request_un_equip_item, handle_use_item,
};
pub(crate) use shots::{
    active_ruby, active_sapphire, auto_shots, handle_request_auto_soul_shot, recharge_shots,
    remove_auto_shot, use_shot_item,
};

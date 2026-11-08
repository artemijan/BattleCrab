//! `AdminAugment` — `//augment <item id> <slot> <option id>` stamps one
//! option onto the target's (or the GM's) worn item.
//!
//! Java quirks kept:
//! - The line is `trim().split(" ")`, so a doubled space is an empty part and
//!   fewer than four parts is the usage line.
//! - A non-player target is `INVALID_TARGET`; no target means the GM.
//! - The item is the first worn one with that id, in paperdoll slot order.
//! - The option goes through `OptionData.getOptions`, so an unknown id becomes
//!   no option (id 0).
//! - The slot is compared as the strings `"1"`/`"2"`/`"3"`, and only an option
//!   id above 0 picks a branch. Anything else falls to the "option 3" branch
//!   with no option: an augmented item keeps its first two options and loses
//!   the third, an unaugmented one gets an empty variation (no option at all,
//!   which this port's `is_augmented` reads as unaugmented).
//! - The mineral is 0.
//! - No bonus moves. Java calls `removeAugmentation` (which drops the
//!   variation without removing its bonus) and then `setAugmentation`, which
//!   finds nothing to remove and never applies the new one. So a worn item
//!   keeps the old options' effects and gains none until it is re-equipped.

use super::send_sys_message;
use crate::game_loop::combat::target;
use crate::model::inventory::Inventory;
use crate::network::server_packets::sm_ids;
use crate::world::World;

pub(super) fn admin_augment(world: &mut World, client_id: u32, gm: i32, full: &str) {
    let parts: Vec<&str> = full.trim().split(' ').collect();
    if parts.len() < 4 {
        send_sys_message(
            world,
            client_id,
            "Usage: //augment <item id> <augment slot> <option id>",
        );
        return;
    }
    let t = target::current(world, gm).unwrap_or(gm);
    if !world.objects.has_component::<crate::model::Player>(&t) {
        crate::game_loop::helpers::send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
        return;
    }
    let Ok(item_id) = parts[1].parse::<i32>() else {
        send_sys_message(world, client_id, &format!("No item with id {}", parts[1]));
        return;
    };
    let item = world
        .objects
        .get_component::<Inventory>(&t)
        .and_then(|inv| {
            inv.equipped_object_ids()
                .into_iter()
                .find(|&oid| inv.by_object_id(oid).is_some_and(|i| i.item_id == item_id))
                .map(|oid| (oid, inv.augmentation_of(oid)))
        });
    let Some((item_oid, old)) = item else {
        send_sys_message(
            world,
            client_id,
            &format!("No equipped item with id {}", parts[1]),
        );
        return;
    };
    let Ok(option_id) = parts[3].parse::<i32>() else {
        send_sys_message(world, client_id, &format!("No option with id {}", parts[3]));
        return;
    };
    let slot = |n: &str| if parts[2] == n { option_id } else { 0 };
    let (option1, option2, option3) = (slot("1"), slot("2"), slot("3"));
    // `OptionData.getOptions(id)`, read back through `getOptionNId()`.
    let known = |id: i32| {
        if world.data.options.get(id).is_some() {
            id
        } else {
            0
        }
    };
    let options = match old {
        Some([_, o2, o3]) if option1 > 0 => [known(option1), o2, o3],
        Some([o1, _, o3]) if option2 > 0 => [o1, known(option2), o3],
        Some([o1, o2, _]) => [o1, o2, known(option3)],
        None if option1 > 0 => [known(option1), 0, 0],
        None if option2 > 0 => [0, known(option2), 0],
        None => [0, 0, known(option3)],
    };
    if let Some(inv) = world.objects.get_component_mut::<Inventory>(&t) {
        inv.set_augmentation(item_oid, 0, options);
    }
    crate::game_loop::character::inventory::send_inventory_item_list(world, t);
}

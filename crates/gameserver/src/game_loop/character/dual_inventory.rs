//! The dual inventory (`RequestExDualInventorySwap`, Java's
//! `Player._dualInventorySlot` with its A and B paperdoll sets).
//!
//! Each set holds a paperdoll object id per slot. `useEquippableItem` writes
//! the clicked item into the active set: 0 at its slot when it comes off,
//! its object id where it went on. The swap takes off whatever differs from
//! the set of the slot it is leaving and puts that set's items on through
//! that same equip (Java reads the set before it assigns the new slot).
//!
//! Java quirks kept:
//! - Only the clicked item is recorded; items an equip displaces keep their
//!   place in the set.
//! - The set the swap compares against is the OLD slot's, captured before
//!   the assignment; the equips it runs record into the NEW slot's set.
//! - The swap answers with the requested slot even when nothing changed,
//!   and the item list and `UserInfo` follow only a change.
//!
//! Differences: Java writes the variables at `storeMe`; the port writes them
//! through on every change, which stores the same values. Each slot the swap
//! takes off goes through the shared equip tail, so its refresh packets come
//! per slot rather than only from `setPaperdollItem`.

use crate::game_loop::helpers;
use crate::model::components::player::{DualInventory, PlayerVariables};
use crate::model::inventory::{Inventory, PAPERDOLL_TOTAL_SLOTS};
use crate::network::server_packets as sp;
use crate::world::World;
use commons::network::PacketReader;

/// `PlayerVariables.DUAL_INVENTORY_SLOT`.
const DUAL_INVENTORY_SLOT: &str = "DUAL_INVENTORY_SLOT";
/// `PlayerVariables.DUAL_INVENTORY_SET_A`.
const DUAL_INVENTORY_SET_A: &str = "DUAL_INVENTORY_SET_A";
/// `PlayerVariables.DUAL_INVENTORY_SET_B`.
const DUAL_INVENTORY_SET_B: &str = "DUAL_INVENTORY_SET_B";

/// `Player.restoreDualInventory`, at enter world: the slot, set A (the
/// current paperdoll when unset), set B (empty when unset), then the swap
/// packet.
pub(crate) fn restore(world: &mut World, player: i32) {
    let paperdoll: Vec<i32> = world
        .objects
        .get_component::<Inventory>(&player)
        .map(|inv| {
            (0..PAPERDOLL_TOTAL_SLOTS)
                .map(|i| inv.paperdoll_object_id(crate::model::inventory::PaperdollSlot::ALL[i]))
                .collect()
        })
        .unwrap_or_else(|| vec![0; PAPERDOLL_TOTAL_SLOTS]);
    let Some(vars) = world.objects.get_component_mut::<PlayerVariables>(&player) else {
        return;
    };
    let slot = vars
        .0
        .get(DUAL_INVENTORY_SLOT)
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    let set_a = if vars.0.contains_key(DUAL_INVENTORY_SET_A) {
        vars.get_int_list(DUAL_INVENTORY_SET_A)
    } else {
        vars.set_int_list(DUAL_INVENTORY_SET_A, &paperdoll);
        paperdoll
    };
    let set_b = if vars.0.contains_key(DUAL_INVENTORY_SET_B) {
        vars.get_int_list(DUAL_INVENTORY_SET_B)
    } else {
        let empty = vec![0; PAPERDOLL_TOTAL_SLOTS];
        vars.set_int_list(DUAL_INVENTORY_SET_B, &empty);
        empty
    };
    world
        .objects
        .add_components(&player, DualInventory { slot, set_a, set_b });
    helpers::send_to_player(world, player, sp::ex_dual_inventory_swap(slot));
}

/// `useEquippableItem`'s `getDualInventorySet().set(slot, objectId)`.
pub(crate) fn record(world: &mut World, player: i32, slot: usize, object_id: i32) {
    let Some(d) = world.objects.get_component_mut::<DualInventory>(&player) else {
        return;
    };
    let set = if d.slot == 0 {
        &mut d.set_a
    } else {
        &mut d.set_b
    };
    if let Some(entry) = set.get_mut(slot) {
        *entry = object_id;
    }
    store(world, player);
}

/// `storeDualInventory`.
fn store(world: &mut World, player: i32) {
    let Some(d) = world
        .objects
        .get_component::<DualInventory>(&player)
        .cloned()
    else {
        return;
    };
    if let Some(vars) = world.objects.get_component_mut::<PlayerVariables>(&player) {
        vars.0
            .insert(DUAL_INVENTORY_SLOT.to_string(), d.slot.to_string());
        vars.set_int_list(DUAL_INVENTORY_SET_A, &d.set_a);
        vars.set_int_list(DUAL_INVENTORY_SET_B, &d.set_b);
    }
}

/// `Player.getDualInventorySlotPresetId`: 0 before the restore.
pub(crate) fn slot_of(world: &World, player: i32) -> i32 {
    world
        .objects
        .get_component::<DualInventory>(&player)
        .map_or(0, |d| d.slot)
}

/// `RequestExDualInventorySwap`: a 0 byte is set A, anything else B.
pub(crate) fn handle_swap(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(b) = PacketReader::new(body).read_u8() else {
        return;
    };
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    set_slot(world, client_id, player, i32::from(b != 0));
}

/// `Player.setDualInventorySlot`.
fn set_slot(world: &mut World, client_id: u32, player: i32, slot: i32) {
    let Some(d) = world.objects.get_component_mut::<DualInventory>(&player) else {
        return;
    };
    // Java reads `getDualInventorySet()` *before* it assigns the new slot, so
    // the loop below compares the paperdoll against the OLD slot's set.
    let old_set = if d.slot == 0 {
        d.set_a.clone()
    } else {
        d.set_b.clone()
    };
    d.slot = slot;
    store(world, player);
    let mut changed = false;
    for i in 0..PAPERDOLL_TOTAL_SLOTS {
        let existing = world
            .objects
            .get_component::<Inventory>(&player)
            .map_or(0, |inv| {
                inv.paperdoll_object_id(crate::model::inventory::PaperdollSlot::ALL[i])
            });
        let wanted = old_set.get(i).copied().unwrap_or(0);
        if existing == wanted {
            continue;
        }
        changed = true;
        if existing > 0 {
            crate::game_loop::items::unequip_if_worn(world, client_id, player, existing);
        }
        if wanted > 0
            && world
                .objects
                .get_component::<Inventory>(&player)
                .is_some_and(|inv| inv.by_object_id(wanted).is_some())
        {
            crate::game_loop::items::use_equippable_item(world, client_id, player, wanted);
        }
    }
    helpers::send_to_client(world, client_id, sp::ex_dual_inventory_swap(slot));
    if changed {
        crate::game_loop::character::inventory::send_inventory_item_list(world, player);
        crate::game_loop::character::player_info::broadcast_user_info(world, player);
    }
}

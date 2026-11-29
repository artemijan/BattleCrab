//! The dual inventory: restore at enter world, the equip record, and the
//! A/B swap (`RequestExDualInventorySwap`).

use super::*;
use crate::model::components::player::{DualInventory, PlayerVariables};

const PLAYER: i32 = 9852;
const SWORD: i32 = 69;

fn dual_world() -> (World, UnboundedReceiver<bytes::Bytes>, i32) {
    let (mut world, ..) = admin_world();
    world.data.item_data = dist::items_owned();
    world.id_pool = 0x4400_0000..0x4400_0100;
    let mut rx = ingame_player_access(&mut world, 1, PLAYER, 0);
    world
        .objects
        .add_components(&PLAYER, PlayerVariables::default());
    let sword = inventory::add_inventory_item(&mut world, PLAYER, SWORD, 1).unwrap()[0];
    items::handle_use_item(&mut world, 1, &use_item_body(sword));
    drain(&mut rx);
    (world, rx, sword)
}

fn swap(world: &mut World, slot: u8) {
    on_packet(
        world,
        1,
        ex_packet(cp::ex_opcodes::EX_DUAL_INVENTORY_SWAP, &[slot]),
    );
}

fn worn(world: &World, oid: i32) -> bool {
    world
        .objects
        .get_component::<Inventory>(&PLAYER)
        .is_some_and(|inv| inv.paperdoll_slot_of(oid).is_some())
}

fn var(world: &World, key: &str) -> Option<String> {
    world
        .objects
        .get_component::<PlayerVariables>(&PLAYER)
        .and_then(|v| v.0.get(key).cloned())
}

/// Restore takes the worn paperdoll as set A, an empty set B, stores both
/// and answers slot 0.
#[test]
fn restore_takes_the_paperdoll_as_set_a() {
    let (mut world, mut rx, sword) = dual_world();
    crate::game_loop::character::dual_inventory::restore(&mut world, PLAYER);
    let d = world
        .objects
        .get_component::<DualInventory>(&PLAYER)
        .unwrap();
    assert_eq!(d.set_a.len(), 59);
    assert_eq!(d.set_a[5], sword, "right hand");
    assert!(d.set_b.iter().all(|&o| o == 0));
    assert!(
        var(&world, "DUAL_INVENTORY_SET_A")
            .unwrap()
            .contains(&sword.to_string())
    );
    let out = drain(&mut rx);
    let p = out.iter().find(|p| is_ex(p, 0x336)).unwrap();
    assert_eq!(&p[3..6], &[0, 1, 1]);
}

/// Java compares the paperdoll with the set of the slot it is LEAVING, so a
/// swap right after the restore changes nothing but the slot; equipping in B
/// then records there only, and swapping back is a no-op again.
#[test]
fn the_swap_compares_against_the_old_slots_set() {
    let (mut world, mut rx, sword) = dual_world();
    crate::game_loop::character::dual_inventory::restore(&mut world, PLAYER);
    drain(&mut rx);
    swap(&mut world, 1);
    assert!(worn(&world, sword), "the old set matches the paperdoll");
    let out = drain(&mut rx);
    assert!(out.iter().any(|p| is_ex(p, 0x336) && p[3] == 1));
    assert_eq!(var(&world, "DUAL_INVENTORY_SLOT").as_deref(), Some("1"));

    let other = inventory::add_inventory_item(&mut world, PLAYER, SWORD, 1).unwrap()[0];
    items::handle_use_item(&mut world, 1, &use_item_body(other));
    {
        let d = world
            .objects
            .get_component::<DualInventory>(&PLAYER)
            .unwrap();
        assert_eq!(d.set_b[5], other);
        assert_eq!(d.set_a[5], sword, "A untouched");
    }

    swap(&mut world, 0);
    assert!(
        worn(&world, other),
        "B's set matches the paperdoll: no change"
    );
    assert!(!worn(&world, sword));
}

/// Taking an item off by hand writes 0 into the active set.
#[test]
fn taking_an_item_off_clears_its_slot() {
    let (mut world, _rx, sword) = dual_world();
    crate::game_loop::character::dual_inventory::restore(&mut world, PLAYER);
    items::handle_use_item(&mut world, 1, &use_item_body(sword));
    assert!(!worn(&world, sword));
    let d = world
        .objects
        .get_component::<DualInventory>(&PLAYER)
        .unwrap();
    assert_eq!(d.set_a[5], 0);
}

/// Before the restore there are no sets: the swap does nothing.
#[test]
fn no_swap_before_the_restore() {
    let (mut world, mut rx, sword) = dual_world();
    swap(&mut world, 1);
    assert!(worn(&world, sword));
    assert!(drain(&mut rx).iter().all(|p| !is_ex(p, 0x336)));
}

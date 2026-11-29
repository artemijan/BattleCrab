//! Time-limited items (`Item._time`, `endOfLife`, `ItemLifeTimeTaskManager`).

use super::*;
use crate::game_loop::items::item_lifetime;
use crate::model::inventory::{ItemChange, Warehouse};

const PLAYER: i32 = 9861;
/// Santa Hat: worn, `time` 20160 minutes, not tradable.
const HAT: i32 = 20900;
/// Talisman of Darkness Box - P. Atk.: stackable, tradable, 60 minutes.
const BOX: i32 = 49717;
const SWORD: i32 = 69;

fn life_world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = admin_world();
    world.data.item_data = dist::items_owned();
    world.id_pool = 0x4800_0000..0x4800_0100;
    let mut rx = ingame_player_access(&mut world, 1, PLAYER, 0);
    drain(&mut rx);
    (world, rx)
}

fn item(world: &World, oid: i32) -> Option<crate::model::inventory::ItemInstance> {
    world
        .objects
        .get_component::<Inventory>(&PLAYER)
        .and_then(|inv| inv.by_object_id(oid).copied())
}

fn time_field(world: &World, oid: i32) -> i32 {
    let it = item(world, oid).unwrap();
    let t = world.data.item_data.get(it.item_id).unwrap();
    let mut w = commons::network::PacketWriter::new();
    crate::network::enter_world::write_item_entry(&mut w, &it, t, false);
    let b = w.into_bytes();
    i32::from_le_bytes(b[38..42].try_into().unwrap())
}

/// A new item expires its template's minutes from now; the item packets
/// write the remaining seconds, and -9999 for a permanent item.
#[test]
fn a_new_item_is_stamped_and_shows_its_seconds() {
    let (mut world, _rx) = life_world();
    let before = commons::util::now_millis();
    let hat = inventory::add_inventory_item(&mut world, PLAYER, HAT, 1).unwrap()[0];
    let sword = inventory::add_inventory_item(&mut world, PLAYER, SWORD, 1).unwrap()[0];
    let time = item(&world, hat).unwrap().time;
    assert!(
        time >= before + 20160 * 60_000 && time <= commons::util::now_millis() + 20160 * 60_000
    );
    assert_eq!(item(&world, sword).unwrap().time, -1);
    let left = time_field(&world, hat);
    assert!((20160 * 60 - 5..=20160 * 60).contains(&left), "{left}");
    assert_eq!(time_field(&world, sword), -9999);
}

/// Past its time, the sweep takes a worn item off and destroys it.
#[test]
fn the_sweep_ends_a_worn_item() {
    let (mut world, mut rx) = life_world();
    let hat = inventory::add_inventory_item(&mut world, PLAYER, HAT, 1).unwrap()[0];
    items::handle_use_item(&mut world, 1, &use_item_body(hat));
    let inv = world.objects.get_component::<Inventory>(&PLAYER).unwrap();
    assert!(inv.paperdoll_slot_of(hat).is_some());
    let time = item(&world, hat).unwrap().time;
    drain(&mut rx);

    // `now > time`: the very millisecond is not yet past.
    item_lifetime::sweep(&mut world, time);
    assert!(item(&world, hat).is_some());

    item_lifetime::sweep(&mut world, time + 1);
    assert!(item(&world, hat).is_none());
    assert!(has_sm(
        &drain(&mut rx),
        server_packets::sm_ids::S1_HAS_EXPIRED
    ));
}

/// At enter world an expired item ends at once, the warehouse's too.
#[test]
fn enter_world_ends_the_expired_items() {
    let (mut world, mut rx) = life_world();
    let hat = inventory::add_inventory_item(&mut world, PLAYER, HAT, 1).unwrap()[0];
    let time = item(&world, hat).unwrap().time;
    let mut wh = Warehouse::default();
    wh.0.add_item(&world.data.item_data, 0x4800_00F0, HAT, 1);
    world.objects.add_components(&PLAYER, wh);
    drain(&mut rx);

    world.forced_now_millis = Some(time - 1);
    item_lifetime::on_enter_world(&mut world, 1, PLAYER);
    assert!(item(&world, hat).is_some());

    // `time - now <= 0`.
    world.forced_now_millis = Some(time + 60_000);
    item_lifetime::on_enter_world(&mut world, 1, PLAYER);
    assert!(item(&world, hat).is_none());
    let wh = world.objects.get_component::<Warehouse>(&PLAYER).unwrap();
    assert!(wh.0.items().is_empty());
    let out = drain(&mut rx);
    let expired = out.iter().filter(|p| {
        p[0] == server_packets::opcodes::SYSTEM_MESSAGE
            && sm_id(p) == server_packets::sm_ids::S1_HAS_EXPIRED
    });
    assert_eq!(expired.count(), 2);
}

/// A whole item changing hands keeps its expiry; a split stack is new.
#[test]
fn a_traded_item_keeps_its_time() {
    let (mut world, _rx) = life_world();
    let _other = ingame_player(&mut world, 2, 9862, 0, 0, 0);
    let boxes = inventory::add_inventory_item(&mut world, PLAYER, BOX, 3).unwrap()[0];
    let time = item(&world, boxes).unwrap().time;
    let mut taken = world
        .objects
        .get_component_mut::<Inventory>(&PLAYER)
        .and_then(|inv| inv.remove_by_object_id(boxes, 3));
    // An older stamp than any new one could be.
    let Some(ItemChange::Removed(whole)) = taken.as_mut() else {
        panic!("the whole stack left");
    };
    whole.time = time - 1_000_000;
    inventory::give_transferred_item(&mut world, 9862, taken.as_ref(), BOX, 3, 0);
    let got = *world
        .objects
        .get_component::<Inventory>(&9862)
        .unwrap()
        .first_of_item(BOX)
        .unwrap();
    assert_eq!(got.time, time - 1_000_000);
    assert_eq!(got.count, 3);
}

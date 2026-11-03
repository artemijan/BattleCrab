//! The collection window: registering items, completion and its option, the
//! favourites and the login info.

use super::*;
use crate::game_loop::character::collections;
use crate::model::components::player::PlayerCollections;
use crate::network::server_packets::opcodes;

const PLAYER: i32 = 4001;
/// "Bone Snatcher II": Bone Breastplate (or a sealed mark) in slot 0, Relic
/// of the Saints (or a sealed mark) in slot 1; complete at 2, option 39032.
const BONE_II: i32 = 2;
const BONE_BREASTPLATE: i32 = 24;
const RELIC_OF_THE_SAINTS: i32 = 310;
/// "Bone Snatcher I": three slots, complete at 3.
const BONE_I: i32 = 1;
const SEALED_MARK: i32 = 103153;

fn collection_world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = test_world();
    world.data = dist::game_data_owned();
    world.id_pool = 0x2000_0000..0x2000_1000;
    let rx = ingame_player(&mut world, 1, PLAYER, 78000, 148000, -3500);
    (world, rx)
}

fn register_body(collection_id: i16, index: i32, item_oid: i32) -> Vec<u8> {
    let mut body = collection_id.to_le_bytes().to_vec();
    body.extend(index.to_le_bytes());
    body.extend(item_oid.to_le_bytes());
    body
}

/// Register, then read `ExCollectionRegister`'s success byte.
fn register(
    world: &mut World,
    rx: &mut UnboundedReceiver<bytes::Bytes>,
    collection_id: i32,
    index: i32,
    item_oid: i32,
) -> Option<bool> {
    drain(rx);
    collections::handle_register(
        world,
        1,
        &register_body(collection_id as i16, index, item_oid),
    );
    find_ex_opcode(rx, opcodes::EX_COLLECTION_REGISTER).map(|pkt| pkt[5] == 1)
}

fn entries(world: &World) -> Vec<(i32, i32, i32)> {
    world
        .objects
        .get_component::<PlayerCollections>(&PLAYER)
        .unwrap()
        .entries
        .iter()
        .map(|e| (e.collection_id, e.item_id, e.index))
        .collect()
}

fn has_option(world: &World, option_id: i32) -> bool {
    crate::game_loop::skills::effects::buffs_snapshot(world, PLAYER, |b| Some(b.skill_id))
        .contains(&(-1_000_000 - option_id))
}

fn count(world: &World, item_id: i32) -> i64 {
    crate::game_loop::character::inventory::count_of(world, PLAYER, item_id)
}

#[test]
fn registering_takes_the_item_and_completion_applies_the_option() {
    let (mut world, mut rx) = collection_world();
    give_item(&mut world, PLAYER, 0x7300_0001, BONE_BREASTPLATE, 1);
    give_item(&mut world, PLAYER, 0x7300_0002, RELIC_OF_THE_SAINTS, 1);
    assert_eq!(
        register(&mut world, &mut rx, BONE_II, 0, 0x7300_0001),
        Some(true)
    );
    assert_eq!(count(&world, BONE_BREASTPLATE), 0);
    assert_eq!(entries(&world), [(BONE_II, BONE_BREASTPLATE, 0)]);
    assert!(!has_option(&world, 39032));

    assert_eq!(
        register(&mut world, &mut rx, BONE_II, 1, 0x7300_0002),
        Some(true)
    );
    assert_eq!(count(&world, RELIC_OF_THE_SAINTS), 0);
    drain(&mut rx);
    assert!(has_option(&world, 39032));
}

#[test]
fn the_completion_sends_its_packet_and_message() {
    let (mut world, mut rx) = collection_world();
    give_item(&mut world, PLAYER, 0x7300_0001, SEALED_MARK, 2);
    assert_eq!(
        register(&mut world, &mut rx, BONE_II, 0, 0x7300_0001),
        Some(true)
    );
    drain(&mut rx);
    collections::handle_register(
        &mut world,
        1,
        &register_body(BONE_II as i16, 1, 0x7300_0001),
    );
    let complete = find_ex_opcode(&mut rx, opcodes::EX_COLLECTION_COMPLETE).expect("complete");
    assert_eq!(i16::from_le_bytes(complete[3..5].try_into().unwrap()), 2);
    assert_eq!(count(&world, SEALED_MARK), 0);
}

#[test]
fn only_the_first_entry_guards_its_slot() {
    let (mut world, mut rx) = collection_world();
    give_item(&mut world, PLAYER, 0x7300_0001, SEALED_MARK, 4);
    assert_eq!(
        register(&mut world, &mut rx, BONE_I, 0, 0x7300_0001),
        Some(true)
    );
    // Slot 0 again: the first entry's slot, refused.
    assert_eq!(
        register(&mut world, &mut rx, BONE_I, 0, 0x7300_0001),
        Some(false)
    );
    assert_eq!(count(&world, SEALED_MARK), 3);
    // Slot 1 twice: only the first entry is looked at, so both count.
    assert_eq!(
        register(&mut world, &mut rx, BONE_I, 1, 0x7300_0001),
        Some(true)
    );
    assert!(!has_option(&world, 39031));
    assert_eq!(
        register(&mut world, &mut rx, BONE_I, 1, 0x7300_0001),
        Some(true)
    );
    assert!(has_option(&world, 39031), "three entries complete it");
    assert_eq!(count(&world, SEALED_MARK), 1);
}

#[test]
fn an_item_the_collection_does_not_take_stays() {
    let (mut world, mut rx) = collection_world();
    give_item(&mut world, PLAYER, 0x7300_0001, RELIC_OF_THE_SAINTS, 1);
    assert_eq!(register(&mut world, &mut rx, BONE_I, 0, 0x7300_0001), None);
    assert_eq!(register(&mut world, &mut rx, 9999, 0, 0x7300_0001), None);
    assert_eq!(register(&mut world, &mut rx, BONE_II, 0, 0x7300_0099), None);
    assert_eq!(count(&world, RELIC_OF_THE_SAINTS), 1);
    assert!(entries(&world).is_empty());
}

#[test]
fn the_login_info_lists_the_category_and_the_favourites() {
    let (mut world, mut rx) = collection_world();
    give_item(&mut world, PLAYER, 0x7300_0001, BONE_BREASTPLATE, 1);
    assert_eq!(
        register(&mut world, &mut rx, BONE_II, 0, 0x7300_0001),
        Some(true)
    );
    for (is_add, id) in [(1u8, 5i16), (1, 7), (0, 5)] {
        let mut body = vec![is_add];
        body.extend(id.to_le_bytes());
        collections::handle_update_favorite(&mut world, 1, &body);
    }
    let held = world
        .objects
        .get_component::<PlayerCollections>(&PLAYER)
        .unwrap()
        .clone();
    assert_eq!(held.favorites, [7]);

    let pkt = collections::info_packet(&world, &held, 2);
    let mut expected = vec![0xFE];
    expected.extend(opcodes::EX_COLLECTION_INFO.to_le_bytes());
    expected.extend(1i32.to_le_bytes()); // one collection
    expected.extend(1i32.to_le_bytes()); // one slot
    expected.push(0); // index
    expected.extend(BONE_BREASTPLATE.to_le_bytes());
    expected.extend([0, 0, 0]); // enchant, bless, bless condition
    expected.extend(1i32.to_le_bytes());
    expected.extend((BONE_II as i16).to_le_bytes());
    expected.extend(1i32.to_le_bytes()); // one favourite
    expected.extend(7i16.to_le_bytes());
    expected.extend(0i32.to_le_bytes()); // rewards
    expected.push(2);
    expected.extend(0i16.to_le_bytes());
    assert_eq!(pkt, expected);

    let other = collections::info_packet(&world, &held, 3);
    assert_eq!(i32::from_le_bytes(other[3..7].try_into().unwrap()), 0);
}

#[test]
fn the_list_answers_once_until_the_window_closes() {
    let (mut world, mut rx) = collection_world();
    drain(&mut rx);
    collections::handle_list(&mut world, 1, &[2]);
    assert!(find_ex_opcode(&mut rx, opcodes::EX_COLLECTION_LIST).is_some());
    collections::handle_list(&mut world, 1, &[2]);
    assert!(find_ex_opcode(&mut rx, opcodes::EX_COLLECTION_LIST).is_none());
    collections::handle_close_ui(&mut world, 1);
    collections::handle_list(&mut world, 1, &[3]);
    assert!(find_ex_opcode(&mut rx, opcodes::EX_COLLECTION_LIST).is_some());
}

#[test]
fn the_login_restore_applies_completed_collections() {
    let (mut world, ..) = collection_world();
    world
        .objects
        .get_component_mut::<PlayerCollections>(&PLAYER)
        .unwrap()
        .entries = [(BONE_II, 0), (BONE_II, 1), (BONE_I, 0)]
        .map(
            |(collection_id, index)| crate::model::components::player::CollectionEntry {
                collection_id,
                item_id: SEALED_MARK,
                index,
            },
        )
        .to_vec();
    collections::apply_bonuses(&mut world, PLAYER);
    assert!(has_option(&world, 39032));
    assert!(!has_option(&world, 39031));
}

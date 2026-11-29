//! Appearance stones: the window, the target and extraction checks, the
//! fixed, normal and restore changes, the cancel, and the look's effects.

use super::worn_skills::gear;
use super::*;
use crate::data::appearance_data::{
    AppearanceHolder, AppearanceStone, AppearanceTargetType, AppearanceType, HandType,
};
use crate::data::item_data::kinds::{CrystalType, ItemHandler, ItemKind, WeaponType};
use crate::data::item_data::template::ItemTemplate;
use crate::data::item_data::{ADENA_ID, SLOT_R_HAND};
use crate::model::components::commerce::{EnchantRequest, ShapeShiftRequest};
use crate::model::inventory::Inventory;
use crate::network::client_packets::ex_opcodes as exop;
use crate::network::server_packets::{opcodes, sm_ids};

const P: i32 = 8970;
const CID: u32 = 1;

const RESTORE: i32 = 94041;
const FIXED: i32 = 94042;
const NORMAL: i32 = 93001;
const SWORD: i32 = 93002;
const OTHER_SWORD: i32 = 93003;
const HIGH_SWORD: i32 = 93004;
const RAPIER: i32 = 93005;
const PLAIN: i32 = 93006;
const LOOK: i32 = 94026;

fn world() -> (World, db::CmdRx, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, _tx, db_rx, _link) = test_world();
    world.id_pool = 0x4A00_0000..0x4A00_0200;
    let items = &mut world.data.item_data;
    items.insert_for_test(ItemTemplate {
        is_stackable: true,
        ..gear(ADENA_ID, ItemKind::Etc, 0)
    });
    for id in [RESTORE, FIXED, NORMAL] {
        items.insert_for_test(ItemTemplate {
            handler: ItemHandler::Appearance,
            is_stackable: true,
            ..gear(id, ItemKind::Etc, 0)
        });
    }
    let weapon = |id, crystal, appearanceable| ItemTemplate {
        crystal_type: crystal,
        is_appearanceable: appearanceable,
        ..gear(id, ItemKind::Weapon, SLOT_R_HAND)
    };
    items.insert_for_test(weapon(SWORD, CrystalType::C, true));
    items.insert_for_test(weapon(OTHER_SWORD, CrystalType::D, true));
    items.insert_for_test(weapon(HIGH_SWORD, CrystalType::A, true));
    items.insert_for_test(weapon(RAPIER, CrystalType::C, true));
    items.insert_for_test(weapon(PLAIN, CrystalType::C, false));
    for id in [SWORD, OTHER_SWORD, HIGH_SWORD, PLAIN] {
        items.set_weapon_type_for_test(id, WeaponType::Sword);
    }
    items.set_weapon_type_for_test(RAPIER, WeaponType::Rapier);
    let grades = vec![
        CrystalType::D,
        CrystalType::C,
        CrystalType::B,
        CrystalType::A,
    ];
    let stones = &mut world.data.appearance.stones;
    stones.insert(
        RESTORE,
        AppearanceStone {
            id: RESTORE,
            kind: AppearanceType::Restore,
            target_types: vec![AppearanceTargetType::Weapon, AppearanceTargetType::Armor],
            crystal_types: grades.clone(),
            ..Default::default()
        },
    );
    stones.insert(
        FIXED,
        AppearanceStone {
            id: FIXED,
            kind: AppearanceType::Fixed,
            target_types: vec![AppearanceTargetType::Weapon],
            crystal_types: grades.clone(),
            visuals: vec![AppearanceHolder {
                visual_id: LOOK,
                weapon_type: WeaponType::Sword,
                hand_type: HandType::OneHanded,
                ..Default::default()
            }],
            ..Default::default()
        },
    );
    stones.insert(
        NORMAL,
        AppearanceStone {
            id: NORMAL,
            kind: AppearanceType::Normal,
            cost: 100,
            target_types: vec![AppearanceTargetType::Weapon],
            crystal_types: grades,
            ..Default::default()
        },
    );
    let rx = ingame_player(&mut world, CID, P, 0, 0, 0);
    (world, db_rx, rx)
}

fn give(world: &mut World, item_id: i32, count: i64) -> i32 {
    inventory::add_inventory_item(world, P, item_id, count).unwrap()[0]
}

fn ex_ints(pkt: &[u8]) -> Vec<i32> {
    pkt[3..]
        .as_chunks::<4>()
        .0
        .iter()
        .map(|&c| i32::from_le_bytes(c))
        .collect()
}

fn ex_of(pkts: &[Vec<u8>], opcode: i16) -> Vec<Vec<u8>> {
    pkts.iter().filter(|p| is_ex(p, opcode)).cloned().collect()
}

fn send_ints(world: &mut World, sub: u16, ints: &[i32]) {
    let body: Vec<u8> = ints.iter().flat_map(|v| v.to_le_bytes()).collect();
    on_packet(world, CID, ex_packet(sub, &body));
}

fn look(world: &World, oid: i32) -> (i32, i32) {
    world
        .objects
        .get_component::<Inventory>(&P)
        .and_then(|inv| inv.by_object_id(oid))
        .map(|it| (it.visual_id, it.visual_stone_id))
        .unwrap()
}

fn count(world: &World, item_id: i32) -> i64 {
    world
        .objects
        .get_component::<Inventory>(&P)
        .unwrap()
        .count_of(item_id)
}

/// The `ExShapeShiftingResult` ints of the drained packets.
fn results(pkts: &[Vec<u8>]) -> Vec<Vec<i32>> {
    ex_of(pkts, opcodes::EX_SHAPE_SHIFTING_RESULT)
        .iter()
        .map(|p| ex_ints(p))
        .collect()
}

/// **A stone opens the window with its target type, type and id; a second
/// use is refused while the request is open. With an enchant window open
/// the window opens but no request is made.**
#[test]
fn a_stone_opens_the_window() {
    let (mut world, _db, mut rx) = world();
    let stone = give(&mut world, FIXED, 2);
    drain(&mut rx);
    on_packet(&mut world, CID, use_item_packet(stone));
    let out = drain(&mut rx);
    let open = ex_of(&out, opcodes::EX_CHOOSE_SHAPE_SHIFTING_ITEM);
    assert_eq!(ex_ints(&open[0]), [1, 3, FIXED]);
    assert!(world.objects.has_component::<ShapeShiftRequest>(&P));
    on_packet(&mut world, CID, use_item_packet(stone));
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::APPEARANCE_MODIFICATION_OR_RESTORATION_IN_PROGRESS_PLEASE_TRY_AGAIN_AFTER_COMPLETING_THIS_TASK
    ));

    world.objects.remove_component::<ShapeShiftRequest>(&P);
    world.objects.add_components(&P, EnchantRequest::default());
    on_packet(&mut world, CID, use_item_packet(stone));
    let out = drain(&mut rx);
    assert_eq!(ex_of(&out, opcodes::EX_CHOOSE_SHAPE_SHIFTING_ITEM).len(), 1);
    assert!(!world.objects.has_component::<ShapeShiftRequest>(&P));
    send_ints(
        &mut world,
        exop::EX_TRY_TO_PUT_SHAPE_SHIFTING_TARGET_ITEM,
        &[1],
    );
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::YOU_CANNOT_USE_THIS_SYSTEM_DURING_TRADING_PRIVATE_STORE_AND_WORKSHOP_SETUP
    ));
}

/// **The fixed stone puts its row's look on a one-handed sword: the cost
/// answer, the stone spent, the look and stone stored, the success with the
/// look, and an item that no longer drops.**
#[test]
fn the_fixed_stone_changes_a_sword() {
    let (mut world, mut db, mut rx) = world();
    let stone = give(&mut world, FIXED, 2);
    let sword = give(&mut world, SWORD, 1);
    on_packet(&mut world, CID, use_item_packet(stone));
    drain(&mut rx);

    send_ints(
        &mut world,
        exop::EX_TRY_TO_PUT_SHAPE_SHIFTING_TARGET_ITEM,
        &[sword],
    );
    let out = drain(&mut rx);
    let put = ex_of(&out, opcodes::EX_PUT_SHAPE_SHIFTING_TARGET_ITEM_RESULT);
    assert_eq!(ex_ints(&put[0]), [1, 0, 0]);

    send_ints(&mut world, exop::EX_REQUEST_SHAPE_SHIFTING, &[sword]);
    let out = drain(&mut rx);
    assert_eq!(results(&out), [vec![1, SWORD, LOOK]]);
    assert_eq!(look(&world, sword), (LOOK, FIXED));
    assert_eq!(count(&world, FIXED), 1);
    assert!(!world.objects.has_component::<ShapeShiftRequest>(&P));
    assert!(drain_db(&mut db).iter().any(|c| matches!(
        c,
        db::DbCommand::SetItemVisual { object_id, visual_id: LOOK, stone_id: FIXED }
            if *object_id == sword
    )));
    let item = *world
        .objects
        .get_component::<Inventory>(&P)
        .unwrap()
        .by_object_id(sword)
        .unwrap();
    let mut t = world.data.item_data.get(SWORD).unwrap().clone();
    t.trade_flags.dropable = true;
    assert!(!item.is_dropable(&t, false, true, false));
    let plain = crate::model::inventory::ItemInstance {
        visual_id: 0,
        ..item
    };
    assert!(plain.is_dropable(&t, false, true, false));
}

/// **A fixed stone with no row for the weapon still passes and spends the
/// stone, changes nothing and answers success with look 0.**
#[test]
fn the_fixed_stone_without_a_row_spends_the_stone() {
    let (mut world, _db, mut rx) = world();
    let stone = give(&mut world, FIXED, 1);
    let rapier = give(&mut world, RAPIER, 1);
    on_packet(&mut world, CID, use_item_packet(stone));
    drain(&mut rx);
    send_ints(&mut world, exop::EX_REQUEST_SHAPE_SHIFTING, &[rapier]);
    assert_eq!(results(&drain(&mut rx)), [vec![1, RAPIER, 0]]);
    assert_eq!(look(&world, rapier), (0, 0));
    assert_eq!(count(&world, FIXED), 0);
}

/// **The restore refuses an unchanged item, and resets a changed one with
/// the reset line (the enchanted form for an enchanted item).**
#[test]
fn the_restore_resets_a_look() {
    let (mut world, _db, mut rx) = world();
    let restore = give(&mut world, RESTORE, 2);
    let sword = give(&mut world, SWORD, 1);
    on_packet(&mut world, CID, use_item_packet(restore));
    drain(&mut rx);
    send_ints(
        &mut world,
        exop::EX_TRY_TO_PUT_SHAPE_SHIFTING_TARGET_ITEM,
        &[sword],
    );
    let out = drain(&mut rx);
    assert!(has_sm(
        &out,
        sm_ids::YOU_CANNOT_RESTORE_ITEMS_THAT_HAVE_NOT_BEEN_MODIFIED
    ));
    let put = ex_of(&out, opcodes::EX_PUT_SHAPE_SHIFTING_TARGET_ITEM_RESULT);
    assert_eq!(ex_ints(&put[0])[0], 0);

    world
        .objects
        .get_component_mut::<Inventory>(&P)
        .unwrap()
        .set_visual(sword, LOOK, FIXED);
    send_ints(&mut world, exop::EX_REQUEST_SHAPE_SHIFTING, &[sword]);
    let out = drain(&mut rx);
    assert!(has_sm(
        &out,
        sm_ids::S1_THE_ITEM_S_TEMPORARY_APPEARANCE_HAS_BEEN_RESET
    ));
    assert_eq!(results(&out), [vec![1, SWORD, 0]]);
    assert_eq!(look(&world, sword), (0, 0));
    assert_eq!(count(&world, RESTORE), 1);

    let inv = world.objects.get_component_mut::<Inventory>(&P).unwrap();
    inv.set_visual(sword, LOOK, FIXED);
    inv.set_enchant_level(sword, 3);
    on_packet(&mut world, CID, use_item_packet(restore));
    send_ints(&mut world, exop::EX_REQUEST_SHAPE_SHIFTING, &[sword]);
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::S1_S2_THE_ITEM_S_TEMPORARY_APPEARANCE_HAS_BEEN_RESET
    ));
}

/// **A normal stone takes another sword's look: the same item, a higher
/// grade and a fixed stone's window are refused; the change spends the
/// extraction item, the stone and the cost.**
#[test]
fn a_normal_stone_takes_another_items_look() {
    let (mut world, _db, mut rx) = world();
    let stone = give(&mut world, NORMAL, 1);
    let sword = give(&mut world, SWORD, 1);
    let same = give(&mut world, SWORD, 1);
    let high = give(&mut world, HIGH_SWORD, 1);
    let other = give(&mut world, OTHER_SWORD, 1);
    give(&mut world, ADENA_ID, 500);
    on_packet(&mut world, CID, use_item_packet(stone));
    drain(&mut rx);

    send_ints(
        &mut world,
        exop::EX_TRY_TO_PUT_SHAPE_SHIFTING_EXTRACTION_ITEM,
        &[sword, same],
    );
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::THIS_ITEM_DOES_NOT_MEET_REQUIREMENTS
    ));
    send_ints(
        &mut world,
        exop::EX_TRY_TO_PUT_SHAPE_SHIFTING_EXTRACTION_ITEM,
        &[sword, high],
    );
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::YOU_CANNOT_EXTRACT_FROM_ITEMS_THAT_ARE_HIGHER_GRADE_THAN_ITEMS_TO_BE_MODIFIED
    ));
    send_ints(
        &mut world,
        exop::EX_TRY_TO_PUT_SHAPE_SHIFTING_EXTRACTION_ITEM,
        &[sword, other],
    );
    let out = drain(&mut rx);
    let put = ex_of(&out, opcodes::EX_PUT_SHAPE_SHIFTING_EXTRACTION_ITEM_RESULT);
    assert_eq!(ex_ints(&put[0]), [1]);

    send_ints(&mut world, exop::EX_REQUEST_SHAPE_SHIFTING, &[sword]);
    assert_eq!(results(&drain(&mut rx)), [vec![1, SWORD, OTHER_SWORD]]);
    assert_eq!(look(&world, sword), (OTHER_SWORD, 0));
    assert_eq!(count(&world, OTHER_SWORD), 0);
    assert_eq!(count(&world, NORMAL), 0);
    assert_eq!(count(&world, ADENA_ID), 400);
}

/// **A change with no extraction item put in closes the window; too
/// little adena closes it with a line.**
#[test]
fn a_normal_stone_needs_the_item_and_the_cost() {
    let (mut world, _db, mut rx) = world();
    let stone = give(&mut world, NORMAL, 1);
    let sword = give(&mut world, SWORD, 1);
    let other = give(&mut world, OTHER_SWORD, 1);
    on_packet(&mut world, CID, use_item_packet(stone));
    drain(&mut rx);
    send_ints(&mut world, exop::EX_REQUEST_SHAPE_SHIFTING, &[sword]);
    assert_eq!(results(&drain(&mut rx)), [vec![2, 0, 0]]);
    assert!(!world.objects.has_component::<ShapeShiftRequest>(&P));

    on_packet(&mut world, CID, use_item_packet(stone));
    send_ints(
        &mut world,
        exop::EX_TRY_TO_PUT_SHAPE_SHIFTING_EXTRACTION_ITEM,
        &[sword, other],
    );
    drain(&mut rx);
    send_ints(&mut world, exop::EX_REQUEST_SHAPE_SHIFTING, &[sword]);
    let out = drain(&mut rx);
    assert!(has_sm(
        &out,
        sm_ids::YOU_CANNOT_MODIFY_AS_YOU_DO_NOT_HAVE_ENOUGH_ADENA
    ));
    assert_eq!(results(&out), [vec![2, 0, 0]]);
    assert_eq!(count(&world, NORMAL), 1);
}

/// **An item that cannot take a look is refused; the cancel ends the
/// request with a failure; logging out waits on the request.**
#[test]
fn refusals_and_the_cancel() {
    let (mut world, _db, mut rx) = world();
    let stone = give(&mut world, FIXED, 1);
    let plain = give(&mut world, PLAIN, 1);
    on_packet(&mut world, CID, use_item_packet(stone));
    drain(&mut rx);
    send_ints(
        &mut world,
        exop::EX_TRY_TO_PUT_SHAPE_SHIFTING_TARGET_ITEM,
        &[plain],
    );
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::THIS_ITEM_CANNOT_BE_MODIFIED_OR_RESTORED
    ));
    assert!(world.objects.has_component::<ShapeShiftRequest>(&P));
    assert!(!crate::game_loop::net::can_logout(&world, P));

    on_packet(
        &mut world,
        CID,
        ex_packet(exop::EX_CANCEL_SHAPE_SHIFTING, &[]),
    );
    assert_eq!(results(&drain(&mut rx)), [vec![0, 0, 0]]);
    assert!(!world.objects.has_component::<ShapeShiftRequest>(&P));
}

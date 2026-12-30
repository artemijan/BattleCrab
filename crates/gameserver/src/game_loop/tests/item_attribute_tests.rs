//! R6 — elemental attributes on items: the stone window and its rolls, the
//! removal service, the change crystal, `//setl*`, the item-request gate, and
//! the attributes surviving a move between containers.
//!
//! All against the dist: the Arcana Mace (6579) is an S-grade elementable
//! weapon, the Imperial Crusader Breastplate (6373) S-grade armor. 9546 is a
//! fire stone (STONE, three levels), 9547 a water one; 33502 is the S-grade
//! weapon attribute change crystal.

use super::*;

use crate::game_loop::items::attributes;
use data::model::components::commerce::EnchantItemAttributeRequest;
use data::model::components::stats::StatModifiers;
use data::model::inventory::{Inventory, PaperdollSlot};
use data::model::stats::Element;
use network::server_packets::{opcodes, sm_ids};

const PLAYER: i32 = 8101;
const CID: u32 = 1;
const ARCANA_MACE: i32 = 6579;
const MACE_OID: i32 = 9601;
const BREASTPLATE: i32 = 6373;
const PLATE_OID: i32 = 9602;
const FIRE_STONE: i32 = 9546;
const WATER_STONE: i32 = 9547;
const STONE_OID: i32 = 9603;
const CHANGE_CRYSTAL: i32 = 33502;
const CRYSTAL_OID: i32 = 9604;
const ADENA_OID: i32 = 9605;

fn attr_world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = test_world();
    world.data.item_data = data::dist::items_owned();
    world.data.elemental_items = data::elemental_attribute_data::ElementalAttributeData::load_from(
        data::DIST_GAME,
        &world.data.item_data,
    )
    .into();
    world.id_pool = 0x4300_0000..0x4300_0100;
    let rx = ingame_player(&mut world, CID, PLAYER, 0, 0, 0);
    (world, rx)
}

fn inv(world: &World) -> &Inventory {
    world.objects.get_component::<Inventory>(&PLAYER).unwrap()
}

fn attr_of(world: &World, oid: i32, el: Element) -> Option<i32> {
    inv(world)
        .by_object_id(oid)
        .and_then(|it| it.attributes.get(el))
}

fn set_attr(world: &mut World, oid: i32, el: Element, value: i32) {
    world
        .objects
        .get_component_mut::<Inventory>(&PLAYER)
        .unwrap()
        .attributes_mut(oid)
        .unwrap()
        .set(el, value);
}

fn enchant_body(object_id: i32, count: i64) -> Vec<u8> {
    let mut b = object_id.to_le_bytes().to_vec();
    b.extend_from_slice(&count.to_le_bytes());
    b
}

fn ints(values: &[i32]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_le_bytes()).collect()
}

/// Use the stone, then answer the window with `count` stones on `target`.
fn use_stone(world: &mut World, target: i32, count: i64) {
    items::handle_use_item(world, CID, &use_item_body(STONE_OID));
    attributes::handle_enchant_item_attribute(world, CID, &enchant_body(target, count));
}

#[test]
fn the_dist_tables_load() {
    let (world, _rx) = attr_world();
    let data = &world.data.elemental_items;
    assert!(data.len() > 100, "the stones load, got {}", data.len());
    assert_eq!(data.item_element(FIRE_STONE), Some(Element::Fire));
    assert_eq!(data.max_element_level(FIRE_STONE), 3);
    assert_eq!(data.max_element_level(57), -1);
    let t = world.data.item_data.get(ARCANA_MACE).unwrap();
    assert!(t.elementable, "element_enabled reads");
    assert_eq!(
        world.data.item_data.get(FIRE_STONE).unwrap().handler,
        data::item_data::kinds::ItemHandler::EnchantAttribute
    );
}

/// The stone opens the window listing the elementable items, then three
/// stones roll one by one: 20 for the first success, 5 for the next, and a
/// failure in between still spends its stone.
#[test]
fn stones_roll_one_by_one_and_all_are_spent() {
    let (mut world, mut rx) = attr_world();
    give_item(&mut world, PLAYER, MACE_OID, ARCANA_MACE, 1);
    give_item(&mut world, PLAYER, STONE_OID, FIRE_STONE, 5);
    drain(&mut rx);

    items::handle_use_item(&mut world, CID, &use_item_body(STONE_OID));
    let window = find_ex_opcode(&mut rx, opcodes::EX_CHOOSE_INVENTORY_ATTRIBUTE_ITEM)
        .expect("the stone's window opens");
    // id, count, six flags (fire first), max level, one item: the mace.
    assert_eq!(&window[3..7], &FIRE_STONE.to_le_bytes());
    assert_eq!(&window[15..19], &1i32.to_le_bytes(), "the fire flag");
    assert_eq!(
        &window[39..43],
        &3i32.to_le_bytes(),
        "a stone goes to level 3"
    );
    assert_eq!(&window[43..47], &1i32.to_le_bytes());
    assert_eq!(&window[47..51], &MACE_OID.to_le_bytes());
    assert!(
        world
            .objects
            .has_component::<EnchantItemAttributeRequest>(&PLAYER)
    );

    // S grade weapon stone: 50 %. Success, failure, success.
    world.forced_rolls.borrow_mut().extend([0, 99, 0]);
    attributes::handle_enchant_item_attribute(&mut world, CID, &enchant_body(MACE_OID, 3));

    assert_eq!(attr_of(&world, MACE_OID, Element::Fire), Some(25));
    assert_eq!(
        inv(&world).count_of(FIRE_STONE),
        2,
        "all three stones spent"
    );
    assert!(
        !world
            .objects
            .has_component::<EnchantItemAttributeRequest>(&PLAYER)
    );
    let out = drain(&mut rx);
    assert!(has_sm(
        &out,
        sm_ids::S2_ELEMENTAL_POWER_HAS_BEEN_ADDED_SUCCESSFULLY_TO_S1
    ));
    let result = out
        .iter()
        .find(|p| is_ex(p, opcodes::EX_ATTRIBUTE_ENCHANT_RESULT))
        .expect("the result");
    // result, weapon, element, before, after, successes, failures.
    assert_eq!(&result[3..7], &0i32.to_le_bytes());
    assert_eq!(result[7], 1);
    assert_eq!(
        &result[8..18],
        &[0, 0, 0, 0, 25, 0, 2, 0, 1, 0],
        "fire, 0 -> 25, two successes and a failure"
    );
}

/// Every stone failing is result 2 and the failure message.
#[test]
fn all_failures_report_result_two() {
    let (mut world, mut rx) = attr_world();
    give_item(&mut world, PLAYER, MACE_OID, ARCANA_MACE, 1);
    give_item(&mut world, PLAYER, STONE_OID, FIRE_STONE, 1);
    drain(&mut rx);
    world.forced_rolls.borrow_mut().push_back(99);
    use_stone(&mut world, MACE_OID, 1);
    assert_eq!(attr_of(&world, MACE_OID, Element::Fire), None);
    assert_eq!(inv(&world).count_of(FIRE_STONE), 0);
    let out = drain(&mut rx);
    assert!(has_sm(&out, sm_ids::YOU_HAVE_FAILED_TO_ADD_ELEMENTAL_POWER));
    let result = out
        .iter()
        .find(|p| is_ex(p, opcodes::EX_ATTRIBUTE_ENCHANT_RESULT))
        .unwrap();
    assert_eq!(&result[3..7], &2i32.to_le_bytes());
}

/// A stone stops at its level's cap: a fire stone takes a weapon to 150 and
/// no further, and at the cap the window refuses before spending anything.
#[test]
fn a_stone_stops_at_its_cap() {
    let (mut world, mut rx) = attr_world();
    give_item(&mut world, PLAYER, MACE_OID, ARCANA_MACE, 1);
    give_item(&mut world, PLAYER, STONE_OID, FIRE_STONE, 5);
    set_attr(&mut world, MACE_OID, Element::Fire, 148);
    world.forced_rolls.borrow_mut().extend([0, 0]);
    use_stone(&mut world, MACE_OID, 2);
    assert_eq!(attr_of(&world, MACE_OID, Element::Fire), Some(150));
    assert_eq!(
        inv(&world).count_of(FIRE_STONE),
        4,
        "the second stone found nothing to add and was not spent"
    );
    drain(&mut rx);

    use_stone(&mut world, MACE_OID, 1);
    assert_eq!(inv(&world).count_of(FIRE_STONE), 4);
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::ATTRIBUTE_ITEM_USAGE_HAS_BEEN_CANCELLED
    ));
}

/// Fixed (F102): a weapon already carrying another element refuses the
/// stone, and keeps it.
#[test]
fn a_weapon_with_another_element_refuses_the_stone() {
    let (mut world, mut rx) = attr_world();
    give_item(&mut world, PLAYER, MACE_OID, ARCANA_MACE, 1);
    give_item(&mut world, PLAYER, STONE_OID, WATER_STONE, 1);
    set_attr(&mut world, MACE_OID, Element::Fire, 25);
    drain(&mut rx);
    world.forced_rolls.borrow_mut().push_back(0);
    use_stone(&mut world, MACE_OID, 1);
    assert_eq!(attr_of(&world, MACE_OID, Element::Water), None);
    assert_eq!(inv(&world).count_of(WATER_STONE), 1);
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::ANOTHER_ELEMENTAL_POWER_HAS_ALREADY_BEEN_ADDED_THIS_ELEMENTAL_POWER_CANNOT_BE_ADDED
    ));
}

/// Armor takes the stone's opposite: a fire stone gives water resistance, 6
/// a stone.
#[test]
fn armor_takes_the_opposite_element() {
    let (mut world, mut rx) = attr_world();
    give_item(&mut world, PLAYER, PLATE_OID, BREASTPLATE, 1);
    give_item(&mut world, PLAYER, STONE_OID, FIRE_STONE, 1);
    drain(&mut rx);
    // S armor stone: 60 %.
    world.forced_rolls.borrow_mut().push_back(59);
    use_stone(&mut world, PLATE_OID, 1);
    assert_eq!(attr_of(&world, PLATE_OID, Element::Water), Some(6));
    assert_eq!(attr_of(&world, PLATE_OID, Element::Fire), None);
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::THE_S2_S_ATTRIBUTE_WAS_SUCCESSFULLY_BESTOWED_ON_S1_AND_RESISTANCE_TO_S3_WAS_INCREASED
    ));
}

/// A stone on the worn weapon moves the attack element and its power.
#[test]
fn a_stone_on_the_worn_weapon_moves_the_stats() {
    let (mut world, mut rx) = attr_world();
    world.objects.add_components(
        &PLAYER,
        Inventory::from_rows(&[item_row(MACE_OID, ARCANA_MACE, 1, PaperdollSlot::RHand)]),
    );
    give_item(&mut world, PLAYER, STONE_OID, FIRE_STONE, 1);
    drain(&mut rx);
    world.forced_rolls.borrow_mut().push_back(0);
    use_stone(&mut world, MACE_OID, 1);
    let mods = world
        .objects
        .get_component::<StatModifiers>(&PLAYER)
        .unwrap();
    assert_eq!(mods.item_elements.weapon, Some(Element::Fire));
    assert_eq!(mods.item_elements.power[Element::Fire.index()], 20.0);
    assert_eq!(
        data::model::attributes::attack_element(mods),
        Some(Element::Fire)
    );
}

/// Cancelling the window closes it with the message and spends nothing.
#[test]
fn cancelling_the_window_spends_nothing() {
    let (mut world, mut rx) = attr_world();
    give_item(&mut world, PLAYER, MACE_OID, ARCANA_MACE, 1);
    give_item(&mut world, PLAYER, STONE_OID, FIRE_STONE, 1);
    drain(&mut rx);
    use_stone(&mut world, -1, 1);
    assert_eq!(inv(&world).count_of(FIRE_STONE), 1);
    assert!(
        !world
            .objects
            .has_component::<EnchantItemAttributeRequest>(&PLAYER)
    );
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::ATTRIBUTE_ITEM_USAGE_HAS_BEEN_CANCELLED
    ));
}

/// The attribute window is an item request: an enchant scroll will not open
/// beside it, and a second stone neither.
#[test]
fn the_window_blocks_other_item_windows() {
    let (mut world, mut rx) = attr_world();
    give_item(&mut world, PLAYER, STONE_OID, FIRE_STONE, 2);
    items::handle_use_item(&mut world, CID, &use_item_body(STONE_OID));
    assert!(crate::game_loop::helpers::has_item_request(&world, PLAYER));
    drain(&mut rx);
    crate::game_loop::items::enchant::open(&mut world, CID, PLAYER, STONE_OID);
    assert!(
        !world
            .objects
            .has_component::<data::model::components::commerce::EnchantRequest>(&PLAYER)
    );
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::ANOTHER_ENCHANTMENT_IS_IN_PROGRESS_PLEASE_COMPLETE_THE_PREVIOUS_TASK_THEN_TRY_AGAIN
    ));

    // A water stone on top: refused, and the window stays the fire stone's.
    const SECOND_STONE_OID: i32 = STONE_OID + 50;
    give_item(&mut world, PLAYER, SECOND_STONE_OID, WATER_STONE, 1);
    drain(&mut rx);
    items::handle_use_item(&mut world, CID, &use_item_body(SECOND_STONE_OID));
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::ANOTHER_ENCHANTMENT_IS_IN_PROGRESS_PLEASE_COMPLETE_THE_PREVIOUS_TASK_THEN_TRY_AGAIN
    ));
    assert_eq!(
        world
            .objects
            .get_component::<EnchantItemAttributeRequest>(&PLAYER)
            .map(|r| r.stone_oid),
        Some(STONE_OID)
    );
}

/// Removal charges by grade, strips the element and answers the window; with
/// too little adena nothing changes.
#[test]
fn removal_charges_and_strips_the_element() {
    let (mut world, mut rx) = attr_world();
    give_item(&mut world, PLAYER, MACE_OID, ARCANA_MACE, 1);
    give_item(&mut world, PLAYER, ADENA_OID, 57, 70_000);
    set_attr(&mut world, MACE_OID, Element::Fire, 25);
    drain(&mut rx);

    attributes::show_cancel_window(&world, CID, PLAYER);
    let window = find_ex_opcode(&mut rx, opcodes::EX_SHOW_BASE_ATTRIBUTE_CANCEL_WINDOW).unwrap();
    assert_eq!(&window[3..7], &1i32.to_le_bytes());
    assert_eq!(&window[7..11], &MACE_OID.to_le_bytes());
    assert_eq!(&window[11..19], &50_000i64.to_le_bytes(), "an S weapon");

    attributes::handle_remove_item_attribute(&mut world, CID, &ints(&[MACE_OID, 0]));
    assert_eq!(attr_of(&world, MACE_OID, Element::Fire), None);
    assert_eq!(inv(&world).adena(), 20_000);
    let out = drain(&mut rx);
    assert!(has_sm(&out, sm_ids::S1_S_S2_ATTRIBUTE_HAS_BEEN_REMOVED));
    assert!(
        out.iter()
            .any(|p| is_ex(p, opcodes::EX_BASE_ATTRIBUTE_CANCEL_RESULT))
    );

    set_attr(&mut world, MACE_OID, Element::Fire, 25);
    attributes::handle_remove_item_attribute(&mut world, CID, &ints(&[MACE_OID, 0]));
    assert_eq!(attr_of(&world, MACE_OID, Element::Fire), Some(25));
    assert_eq!(inv(&world).adena(), 20_000);
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::YOU_DO_NOT_HAVE_ENOUGH_FUNDS_TO_CANCEL_THIS_ATTRIBUTE
    ));
}

/// The change crystal lists the weapon, then moves its power to the new
/// element and is spent.
#[test]
fn the_change_crystal_moves_the_power() {
    let (mut world, mut rx) = attr_world();
    give_item(&mut world, PLAYER, MACE_OID, ARCANA_MACE, 1);
    give_item(&mut world, PLAYER, CRYSTAL_OID, CHANGE_CRYSTAL, 1);
    set_attr(&mut world, MACE_OID, Element::Fire, 150);
    drain(&mut rx);

    items::handle_use_item(&mut world, CID, &use_item_body(CRYSTAL_OID));
    let lists: Vec<_> = drain(&mut rx)
        .into_iter()
        .filter(|p| is_ex(p, opcodes::EX_CHANGE_ATTRIBUTE_ITEM_LIST))
        .collect();
    assert_eq!(lists.len(), 2, "type 1, then type 0");
    assert_eq!(lists[0][3], 1);
    assert_eq!(lists[1][3], 0);

    attributes::handle_send_change_attribute_target_item(
        &mut world,
        CID,
        &ints(&[CHANGE_CRYSTAL, MACE_OID]),
    );
    let info = find_ex_opcode(&mut rx, opcodes::EX_CHANGE_ATTRIBUTE_INFO).unwrap();
    assert_eq!(
        &info[7..11],
        &0b11_1110i32.to_le_bytes(),
        "every element but fire"
    );
    assert_eq!(&info[11..15], &MACE_OID.to_le_bytes(), "fixed (F100)");

    attributes::handle_change_attribute_item(
        &mut world,
        CID,
        &ints(&[CHANGE_CRYSTAL, MACE_OID, Element::Water.index() as i32]),
    );
    assert_eq!(attr_of(&world, MACE_OID, Element::Water), Some(150));
    assert_eq!(attr_of(&world, MACE_OID, Element::Fire), None);
    assert_eq!(inv(&world).count_of(CHANGE_CRYSTAL), 0);
    let out = drain(&mut rx);
    assert!(has_sm(
        &out,
        sm_ids::S1_S_S2_ATTRIBUTE_HAS_SUCCESSFULLY_CHANGED_TO_S3_ATTRIBUTE
    ));
    assert!(
        out.iter()
            .any(|p| is_ex(p, opcodes::EX_CHANGE_ATTRIBUTE_OK))
    );
}

/// Fixed (F99): an item that is not a change crystal, or a change to the
/// element the weapon already has, fails before anything is spent.
#[test]
fn the_change_validates_before_spending() {
    let (mut world, mut rx) = attr_world();
    give_item(&mut world, PLAYER, MACE_OID, ARCANA_MACE, 1);
    give_item(&mut world, PLAYER, ADENA_OID, 57, 1_000);
    give_item(&mut world, PLAYER, CRYSTAL_OID, CHANGE_CRYSTAL, 1);
    set_attr(&mut world, MACE_OID, Element::Fire, 150);
    drain(&mut rx);

    attributes::handle_change_attribute_item(&mut world, CID, &ints(&[57, MACE_OID, 1]));
    assert_eq!(inv(&world).adena(), 1_000, "adena is no change crystal");
    attributes::handle_change_attribute_item(
        &mut world,
        CID,
        &ints(&[CHANGE_CRYSTAL, MACE_OID, Element::Fire.index() as i32]),
    );
    assert_eq!(inv(&world).count_of(CHANGE_CRYSTAL), 1, "fire to fire");
    attributes::handle_change_attribute_item(
        &mut world,
        CID,
        &ints(&[CHANGE_CRYSTAL, MACE_OID, 9]),
    );
    assert_eq!(inv(&world).count_of(CHANGE_CRYSTAL), 1, "no element 9");
    assert_eq!(attr_of(&world, MACE_OID, Element::Fire), Some(150));
    let fails = drain(&mut rx)
        .into_iter()
        .filter(|p| is_ex(p, opcodes::EX_CHANGE_ATTRIBUTE_FAIL))
        .count();
    assert_eq!(fails, 3);
}

/// `//setlw fire 150` sets the worn weapon's element, `//setlw none 0`
/// clears it all and (fixed, F101) reports "None" rather than the usage.
#[test]
fn admin_setlw_sets_and_clears() {
    let (mut world, ..) = admin_world();
    world.data.item_data = data::dist::items_owned();
    let mut gm_rx = ingame_player_access(&mut world, 1, PLAYER, 100);
    world.objects.add_components(
        &PLAYER,
        Inventory::from_rows(&[item_row(MACE_OID, ARCANA_MACE, 1, PaperdollSlot::RHand)]),
    );
    drain(&mut gm_rx);

    on_packet(&mut world, 1, build_admin("setlw fire 150"));
    assert_eq!(attr_of(&world, MACE_OID, Element::Fire), Some(150));
    assert_eq!(
        inv(&world)
            .paperdoll_item(PaperdollSlot::RHand)
            .map(|i| i.object_id),
        Some(MACE_OID),
        "worn again"
    );
    drain(&mut gm_rx);

    on_packet(&mut world, 1, build_admin("setlw none 0"));
    assert!(
        inv(&world)
            .by_object_id(MACE_OID)
            .unwrap()
            .attributes
            .is_empty()
    );
    let report: Vec<u8> = "from None to None."
        .encode_utf16()
        .flat_map(|c| c.to_le_bytes())
        .collect();
    let out = drain(&mut gm_rx);
    assert!(
        out.iter()
            .any(|p| p.windows(report.len()).any(|w| w == report)),
        "the report, not the usage line"
    );

    on_packet(&mut world, 1, build_admin("setlw fire 451"));
    assert!(
        inv(&world)
            .by_object_id(MACE_OID)
            .unwrap()
            .attributes
            .is_empty()
    );
}

/// Attributes ride the rows, so a save and load keeps them, and a moved
/// instance carries them to its new object id.
#[test]
fn attributes_survive_rows_and_moves() {
    let (mut world, _rx) = attr_world();
    give_item(&mut world, PLAYER, PLATE_OID, BREASTPLATE, 1);
    set_attr(&mut world, PLATE_OID, Element::Water, 30);
    set_attr(&mut world, PLATE_OID, Element::Earth, 12);

    let rows = inv(&world).to_rows();
    let back = Inventory::from_rows(&rows);
    let plate = back.by_object_id(PLATE_OID).unwrap();
    assert_eq!(plate.attributes.get(Element::Water), Some(30));
    assert_eq!(plate.attributes.get(Element::Earth), Some(12));
    assert_eq!(
        plate.attributes.first(),
        Some((Element::Water, 30)),
        "insertion order kept"
    );

    let src = *inv(&world).by_object_id(PLATE_OID).unwrap();
    let mut other = Inventory::new();
    other.insert_moved(&world.data.item_data, 9700, &src, 1);
    assert_eq!(
        other
            .by_object_id(9700)
            .unwrap()
            .attributes
            .get(Element::Earth),
        Some(12)
    );
}

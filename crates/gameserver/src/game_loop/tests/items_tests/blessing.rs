//! Blessing scrolls: the window, the roll, the already-blessed answer, the
//! blessed item's mask, and its `ON_BLESSING` skills.

use super::worn_skills::{gear, row, skill};
use super::*;
use crate::data::item_data::kinds::{ItemHandler, ItemKind, ItemSkillType};
use crate::data::item_data::template::ItemTemplate;
use crate::data::item_data::{SLOT_CHEST, SLOT_R_HAND};
use crate::game_loop::items::item_skills;
use crate::model::components::commerce::{BlessingRequest, EnchantRequest};
use crate::model::components::skills::OptionSkills;
use crate::model::inventory::Inventory;
use crate::model::skill::target::OperateType;
use crate::network::server_packets::{opcodes, sm_ids};

const P: i32 = 8960;
const CID: u32 = 1;

const SCROLL: i32 = 92001;
const OTHER_SCROLL: i32 = 92002;
const SWORD: i32 = 92003;
const CHEST: i32 = 92004;

const BLESS_PASSIVE: i32 = 90101;
const BLESS_PASSIVE_5: i32 = 90102;

fn world() -> World {
    world_and_db().0
}

/// [`world`] with the db receiver kept.
fn world_and_db() -> (World, db::CmdRx) {
    let (mut world, _tx, db_rx, _link) = test_world();
    world.id_pool = 0x4900_0000..0x4900_0200;
    for id in [BLESS_PASSIVE, BLESS_PASSIVE_5] {
        world
            .data
            .skill_data
            .insert_for_test(skill(id, OperateType::Passive));
    }
    let items = &mut world.data.item_data;
    for id in [SCROLL, OTHER_SCROLL] {
        items.insert_for_test(ItemTemplate {
            handler: ItemHandler::BlessingScrolls,
            is_stackable: true,
            ..gear(id, ItemKind::Etc, 0)
        });
    }
    items.insert_for_test(ItemTemplate {
        typed_skills: vec![
            row(BLESS_PASSIVE, ItemSkillType::OnBlessing, 0),
            row(BLESS_PASSIVE_5, ItemSkillType::OnBlessing, 5),
        ],
        ..gear(SWORD, ItemKind::Weapon, SLOT_R_HAND)
    });
    items.insert_for_test(gear(CHEST, ItemKind::Armor, SLOT_CHEST));
    (world, db_rx)
}

fn give(world: &mut World, item_id: i32, count: i64) -> i32 {
    inventory::add_inventory_item(world, P, item_id, count).unwrap()[0]
}

fn blessed(world: &World, item_oid: i32) -> bool {
    world
        .objects
        .get_component::<Inventory>(&P)
        .and_then(|inv| inv.by_object_id(item_oid))
        .is_some_and(|it| it.blessed)
}

fn granted(world: &World, skill_id: i32) -> bool {
    world
        .objects
        .get_component::<OptionSkills>(&P)
        .is_some_and(|o| o.0.contains_key(&skill_id))
}

fn put_item(world: &mut World, item_oid: i32) {
    let mut w = PacketWriter::new();
    w.write_i32(item_oid);
    on_packet(
        world,
        CID,
        ex_packet(cp::ex_opcodes::EX_BLESS_OPTION_PUT_ITEM, &w.into_bytes()),
    );
}

fn press(world: &mut World, scroll_id: i32, item_oid: i32) {
    let mut w = PacketWriter::new();
    w.write_i32(scroll_id);
    w.write_i32(item_oid);
    on_packet(
        world,
        CID,
        ex_packet(cp::ex_opcodes::EX_BLESS_OPTION_ENCHANT, &w.into_bytes()),
    );
}

/// The ints after an ex packet's header.
fn ints(pkt: &[u8]) -> Vec<i32> {
    pkt[3..]
        .chunks(4)
        .map(|c| i32::from_le_bytes(c.try_into().unwrap()))
        .collect()
}

fn ex_of(pkts: &[Vec<u8>], opcode: i16) -> Vec<Vec<u8>> {
    pkts.iter().filter(|p| is_ex(p, opcode)).cloned().collect()
}

fn count(world: &World, item_id: i32) -> i64 {
    world
        .objects
        .get_component::<Inventory>(&P)
        .unwrap()
        .count_of(item_id)
}

/// Using a scroll opens the window with its id and `BlessingChance`
/// ×100000; an open enchant window refuses it.
#[test]
fn a_scroll_opens_the_window_unless_an_enchant_is_open() {
    let mut world = world();
    let mut rx = ingame_player(&mut world, CID, P, 0, 0, 0);
    let scroll = give(&mut world, SCROLL, 2);
    drain(&mut rx);

    world.objects.add_components(&P, EnchantRequest::default());
    on_packet(&mut world, CID, use_item_packet(scroll));
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::ANOTHER_ENCHANTMENT_IS_IN_PROGRESS_PLEASE_COMPLETE_THE_PREVIOUS_TASK_THEN_TRY_AGAIN
    ));
    assert!(!world.objects.has_component::<BlessingRequest>(&P));

    world.objects.remove_component::<EnchantRequest>(&P);
    on_packet(&mut world, CID, use_item_packet(scroll));
    let open = ex_of(&drain(&mut rx), opcodes::EX_OPEN_BLESS_OPTION_SCROLL);
    assert_eq!(ints(&open[0]), vec![SCROLL, 1_500_000]);
    assert_eq!(
        world
            .objects
            .get_component::<BlessingRequest>(&P)
            .unwrap()
            .scroll_item_id,
        SCROLL
    );
    assert_eq!(count(&world, SCROLL), 2, "opening spends nothing");
}

/// A roll under `BlessingChance` blesses the item and stores it; one over
/// it fails. Either way one scroll goes.
#[test]
fn the_roll_blesses_or_fails_and_spends_a_scroll() {
    let (mut world, mut db_rx) = world_and_db();
    let mut rx = ingame_player(&mut world, CID, P, 0, 0, 0);
    let scroll = give(&mut world, SCROLL, 2);
    let sword = give(&mut world, SWORD, 1);
    on_packet(&mut world, CID, use_item_packet(scroll));
    drain(&mut rx);

    put_item(&mut world, sword);
    let put = ex_of(&drain(&mut rx), opcodes::EX_BLESS_OPTION_PUT_ITEM);
    assert_eq!(put[0][3], 1, "taken");

    world.force_roll(15);
    press(&mut world, SCROLL, sword);
    let out = drain(&mut rx);
    assert!(!blessed(&world, sword));
    assert_eq!(
        ints(&ex_of(&out, opcodes::EX_BLESS_OPTION_ENCHANT)[0]),
        vec![SCROLL, 0],
        "a failure answers with the success code"
    );
    assert_eq!(count(&world, SCROLL), 1);

    world.force_roll(14);
    press(&mut world, SCROLL, sword);
    let out = drain(&mut rx);
    assert!(blessed(&world, sword));
    assert_eq!(
        ints(&ex_of(&out, opcodes::EX_BLESS_OPTION_ENCHANT)[0]),
        vec![SCROLL, 0]
    );
    assert_eq!(count(&world, SCROLL), 0);
    assert!(
        drain_db(&mut db_rx).iter().any(|c| matches!(
            c,
            db::DbCommand::SetItemBlessed { object_id, blessed: true } if *object_id == sword
        )),
        "the blessing is stored at once"
    );
    assert!(
        world.objects.has_component::<BlessingRequest>(&P),
        "the request outlives the enchant"
    );
}

/// An already blessed item is refused when put in; pressed anyway, it
/// spends nothing and 3 s later the window is reopened.
#[test]
fn an_already_blessed_item_reopens_the_window_later() {
    let mut world = world();
    let mut rx = ingame_player(&mut world, CID, P, 0, 0, 0);
    let scroll = give(&mut world, SCROLL, 1);
    let sword = give(&mut world, SWORD, 1);
    world
        .objects
        .get_component_mut::<Inventory>(&P)
        .unwrap()
        .set_blessed(sword, true);
    on_packet(&mut world, CID, use_item_packet(scroll));
    drain(&mut rx);

    put_item(&mut world, sword);
    let out = drain(&mut rx);
    assert!(has_sm(
        &out,
        sm_ids::AUGMENTATION_REQUIREMENTS_ARE_NOT_FULFILLED
    ));
    assert_eq!(ex_of(&out, opcodes::EX_BLESS_OPTION_PUT_ITEM)[0][3], 0);

    press(&mut world, SCROLL, sword);
    assert!(ex_of(&drain(&mut rx), opcodes::EX_BLESS_OPTION_ENCHANT).is_empty());
    assert_eq!(count(&world, SCROLL), 1, "nothing spent");

    advance_ticks(&mut world, crate::scheduler::ms_to_ticks(3000));
    let out = drain(&mut rx);
    assert_eq!(
        ints(&ex_of(&out, opcodes::EX_BLESS_OPTION_ENCHANT)[0]),
        vec![0, 0]
    );
    assert_eq!(
        ints(&ex_of(&out, opcodes::EX_OPEN_BLESS_OPTION_SCROLL)[0]),
        vec![SCROLL, 1_500_000]
    );
}

/// A second scroll used while the window is up keeps the first request, so
/// the press spends the first scroll's kind.
#[test]
fn a_second_scroll_keeps_the_first_request() {
    let mut world = world();
    let mut rx = ingame_player(&mut world, CID, P, 0, 0, 0);
    let first = give(&mut world, SCROLL, 1);
    let second = give(&mut world, OTHER_SCROLL, 1);
    let sword = give(&mut world, SWORD, 1);
    on_packet(&mut world, CID, use_item_packet(first));
    on_packet(&mut world, CID, use_item_packet(second));
    let open = ex_of(&drain(&mut rx), opcodes::EX_OPEN_BLESS_OPTION_SCROLL);
    assert_eq!(
        ints(&open[1])[0],
        OTHER_SCROLL,
        "the window shows the new id"
    );

    world.force_roll(99);
    press(&mut world, OTHER_SCROLL, sword);
    assert_eq!(count(&world, SCROLL), 0, "the request's scroll is spent");
    assert_eq!(count(&world, OTHER_SCROLL), 1);
}

/// Cancel drops the request; a press without one is an error. The rate list
/// echoes its two ids.
#[test]
fn cancel_ends_the_request_and_the_rate_list_echoes() {
    let mut world = world();
    let mut rx = ingame_player(&mut world, CID, P, 0, 0, 0);
    let scroll = give(&mut world, SCROLL, 1);
    let sword = give(&mut world, SWORD, 1);
    on_packet(&mut world, CID, use_item_packet(scroll));
    drain(&mut rx);

    on_packet(
        &mut world,
        CID,
        ex_packet(cp::ex_opcodes::EX_BLESS_OPTION_CANCEL, &[]),
    );
    let out = drain(&mut rx);
    assert_eq!(ex_of(&out, opcodes::EX_BLESS_OPTION_CANCEL)[0][3], 1);
    assert!(!world.objects.has_component::<BlessingRequest>(&P));

    press(&mut world, SCROLL, sword);
    assert_eq!(
        ints(&ex_of(&drain(&mut rx), opcodes::EX_BLESS_OPTION_ENCHANT)[0]),
        vec![0, 2]
    );
    assert_eq!(count(&world, SCROLL), 1);

    let mut w = PacketWriter::new();
    w.write_i32(7);
    w.write_i32(8);
    on_packet(
        &mut world,
        CID,
        ex_packet(cp::ex_opcodes::EX_BLESS_OPTION_PROB_LIST, &w.into_bytes()),
    );
    assert_eq!(
        ints(&ex_of(&drain(&mut rx), opcodes::EX_BLESS_OPTION_PROB_LIST)[0]),
        vec![7, 8, 0, 0]
    );
}

/// The item list marks a blessed item with the `BLESSED` bit and its one
/// trailing byte.
#[test]
fn a_blessed_item_carries_the_mask() {
    let mut world = world();
    let _rx = ingame_player(&mut world, CID, P, 0, 0, 0);
    let sword = give(&mut world, SWORD, 1);
    let entry = |world: &World| {
        let inv = world.objects.get_component::<Inventory>(&P).unwrap();
        let mut w = PacketWriter::new();
        crate::network::enter_world::write_item_entry(
            &mut w,
            inv.by_object_id(sword).unwrap(),
            world.data.item_data.get(SWORD).unwrap(),
            false,
        );
        w.into_bytes()
    };
    let plain = entry(&world);
    world
        .objects
        .get_component_mut::<Inventory>(&P)
        .unwrap()
        .set_blessed(sword, true);
    let marked = entry(&world);
    assert_eq!(i16::from_le_bytes([plain[0], plain[1]]), 0);
    assert_eq!(i16::from_le_bytes([marked[0], marked[1]]), 0x80);
    assert_eq!(marked.len(), plain.len() + 1);
    assert_eq!(*marked.last().unwrap(), 1);
}

/// A worn item blessed gets every `ON_BLESSING` row, its enchant unread;
/// taking it off keeps them; a class change takes them.
#[test]
fn a_worn_blessing_grants_every_row_and_outlives_the_unequip() {
    let mut world = world();
    let _rx = ingame_player(&mut world, CID, P, 0, 0, 0);
    let scroll = give(&mut world, SCROLL, 1);
    let sword = give(&mut world, SWORD, 1);
    items::use_equipable_item(&mut world, CID, P, sword);
    on_packet(&mut world, CID, use_item_packet(scroll));
    world.force_roll(0);
    press(&mut world, SCROLL, sword);
    assert!(granted(&world, BLESS_PASSIVE) && granted(&world, BLESS_PASSIVE_5));

    items::use_equipable_item(&mut world, CID, P, sword);
    assert!(
        granted(&world, BLESS_PASSIVE) && granted(&world, BLESS_PASSIVE_5),
        "the unequip leaves them"
    );

    item_skills::on_class_change(&mut world, P);
    assert!(!granted(&world, BLESS_PASSIVE) && !granted(&world, BLESS_PASSIVE_5));
}

/// Equipping a blessed item adds all its rows: its own pass reads the
/// enchant, but the every-worn pass that follows counts the item too and
/// reads none.
#[test]
fn equipping_a_blessed_item_ignores_its_enchant() {
    let mut world = world();
    let _rx = ingame_player(&mut world, CID, P, 0, 0, 0);
    let sword = give(&mut world, SWORD, 1);
    {
        let inv = world.objects.get_component_mut::<Inventory>(&P).unwrap();
        inv.set_blessed(sword, true);
        inv.set_enchant_level(sword, 3);
    }
    items::use_equipable_item(&mut world, CID, P, sword);
    assert!(
        granted(&world, BLESS_PASSIVE) && granted(&world, BLESS_PASSIVE_5),
        "+3 under the row's 5 still gets it"
    );
}

/// An unblessed item's rows never count.
#[test]
fn an_unblessed_item_grants_no_blessing_rows() {
    let mut world = world();
    let _rx = ingame_player(&mut world, CID, P, 0, 0, 0);
    let sword = give(&mut world, SWORD, 1);
    let chest = give(&mut world, CHEST, 1);
    items::use_equipable_item(&mut world, CID, P, sword);
    items::use_equipable_item(&mut world, CID, P, chest);
    assert!(!granted(&world, BLESS_PASSIVE) && !granted(&world, BLESS_PASSIVE_5));
}

/// The dist's blessing rows load as `ON_BLESSING`, and the four scrolls
/// carry the handler.
#[test]
fn the_dist_blessing_rows_and_scrolls_load() {
    let data = dist::items_owned();
    let rows = data
        .all()
        .flat_map(|t| &t.typed_skills)
        .filter(|s| s.kind == ItemSkillType::OnBlessing)
        .count();
    assert_eq!(rows, 2464);
    let mut scrolls: Vec<i32> = data
        .all()
        .filter(|t| t.handler == ItemHandler::BlessingScrolls)
        .map(|t| t.item_id)
        .collect();
    scrolls.sort_unstable();
    assert_eq!(scrolls, vec![94184, 94208, 97338, 97339]);
}

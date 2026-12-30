//! Warehouse, freight (including a send to an offline character) and
//! crystallizing.

use super::*;

/// Warehouse deposit → the item moves inventory→warehouse; withdraw moves it
/// back; and the save gathers both containers with the right `loc`s (so a
/// deposit survives relog).
#[test]
fn warehouse_deposit_withdraw_and_persist() {
    use data::model::inventory::{Inventory, Warehouse};
    let (mut world, ..) = admin_world();
    world.data.item_data = dist::items_owned();
    world.id_pool = 0x4000_0000..0x4000_0100;
    let mut rx = ingame_player_access(&mut world, 1, 9400, 0);
    drain(&mut rx);
    inventory::add_inventory_item(&mut world, 9400, 57, 1000).expect("adena");
    stand_at_warehouse_keeper(&mut world, 9400, NPC_OID);
    warehouse::set_active(
        &mut world,
        9400,
        data::model::components::commerce::ActiveWarehouse::Private,
    );
    let inv_adena = |w: &World| {
        w.objects
            .get_component::<Inventory>(&9400)
            .unwrap()
            .count_of(57)
    };
    let wh_adena = |w: &World| {
        w.objects
            .get_component::<Warehouse>(&9400)
            .unwrap()
            .0
            .count_of(57)
    };
    let adena_oid = item_oid(&world, 9400, 57);

    // Deposit 400.
    let mut w = PacketWriter::new();
    w.write_u8(cop::SEND_WARE_HOUSE_DEPOSIT_LIST);
    w.write_i32(1);
    w.write_i32(adena_oid);
    w.write_i64(400);
    on_packet(&mut world, 1, w.into_bytes());
    assert_eq!(inv_adena(&world), 570, "400 and the 30 fee left inventory");
    assert_eq!(wh_adena(&world), 400, "400 in warehouse");

    // The whole persisted set carries both containers with distinct locs.
    let save = build_save_data(&world, 9400).expect("save");
    let inv_row = save
        .items
        .iter()
        .find(|r| r.item_id == 57 && r.loc == "INVENTORY")
        .expect("inv adena row");
    let wh_row = save
        .items
        .iter()
        .find(|r| r.item_id == 57 && r.loc == "WAREHOUSE")
        .expect("wh adena row");
    assert_eq!((inv_row.count, wh_row.count), (570, 400));

    // Withdraw 150 back.
    let wh_oid = world
        .objects
        .get_component::<Warehouse>(&9400)
        .unwrap()
        .0
        .items()
        .iter()
        .find(|it| it.item_id == 57)
        .unwrap()
        .object_id;
    let mut w = PacketWriter::new();
    w.write_u8(cop::SEND_WARE_HOUSE_WITH_DRAW_LIST);
    w.write_i32(1);
    w.write_i32(wh_oid);
    w.write_i64(150);
    world.tick += 20; // past the transaction flood protector
    on_packet(&mut world, 1, w.into_bytes());
    assert_eq!(wh_adena(&world), 250, "150 withdrawn");
    assert_eq!(inv_adena(&world), 720, "back in inventory");
}

/// Crystallizing a D-grade item destroys it and yields its `crystal_count` of
/// Crystal (D-grade) (1458) — but only with the Crystallize skill.
#[test]
fn crystallize_item_yields_crystals_when_skilled() {
    use data::model::inventory::Inventory;
    let (mut world, ..) = admin_world();
    world.data.item_data = dist::items_owned();
    world.id_pool = 0x4000_0000..0x4000_0100;
    // Leather Boots (40): D-grade with a crystal count.
    let cc = world.data.item_data.get(40).unwrap().crystal_count;
    assert!(cc > 0, "test item is crystallizable");

    let mut rx = ingame_player_access(&mut world, 1, 9500, 0);
    drain(&mut rx);
    inventory::add_inventory_item(&mut world, 9500, 40, 1).expect("boots");
    let boots_oid = item_oid(&world, 9500, 40);
    let crystallize = |oid: i32| -> Vec<u8> {
        let mut w = PacketWriter::new();
        w.write_u8(cop::REQUEST_CRYSTALLIZE_ITEM);
        w.write_i32(oid);
        w.write_i64(1);
        w.into_bytes()
    };

    // No skill → refused, boots keep.
    on_packet(&mut world, 1, crystallize(boots_oid));
    assert_eq!(
        world
            .objects
            .get_component::<Inventory>(&9500)
            .unwrap()
            .count_of(40),
        1,
        "no skill, no crystallize"
    );

    // Grant Crystallize (248) level 1, then crystallize.
    world
        .objects
        .get_component_mut::<SkillBook>(&9500)
        .unwrap()
        .0
        .insert(248, 1);
    // Java needs the estimate open first (`isInCrystallize`).
    on_packet(&mut world, 1, crystallize(boots_oid));
    assert_eq!(
        world
            .objects
            .get_component::<Inventory>(&9500)
            .unwrap()
            .count_of(40),
        1,
        "no estimate, no crystallize"
    );
    let mut estimate = Vec::new();
    estimate.extend_from_slice(&boots_oid.to_le_bytes());
    estimate.extend_from_slice(&1i64.to_le_bytes());
    on_packet(
        &mut world,
        1,
        ex_packet(
            network::client_packets::ex_opcodes::REQUEST_CRYSTALLIZE_ESTIMATE,
            &estimate,
        ),
    );
    on_packet(&mut world, 1, crystallize(boots_oid));
    let inv = world.objects.get_component::<Inventory>(&9500).unwrap();
    assert_eq!(inv.count_of(40), 0, "boots crystallized away");
    assert_eq!(
        inv.count_of(1458),
        cc as i64,
        "got crystal_count Crystal (D-grade)"
    );
}

/// Freight (the account-package warehouse): the `package_withdraw` half. Seed
/// the container as if another character had sent items, withdraw part of it,
/// and confirm it persists with `loc="FREIGHT"`.
#[test]
fn freight_withdraw_and_persist() {
    use data::model::inventory::{Freight, Inventory};
    let (mut world, ..) = admin_world();
    world.data.item_data = dist::items_owned();
    world.id_pool = 0x4000_0000..0x4000_0100;
    let mut rx = ingame_player_access(&mut world, 1, 9600, 0);
    drain(&mut rx);

    // Seed 300 adena into the freight (as if sent by another character).
    let fr_oid = world.alloc_object_id().unwrap();
    {
        let World { objects, data, .. } = &mut world;
        objects
            .get_component_mut::<Freight>(&9600)
            .unwrap()
            .0
            .add_item(&data.item_data, fr_oid, 57, 300);
    }

    // package_withdraw → active = freight, window opens.
    stand_at_warehouse_keeper(&mut world, 9600, NPC_OID);
    warehouse::open_freight_withdraw(&mut world, 1);
    let withdraw = {
        let mut w = PacketWriter::new();
        w.write_u8(cop::SEND_WARE_HOUSE_WITH_DRAW_LIST);
        w.write_i32(1);
        w.write_i32(fr_oid);
        w.write_i64(120);
        w.into_bytes()
    };
    on_packet(&mut world, 1, withdraw);

    assert_eq!(
        world
            .objects
            .get_component::<Freight>(&9600)
            .unwrap()
            .0
            .count_of(57),
        180,
        "180 left in freight"
    );
    assert_eq!(
        world
            .objects
            .get_component::<Inventory>(&9600)
            .unwrap()
            .count_of(57),
        120,
        "120 withdrawn to inventory"
    );

    // Persisted with its own loc alongside inventory + warehouse.
    let save = build_save_data(&world, 9600).expect("save");
    let fr_row = save
        .items
        .iter()
        .find(|r| r.item_id == 57 && r.loc == "FREIGHT")
        .expect("freight row");
    assert_eq!(fr_row.count, 180);
    assert!(
        save.items
            .iter()
            .any(|r| r.item_id == 57 && r.loc == "INVENTORY" && r.count == 120),
        "inventory row"
    );
}

/// **Freighting items to another character on the account.** `package_deposit`
/// offers the account's other characters, the send window lists only
/// `is_freightable` items, and the send itself charges `FreightPrice` per slot
/// and writes the items to the (offline) recipient's freight rows.
#[test]
fn freight_send_delivers_to_an_offline_character() {
    use data::model::components::player::LastFolkNpc;
    use data::model::inventory::Inventory;

    let (mut world, mut db, _link) = quest_test_world();
    world.data.item_data = dist::items_owned();
    world.id_pool = 0x4400_0000..0x4400_0200;

    // The sender, with a second character (9902 "Alt") on the account.
    let chr = dummy_char(9901, "Sender");
    let bundle = Player::from_char(&world.data, &chr);
    let mut rx = ingame_bundle(
        &mut world,
        1,
        vec![dummy_char(9901, "Sender"), dummy_char(9902, "Alt")],
        bundle,
    );

    // A freight manager in range (the send checks the last folk NPC).
    add_test_npc(&mut world, NPC_OID, 30001, "Warehouse", 70, 0, 0, 0);
    world.objects.add_components(&9901, LastFolkNpc(NPC_OID));

    // **No item below id 10000 declares `is_freightable` on this dist** — every
    // one of the 3416 that do is later-chronicle (10649+). Java's gate is the
    // same, so the freight can only ever carry those; 10649 (Feather of
    // Blessing) is the lowest and stands in for the mechanism here.
    const FREIGHTABLE: i32 = 10649;
    assert!(
        world
            .data
            .item_data
            .get(FREIGHTABLE)
            .unwrap()
            .is_freightable,
        "fixture assumption: 10649 is freightable"
    );
    inventory::add_inventory_item(&mut world, 9901, FREIGHTABLE, 10).unwrap();
    inventory::add_inventory_item(&mut world, 9901, 57, 5_000).unwrap();
    let crystal = item_oid(&world, 9901, FREIGHTABLE);
    drain(&mut rx);

    // `package_deposit` → the account's other characters.
    handle_request_bypass_to_server(
        &mut world,
        1,
        &bypass_body(&format!("npc_{NPC_OID}_package_deposit")),
    );
    let list = drain(&mut rx)
        .into_iter()
        .find(|p| p[0] == server_packets::opcodes::PACKAGE_TO_LIST)
        .expect("the send-to list");
    assert_eq!(
        i32::from_le_bytes([list[1], list[2], list[3], list[4]]),
        1,
        "one other character on the account"
    );

    // The send window lists the freightable item.
    let mut w = PacketWriter::new();
    w.write_u8(cop::REQUEST_PACKAGE_SENDABLE_ITEM_LIST);
    w.write_i32(9902);
    on_packet(&mut world, 1, w.into_bytes());
    assert!(
        drain(&mut rx)
            .iter()
            .any(|p| p[0] == server_packets::opcodes::PACKAGE_SENDABLE_LIST),
        "the sendable-item window opens"
    );
    // The DB answers the window's read of the offline recipient's freight.
    crate::game_loop::commerce::warehouse::on_freight_preview(&mut world, 1, 9902, Vec::new());

    // Send 4 crystals: they leave the inventory, the 1000-adena slot fee is
    // charged, and the delivery is written to the offline recipient's rows.
    drain_db(&mut db);
    let mut w = PacketWriter::new();
    w.write_u8(cop::REQUEST_PACKAGE_SEND);
    w.write_i32(9902);
    w.write_i32(1);
    w.write_i32(crystal);
    w.write_i64(4);
    on_packet(&mut world, 1, w.into_bytes());

    let inv = world.objects.get_component::<Inventory>(&9901).unwrap();
    assert_eq!(inv.count_of(FREIGHTABLE), 6, "4 items left the sender");
    assert_eq!(inv.count_of(57), 4_000, "the 1000-adena fee was charged");
    let cmds = drain_db(&mut db);
    let saved = cmds.iter().position(
        |c| matches!(c, db::DbCommand::StorePlayer { save } if save.base.object_id == 9901),
    );
    let sent = cmds
        .iter()
        .position(|c| matches!(c, db::DbCommand::AddFreightItems { .. }));
    assert!(
        saved.is_some() && saved < sent,
        "the sender is saved without the items before the recipient has them"
    );
    let delivered = cmds.into_iter().find_map(|c| match c {
        db::DbCommand::AddFreightItems {
            owner_id: 9902,
            items,
            ..
        } => Some(items),
        _ => None,
    });
    let items = delivered.expect("the freight rows were written");
    assert_eq!(items.len(), 1);
    assert_eq!((items[0].item_id, items[0].count), (FREIGHTABLE, 4));
}

/// **The freight refuses what it may not carry.** A non-freightable item and a
/// recipient who isn't on the account both leave everything where it is.
#[test]
fn freight_send_refuses_bad_items_and_strangers() {
    use data::model::components::player::LastFolkNpc;
    use data::model::inventory::Inventory;

    let (mut world, _db, _link) = quest_test_world();
    world.data.item_data = dist::items_owned();
    world.id_pool = 0x4500_0000..0x4500_0200;
    let chr = dummy_char(9903, "Sender");
    let bundle = Player::from_char(&world.data, &chr);
    let mut rx = ingame_bundle(
        &mut world,
        1,
        vec![dummy_char(9903, "Sender"), dummy_char(9904, "Alt")],
        bundle,
    );
    add_test_npc(&mut world, NPC_OID, 30001, "Warehouse", 70, 0, 0, 0);
    world.objects.add_components(&9903, LastFolkNpc(NPC_OID));

    // Adena — like every other Interlude-range item on this dist — is not
    // freightable; 10649 is, and stands in for a legal cargo below.
    inventory::add_inventory_item(&mut world, 9903, 57, 5_000).unwrap();
    inventory::add_inventory_item(&mut world, 9903, 10649, 5).unwrap();
    assert!(
        !world.data.item_data.get(1458).unwrap().is_freightable,
        "Crystal (D) — an Interlude item — may not be freighted"
    );
    let (adena_oid, crystal) = (item_oid(&world, 9903, 57), item_oid(&world, 9903, 10649));
    drain(&mut rx);

    // A non-freightable line aborts the whole send.
    let mut w = PacketWriter::new();
    w.write_u8(cop::REQUEST_PACKAGE_SEND);
    w.write_i32(9904);
    w.write_i32(1);
    w.write_i32(adena_oid);
    w.write_i64(100);
    on_packet(&mut world, 1, w.into_bytes());
    assert_eq!(
        world
            .objects
            .get_component::<Inventory>(&9903)
            .unwrap()
            .count_of(57),
        5_000,
        "a non-freightable item is refused, fee included"
    );

    // A recipient who isn't on the account is refused too.
    let mut w = PacketWriter::new();
    w.write_u8(cop::REQUEST_PACKAGE_SEND);
    w.write_i32(7777);
    w.write_i32(1);
    w.write_i32(crystal);
    w.write_i64(5);
    on_packet(&mut world, 1, w.into_bytes());
    let inv = world.objects.get_component::<Inventory>(&9903).unwrap();
    assert_eq!(inv.count_of(10649), 5, "nothing was sent to a stranger");
    assert_eq!(inv.count_of(57), 5_000, "and no fee was taken");
}

/// A sender (`sender`, holding `stacks` and 5,000 adena at a freight manager)
/// with a second character, `sender + 1`, on the account.
fn freight_sender(
    sender: i32,
    stacks: &[(i32, i64)],
) -> (World, UnboundedReceiver<bytes::Bytes>, db::CmdRx) {
    let (mut world, db, _link) = quest_test_world();
    world.data.item_data = dist::items_owned();
    world.id_pool = 0x4600_0000..0x4600_0200;
    let bundle = Player::from_char(&world.data, &dummy_char(sender, "Sender"));
    let mut rx = ingame_bundle(
        &mut world,
        1,
        vec![dummy_char(sender, "Sender"), dummy_char(sender + 1, "Alt")],
        bundle,
    );
    add_test_npc(&mut world, NPC_OID, 30001, "Warehouse", 70, 0, 0, 0);
    world.objects.add_components(
        &sender,
        data::model::components::player::LastFolkNpc(NPC_OID),
    );
    for &(item_id, count) in stacks {
        inventory::add_inventory_item(&mut world, sender, item_id, count).unwrap();
    }
    inventory::add_inventory_item(&mut world, sender, 57, 5_000).unwrap();
    drain(&mut rx);
    (world, rx, db)
}

fn send_package(world: &mut World, recipient: i32, lines: &[(i32, i64)]) {
    let mut w = PacketWriter::new();
    w.write_u8(cop::REQUEST_PACKAGE_SEND);
    w.write_i32(recipient);
    w.write_i32(lines.len() as i32);
    for &(object_id, count) in lines {
        w.write_i32(object_id);
        w.write_i64(count);
    }
    on_packet(world, 1, w.into_bytes());
}

/// What an `AddFreightItems` for `owner` wrote, as (item id, count).
fn freight_rows(db: &mut db::CmdRx, owner: i32) -> Vec<(i32, i64)> {
    drain_db(db)
        .into_iter()
        .filter_map(|c| match c {
            db::DbCommand::AddFreightItems {
                owner_id, items, ..
            } if owner_id == owner => Some(items),
            _ => None,
        })
        .flatten()
        .map(|r| (r.item_id, r.count))
        .collect()
}

/// **One stack named on two lines (N-1, then N) is not copied.** Both lines
/// passed against the untouched stack and an offline recipient was credited
/// with 2N-1, at once or after the send had waited for the freight preview.
#[test]
fn freight_send_refuses_one_stack_named_twice_offline() {
    let (mut world, _rx, mut db) = freight_sender(9911, &[(10649, 10)]);
    let feather = item_oid(&world, 9911, 10649);
    let lines = [(feather, 9), (feather, 10)];

    // Without a preview the send used to be held and run by its arrival.
    send_package(&mut world, 9912, &lines);
    warehouse::on_freight_preview(&mut world, 1, 9912, Vec::new());
    assert!(freight_rows(&mut db, 9912).is_empty(), "held send");
    // With the preview there it used to run at once.
    world.tick += 1_000;
    send_package(&mut world, 9912, &lines);
    assert!(freight_rows(&mut db, 9912).is_empty(), "direct send");

    let inv = world
        .objects
        .get_component::<data::model::inventory::Inventory>(&9911)
        .unwrap();
    assert_eq!(inv.count_of(10649), 10, "the stack stays");
    assert_eq!(inv.count_of(57), 5_000, "no fee");
}

/// The same request to a recipient who is in game.
#[test]
fn freight_send_refuses_one_stack_named_twice_online() {
    use data::model::inventory::{Freight, Inventory};
    let (mut world, _rx, _db) = freight_sender(9913, &[(10649, 10)]);
    let _alt = ingame_player_access(&mut world, 2, 9914, 0);
    let feather = item_oid(&world, 9913, 10649);

    send_package(&mut world, 9914, &[(feather, 9), (feather, 10)]);

    let freight = world.objects.get_component::<Freight>(&9914).unwrap();
    assert_eq!(freight.0.count_of(10649), 0, "nothing arrived");
    let inv = world.objects.get_component::<Inventory>(&9913).unwrap();
    assert_eq!(inv.count_of(10649), 10, "the stack stays");
    assert_eq!(inv.count_of(57), 5_000, "no fee");

    // A plain send of the stack still arrives.
    world.tick += 1_000;
    send_package(&mut world, 9914, &[(feather, 4)]);
    let freight = world.objects.get_component::<Freight>(&9914).unwrap();
    assert_eq!(freight.0.count_of(10649), 4);
}

/// Two different stacks in one send both go, for a fee each.
#[test]
fn freight_send_carries_two_different_items() {
    let (mut world, _rx, mut db) = freight_sender(9915, &[]);
    let second = (10650..60_000)
        .find(|&id| {
            world
                .data
                .item_data
                .get(id)
                .is_some_and(|t| t.is_freightable && t.is_stackable)
        })
        .expect("a second freightable stack");
    for id in [10649, second] {
        inventory::add_inventory_item(&mut world, 9915, id, 10).unwrap();
    }
    let lines = [
        (item_oid(&world, 9915, 10649), 4),
        (item_oid(&world, 9915, second), 10),
    ];
    warehouse::on_freight_preview(&mut world, 1, 9916, Vec::new());
    send_package(&mut world, 9916, &lines);

    let mut rows = freight_rows(&mut db, 9916);
    rows.sort_unstable();
    assert_eq!(rows, [(10649, 4), (second, 10)]);
    let inv = world
        .objects
        .get_component::<data::model::inventory::Inventory>(&9915)
        .unwrap();
    assert_eq!((inv.count_of(10649), inv.count_of(second)), (6, 0));
    assert_eq!(inv.count_of(57), 3_000, "1,000 a line");
}

/// `remove_inventory_item_change` takes all of `count` or nothing: a caller
/// that then hands out `count` cannot hand out more than was there.
#[test]
fn removing_more_than_the_stack_takes_nothing() {
    let (mut world, ..) = freight_sender(9917, &[(10649, 10)]);
    let feather = item_oid(&world, 9917, 10649);
    assert!(inventory::remove_inventory_item_change(&mut world, 9917, feather, 11).is_none());
    let held = |w: &World| {
        w.objects
            .get_component::<data::model::inventory::Inventory>(&9917)
            .unwrap()
            .count_of(10649)
    };
    assert_eq!(held(&world), 10);
    assert!(inventory::remove_inventory_item_change(&mut world, 9917, feather, 10).is_some());
    assert_eq!(held(&world), 0);
}

/// What `owner`'s freight holds of an item, in the world.
fn live_freight(world: &World, owner: i32, item_id: i32) -> i64 {
    world
        .objects
        .get_component::<data::model::inventory::Freight>(&owner)
        .map_or(0, |f| f.0.count_of(item_id))
}

/// A recipient without a client may still be in the world: a disconnect waiting
/// out its combat time, an unattended shop. Rows written past them went with
/// their next save.
#[test]
fn freight_reaches_a_recipient_who_is_here_without_a_client() {
    let (mut world, _rx, mut db) = freight_sender(9918, &[(10649, 10)]);
    let feather = item_oid(&world, 9918, 10649);
    let _alt = ingame_player(&mut world, 2, 9919, 0, 0, 0);
    world
        .objects
        .get_component_mut::<model::components::combat::AttackState>(&9919)
        .unwrap()
        .stance_until_tick = world.tick + 100;
    on_disconnect(&mut world, 2);
    assert!(world.objects.has_component::<Player>(&9919), "lingers");
    drain_db(&mut db);

    send_package(&mut world, 9919, &[(feather, 4)]);

    assert_eq!(live_freight(&world, 9919, 10649), 4);
    assert_eq!(item_count(&world, 9918, 10649), 6);
    assert!(
        freight_rows(&mut db, 9919).is_empty(),
        "stored with the recipient, not beside them"
    );
}

/// The same for one whose client is loading the world: the rows are written and
/// the waiting character has the items as well.
#[test]
fn freight_reaches_a_recipient_who_is_entering() {
    let (mut world, _rx, mut db) = freight_sender(9921, &[(10649, 10)]);
    let feather = item_oid(&world, 9921, 10649);
    let _alt = entering_player(&mut world, 2, 9922, 0, 0, 0);
    drain_db(&mut db);

    send_package(&mut world, 9922, &[(feather, 4)]);

    let cmds = drain_db(&mut db);
    let sender = cmds.iter().position(|c| match c {
        db::DbCommand::StorePlayer { save } => save.base.object_id == 9921,
        _ => false,
    });
    let stored = cmds.iter().position(|c| {
        matches!(
            c,
            db::DbCommand::StoreOfflineItems {
                owner_id: 9922,
                loc: "FREIGHT",
                ..
            }
        )
    });
    assert!(sender.is_some() && sender < stored, "the sender is first");
    handle_enter_world(&mut world, 2);
    assert_eq!(live_freight(&world, 9922, 10649), 4);
}

/// Without object ids for the parcel nothing leaves the sender.
#[test]
fn freight_without_object_ids_moves_nothing() {
    let (mut world, _rx, _db) = freight_sender(9923, &[(10649, 10)]);
    let feather = item_oid(&world, 9923, 10649);
    let _alt = ingame_player(&mut world, 2, 9924, 0, 0, 0);
    world.id_pool = 0..0;

    send_package(&mut world, 9924, &[(feather, 4)]);

    assert_eq!(item_count(&world, 9923, 10649), 10);
    assert_eq!(item_count(&world, 9923, 57), 5_000, "no fee either");
    assert_eq!(live_freight(&world, 9924, 10649), 0);
}

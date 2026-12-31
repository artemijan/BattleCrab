use super::*;
use commons::number::ToNumber;

fn move_stored(world: &mut World, opcode: u8, item_oid: i32, count: i64) {
    let list = packet_body(&[&1, &item_oid, &count]);
    send(world, 1, opcode, list);
}

fn saved_adena(world: &World, oid: i32, loc: &str) -> Option<i64> {
    let save = build_save_data(world, oid).expect("save");
    let mut rows = save.items.iter();
    rows.find(|r| r.item_id == 57 && r.loc == loc)
        .map(|r| r.count)
}

#[test]
fn warehouse_deposit_withdraw_and_persist() {
    use data::model::inventory::Warehouse;
    let (mut world, [_rx]) = players_with_items([(9400, 0)]);
    inventory::add_inventory_item(&mut world, 9400, 57, 1000).expect("adena");
    stand_at_warehouse_keeper(&mut world, 9400, NPC_OID);
    warehouse::set_active(
        &mut world,
        9400,
        data::model::components::commerce::ActiveWarehouse::Private,
    );
    let inv_adena = |w: &World| w.bag(9400).count_of(57);
    let wh_adena = |w: &World| w.comp::<Warehouse>(9400).0.count_of(57);
    let adena_oid = item_oid(&world, 9400, 57);

    move_stored(
        &mut world,
        cop::SEND_WARE_HOUSE_DEPOSIT_LIST,
        adena_oid,
        400,
    );
    assert_eq!(inv_adena(&world), 570, "400 and the 30 fee left inventory");
    assert_eq!(wh_adena(&world), 400, "400 in warehouse");

    let saved = ["INVENTORY", "WAREHOUSE"].map(|loc| saved_adena(&world, 9400, loc));
    assert_eq!(saved, [Some(570), Some(400)]);

    let wh_oid = world
        .comp::<Warehouse>(9400)
        .0
        .items()
        .iter()
        .find(|it| it.item_id == 57)
        .unwrap()
        .object_id;
    world.tick += 20;
    move_stored(&mut world, cop::SEND_WARE_HOUSE_WITH_DRAW_LIST, wh_oid, 150);
    assert_eq!(wh_adena(&world), 250, "150 withdrawn");
    assert_eq!(inv_adena(&world), 720, "back in inventory");
}

#[test]
fn crystallize_item_yields_crystals_when_skilled() {
    let (mut world, ..) = admin_world();
    world.data.item_data = dist::items_owned();
    world.id_pool = 0x4000_0000..0x4000_0100;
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

    on_packet(&mut world, 1, &crystallize(boots_oid));
    assert_eq!(world.bag(9500).count_of(40), 1, "no skill, no crystallize");

    world
        .objects
        .get_component_mut::<SkillBook>(&9500)
        .unwrap()
        .0
        .insert(248, 1);
    // Crystallizing is accepted only after the estimate has been opened.
    on_packet(&mut world, 1, &crystallize(boots_oid));
    assert_eq!(
        world.bag(9500).count_of(40),
        1,
        "no estimate, no crystallize"
    );
    let mut estimate = Vec::new();
    estimate.extend_from_slice(&boots_oid.to_le_bytes());
    estimate.extend_from_slice(&1i64.to_le_bytes());
    send_ex(
        &mut world,
        1,
        network::client_packets::ex_opcodes::REQUEST_CRYSTALLIZE_ESTIMATE,
        &estimate,
    );
    on_packet(&mut world, 1, &crystallize(boots_oid));
    let inv = world.bag(9500);
    assert_eq!(inv.count_of(40), 0, "boots crystallized away");
    assert_eq!(
        inv.count_of(1458),
        i64::from(cc),
        "got crystal_count Crystal (D-grade)"
    );
}

#[test]
fn freight_withdraw_and_persist() {
    use data::model::inventory::Freight;
    let (mut world, [_rx]) = players_with_items([(9600, 0)]);

    let fr_oid = world.alloc_object_id().unwrap();
    {
        let World { objects, data, .. } = &mut world;
        objects
            .get_component_mut::<Freight>(&9600)
            .unwrap()
            .0
            .add_item(&data.item_data, fr_oid, 57, 300);
    }

    stand_at_warehouse_keeper(&mut world, 9600, NPC_OID);
    warehouse::open_freight_withdraw(&mut world, 1);
    move_stored(&mut world, cop::SEND_WARE_HOUSE_WITH_DRAW_LIST, fr_oid, 120);

    assert_eq!(
        world.comp::<Freight>(9600).0.count_of(57),
        180,
        "180 left in freight"
    );
    assert_eq!(
        world.bag(9600).count_of(57),
        120,
        "120 withdrawn to inventory"
    );

    assert_eq!(saved_adena(&world, 9600, "FREIGHT"), Some(180));
    assert_eq!(
        saved_adena(&world, 9600, "INVENTORY"),
        Some(120),
        "inventory row"
    );
}

#[test]
fn freight_send_delivers_to_an_offline_character() {
    // No item below id 10000 is freightable on this dist; 10649 is the lowest
    // that is.
    const FREIGHTABLE: i32 = 10649;
    let (mut world, mut rx, mut db) = freight_sender(9901, &[(FREIGHTABLE, 10)]);
    assert!(
        world
            .data
            .item_data
            .get(FREIGHTABLE)
            .unwrap()
            .is_freightable,
        "fixture assumption: 10649 is freightable"
    );
    let feather = item_oid(&world, 9901, FREIGHTABLE);

    bypass(&mut world, 1, &format!("npc_{NPC_OID}_package_deposit"));
    let list = drain(&mut rx)
        .into_iter()
        .find(|p| p[0] == server_packets::opcodes::PACKAGE_TO_LIST)
        .expect("the send-to list");
    assert_eq!(
        i32::from_le_bytes([list[1], list[2], list[3], list[4]]),
        1,
        "one other character on the account"
    );

    send(
        &mut world,
        1,
        cop::REQUEST_PACKAGE_SENDABLE_ITEM_LIST,
        int_body(9902),
    );
    assert!(
        drain(&mut rx)
            .iter()
            .any(|p| p[0] == server_packets::opcodes::PACKAGE_SENDABLE_LIST),
        "the sendable-item window opens"
    );
    crate::game_loop::commerce::warehouse::on_freight_preview(&mut world, 1, 9902, Vec::new());

    drain_db(&mut db);
    send_package(&mut world, 9902, &[(feather, 4)]);

    let inv = world.bag(9901);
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
    assert_eq!(freight_rows(cmds, 9902), [(FREIGHTABLE, 4)]);
}

#[test]
fn freight_send_refuses_bad_items_and_strangers() {
    let (mut world, ..) = freight_sender(9903, &[(10649, 5)]);
    assert!(
        !world.data.item_data.get(1458).unwrap().is_freightable,
        "Crystal (D) — an Interlude item — may not be freighted"
    );
    let (adena, feather) = (item_oid(&world, 9903, 57), item_oid(&world, 9903, 10649));

    send_package(&mut world, 9904, &[(adena, 100)]);
    assert_eq!(
        adena_of(&world, 9903),
        5_000,
        "a non-freightable item is refused, fee included"
    );

    send_package(&mut world, 7777, &[(feather, 5)]);
    assert_eq!(
        item_count(&world, 9903, 10649),
        5,
        "nothing was sent to a stranger"
    );
    assert_eq!(adena_of(&world, 9903), 5_000, "and no fee was taken");
}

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
    w.write_i32(lines.len().to_i32());
    for &(object_id, count) in lines {
        w.write_i32(object_id);
        w.write_i64(count);
    }
    on_packet(world, 1, &w.into_bytes());
}

fn freight_rows(cmds: Vec<db::DbCommand>, owner: i32) -> Vec<(i32, i64)> {
    cmds.into_iter()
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

/// One stack named on two lines (N-1, then N) must be refused, or an offline or
/// online recipient is credited with 2N-1.
#[test]
fn freight_send_refuses_one_stack_named_twice() {
    for online in [false, true] {
        let (mut world, _rx, mut db) = freight_sender(9911, &[(10649, 10)]);
        let _alt = online.then(|| ingame_player_access(&mut world, 2, 9912, 0));
        let feather = item_oid(&world, 9911, 10649);
        let lines = [(feather, 9), (feather, 10)];

        send_package(&mut world, 9912, &lines);
        if !online {
            warehouse::on_freight_preview(&mut world, 1, 9912, Vec::new());
            assert!(
                freight_rows(drain_db(&mut db), 9912).is_empty(),
                "held send"
            );
            world.tick += 1_000;
            send_package(&mut world, 9912, &lines);
            assert!(
                freight_rows(drain_db(&mut db), 9912).is_empty(),
                "direct send"
            );
        }
        assert_eq!(live_freight(&world, 9912, 10649), 0, "nothing arrived");
        assert_eq!(
            item_count(&world, 9911, 10649),
            10,
            "the stack stays (online: {online})"
        );
        assert_eq!(adena_of(&world, 9911), 5_000, "no fee (online: {online})");

        if online {
            world.tick += 1_000;
            send_package(&mut world, 9912, &[(feather, 4)]);
            assert_eq!(live_freight(&world, 9912, 10649), 4);
        }
    }
}

#[test]
fn freight_send_carries_two_different_items() {
    let (mut world, _rx, mut db) = freight_sender(9915, &[]);
    let templates = world.data.item_data.all();
    let second = templates
        .filter(|t| t.item_id > 10649 && t.is_freightable && t.is_stackable)
        .map(|t| t.item_id)
        .min()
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

    let mut rows = freight_rows(drain_db(&mut db), 9916);
    rows.sort_unstable();
    assert_eq!(rows, [(10649, 4), (second, 10)]);
    let inv = world.bag(9915);
    assert_eq!((inv.count_of(10649), inv.count_of(second)), (6, 0));
    assert_eq!(inv.count_of(57), 3_000, "1,000 a line");
}

#[test]
fn removing_more_than_the_stack_takes_nothing() {
    let (mut world, ..) = freight_sender(9917, &[(10649, 10)]);
    let feather = item_oid(&world, 9917, 10649);
    assert!(inventory::remove_inventory_item_change(&mut world, 9917, feather, 11).is_none());
    let held = |w: &World| w.bag(9917).count_of(10649);
    assert_eq!(held(&world), 10);
    assert!(inventory::remove_inventory_item_change(&mut world, 9917, feather, 10).is_some());
    assert_eq!(held(&world), 0);
}

fn live_freight(world: &World, owner: i32, item_id: i32) -> i64 {
    let freight = world.comp_opt::<data::model::inventory::Freight>(owner);
    freight.map_or(0, |f| f.0.count_of(item_id))
}

#[test]
fn freight_reaches_a_recipient_who_is_here_without_a_client() {
    let (mut world, _rx, mut db) = freight_sender(9918, &[(10649, 10)]);
    let feather = item_oid(&world, 9918, 10649);
    let _alt = ingame_player(&mut world, 2, 9919, 0, 0, 0);
    drop_while_fighting(&mut world, 2, 9919, 100);
    drain_db(&mut db);

    send_package(&mut world, 9919, &[(feather, 4)]);

    assert_eq!(live_freight(&world, 9919, 10649), 4);
    assert_eq!(item_count(&world, 9918, 10649), 6);
    assert!(
        freight_rows(drain_db(&mut db), 9919).is_empty(),
        "stored with the recipient, not beside them"
    );
}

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

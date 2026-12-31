use super::*;

#[test]
fn augment_make_and_cancel() {
    let (mut world, mut rx, weapon, lifestone, gem) = refine_setup(9900);
    inventory::add_inventory_item(&mut world, 9900, 57, 200_000).unwrap();

    let mut confirm = PacketWriter::new();
    confirm.write_i32(weapon);
    confirm.write_i32(lifestone);
    drain(&mut rx);
    send_ex(
        &mut world,
        1,
        cp::ex_opcodes::REQUEST_CONFIRM_REFINER_ITEM,
        &confirm.into_bytes(),
    );
    let confirm_out = drain(&mut rx);
    assert!(
        confirm_out.iter().any(|p| is_ex(
            p,
            server_packets::opcodes::EX_PUT_INTENSIVE_RESULT_FOR_VARIATION_MAKE
        )),
        "confirm echoes fee"
    );

    world.force_rolls(std::iter::repeat_n(0, 8));
    send_refine(&mut world, weapon, lifestone, gem, 20);

    let inv = world.bag(9900);
    assert!(inv.is_augmented(weapon), "weapon augmented");
    assert_eq!(inv.count_of(8723), 0, "life stone consumed");
    assert_eq!(inv.count_of(2130), 0, "20 gemstones consumed");
    let (o1, o2) = inv.augmentation_of(weapon).unwrap();
    assert!(o1 != 0 && o2 != 0, "two options rolled");

    let save = build_save_data(&world, 9900).expect("save");
    let wrow = save
        .items
        .iter()
        .find(|r| r.object_id == weapon)
        .expect("weapon row");
    assert_eq!(
        (
            wrow.augment_mineral,
            wrow.augment_option1,
            wrow.augment_option2
        ),
        (8723, o1, o2),
        "augment persisted on the row"
    );
    let restored = Inventory::from_rows(&save.items);
    assert_eq!(
        restored.augmentation_of(weapon),
        Some((o1, o2)),
        "augment restored on reload"
    );

    send_ex(
        &mut world,
        1,
        cp::ex_opcodes::REQUEST_REFINE_CANCEL,
        &int_body(weapon),
    );
    let inv = world.bag(9900);
    assert!(!inv.is_augmented(weapon), "augment removed");
    assert_eq!(
        inv.count_of(57),
        200_000 - 95_000,
        "adena cancel fee charged"
    );
}

#[test]
fn augment_options_apply_while_the_item_is_equipped() {
    use data::item_data::SLOT_R_HAND;
    use data::item_data::kinds::ItemKind;
    use data::item_data::template::ItemStats;
    use data::model::stats::StatModifierType;
    use data::option_data::OptionEntry;
    const BLADE: i32 = 600;
    const BLADE_OID: i32 = 9500;

    let (mut world, ..) = test_world();
    let _rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let items = &mut world.data.item_data;
    items.insert_for_test(gear(BLADE, ItemKind::Weapon, SLOT_R_HAND));
    items.set_item_stats_for_test(
        BLADE,
        ItemStats {
            bonuses: vec![(Stat::PhysicalAttack, 100.0)],
            ..Default::default()
        },
    );
    for (id, stat, amount) in [
        (4001, Stat::PhysicalDefence, 200.0),
        (4002, Stat::PhysicalAttack, 100.0),
    ] {
        world.data.options.insert_for_test(OptionEntry {
            id,
            effects: vec![stat_modifier(stat, StatModifierType::Diff, amount)],
            ..Default::default()
        });
    }
    give_item(&mut world, 3001, BLADE_OID, BLADE, 1);
    let stats = |world: &World| (pcs(world, 3001).p_def, pcs(world, 3001).p_atk);
    let bare = stats(&world);

    use_item(&mut world, BLADE_OID);
    let plain = stats(&world);
    assert!(plain.1 > bare.1, "the blade itself: {bare:?} -> {plain:?}");
    use_item(&mut world, BLADE_OID);
    assert_eq!(stats(&world), bare, "off");

    world
        .bag_mut(3001)
        .set_augmentation(BLADE_OID, 8723, 4001, 4002);
    use_item(&mut world, BLADE_OID);
    let augmented = stats(&world);
    assert!(
        augmented.0 >= plain.0 + 200.0,
        "the +200 P.Def option applied: {plain:?} -> {augmented:?}"
    );
    assert!(
        augmented.1 >= plain.1 + 100.0,
        "…and the +100 P.Atk one: {plain:?} -> {augmented:?}"
    );

    use_item(&mut world, BLADE_OID);
    assert_eq!(stats(&world), bare, "both come back off, exactly");
}

fn confirm_gemstones(world: &mut World, [weapon, lifestone, gem]: [i32; 3], count: i64) {
    let body = packet_body(&[&weapon, &lifestone, &gem, &count]);
    send_ex(world, 1, cp::ex_opcodes::REQUEST_CONFIRM_GEMSTONE, &body);
}

#[test]
fn the_augment_window_confirms_each_slot() {
    let (mut world, mut rx, weapon, lifestone, gem) = refine_setup(9910);
    inventory::add_inventory_item(&mut world, 9910, 1458, 1).unwrap();
    let crystal = item_oid(&world, 9910, 1458);
    drain(&mut rx);

    send_ex(
        &mut world,
        1,
        cp::ex_opcodes::REQUEST_CONFIRM_TARGET_ITEM,
        &int_body(weapon),
    );
    assert!(
        drain(&mut rx).iter().any(|p| is_ex(
            p,
            server_packets::opcodes::EX_PUT_ITEM_RESULT_FOR_VARIATION_MAKE
        )),
        "the weapon is accepted"
    );

    send_ex(
        &mut world,
        1,
        cp::ex_opcodes::REQUEST_CONFIRM_TARGET_ITEM,
        &int_body(crystal),
    );
    let pkts = drain(&mut rx);
    assert!(
        !pkts.iter().any(|p| is_ex(
            p,
            server_packets::opcodes::EX_PUT_ITEM_RESULT_FOR_VARIATION_MAKE
        )),
        "an unsuitable item is not echoed"
    );
    assert!(
        ids_after_opcode(&pkts, server_packets::opcodes::SYSTEM_MESSAGE)
            .contains(&server_packets::sm_ids::THIS_IS_NOT_A_SUITABLE_ITEM)
    );

    confirm_gemstones(&mut world, [weapon, lifestone, gem], 20);
    assert!(
        drain(&mut rx).iter().any(|p| is_ex(
            p,
            server_packets::opcodes::EX_PUT_COMMISSION_RESULT_FOR_VARIATION_MAKE
        )),
        "the gemstone fee is accepted"
    );

    send_ex(
        &mut world,
        1,
        cp::ex_opcodes::REQUEST_CONFIRM_CANCEL_ITEM,
        &int_body(weapon),
    );
    assert!(
        ids_after_opcode(&drain(&mut rx), server_packets::opcodes::SYSTEM_MESSAGE).contains(
            &server_packets::sm_ids::AUGMENTATION_REMOVAL_CAN_ONLY_BE_DONE_ON_AN_AUGMENTED_ITEM
        )
    );

    world
        .bag_mut(9910)
        .set_augmentation(weapon, 8723, 4001, 4002);
    send_ex(
        &mut world,
        1,
        cp::ex_opcodes::REQUEST_CONFIRM_CANCEL_ITEM,
        &int_body(weapon),
    );
    let echo = drain(&mut rx)
        .into_iter()
        .find(|p| {
            is_ex(
                p,
                server_packets::opcodes::EX_PUT_ITEM_RESULT_FOR_VARIATION_CANCEL,
            )
        })
        .expect("the cancel echo");
    assert_eq!(
        i32::from_le_bytes([echo[11], echo[12], echo[13], echo[14]]),
        4001,
        "…carrying the first option id"
    );
}

fn refine_setup(oid: i32) -> (World, UnboundedReceiver<bytes::Bytes>, i32, i32, i32) {
    let (mut world, ..) = admin_world();
    world.data.item_data = dist::items_owned();
    world.data.variations = data::VariationData::load_from(data::DIST_GAME).into();
    world.id_pool = 0x4800_0000..0x4800_0200;
    let mut rx = ingame_player_access(&mut world, 1, oid, 0);
    inventory::add_inventory_item(&mut world, oid, 2551, 1).unwrap();
    inventory::add_inventory_item(&mut world, oid, 8723, 1).unwrap();
    inventory::add_inventory_item(&mut world, oid, 2130, 20).unwrap();
    let ids = (
        item_oid(&world, oid, 2551),
        item_oid(&world, oid, 8723),
        item_oid(&world, oid, 2130),
    );
    drain(&mut rx);
    (world, rx, ids.0, ids.1, ids.2)
}

fn send_refine(world: &mut World, weapon: i32, lifestone: i32, gem: i32, count: i64) {
    let mut w = PacketWriter::new();
    w.write_i32(weapon);
    w.write_i32(lifestone);
    w.write_i32(gem);
    w.write_i64(count);
    send_ex(world, 1, cp::ex_opcodes::REQUEST_REFINE, &w.into_bytes());
}

#[test]
fn a_private_store_refuses_the_refine() {
    let (mut world, mut rx, weapon, lifestone, gem) = refine_setup(9920);
    world.player_mut(9920).store_type = 1;
    send_refine(&mut world, weapon, lifestone, gem, 20);
    let pkts = drain(&mut rx);
    assert!(has_sm(
        &pkts,
        server_packets::sm_ids::YOU_CANNOT_AUGMENT_ITEMS_WHILE_A_PRIVATE_STORE_OR_PRIVATE_WORKSHOP_IS_IN_OPERATION
    ));
    assert!(has_sm(
        &pkts,
        server_packets::sm_ids::AUGMENTATION_FAILED_DUE_TO_INAPPROPRIATE_CONDITIONS
    ));
    assert!(
        pkts.iter()
            .any(|p| is_ex(p, server_packets::opcodes::EX_VARIATION_RESULT))
    );
    let inv = world.bag(9920);
    assert!(!inv.is_augmented(weapon));
    assert_eq!(
        (inv.count_of(8723), inv.count_of(2130)),
        (1, 20),
        "nothing spent"
    );
}

#[test]
fn an_open_enchant_window_refuses_the_target_silently() {
    let (mut world, mut rx, weapon, ..) = refine_setup(9921);
    world.objects.add_components(
        &9921,
        data::model::components::commerce::EnchantRequest::default(),
    );
    send_ex(
        &mut world,
        1,
        cp::ex_opcodes::REQUEST_CONFIRM_TARGET_ITEM,
        &int_body(weapon),
    );
    let pkts = drain(&mut rx);
    assert_eq!(
        ids_after_opcode(&pkts, server_packets::opcodes::SYSTEM_MESSAGE).len(),
        1
    );
    assert!(has_sm(
        &pkts,
        server_packets::sm_ids::THIS_IS_NOT_A_SUITABLE_ITEM
    ));
}

fn updates_around(pkts: &[Vec<u8>], result: i16) -> (usize, bool) {
    let at = pkts
        .iter()
        .position(|p| is_ex(p, result))
        .expect("the result packet");
    (
        pkts[..at].iter().filter(|p| p[0] == 0x21).count(),
        pkts[at..].iter().any(|p| p[0] == 0x21),
    )
}

#[test]
fn refining_a_worn_weapon_takes_it_off_and_says_so_last() {
    let (mut world, mut rx, weapon, lifestone, gem) = refine_setup(9925);
    items::use_equipable_item(&mut world, 1, 9925, weapon);
    assert!(world.bag(9925).paperdoll_slot_of(weapon).is_some());
    drain(&mut rx);
    world.force_rolls(std::iter::repeat_n(0, 8));
    send_refine(&mut world, weapon, lifestone, gem, 20);
    assert_eq!(
        updates_around(
            &drain(&mut rx),
            server_packets::opcodes::EX_VARIATION_RESULT
        ),
        (2, true)
    );
    let inv = world.bag(9925);
    assert!(inv.is_augmented(weapon));
    assert!(inv.paperdoll_slot_of(weapon).is_none(), "taken off");

    items::use_equipable_item(&mut world, 1, 9925, weapon);
    inventory::add_inventory_item(&mut world, 9925, 57, 10_000_000).unwrap();
    drain(&mut rx);
    send_ex(
        &mut world,
        1,
        cp::ex_opcodes::REQUEST_REFINE_CANCEL,
        &int_body(weapon),
    );
    assert_eq!(
        updates_around(
            &drain(&mut rx),
            server_packets::opcodes::EX_VARIATION_CANCEL_RESULT
        ),
        (1, true)
    );
    let inv = world.bag(9925);
    assert!(!inv.is_augmented(weapon));
    assert!(inv.paperdoll_slot_of(weapon).is_none(), "taken off");
}

#[test]
fn the_wrong_gemstone_count_is_named() {
    let (mut world, mut rx, weapon, lifestone, gem) = refine_setup(9923);
    confirm_gemstones(&mut world, [weapon, lifestone, gem], 19);
    let pkts = drain(&mut rx);
    assert!(has_sm(
        &pkts,
        server_packets::sm_ids::GEMSTONE_QUANTITY_IS_INCORRECT
    ));
    assert!(!pkts.iter().any(|p| is_ex(
        p,
        server_packets::opcodes::EX_PUT_COMMISSION_RESULT_FOR_VARIATION_MAKE
    )));
}

#[test]
fn the_commission_echo_carries_java_s_unknowns() {
    let pkt = server_packets::ex_put_commission_result_for_variation_make(7, 2130, 20);
    // opcode, ex opcode, object id, item id, count.
    let tail = &pkt[19..];
    assert_eq!(i64::from_le_bytes(tail[0..8].try_into().unwrap()), 0);
    assert_eq!(i32::from_le_bytes(tail[8..12].try_into().unwrap()), 1);
}

#[test]
fn an_unpaid_cancel_says_not_enough_adena_once() {
    let (mut world, mut rx, weapon, ..) = refine_setup(9924);
    world
        .bag_mut(9924)
        .set_augmentation(weapon, 8723, 4001, 4002);
    send_ex(
        &mut world,
        1,
        cp::ex_opcodes::REQUEST_REFINE_CANCEL,
        &int_body(weapon),
    );
    let pkts = drain(&mut rx);
    let not_enough = ids_after_opcode(&pkts, server_packets::opcodes::SYSTEM_MESSAGE)
        .into_iter()
        .filter(|id| *id == server_packets::sm_ids::YOU_DO_NOT_HAVE_ENOUGH_ADENA)
        .count();
    assert_eq!(not_enough, 1);
    assert!(world.bag(9924).is_augmented(weapon));
}

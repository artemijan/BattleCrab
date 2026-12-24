//! Augmenting: making and cancelling one, the options it grants while the
//! item is equipped, and the augment window.

use super::*;

/// Augmentation: confirm the life stone, refine (roll + consume + stamp), then
/// cancel for the adena fee.
#[test]
fn augment_make_and_cancel() {
    use crate::model::inventory::Inventory;
    let (mut world, ..) = admin_world();
    world.data.item_data = dist::items_owned();
    world.data.variations = crate::data::VariationData::load_from(crate::data::DIST_GAME).into();
    world.id_pool = 0x4000_0000..0x4000_0200;
    let mut rx = ingame_player_access(&mut world, 1, 9900, 0);
    drain(&mut rx);

    // Crimson Sword (2551, augmentable D weapon), Life Stone Lv.46 (8723),
    // Gemstone D (2130) ×20, and adena for the cancel fee (95000).
    inventory::add_inventory_item(&mut world, 9900, 2551, 1).unwrap();
    inventory::add_inventory_item(&mut world, 9900, 8723, 1).unwrap();
    inventory::add_inventory_item(&mut world, 9900, 2130, 20).unwrap();
    inventory::add_inventory_item(&mut world, 9900, 57, 200_000).unwrap();
    let (weapon, lifestone, gem) = (
        item_oid(&world, 9900, 2551),
        item_oid(&world, 9900, 8723),
        item_oid(&world, 9900, 2130),
    );

    // Confirm the refiner → the make window echoes the gemstone fee.
    let mut confirm = PacketWriter::new();
    confirm.write_i32(weapon);
    confirm.write_i32(lifestone);
    drain(&mut rx);
    on_packet(
        &mut world,
        1,
        ex_packet(
            cp::ex_opcodes::REQUEST_CONFIRM_REFINER_ITEM,
            &confirm.into_bytes(),
        ),
    );
    let confirm_out = drain(&mut rx);
    assert!(
        confirm_out.iter().any(|p| is_ex(
            p,
            server_packets::opcodes::EX_PUT_INTENSIVE_RESULT_FOR_VARIATION_MAKE
        )),
        "confirm echoes fee"
    );

    // Refine: force low rolls so the augment always resolves.
    world.force_rolls(std::iter::repeat_n(0, 8));
    let mut refine = PacketWriter::new();
    refine.write_i32(weapon);
    refine.write_i32(lifestone);
    refine.write_i32(gem);
    refine.write_i64(20);
    on_packet(
        &mut world,
        1,
        ex_packet(cp::ex_opcodes::REQUEST_REFINE, &refine.into_bytes()),
    );

    let inv = world.objects.get_component::<Inventory>(&9900).unwrap();
    assert!(inv.is_augmented(weapon), "weapon augmented");
    assert_eq!(inv.count_of(8723), 0, "life stone consumed");
    assert_eq!(inv.count_of(2130), 0, "20 gemstones consumed");
    let (o1, o2) = inv.augmentation_of(weapon).unwrap();
    assert!(o1 != 0 && o2 != 0, "two options rolled");

    // Persistence round-trip: the augment rides the item rows (→ item_variations)
    // and restores through `from_rows`.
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

    // Cancel: pays the adena fee and strips the augment.
    let mut cancel = PacketWriter::new();
    cancel.write_i32(weapon);
    on_packet(
        &mut world,
        1,
        ex_packet(cp::ex_opcodes::REQUEST_REFINE_CANCEL, &cancel.into_bytes()),
    );
    let inv = world.objects.get_component::<Inventory>(&9900).unwrap();
    assert!(!inv.is_augmented(weapon), "augment removed");
    assert_eq!(
        inv.count_of(57),
        200_000 - 95_000,
        "adena cancel fee charged"
    );
}

/// **An augmented weapon's options pump the wearer's stats while it is worn.**
/// Java's equip listener calls `VariationInstance.applyBonus` before the stat
/// recompute, and the unequip listener `removeBonus` — so the two option ids
/// behave like a pair of passive buffs tied to the item.
#[test]
fn augment_options_apply_while_the_item_is_equipped() {
    use crate::data::item_data::SLOT_R_HAND;
    use crate::data::item_data::kinds::{CrystalType, ItemHandler, ItemKind};
    use crate::data::item_data::template::{ItemStats, ItemTemplate};
    use crate::data::option_data::OptionEntry;
    use crate::model::inventory::Inventory;
    use crate::model::skill::effects::StatModifierEffect;
    use crate::model::stats::{Stat, StatModifierType};

    let (mut world, ..) = test_world();
    let mut rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    world.id_pool = 0x4200_0000..0x4200_0100;

    // A plain weapon…
    let template = ItemTemplate {
        trade_flags: Default::default(),
        pre_conditions: Vec::new(),
        is_oly_restricted: false,
        is_event_restricted: false,
        for_npc: false,
        commission_item_type: crate::data::item_data::kinds::COMMISSION_OTHER_ITEM,
        change_weapon_id: 0,
        ensoul_normal_slots: 0,
        ensoul_special_slots: 0,
        elementable: false,
        attributes: Default::default(),
        time: -1,
        duration: -1,
        immediate_effect: false,
        ex_immediate_effect: false,
        default_action: crate::data::item_data::kinds::ActionType::Other,
        item_id: 600,
        name: "Augmented Blade".into(),
        kind: ItemKind::Weapon,
        body_part: SLOT_R_HAND,
        weight: 0,
        is_stackable: false,
        is_infinite: false,
        type1: 0,
        type2: 0,
        is_quest_item: false,
        is_sellable: true,
        is_freightable: false,
        price: 0,
        handler: ItemHandler::None,
        crystal_type: CrystalType::None,
        blessed: false,
        is_dragon_weapon: false,
        crystal_count: 0,
        attack_radius: 40,
        attack_angle: 0,
        mp_consume: 0,
        reduced_mp_consume: 0,
        reduced_mp_consume_chance: 0,
        reduced_soulshot: 0,
        reduced_soulshot_chance: 0,
        capsuled_items: Vec::new(),
        extractable_count_min: 0,
        extractable_count_max: 0,
        item_skills: Vec::new(),
        typed_skills: Vec::new(),
        equip_reuse_delay_ms: 0,
        reuse_delay: 0,
        shared_reuse_group: 0,
        enchant_options: Default::default(),
        is_appearanceable: false,
        etc_item_type: crate::data::item_data::kinds::EtcItemType::Other,
        enchant_enabled: false,
        enchant_limit: 0,
        is_magic_weapon: false,
        is_force_equip: false,
    };
    world.data.item_data.insert_for_test(template);
    world.data.item_data.set_item_stats_for_test(
        600,
        ItemStats {
            bonuses: vec![(Stat::PhysicalAttack, 100.0)],
            ..Default::default()
        },
    );
    // …and two options: +200 P.Def flat, and +100 P.Atk flat.
    let option = |id: i32, stat: Stat, amount: f64| OptionEntry {
        id,
        effects: vec![StatModifierEffect {
            stat,
            mode: StatModifierType::Diff,
            amount,
            armor_condition: 0,
            weapon_condition: 0,
            qualifier: None,
            two_handed: false,
            hp_percent: 0,
        }],
        ..Default::default()
    };
    world
        .data
        .options
        .insert_for_test(option(4001, Stat::PhysicalDefence, 200.0));
    world
        .data
        .options
        .insert_for_test(option(4002, Stat::PhysicalAttack, 100.0));
    {
        let World { objects, data, .. } = &mut world;
        let inv = objects.get_component_mut::<Inventory>(&3001).unwrap();
        inv.add_item(&data.item_data, 9500, 600, 1);
        inv.set_augmentation(9500, 8723, 4001, 4002);
    }
    drain(&mut rx);

    let base_p_def = pcs(&world, 3001).p_def;
    let base_p_atk = pcs(&world, 3001).p_atk;

    // Equip: both options land.
    items::handle_use_item(&mut world, 1, &use_item_body(9500));
    let equipped_p_def = pcs(&world, 3001).p_def;
    let equipped_p_atk = pcs(&world, 3001).p_atk;
    assert!(
        equipped_p_def >= base_p_def + 200.0,
        "the +200 P.Def option applied (was {base_p_def}, now {equipped_p_def})"
    );
    assert!(
        equipped_p_atk >= base_p_atk + 100.0,
        "…and the +100 P.Atk one (was {base_p_atk}, now {equipped_p_atk})"
    );

    // Unequip: both come back off, exactly.
    items::handle_use_item(&mut world, 1, &use_item_body(9500));
    assert_eq!(
        pcs(&world, 3001).p_def,
        base_p_def,
        "P.Def returns to its unaugmented value"
    );
    assert_eq!(pcs(&world, 3001).p_atk, base_p_atk, "and so does P.Atk");
}

/// **The augment window's three confirm steps echo what the player dropped in**
/// — the weapon, the gemstone fee, and (in the cancel window) the augmented
/// item with its options and price. An unsuitable item is refused instead.
#[test]
fn the_augment_window_confirms_each_slot() {
    use crate::model::inventory::Inventory;

    let (mut world, ..) = admin_world();
    world.data.item_data = dist::items_owned();
    world.data.variations = crate::data::VariationData::load_from(crate::data::DIST_GAME).into();
    world.id_pool = 0x4700_0000..0x4700_0200;
    let mut rx = ingame_player_access(&mut world, 1, 9910, 0);
    inventory::add_inventory_item(&mut world, 9910, 2551, 1).unwrap(); // Crimson Sword
    inventory::add_inventory_item(&mut world, 9910, 8723, 1).unwrap(); // Life Stone 46
    inventory::add_inventory_item(&mut world, 9910, 2130, 20).unwrap(); // Gemstone D
    inventory::add_inventory_item(&mut world, 9910, 1458, 1).unwrap(); // Crystal (D)
    let (weapon, lifestone, gem, crystal) = (
        item_oid(&world, 9910, 2551),
        item_oid(&world, 9910, 8723),
        item_oid(&world, 9910, 2130),
        item_oid(&world, 9910, 1458),
    );
    drain(&mut rx);

    // (1) target item: an augmentable weapon echoes back.
    let mut w = PacketWriter::new();
    w.write_i32(weapon);
    on_packet(
        &mut world,
        1,
        ex_packet(cp::ex_opcodes::REQUEST_CONFIRM_TARGET_ITEM, &w.into_bytes()),
    );
    assert!(
        drain(&mut rx).iter().any(|p| is_ex(
            p,
            server_packets::opcodes::EX_PUT_ITEM_RESULT_FOR_VARIATION_MAKE
        )),
        "the weapon is accepted"
    );

    // …a Crystal is not a weapon: refused with the system message, no echo.
    let mut w = PacketWriter::new();
    w.write_i32(crystal);
    on_packet(
        &mut world,
        1,
        ex_packet(cp::ex_opcodes::REQUEST_CONFIRM_TARGET_ITEM, &w.into_bytes()),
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

    // (2) gemstone: the fee the refiner step quoted is echoed back.
    let mut w = PacketWriter::new();
    w.write_i32(weapon);
    w.write_i32(lifestone);
    w.write_i32(gem);
    w.write_i64(20);
    on_packet(
        &mut world,
        1,
        ex_packet(cp::ex_opcodes::REQUEST_CONFIRM_GEMSTONE, &w.into_bytes()),
    );
    assert!(
        drain(&mut rx).iter().any(|p| is_ex(
            p,
            server_packets::opcodes::EX_PUT_COMMISSION_RESULT_FOR_VARIATION_MAKE
        )),
        "the gemstone fee is accepted"
    );

    // (3) cancel window: an unaugmented item is refused…
    let mut w = PacketWriter::new();
    w.write_i32(weapon);
    on_packet(
        &mut world,
        1,
        ex_packet(cp::ex_opcodes::REQUEST_CONFIRM_CANCEL_ITEM, &w.into_bytes()),
    );
    assert!(
        ids_after_opcode(&drain(&mut rx), server_packets::opcodes::SYSTEM_MESSAGE).contains(
            &server_packets::sm_ids::AUGMENTATION_REMOVAL_CAN_ONLY_BE_DONE_ON_AN_AUGMENTED_ITEM
        )
    );

    // …and an augmented one echoes with its options.
    if let Some(inv) = world.objects.get_component_mut::<Inventory>(&9910) {
        inv.set_augmentation(weapon, 8723, 4001, 4002);
    }
    let mut w = PacketWriter::new();
    w.write_i32(weapon);
    on_packet(
        &mut world,
        1,
        ex_packet(cp::ex_opcodes::REQUEST_CONFIRM_CANCEL_ITEM, &w.into_bytes()),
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

/// A player with Crimson Sword, Life Stone Lv.46 and 20 Gemstone D, and the
/// dist variations: `(world, rx, weapon, lifestone, gem)`.
fn refine_setup(oid: i32) -> (World, UnboundedReceiver<bytes::Bytes>, i32, i32, i32) {
    let (mut world, ..) = admin_world();
    world.data.item_data = dist::items_owned();
    world.data.variations = crate::data::VariationData::load_from(crate::data::DIST_GAME).into();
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
    on_packet(
        world,
        1,
        ex_packet(cp::ex_opcodes::REQUEST_REFINE, &w.into_bytes()),
    );
}

/// `AbstractRefinePacket.isValid(player)`: a private store refuses the refine
/// with its own message, then `RequestRefine` adds the failed result and its
/// "inappropriate conditions". Nothing is spent.
#[test]
fn a_private_store_refuses_the_refine() {
    use crate::model::inventory::Inventory;
    let (mut world, mut rx, weapon, lifestone, gem) = refine_setup(9920);
    world
        .objects
        .get_component_mut::<crate::model::Player>(&9920)
        .unwrap()
        .store_type = 1;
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
    let inv = world.objects.get_component::<Inventory>(&9920).unwrap();
    assert!(!inv.is_augmented(weapon));
    assert_eq!(
        (inv.count_of(8723), inv.count_of(2130)),
        (1, 20),
        "nothing spent"
    );
}

/// An open enchant window refuses silently (`hasRequest(EnchantItemRequest)`):
/// the item is "not suitable" and nothing else is said.
#[test]
fn an_open_enchant_window_refuses_the_target_silently() {
    let (mut world, mut rx, weapon, ..) = refine_setup(9921);
    world.objects.add_components(
        &9921,
        crate::model::components::commerce::EnchantRequest::default(),
    );
    let mut w = PacketWriter::new();
    w.write_i32(weapon);
    on_packet(
        &mut world,
        1,
        ex_packet(cp::ex_opcodes::REQUEST_CONFIRM_TARGET_ITEM, &w.into_bytes()),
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

/// `RequestRefine` takes a worn item off before stamping the augment, as Java
/// does, so its options only apply once it is put back on.
#[test]
fn refining_a_worn_weapon_takes_it_off() {
    use crate::model::inventory::Inventory;
    let (mut world, mut rx, weapon, lifestone, gem) = refine_setup(9922);
    items::use_equipable_item(&mut world, 1, 9922, weapon);
    assert!(
        world
            .objects
            .get_component::<Inventory>(&9922)
            .unwrap()
            .paperdoll_slot_of(weapon)
            .is_some()
    );
    drain(&mut rx);
    world.force_rolls(std::iter::repeat_n(0, 8));
    send_refine(&mut world, weapon, lifestone, gem, 20);
    let inv = world.objects.get_component::<Inventory>(&9922).unwrap();
    assert!(inv.is_augmented(weapon));
    assert!(inv.paperdoll_slot_of(weapon).is_none(), "taken off");
}

/// The `InventoryUpdate`s before `result` in `pkts`, and whether one follows.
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

/// Java records the unequip into the closing `InventoryUpdate`, sent after
/// the result packet: on a refine only the stone's and the gems' updates come
/// before it, on a cancel only the adena's.
#[test]
fn a_worn_item_s_unequip_is_reported_after_the_result() {
    let (mut world, mut rx, weapon, lifestone, gem) = refine_setup(9925);
    items::use_equipable_item(&mut world, 1, 9925, weapon);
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

    items::use_equipable_item(&mut world, 1, 9925, weapon);
    inventory::add_inventory_item(&mut world, 9925, 57, 10_000_000).unwrap();
    drain(&mut rx);
    let mut w = PacketWriter::new();
    w.write_i32(weapon);
    on_packet(
        &mut world,
        1,
        ex_packet(cp::ex_opcodes::REQUEST_REFINE_CANCEL, &w.into_bytes()),
    );
    assert_eq!(
        updates_around(
            &drain(&mut rx),
            server_packets::opcodes::EX_VARIATION_CANCEL_RESULT
        ),
        (1, true)
    );
    let inv = world
        .objects
        .get_component::<crate::model::inventory::Inventory>(&9925)
        .unwrap();
    assert!(!inv.is_augmented(weapon));
    assert!(inv.paperdoll_slot_of(weapon).is_none(), "taken off");
}

/// `RequestConfirmGemStone`: the right gemstone in the wrong count gets its
/// own message.
#[test]
fn the_wrong_gemstone_count_is_named() {
    let (mut world, mut rx, weapon, lifestone, gem) = refine_setup(9923);
    let mut w = PacketWriter::new();
    w.write_i32(weapon);
    w.write_i32(lifestone);
    w.write_i32(gem);
    w.write_i64(19);
    on_packet(
        &mut world,
        1,
        ex_packet(cp::ex_opcodes::REQUEST_CONFIRM_GEMSTONE, &w.into_bytes()),
    );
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

/// `ExPutCommissionResultForVariationMake`'s first unknown is Java's `0`.
#[test]
fn the_commission_echo_carries_java_s_unknowns() {
    let pkt = server_packets::ex_put_commission_result_for_variation_make(7, 2130, 20);
    // opcode, ex opcode, object id, item id, count.
    let tail = &pkt[19..];
    assert_eq!(i64::from_le_bytes(tail[0..8].try_into().unwrap()), 0);
    assert_eq!(i32::from_le_bytes(tail[8..12].try_into().unwrap()), 1);
}

/// F133: a cancel the player cannot pay for says "not enough adena" once;
/// Java's `reduceAdena(…, true)` and the handler each said it.
#[test]
fn an_unpaid_cancel_says_not_enough_adena_once() {
    use crate::model::inventory::Inventory;
    let (mut world, mut rx, weapon, ..) = refine_setup(9924);
    world
        .objects
        .get_component_mut::<Inventory>(&9924)
        .unwrap()
        .set_augmentation(weapon, 8723, 4001, 4002);
    let mut w = PacketWriter::new();
    w.write_i32(weapon);
    on_packet(
        &mut world,
        1,
        ex_packet(cp::ex_opcodes::REQUEST_REFINE_CANCEL, &w.into_bytes()),
    );
    let pkts = drain(&mut rx);
    let not_enough = ids_after_opcode(&pkts, server_packets::opcodes::SYSTEM_MESSAGE)
        .into_iter()
        .filter(|id| *id == server_packets::sm_ids::YOU_DO_NOT_HAVE_ENOUGH_ADENA)
        .count();
    assert_eq!(not_enough, 1);
    assert!(
        world
            .objects
            .get_component::<Inventory>(&9924)
            .unwrap()
            .is_augmented(weapon)
    );
}

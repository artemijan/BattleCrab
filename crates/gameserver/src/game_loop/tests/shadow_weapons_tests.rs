use super::*;

const COUPON_D: i32 = 8869;
const COUPON_C: i32 = 8870;
const SHADOW_TWO_HANDED_SWORD: i32 = 8821;
const MASTER_NPC_ID: i32 = 30288;
const NPC_OID: i32 = 5001;
const PLAYER_OID: i32 = 3001;

fn shadow_test_world() -> (World, db::CmdRx) {
    let (mut world, db_rx, _link_rx) = quest_test_world();
    load_real_multisell_data(&mut world, data::DIST_GAME);
    world.id_pool = 0x7000_0000..0x7000_1000;
    add_test_npc(&mut world, NPC_OID, MASTER_NPC_ID, "Rains", 70, 100, 0, 0);
    (world, db_rx)
}

fn talk_shadow_desk(world: &mut World) {
    bypass(world, 1, &format!("npc_{NPC_OID}_Script ShadowWeapons"));
}

fn mana_of(world: &World, player: i32, item_id: i32) -> Option<i32> {
    inv_item(world, player, item_id).map(|it| it.mana_left)
}

#[test]
fn the_desk_offers_the_page_matching_the_coupons_held() {
    for (d, c, expect_list) in [
        (0, 0, None),
        (15, 0, Some("306893001")),
        (0, 15, Some("306893002")),
        (15, 15, Some("306893003")),
    ] {
        let (mut world, _db_rx) = shadow_test_world();
        let mut rx = ingame_player(&mut world, 1, PLAYER_OID, 0, 0, 0);
        if d > 0 {
            inventory::add_inventory_item(&mut world, PLAYER_OID, COUPON_D, d);
        }
        if c > 0 {
            inventory::add_inventory_item(&mut world, PLAYER_OID, COUPON_C, c);
        }
        drain(&mut rx);

        talk_shadow_desk(&mut world);
        let html = served_html(&mut rx).unwrap_or_else(|| panic!("no html for ({d} D, {c} C)"));

        match expect_list {
            Some(list) => assert!(
                html.contains(&format!("multisell {list}")),
                "({d} D, {c} C) should link multisell {list}, got: {html}"
            ),
            None => assert!(
                html.contains("don't have a Shadow weapon exchange coupon"),
                "({d} D, {c} C) should show the no-coupon page, got: {html}"
            ),
        }
        assert!(
            !html.contains("%objectId%"),
            "the html's %objectId% is replaced"
        );
    }
}

#[test]
fn a_coupon_buys_a_shadow_weapon_charged_with_its_duration() {
    let (mut world, _db_rx) = shadow_test_world();
    let mut rx = ingame_player(&mut world, 1, PLAYER_OID, 0, 0, 0);
    inventory::add_inventory_item(&mut world, PLAYER_OID, COUPON_D, 15);
    drain(&mut rx);

    talk_shadow_desk(&mut world);
    drain(&mut rx);
    bypass(&mut world, 1, &format!("npc_{NPC_OID}_multisell 306893001"));
    assert!(
        drain(&mut rx)
            .iter()
            .any(|p| p[0] == server_packets::opcodes::MULTI_SELL_LIST),
        "the exchange window opens"
    );

    crate::game_loop::commerce::multisell::handle_multi_sell_choose(
        &mut world,
        1,
        &multisell_choose_body(306_893_001, 1, 1),
    );
    drain(&mut rx);

    assert_eq!(
        item_count(&world, PLAYER_OID, COUPON_D),
        14,
        "exactly one coupon spent"
    );
    assert_eq!(
        item_count(&world, PLAYER_OID, SHADOW_TWO_HANDED_SWORD),
        1,
        "the shadow weapon was granted"
    );
    assert_eq!(
        mana_of(&world, PLAYER_OID, SHADOW_TWO_HANDED_SWORD),
        Some(90),
        "born with the template's `duration` as mana (Java `Item._mana`)"
    );
}

fn equip_shadow_weapon(world: &mut World, rx: &mut UnboundedReceiver<bytes::Bytes>) -> i32 {
    let oid = inventory::add_inventory_item(world, PLAYER_OID, SHADOW_TWO_HANDED_SWORD, 1)
        .expect("granted")[0];
    items::use_equipable_item(world, 1, PLAYER_OID, oid);
    drain(rx);
    oid
}

fn wearing_a_shadow_weapon(mana: i32) -> (World, UnboundedReceiver<bytes::Bytes>, i32) {
    let (mut world, _db_rx) = shadow_test_world();
    let mut rx = ingame_player(&mut world, 1, PLAYER_OID, 0, 0, 0);
    let item_oid = equip_shadow_weapon(&mut world, &mut rx);
    world.bag_mut(PLAYER_OID).set_mana_left(item_oid, mana);
    (world, rx, item_oid)
}

/// Equipping burns the first point of mana and arms the 60 s beat; each beat
/// burns one more while the item stays on.
#[test]
fn a_worn_shadow_weapon_burns_one_mana_per_minute() {
    let (mut world, _db_rx) = shadow_test_world();
    let mut rx = ingame_player(&mut world, 1, PLAYER_OID, 0, 0, 0);
    drain(&mut rx);
    let item_oid = equip_shadow_weapon(&mut world, &mut rx);

    assert_eq!(
        mana_of(&world, PLAYER_OID, SHADOW_TWO_HANDED_SWORD),
        Some(89),
        "one point spent the moment it goes on"
    );
    assert!(
        world.item_mana_consuming.contains_key(&item_oid),
        "the beat is armed (Java `_consumingMana`)"
    );

    advance_world(
        &mut world,
        crate::game_loop::items::item_mana::MANA_CONSUMPTION_TICKS,
    );
    assert_eq!(
        mana_of(&world, PLAYER_OID, SHADOW_TWO_HANDED_SWORD),
        Some(88),
        "the 60 s beat spent another point"
    );
    advance_world(
        &mut world,
        crate::game_loop::items::item_mana::MANA_CONSUMPTION_TICKS,
    );
    assert_eq!(
        mana_of(&world, PLAYER_OID, SHADOW_TWO_HANDED_SWORD),
        Some(87),
        "the beat re-arms while worn"
    );
}

#[test]
fn only_an_equip_and_wear_spend_mana() {
    let (mut world, _db_rx) = shadow_test_world();
    let _rx = ingame_player(&mut world, 1, PLAYER_OID, 0, 0, 0);
    let mana = |world: &World| mana_of(world, PLAYER_OID, SHADOW_TWO_HANDED_SWORD);
    let item_oid =
        inventory::add_inventory_item(&mut world, PLAYER_OID, SHADOW_TWO_HANDED_SWORD, 1)
            .expect("granted")[0];

    advance_world(
        &mut world,
        crate::game_loop::items::item_mana::MANA_CONSUMPTION_TICKS * 5,
    );
    assert_eq!(mana(&world), Some(90), "untouched in the bag");
    assert!(world.item_mana_consuming.is_empty(), "no beat was armed");

    items::use_equipable_item(&mut world, 1, PLAYER_OID, item_oid);
    assert_eq!(mana(&world), Some(89), "the first equip spent one point");

    for _ in 0..3 {
        items::finish_equip_change(&mut world, 1, PLAYER_OID, &[item_oid]);
    }
    assert_eq!(mana(&world), Some(89), "a refresh is not an equip");

    items::use_equipable_item(&mut world, 1, PLAYER_OID, item_oid);
    assert_eq!(mana(&world), Some(89), "taking it off is free");

    items::use_equipable_item(&mut world, 1, PLAYER_OID, item_oid);
    assert_eq!(mana(&world), Some(88), "back on: one more, not two");
}

#[test]
fn at_zero_mana_the_shadow_weapon_unequips_and_disappears() {
    let (mut world, mut rx, item_oid) = wearing_a_shadow_weapon(1);

    advance_world(
        &mut world,
        crate::game_loop::items::item_mana::MANA_CONSUMPTION_TICKS,
    );
    let pkts = drain(&mut rx);

    assert_eq!(
        item_count(&world, PLAYER_OID, SHADOW_TWO_HANDED_SWORD),
        0,
        "the item is gone"
    );
    assert!(
        world.bag(PLAYER_OID).paperdoll_slot_of(item_oid).is_none(),
        "and no longer on the paperdoll"
    );
    assert!(
        ids_after_opcode(&pkts, server_packets::opcodes::SYSTEM_MESSAGE).contains(
            &server_packets::sm_ids::S1_S_REMAINING_MANA_IS_NOW_0_AND_THE_ITEM_HAS_DISAPPEARED
        ),
        "the disappearance message is sent"
    );
    assert!(
        !world.item_mana_consuming.contains_key(&item_oid),
        "the beat is dropped with the item"
    );
}

#[test]
fn the_mana_countdown_warns_at_ten_five_and_one() {
    let (mut world, mut rx, _) = wearing_a_shadow_weapon(11);

    let mut seen = Vec::new();
    for _ in 0..10 {
        advance_world(
            &mut world,
            crate::game_loop::items::item_mana::MANA_CONSUMPTION_TICKS,
        );
        seen.extend(ids_after_opcode(
            &drain(&mut rx),
            server_packets::opcodes::SYSTEM_MESSAGE,
        ));
    }
    for id in [
        server_packets::sm_ids::S1_S_REMAINING_MANA_IS_NOW_10,
        server_packets::sm_ids::S1_S_REMAINING_MANA_IS_NOW_5,
        server_packets::sm_ids::S1_S_REMAINING_MANA_IS_NOW_1_IT_WILL_DISAPPEAR_SOON,
    ] {
        assert_eq!(
            seen.iter().filter(|&&s| s == id).count(),
            1,
            "warning {id} sent exactly once"
        );
    }
}

/// A Bastard Sword with a `duration` stamped on it: shadow weapons have no
/// `crystal_count` and would be refused for that reason instead.
#[test]
fn a_shadow_weapon_cannot_be_crystallized() {
    const BASTARD_SWORD: i32 = 69;
    const CRYSTAL_D: i32 = 1458;
    let (mut world, _db_rx) = shadow_test_world();
    let mut template = world.data.item_data.get(BASTARD_SWORD).unwrap().clone();
    assert!(template.crystal_count > 0, "the subject is crystallizable");
    template.duration = 90;
    world.data.item_data.insert_for_test(template);

    let mut rx = ingame_player(&mut world, 1, PLAYER_OID, 0, 0, 0);
    let item_oid = inventory::add_inventory_item(&mut world, PLAYER_OID, BASTARD_SWORD, 1)
        .expect("granted")[0];
    world.objects.add_components(
        &PLAYER_OID,
        SkillBook(rustc_hash::FxHashMap::from_iter([(248, 5)])),
    );
    drain(&mut rx);

    let mut w = PacketWriter::new();
    w.write_i32(item_oid);
    w.write_i64(1);
    items::crystallize::handle_request_crystallize_item(&mut world, 1, &w.into_bytes());

    assert_eq!(
        item_count(&world, PLAYER_OID, BASTARD_SWORD),
        1,
        "the shadow weapon survives"
    );
    assert_eq!(
        item_count(&world, PLAYER_OID, CRYSTAL_D),
        0,
        "no D-grade crystals were minted"
    );
}

#[test]
fn a_shadow_weapon_taken_off_inside_the_beat_window_drains_again_once_worn() {
    let ticks = crate::game_loop::items::item_mana::MANA_CONSUMPTION_TICKS;
    let (mut world, _db_rx) = shadow_test_world();
    let mut rx = ingame_player(&mut world, 1, PLAYER_OID, 0, 0, 0);
    drain(&mut rx);
    let item_oid = equip_shadow_weapon(&mut world, &mut rx);

    advance_world(&mut world, ticks / 2);
    items::use_equipable_item(&mut world, 1, PLAYER_OID, item_oid);
    advance_world(&mut world, ticks / 2);
    drain(&mut rx);
    assert_eq!(
        mana_of(&world, PLAYER_OID, SHADOW_TWO_HANDED_SWORD),
        Some(88),
        "the beat in flight spent its point"
    );
    assert!(
        !world.item_mana_consuming.contains_key(&item_oid),
        "and released the flag although the weapon is off"
    );

    items::use_equipable_item(&mut world, 1, PLAYER_OID, item_oid);
    drain(&mut rx);
    assert_eq!(
        mana_of(&world, PLAYER_OID, SHADOW_TWO_HANDED_SWORD),
        Some(87)
    );
    advance_world(&mut world, ticks);
    assert_eq!(
        mana_of(&world, PLAYER_OID, SHADOW_TWO_HANDED_SWORD),
        Some(86),
        "the clock runs again while it is worn"
    );
}

#[test]
fn a_relog_inside_the_beat_window_leaves_exactly_one_beat_running() {
    let (mut world, _db_rx) = shadow_test_world();
    let mut rx = ingame_player(&mut world, 1, PLAYER_OID, 0, 0, 0);
    drain(&mut rx);
    let item_oid = equip_shadow_weapon(&mut world, &mut rx);
    let armed_at = crate::game_loop::items::item_mana::MANA_CONSUMPTION_TICKS;
    assert_eq!(
        world.item_mana_consuming.get(&item_oid),
        Some(&armed_at),
        "the first beat is due 60 s out"
    );

    advance_world(&mut world, armed_at / 2);
    crate::game_loop::items::item_mana::on_player_leave_world(&mut world, PLAYER_OID);
    assert!(
        !world.item_mana_consuming.contains_key(&item_oid),
        "the flag does not outlive the session (Java's `Item` is discarded)"
    );
    crate::game_loop::items::item_mana::on_enter_world(&mut world, PLAYER_OID);
    drain(&mut rx);
    assert_eq!(
        mana_of(&world, PLAYER_OID, SHADOW_TWO_HANDED_SWORD),
        Some(88),
        "`EnterWorld`'s sweep spends its point"
    );
    assert_eq!(
        world.item_mana_consuming.get(&item_oid),
        Some(&(world.tick + armed_at)),
        "and re-arms the beat — the whole point of clearing the flag"
    );

    // The old session's beat comes due first and must be ignored.
    advance_world(&mut world, armed_at / 2);
    assert_eq!(
        mana_of(&world, PLAYER_OID, SHADOW_TWO_HANDED_SWORD),
        Some(88),
        "the orphaned beat spends nothing"
    );

    advance_world(&mut world, armed_at / 2);
    assert_eq!(
        mana_of(&world, PLAYER_OID, SHADOW_TWO_HANDED_SWORD),
        Some(87),
        "the surviving beat burns a point"
    );
    advance_world(&mut world, armed_at);
    assert_eq!(
        mana_of(&world, PLAYER_OID, SHADOW_TWO_HANDED_SWORD),
        Some(86),
        "one point per minute, not two"
    );
}

#[test]
fn a_time_limited_item_expires() {
    use crate::game_loop::items::life_time;
    let (mut world, _db_rx) = shadow_test_world();
    let (item_id, minutes) = {
        let t = world
            .data
            .item_data
            .all()
            .filter(|t| t.time > 0 && !t.is_stackable)
            .min_by_key(|t| t.item_id)
            .expect("a time-limited item on the dist");
        (t.item_id, i64::from(t.time))
    };
    let mut rx = ingame_player(&mut world, 1, PLAYER_OID, 0, 0, 0);
    let before = commons::util::now_millis();
    let item_oid = 0x7100_0001;
    give_item(&mut world, PLAYER_OID, item_oid, item_id, 1);
    let stamp = world.bag(PLAYER_OID).by_object_id(item_oid).unwrap().time;
    assert!(
        stamp >= before + minutes * 60_000,
        "stamped {minutes} min out"
    );

    world.forced_now_millis = Some(stamp - 1000);
    life_time::on_enter_world(&mut world, PLAYER_OID);
    assert_eq!(item_count(&world, PLAYER_OID, item_id), 1);
    drain(&mut rx);

    world.forced_now_millis = Some(stamp);
    advance_ticks(&mut world, 10);
    assert_eq!(item_count(&world, PLAYER_OID, item_id), 0, "destroyed");
    let packets = drain(&mut rx);
    assert!(
        packets
            .iter()
            .any(|p| p[0] == server_packets::opcodes::SYSTEM_MESSAGE
                && sm_id(p) == server_packets::sm_ids::S1_HAS_EXPIRED),
        "$s1 has expired."
    );
}

#[test]
fn a_time_limited_item_expires_in_the_warehouse() {
    use crate::game_loop::items::life_time;
    use data::model::inventory::Warehouse;
    let (mut world, _db_rx) = shadow_test_world();
    let item_id = world
        .data
        .item_data
        .all()
        .filter(|t| t.time > 0 && !t.is_stackable)
        .map(|t| t.item_id)
        .min()
        .expect("a time-limited item on the dist");
    let mut rx = ingame_player(&mut world, 1, PLAYER_OID, 0, 0, 0);
    let item_oid = 0x7100_0002;
    let mut warehouse = Warehouse::default();
    warehouse
        .0
        .add_item(&world.data.item_data, item_oid, item_id, 1);
    let stamp = warehouse.0.by_object_id(item_oid).unwrap().time;
    world.objects.add_components(&PLAYER_OID, warehouse);
    let stored = |world: &World| {
        world
            .comp::<Warehouse>(PLAYER_OID)
            .0
            .by_object_id(item_oid)
            .is_some()
    };

    world.forced_now_millis = Some(stamp - 1000);
    life_time::on_enter_world(&mut world, PLAYER_OID);
    assert!(stored(&world), "still good a second before the stamp");
    drain(&mut rx);

    world.forced_now_millis = Some(stamp);
    advance_ticks(&mut world, 10);
    assert!(!stored(&world), "destroyed where it lay");
    assert!(
        drain(&mut rx)
            .iter()
            .any(|p| p[0] == server_packets::opcodes::SYSTEM_MESSAGE
                && sm_id(p) == server_packets::sm_ids::S1_HAS_EXPIRED),
        "$s1 has expired."
    );
}

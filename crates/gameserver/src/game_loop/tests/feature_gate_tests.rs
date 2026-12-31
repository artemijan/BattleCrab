use super::*;
use data::config::general::ChatScope;
use data::enums::ChatType;
use data::model::boat::Boat;

const ADENA: i32 = 57;

fn gated_world() -> (World, db::CmdRx) {
    let (mut world, _tx, db_rx, _link) = test_world();
    world.data.item_data = data::dist::items_owned();
    world.id_pool = 0x7000_0000..0x7000_0100;
    // `for_test` ships no map regions, so every position would share region 0.
    world.data.map_region = data::map_region::MapRegionData::load_from(data::DIST_GAME).into();
    (world, db_rx)
}

fn make_gm(world: &mut World, oid: i32) {
    world.data.admin = data::AdminData::load_from(data::DIST_GAME).into();
    world.player_mut(oid).access_level = 100;
}

#[test]
fn allow_discard_item_off_refuses_the_drop_unless_gm() {
    for (key, is_gm, expect_dropped) in [
        (true, false, true),
        (false, false, false),
        (false, true, true),
    ] {
        let (mut world, _rx) = gated_world();
        world.cfg.general.allow_discard_item = key;
        install_wall_region(&mut world);
        let mut rx = ingame_player(&mut world, 1, 100, 1000, 1000, 0);
        give_item(&mut world, 100, 90_101, ADENA, 10);
        if is_gm {
            make_gm(&mut world, 100);
        }
        drain(&mut rx);

        let pos = *world.position(100);
        on_packet(
            &mut world,
            1,
            &drop_packet_for(90_101, 10, pos.x, pos.y, pos.z),
        );
        let gone = world
            .objects
            .get_component::<data::model::inventory::Inventory>(&100)
            .is_some_and(|i| i.by_object_id(90_101).is_none());
        assert_eq!(
            gone, expect_dropped,
            "AllowDiscardItem = {key}, gm = {is_gm}"
        );
    }
}

#[test]
fn allow_boat_off_registers_no_ferries() {
    let (mut world, _rx) = gated_world();
    world.cfg.general.allow_boat = false;
    crate::game_loop::space::boats::spawn_boats(&mut world);
    assert_eq!(
        world.objects.count::<Boat>(),
        0,
        "no boat exists with AllowBoat off"
    );

    let (mut world, _rx) = gated_world();
    crate::game_loop::space::boats::spawn_boats(&mut world);
    assert!(
        world.objects.count::<Boat>() > 0,
        "…and the ferries are back with it on"
    );
}

#[test]
fn allow_refund_off_destroys_the_sold_stack_instead_of_filing_it() {
    const SELLER: i32 = 3001;
    const POTION: i32 = 9_003;
    for key in [true, false] {
        let (mut world, _db, _rx) = shop_world();
        world
            .data
            .item_data
            .insert_for_test(data::item_data::template::ItemTemplate {
                item_id: POTION,
                name: "Potion".into(),
                kind: data::item_data::kinds::ItemKind::Etc,
                is_stackable: true,
                price: 60,
                ..data::item_data::template::ItemTemplate::for_test()
            });
        world.cfg.general.allow_refund = key;
        give_item(&mut world, SELLER, 90_102, POTION, 5);
        let before = adena_of(&world, SELLER);

        world.tick += 20; // past the Transaction flood protector
        crate::game_loop::commerce::shop::handle_request_sell_item(
            &mut world,
            1,
            &sell_body(3, &[(90_102, POTION, 5)]),
        );

        assert_eq!(count_of_item(&world, SELLER, POTION), 0, "sold");
        assert_eq!(
            adena_of(&world, SELLER),
            before + 5 * 30,
            "AllowRefund = {key}: paid half the price"
        );
        let filed: Vec<(i32, i64)> = world
            .objects
            .get_component::<data::model::inventory::Refund>(&SELLER)
            .map_or_default(|r| r.items().iter().map(|i| (i.item_id, i.count)).collect());
        let want = if key { vec![(POTION, 5)] } else { Vec::new() };
        assert_eq!(filed, want, "AllowRefund = {key}: what can be bought back");
    }
}

#[test]
fn the_refund_tab_hides_rows_left_over_from_when_it_was_on() {
    let (mut world, _rx) = gated_world();
    let _rx = ingame_player(&mut world, 1, 100, 0, 0, 0);
    world
        .objects
        .add_components(&100, data::model::inventory::Refund::default());
    give_item(&mut world, 100, 90_104, ADENA, 1);
    let inst = *world
        .objects
        .get_component::<data::model::inventory::Inventory>(&100)
        .and_then(|i| i.by_object_id(90_104))
        .expect("the seeded stack");
    if let Some(r) = world
        .objects
        .get_component_mut::<data::model::inventory::Refund>(&100)
    {
        r.push(inst);
    }
    assert_eq!(
        crate::game_loop::commerce::shop::refund_items_of(&world, 100).len(),
        1
    );
    world.cfg.general.allow_refund = false;
    assert!(
        crate::game_loop::commerce::shop::refund_items_of(&world, 100).is_empty(),
        "the rows survive but the tab does not show them"
    );
}

#[test]
fn the_chat_scopes_route_by_region_globally_or_not_at_all() {
    let far = (-80_000, 250_000);
    for (scope, is_gm, near_hears, far_hears) in [
        (ChatScope::Region, false, true, false),
        (ChatScope::Global, false, true, true),
        (ChatScope::GmOnly, false, false, false),
        (ChatScope::GmOnly, true, true, false),
        (ChatScope::Off, false, false, false),
        (ChatScope::Off, true, false, false),
    ] {
        let (mut world, _rx) = gated_world();
        world.cfg.general.trade_chat = scope;
        let mut speaker_rx = ingame_player(&mut world, 1, 100, 83_400, 148_500, -3_400);
        let mut far_rx = ingame_player(&mut world, 2, 101, far.0, far.1, 0);
        let mut near_rx = ingame_player(&mut world, 3, 102, 83_410, 148_510, -3_400);
        if is_gm {
            make_gm(&mut world, 100);
        }
        for oid in [100, 101, 102] {
            world.player_mut(oid).level = 40;
        }
        for rx in [&mut speaker_rx, &mut far_rx, &mut near_rx] {
            drain(rx);
        }

        crate::game_loop::social::chat::handle_say2(
            &mut world,
            1,
            &say2_body("hi", ChatType::Trade as i32, None),
        );
        let heard = |rx: &mut UnboundedReceiver<bytes::Bytes>| {
            has_opcode(&drain(rx), server_packets::opcodes::SAY2)
        };
        assert_eq!(
            (heard(&mut near_rx), heard(&mut far_rx)),
            (near_hears, far_hears),
            "scope {scope:?}, gm {is_gm}: the near and the far listener"
        );
    }
}

/// Trade chat has a hard-coded minimum of level 20, not `MinimumChatLevel`;
/// Shout has none.
#[test]
fn trade_chat_needs_level_twenty_and_shout_does_not() {
    for (chat_type, level, expect_heard) in [
        (ChatType::Trade, 19, false),
        (ChatType::Trade, 20, true),
        (ChatType::Shout, 19, true),
    ] {
        let (mut world, _rx) = gated_world();
        let mut speaker_rx = ingame_player(&mut world, 1, 100, 83_400, 148_500, -3_400);
        let mut listener_rx = ingame_player(&mut world, 2, 101, 83_410, 148_510, -3_400);
        for oid in [100, 101] {
            world.player_mut(oid).level = level;
        }
        drain(&mut speaker_rx);
        drain(&mut listener_rx);

        crate::game_loop::social::chat::handle_say2(
            &mut world,
            1,
            &say2_body("hi", chat_type as i32, None),
        );
        let heard = drain(&mut listener_rx)
            .iter()
            .any(|p| p[0] == server_packets::opcodes::SAY2);
        assert_eq!(heard, expect_heard, "{chat_type:?} at level {level}");
    }
}

/// `MinimumChatLevel` gates General, Shout and Whisper with a different system
/// message each; GMs are exempt.
#[test]
fn minimum_chat_level_gates_general_and_shout_with_their_own_messages() {
    use server_packets::sm_ids::{
        GENERAL_CHAT_CANNOT_BE_USED_BY_NON_PREMIUM_USERS_LV_S1_OR_LOWER as GENERAL_REFUSED,
        SHOUT_CHAT_CANNOT_BE_USED_BY_NON_PREMIUM_USERS_LV_S1_OR_LOWER as SHOUT_REFUSED,
    };
    for (chat_type, level, is_gm, refusal) in [
        (ChatType::General, 29, false, Some(GENERAL_REFUSED)),
        (ChatType::General, 30, false, None),
        (ChatType::General, 29, true, None),
        (ChatType::Shout, 29, false, Some(SHOUT_REFUSED)),
        (ChatType::Shout, 30, false, None),
        (ChatType::Shout, 29, true, None),
    ] {
        let (mut world, _rx) = gated_world();
        world.cfg.general.minimum_chat_level = 30;
        let mut rx = ingame_player(&mut world, 1, 100, 83_400, 148_500, -3_400);
        let mut listener_rx = ingame_player(&mut world, 2, 101, 83_410, 148_510, -3_400);
        set_level(&mut world, 100, level);
        if is_gm {
            make_gm(&mut world, 100);
        }
        drain(&mut rx);
        drain(&mut listener_rx);

        crate::game_loop::social::chat::handle_say2(
            &mut world,
            1,
            &say2_body("hi", chat_type as i32, None),
        );
        let row = format!("{chat_type:?} at level {level}, gm = {is_gm}");
        let answer = drain(&mut rx);
        for sm in [GENERAL_REFUSED, SHOUT_REFUSED] {
            assert_eq!(has_sm(&answer, sm), refusal == Some(sm), "{row}: {sm}");
        }
        assert_eq!(
            has_opcode(&drain(&mut listener_rx), server_packets::opcodes::SAY2),
            refusal.is_none(),
            "{row}: the line is delivered"
        );
    }
}

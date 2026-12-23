//! Round 7's small missing packets: `NetPing`, `ExBrLoadEventTopRankers`,
//! `ShopPreviewList`, `ExNotifyPremiumItem` and `ExBrPremiumState`, each at
//! the place Java sends it.

use super::*;
use crate::data::item_data::kinds::{CrystalType, ItemKind};
use crate::data::item_data::template::ItemTemplate;
use crate::network::client_packets::ex_opcodes as exop;
use crate::network::server_packets::opcodes as sop;

const PLAYER: i32 = 7991;
/// Far past any test run: an account premium that has not run out.
const FAR_FUTURE_MS: i64 = 4_102_444_800_000;

fn one_player() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = quest_test_world();
    let mut rx = ingame_player(&mut world, 1, PLAYER, 1000, 1000, -3000);
    drain(&mut rx);
    (world, rx)
}

/// `RequestNetPing` (base 0xB1) is answered with `NetPing` carrying the
/// in-game time in game-minutes (`GameTimeTaskManager.getGameTime`).
#[test]
fn net_ping_answers_the_game_time() {
    let (mut world, mut rx) = one_player();
    // 65 game-minutes (10 real seconds each) past in-game midnight: 01:05.
    world.forced_now_millis = Some(65 * 10_000);
    on_packet(&mut world, 1, vec![cop::NET_PING]);
    let mut want = vec![sop::NET_PING];
    want.extend_from_slice(&65i32.to_le_bytes());
    assert_eq!(drain(&mut rx), vec![want]);
}

/// `BrEventRankerList` echoes the event and day back in
/// `ExBrLoadEventTopRankers`, with Java's TODO zeros for the rest.
#[test]
fn br_event_ranker_list_answers_zero_scores() {
    let (mut world, mut rx) = one_player();
    let mut body = Vec::new();
    for v in [7i32, 1, 3] {
        body.extend_from_slice(&v.to_le_bytes());
    }
    on_packet(&mut world, 1, ex_packet(exop::BR_EVENT_RANKER_LIST, &body));
    let mut want = vec![sop::EX];
    want.extend_from_slice(&sop::EX_BR_LOAD_EVENT_TOP_RANKERS.to_le_bytes());
    for v in [7i32, 1, 0, 0, 0] {
        want.extend_from_slice(&v.to_le_bytes());
    }
    assert_eq!(drain(&mut rx), vec![want]);
}

/// `Wear <list>` sends `ShopPreviewList`: only the equipable lines at or below
/// the wearer's grade, each at `WearPrice`, and blocks the inventory.
#[test]
fn the_wear_bypass_sends_the_try_on_list() {
    const TUNIC: i32 = 7_770_101;
    const D_TUNIC: i32 = 7_770_102;
    const WEAR_LIST: i32 = 9;
    let (mut world, _db, mut rx) = shop_world();
    world.cfg.general.allow_wear = true;
    world.cfg.general.wear_price = 10;
    for (item_id, crystal_type) in [(TUNIC, CrystalType::None), (D_TUNIC, CrystalType::D)] {
        world.data.item_data.insert_for_test(ItemTemplate {
            item_id,
            name: "Tunic".into(),
            kind: ItemKind::Armor,
            crystal_type,
            body_part: crate::data::item_data::SLOT_CHEST,
            type1: crate::data::item_data::TYPE1_SHIELD_ARMOR,
            type2: 1,
            ..ItemTemplate::for_test()
        });
    }
    world
        .data
        .buy_lists
        .insert_for_test(crate::data::buy_list_data::BuyList {
            list_id: WEAR_LIST,
            npcs: vec![],
            products: vec![
                crate::data::buy_list_data::Product::unlimited(TUNIC, 100, 0),
                // Above a no-expertise character's grade.
                crate::data::buy_list_data::Product::unlimited(D_TUNIC, 100, 0),
                // Not equipable (the shop's potion).
                crate::data::buy_list_data::Product::unlimited(1061, 10, 0),
            ],
        });

    handle_request_bypass_to_server(
        &mut world,
        1,
        &bypass_body(&format!("npc_{NPC_OID}_Wear {WEAR_LIST}")),
    );

    let mut w = PacketWriter::new();
    w.write_u8(sop::SHOP_PREVIEW_LIST);
    w.write_i32(5056);
    w.write_i64(1000); // the player's adena
    w.write_i32(WEAR_LIST);
    w.write_i16(1);
    w.write_i32(TUNIC);
    w.write_i16(1);
    w.write_i64(crate::data::item_data::SLOT_CHEST);
    w.write_i64(10);
    let want = w.into_bytes();
    assert!(
        drain(&mut rx).contains(&want),
        "the try-on list, with only the wearable line"
    );
    assert!(world.inventory_blocked.contains(&3001), "inventory blocked");

    // Without `AllowWear` Java refuses the bypass itself.
    world.cfg.general.allow_wear = false;
    handle_request_bypass_to_server(
        &mut world,
        1,
        &bypass_body(&format!("npc_{NPC_OID}_Wear {WEAR_LIST}")),
    );
    assert!(!has_opcode(&drain(&mut rx), sop::SHOP_PREVIEW_LIST));
}

/// An entering character built from `chr`, on client 1.
fn entering(world: &mut World, chr: &CharData) -> UnboundedReceiver<bytes::Bytes> {
    let bundle = Player::from_char(&world.data, chr);
    let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
    world.clients.insert(
        1,
        ClientSession::Entering(Box::new(get_test_session(1, tx, bundle))),
    );
    rx
}

/// `EnterWorld` sends `ExNotifyPremiumItem` when Dimensional Merchant items
/// wait, and not otherwise.
#[test]
fn entering_with_premium_items_sends_the_notice() {
    let mut notice = vec![sop::EX];
    notice.extend_from_slice(&sop::EX_NOTIFY_PREMIUM_ITEM.to_le_bytes());
    for (items, expected) in [
        (vec![(1, 57, 10i64, "Shop".to_string())], true),
        (vec![], false),
    ] {
        let (mut world, ..) = test_world();
        let mut chr = dummy_char(PLAYER, "Dimensional");
        chr.premium_items = items;
        let mut rx = entering(&mut world, &chr);
        handle_enter_world(&mut world, 1);
        assert_eq!(drain(&mut rx).contains(&notice), expected);
    }
}

fn premium_state(object_id: i32, premium: bool) -> Vec<u8> {
    let mut p = vec![sop::EX];
    p.extend_from_slice(&sop::EX_BR_PREMIUM_STATE.to_le_bytes());
    p.extend_from_slice(&object_id.to_le_bytes());
    p.push(u8::from(premium));
    p
}

/// `PremiumManager`'s login listener (registered only with the premium
/// system on) sends `ExBrPremiumState` with the account's flag.
#[test]
fn entering_with_premium_sends_the_premium_state() {
    let (mut world, ..) = test_world();
    world.cfg.premium.enabled = true;
    world.premium.insert("bob".into(), FAR_FUTURE_MS);
    let mut rx = entering(&mut world, &dummy_char(PLAYER, "Premium"));
    handle_enter_world(&mut world, 1);
    assert!(drain(&mut rx).contains(&premium_state(PLAYER, true)));

    // Premium system off: no listener, no packet.
    let (mut world, ..) = test_world();
    let mut rx = entering(&mut world, &dummy_char(PLAYER, "Plain"));
    handle_enter_world(&mut world, 1);
    assert!(
        !drain(&mut rx)
            .iter()
            .any(|p| is_ex(p, sop::EX_BR_PREMIUM_STATE))
    );
}

/// `addPremiumTime` flips an online character without premium to premium
/// (`setPremiumStatus(true)`), once; `//premium_remove` flips it back.
#[test]
fn premium_granted_and_removed_online_sends_the_state() {
    let (mut world, _tx, _db, _l) = admin_world();
    let mut rx = ingame_player_access(&mut world, 1, PLAYER, 100);
    world.cfg.premium.enabled = true;
    drain(&mut rx);

    let day = crate::game_loop::admin::premium::DAY_MILLIS;
    crate::game_loop::admin::premium::add_premium_time(&mut world, "BOB", day);
    assert_eq!(
        drain(&mut rx)
            .into_iter()
            .filter(|p| is_ex(p, sop::EX_BR_PREMIUM_STATE))
            .collect::<Vec<_>>(),
        vec![premium_state(PLAYER, true)]
    );
    // Already premium: Java's `if (!player.hasPremiumStatus())` sends nothing.
    crate::game_loop::admin::premium::add_premium_time(&mut world, "bob", day);
    assert!(
        !drain(&mut rx)
            .iter()
            .any(|p| is_ex(p, sop::EX_BR_PREMIUM_STATE))
    );

    crate::game_loop::admin::use_admin_command(&mut world, 1, "admin_premium_remove bob", false);
    assert!(drain(&mut rx).contains(&premium_state(PLAYER, false)));
}

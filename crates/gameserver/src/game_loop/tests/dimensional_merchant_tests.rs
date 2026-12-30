//! The Dimensional Merchant and the premium-item mailbox (R12).

use super::*;
use data::model::components::player::LastFolkNpc;
use data::model::components::social::{PremiumItem, PremiumItems};
use network::client_packets::ex_opcodes as exop;
use network::server_packets::sm_ids;

const PLAYER: i32 = 7901;
const MERCHANT: i32 = 32478;
const COUPON: i32 = 13273;
const WEASEL: i32 = 13017;

fn merchant_world() -> (World, db::CmdRx, UnboundedReceiver<bytes::Bytes>, i32) {
    let (mut world, mut db_rx, _l) = quest_test_world();
    world.data.item_data = dist::items_owned();
    world.id_pool = 0x4000_0000..0x4000_0100;
    let mut rx = ingame_player(&mut world, 1, PLAYER, 0, 0, 0);
    add_test_npc(&mut world, NPC_OID, MERCHANT, "Folk", 70, 50, 0, 0);
    world.objects.add_components(&PLAYER, LastFolkNpc(NPC_OID));
    drain(&mut rx);
    drain_db(&mut db_rx);
    (world, db_rx, rx, NPC_OID)
}

fn event(world: &mut World, event: &str) {
    handle_request_bypass_to_server(
        world,
        1,
        &bypass_body(&format!("Script DimensionalMerchant {event}")),
    );
}

fn mailbox(world: &mut World, items: &[(i32, i32, i64)]) {
    world.objects.add_components(
        &PLAYER,
        PremiumItems(
            items
                .iter()
                .map(|&(num, item_id, count)| {
                    (
                        num,
                        PremiumItem {
                            item_id,
                            count,
                            sender: "Shop".into(),
                        },
                    )
                })
                .collect(),
        ),
    );
}

fn withdraw(world: &mut World, num: i32, char_id: i32, count: i64) {
    let mut b = num.to_le_bytes().to_vec();
    b.extend_from_slice(&char_id.to_le_bytes());
    b.extend_from_slice(&count.to_le_bytes());
    on_packet(world, 1, ex_packet(exop::REQUEST_WITHDRAW_PREMIUM_ITEM, &b));
}

#[test]
fn an_empty_mailbox_says_so() {
    let (mut world, _db, mut rx, _npc) = merchant_world();
    mailbox(&mut world, &[]);
    event(&mut world, "getDimensonalItem");
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::THERE_ARE_NO_MORE_DIMENSIONAL_ITEMS_TO_BE_FOUND
    ));
}

#[test]
fn the_mailbox_lists_its_items() {
    let (mut world, _db, mut rx, _npc) = merchant_world();
    mailbox(&mut world, &[(1, 57, 500), (2, 1060, 3)]);
    event(&mut world, "getDimensonalItem");
    let out = drain(&mut rx);
    let list = out
        .iter()
        .find(|p| is_ex(p, server_packets::opcodes::EX_GET_PREMIUM_ITEM_LIST))
        .expect("list");
    assert_eq!(i32::from_le_bytes(list[3..7].try_into().unwrap()), 2);
    assert_eq!(i64::from_le_bytes(list[7..15].try_into().unwrap()), 1);
}

#[test]
fn withdrawing_part_keeps_the_rest() {
    let (mut world, mut db, mut rx, _npc) = merchant_world();
    mailbox(&mut world, &[(4, 1060, 5)]);
    withdraw(&mut world, 4, PLAYER, 2);
    assert_eq!(count_of_item(&world, PLAYER, 1060), 2);
    let left = world
        .objects
        .get_component::<PremiumItems>(&PLAYER)
        .unwrap()
        .0[&4]
        .count;
    assert_eq!(left, 3);
    assert!(drain_db(&mut db).iter().any(|c| matches!(
        c,
        db::DbCommand::UpdatePremiumItem {
            item_num: 4,
            count: 3,
            ..
        }
    )));
    let out = drain(&mut rx);
    assert!(has_sm(&out, sm_ids::YOU_HAVE_OBTAINED_S2_S1));
    assert!(
        out.iter()
            .any(|p| is_ex(p, server_packets::opcodes::EX_GET_PREMIUM_ITEM_LIST))
    );
}

#[test]
fn withdrawing_all_empties_the_mailbox() {
    let (mut world, mut db, mut rx, _npc) = merchant_world();
    mailbox(&mut world, &[(4, 1060, 5)]);
    withdraw(&mut world, 4, PLAYER, 5);
    assert!(
        world
            .objects
            .get_component::<PremiumItems>(&PLAYER)
            .unwrap()
            .0
            .is_empty()
    );
    assert!(
        drain_db(&mut db)
            .iter()
            .any(|c| matches!(c, db::DbCommand::DeletePremiumItem { item_num: 4, .. }))
    );
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::THERE_ARE_NO_MORE_DIMENSIONAL_ITEMS_TO_BE_FOUND
    ));
}

#[test]
fn a_coupon_buys_a_minion_necklace() {
    let (mut world, _db, mut rx, _npc) = merchant_world();
    inventory::add_inventory_item(&mut world, PLAYER, COUPON, 1).unwrap();
    event(&mut world, "whiteWeasel");
    assert_eq!(count_of_item(&world, PLAYER, COUPON), 0);
    assert_eq!(count_of_item(&world, PLAYER, WEASEL), 1);
    assert!(any_html(&mut rx).contains("Thank you for your patronage"));
}

#[test]
fn no_coupon_no_necklace() {
    let (mut world, _db, mut rx, _npc) = merchant_world();
    event(&mut world, "toyKnight");
    assert_eq!(count_of_item(&world, PLAYER, 14061), 0);
    assert!(any_html(&mut rx).contains("sufficient Minion Coupons"));
}

/// Nothing moves on a refused withdraw. A count the slot cannot pay is dropped
/// in silence; naming another character, or asking an empty mailbox, is an
/// illegal action under `DefaultPunish`.
#[test]
fn a_refused_withdraw_moves_nothing() {
    const FULL: &[(i32, i32, i64)] = &[(4, 1060, 5)];
    let (mut world, _db, mut rx, _npc) = merchant_world();
    world.cfg.general.default_punish = data::model::punishment::IllegalActionPunishment::Kick;

    for (why, items, num, char_id, count, illegal) in [
        ("more than is there", FULL, 4, PLAYER, 6, false),
        ("a count of zero", FULL, 4, PLAYER, 0, false),
        ("a slot that is not there", FULL, 5, PLAYER, 1, false),
        ("someone else's mailbox", FULL, 4, PLAYER + 1, 1, true),
        ("an empty mailbox", &[][..], 4, PLAYER, 1, true),
    ] {
        mailbox(&mut world, items);
        withdraw(&mut world, num, char_id, count);
        let out = drain(&mut rx);
        if illegal {
            assert_eq!(
                texts(&out),
                ["You will be kicked for illegal action, GM informed."],
                "{why}"
            );
        } else {
            assert!(out.is_empty(), "{why}: no answer");
        }
        assert_eq!(count_of_item(&world, PLAYER, 1060), 0, "{why}");
        let left: Vec<(i32, i64)> = world
            .objects
            .get_component::<PremiumItems>(&PLAYER)
            .unwrap()
            .0
            .iter()
            .map(|(&num, item)| (num, item.count))
            .collect();
        let want: Vec<(i32, i64)> = items.iter().map(|&(num, _, count)| (num, count)).collect();
        assert_eq!(left, want, "{why}: the mailbox is as it was");
    }
}

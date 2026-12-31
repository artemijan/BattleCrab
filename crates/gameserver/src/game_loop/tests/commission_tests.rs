//! R9: the auction house. A seller lists Corroded Mithril Ore (1876, a
//! stackable material) at a commission manager (33417); a buyer buys it, the
//! seller takes it down, or it runs out of time.

use super::*;
use commons::number::ToNumber;

use data::model::commission::CommissionItem;
use data::model::components::commerce::LastCommissionInfos;
use data::model::components::player::LastFolkNpc;
use data::model::mail::MailType;
use network::client_packets::ex_opcodes as exop;
use network::server_packets::{self as sp, opcodes, sm_ids};

const SELLER: i32 = 8401;
const BUYER: i32 = 8402;
const SELLER_CID: u32 = 1;
const BUYER_CID: u32 = 2;
const MANAGER: i32 = 8490;
const ORE: i32 = 1876;
const ORE_OID: i32 = 9801;
const ADENA: i32 = 57;

struct Fixture {
    world: World,
    seller_rx: UnboundedReceiver<bytes::Bytes>,
    buyer_rx: UnboundedReceiver<bytes::Bytes>,
    db_rx: db::CmdRx,
}

fn fixture() -> Fixture {
    let (mut world, _db_tx, db_rx, _link_rx) = test_world();
    world.data.item_data = data::dist::items_owned();
    world.id_pool = 0x4600_0000..0x4600_0100;
    let mut seller_rx = ingame_player(&mut world, SELLER_CID, SELLER, 0, 0, 0);
    let mut buyer_rx = ingame_player(&mut world, BUYER_CID, BUYER, 20, 0, 0);
    add_test_npc(
        &mut world,
        MANAGER,
        33417,
        "CommissionManager",
        85,
        40,
        0,
        0,
    );
    for p in [SELLER, BUYER] {
        world.objects.add_components(&p, LastFolkNpc(MANAGER));
    }
    give_item(&mut world, SELLER, ORE_OID, ORE, 10);
    give_item(&mut world, SELLER, 9802, ADENA, 100_000);
    give_item(&mut world, BUYER, 9803, ADENA, 10_000);
    drain(&mut seller_rx);
    drain(&mut buyer_rx);
    let mut f = Fixture {
        world,
        seller_rx,
        buyer_rx,
        db_rx,
    };
    drain_db(&mut f.db_rx);
    f
}

/// The first `i32` after the ex header of the first `op` packet.
fn first_int(out: &[Vec<u8>], op: i16) -> i32 {
    let p = out.iter().find(|p| is_ex(p, op)).expect("packet sent");
    i32::from_le_bytes(p[3..7].try_into().unwrap())
}

fn register_body(oid: i32, price: i64, count: i64, duration: i32, discount: i16) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_i32(oid);
    w.write_string("ignored");
    w.write_i64(price);
    w.write_i64(count);
    w.write_i32(duration);
    w.write_i16(discount);
    w.write_i16(0);
    w.write_i32(0);
    w.write_i32(0);
    w.into_bytes()
}

fn register(f: &mut Fixture, price: i64, count: i64, duration: i32, discount: i16) -> Vec<Vec<u8>> {
    let body = register_body(ORE_OID, price, count, duration, discount);
    send_ex(
        &mut f.world,
        SELLER_CID,
        exop::REQUEST_COMMISSION_REGISTER,
        &body,
    );
    drain(&mut f.seller_rx)
}

fn id_body(commission_id: i64) -> Vec<u8> {
    packet_body(&[&commission_id, &0])
}

fn only_listing(world: &World) -> CommissionItem {
    assert_eq!(world.commission.items.len(), 1);
    world.commission.items.values().next().unwrap().clone()
}

#[test]
fn registering_lists_part_of_a_stack_and_charges_the_fee() {
    let mut f = fixture();
    let out = register(&mut f, 1000, 4, 1, 0);
    assert!(has_sm(
        &out,
        sm_ids::THE_ITEM_HAS_BEEN_SUCCESSFULLY_REGISTERED
    ));
    assert_eq!(first_int(&out, opcodes::EX_RESPONSE_COMMISSION_REGISTER), 1);

    // 4000 total over 3 days: max(1000, 4000 * 0.0001 * 3) = 1000.
    assert_eq!(item_count(&f.world, SELLER, ADENA), 99_000);
    assert_eq!(item_count(&f.world, SELLER, ORE), 6);
    let listing = only_listing(&f.world);
    assert_eq!(listing.owner_id, SELLER);
    assert_eq!(listing.item.count, 4);
    assert_ne!(
        listing.item.object_id, ORE_OID,
        "a part leaves under a new id"
    );
    assert_eq!(listing.duration_days, 3);
    let db = drain_db(&mut f.db_rx);
    assert!(db.iter().any(|c| matches!(
        c,
        db::DbCommand::InsertCommissionItem { row }
            if row.owner_id == SELLER && row.item.count == 4 && row.item.loc == "COMMISSION"
    )));

    // The form remembers the registration for the item id.
    let infos = f.world.comp::<LastCommissionInfos>(SELLER);
    assert_eq!(infos.0.get(&ORE), Some(&(1000, 4, 1)));
    let mut w = PacketWriter::new();
    w.write_i32(ORE_OID);
    send_ex(
        &mut f.world,
        SELLER_CID,
        exop::REQUEST_COMMISSION_INFO,
        &w.into_bytes(),
    );
    let out = drain(&mut f.seller_rx);
    assert_eq!(first_int(&out, opcodes::EX_RESPONSE_COMMISSION_INFO), 1);

    // The seller's own listings.
    send_ex(
        &mut f.world,
        SELLER_CID,
        exop::REQUEST_COMMISSION_REGISTERED_ITEM,
        &[],
    );
    let out = drain(&mut f.seller_rx);
    assert_eq!(
        first_int(&out, opcodes::EX_RESPONSE_COMMISSION_LIST),
        sp::COMMISSION_LIST_PLAYER_AUCTIONS
    );
}

#[test]
fn a_registration_needs_a_price_over_the_floor_and_fewer_than_ten_listings() {
    let mut f = fixture();
    let out = register(&mut f, 250, 4, 0, 0);
    assert!(has_sm(
        &out,
        sm_ids::THE_ITEM_CANNOT_BE_REGISTERED_BECAUSE_REQUIREMENTS_ARE_NOT_MET
    ));
    assert_eq!(first_int(&out, opcodes::EX_RESPONSE_COMMISSION_REGISTER), 0);
    assert!(f.world.commission.items.is_empty());

    let out = register(&mut f, 1000, 11, 0, 0);
    assert!(
        has_sm(&out, sm_ids::THE_ITEM_HAS_FAILED_TO_BE_REGISTERED),
        "more than held"
    );

    for _ in 0..9 {
        register(&mut f, 2000, 1, 0, 0);
    }
    assert_eq!(f.world.commission.items.len(), 9);
    // The tenth takes the rest of the stack under the stack's own id.
    register(&mut f, 2000, 1, 0, 0);
    assert_eq!(f.world.commission.items.len(), 10);
    assert!(
        f.world
            .commission
            .items
            .values()
            .any(|c| c.item.object_id == ORE_OID)
    );

    give_item(&mut f.world, SELLER, 9810, ORE, 1);
    let body = register_body(9810, 2000, 1, 0, 0);
    send_ex(
        &mut f.world,
        SELLER_CID,
        exop::REQUEST_COMMISSION_REGISTER,
        &body,
    );
    let out = drain(&mut f.seller_rx);
    assert!(has_sm(
        &out,
        sm_ids::THE_MAXIMUM_NUMBER_OF_AUCTION_HOUSE_ITEMS_FOR_REGISTRATION_IS_10
    ));
    assert_eq!(f.world.commission.items.len(), 10);
}

/// F113: an extension and a discount used together are both spent.
#[test]
fn an_extension_and_a_discount_are_both_spent() {
    let mut f = fixture();
    give_item(
        &mut f.world,
        SELLER,
        9811,
        data::model::commission::EXTENSION_30_DAYS,
        1,
    );
    give_item(
        &mut f.world,
        SELLER,
        9812,
        data::model::commission::DISCOUNT_30,
        1,
    );
    drain(&mut f.seller_rx);
    let out = register(&mut f, 1000, 4, 5, 1);
    assert!(has_sm(
        &out,
        sm_ids::THE_ITEM_HAS_BEEN_SUCCESSFULLY_REGISTERED
    ));
    assert_eq!(
        item_count(&f.world, SELLER, data::model::commission::EXTENSION_30_DAYS),
        0
    );
    assert_eq!(
        item_count(&f.world, SELLER, data::model::commission::DISCOUNT_30),
        0
    );
    let listing = only_listing(&f.world);
    assert_eq!((listing.duration_days, listing.discount_percent), (30, 30));

    // A voucher the player does not hold drops the packet unanswered.
    let out = register(&mut f, 1000, 1, 0, 2);
    commons::assert_empty!(out);
    assert_eq!(f.world.commission.items.len(), 1);
}

#[test]
fn buying_pays_the_seller_by_mail_less_the_sale_fee() {
    let mut f = fixture();
    give_item(
        &mut f.world,
        SELLER,
        9812,
        data::model::commission::DISCOUNT_30,
        1,
    );
    register(&mut f, 1000, 4, 1, 1);
    let id = only_listing(&f.world).commission_id;
    drain_db(&mut f.db_rx);

    // Not one's own.
    send_ex(
        &mut f.world,
        SELLER_CID,
        exop::REQUEST_COMMISSION_BUY_ITEM,
        &id_body(id),
    );
    assert!(has_sm(
        &drain(&mut f.seller_rx),
        sm_ids::ITEM_PURCHASE_HAS_FAILED
    ));

    send_ex(
        &mut f.world,
        BUYER_CID,
        exop::REQUEST_COMMISSION_BUY_INFO,
        &id_body(id),
    );
    assert_eq!(
        first_int(
            &drain(&mut f.buyer_rx),
            opcodes::EX_RESPONSE_COMMISSION_BUY_INFO
        ),
        1
    );
    send_ex(
        &mut f.world,
        BUYER_CID,
        exop::REQUEST_COMMISSION_BUY_ITEM,
        &id_body(id),
    );
    let out = drain(&mut f.buyer_rx);
    assert_eq!(first_int(&out, opcodes::EX_RESPONSE_COMMISSION_BUY_ITEM), 1);
    assert_eq!(item_count(&f.world, BUYER, ORE), 4);
    assert_eq!(item_count(&f.world, BUYER, ADENA), 6_000);
    assert!(f.world.commission.items.is_empty());
    assert!(drain_db(&mut f.db_rx).iter().any(|c| matches!(
        c,
        db::DbCommand::DeleteCommissionItem { commission_id, .. } if *commission_id == id
    )));

    // 4000 less max(1000, 4000 * 0.005 * 3) = 1000, plus 30% of that fee back.
    let inbox = f.world.mail.inbox(SELLER);
    assert_eq!(inbox.len(), 1);
    let letter = inbox[0];
    assert_eq!(letter.mail_type, MailType::CommissionItemSold);
    assert_eq!(letter.item_id, ORE);
    let paid = f
        .world
        .mail
        .attachments
        .get(&letter.id)
        .unwrap()
        .count_of(ADENA);
    assert_eq!(paid, 3_300);
    assert!(got(
        &drain(&mut f.seller_rx),
        opcodes::EX_NOTICE_POST_ARRIVED
    ));

    // Gone now.
    send_ex(
        &mut f.world,
        BUYER_CID,
        exop::REQUEST_COMMISSION_BUY_ITEM,
        &id_body(id),
    );
    assert!(has_sm(
        &drain(&mut f.buyer_rx),
        sm_ids::ITEM_PURCHASE_HAS_FAILED
    ));
}

#[test]
fn a_buyer_short_of_adena_gets_nothing() {
    let mut f = fixture();
    register(&mut f, 5000, 4, 0, 0);
    let id = only_listing(&f.world).commission_id;
    send_ex(
        &mut f.world,
        BUYER_CID,
        exop::REQUEST_COMMISSION_BUY_ITEM,
        &id_body(id),
    );
    let out = drain(&mut f.buyer_rx);
    assert!(has_sm(&out, sm_ids::YOU_DO_NOT_HAVE_ENOUGH_ADENA));
    assert_eq!(first_int(&out, opcodes::EX_RESPONSE_COMMISSION_BUY_ITEM), 0);
    assert_eq!(item_count(&f.world, BUYER, ADENA), 10_000);
    assert_eq!(f.world.commission.items.len(), 1);
}

#[test]
fn the_seller_takes_a_listing_down() {
    let mut f = fixture();
    register(&mut f, 1000, 4, 0, 0);
    let id = only_listing(&f.world).commission_id;

    // Only the seller may.
    send_ex(
        &mut f.world,
        BUYER_CID,
        exop::REQUEST_COMMISSION_DELETE,
        &id_body(id),
    );
    let out = drain(&mut f.buyer_rx);
    assert_eq!(first_int(&out, opcodes::EX_RESPONSE_COMMISSION_DELETE), 0);
    assert_eq!(f.world.commission.items.len(), 1);

    send_ex(
        &mut f.world,
        SELLER_CID,
        exop::REQUEST_COMMISSION_DELETE,
        &id_body(id),
    );
    let out = drain(&mut f.seller_rx);
    assert!(has_sm(
        &out,
        sm_ids::CANCELLATION_OF_SALE_FOR_THE_ITEM_IS_SUCCESSFUL
    ));
    assert_eq!(first_int(&out, opcodes::EX_RESPONSE_COMMISSION_DELETE), 1);
    assert!(f.world.commission.items.is_empty());
    assert_eq!(item_count(&f.world, SELLER, ORE), 10, "back on the stack");
}

#[test]
fn an_expired_listing_comes_back_by_mail() {
    let mut f = fixture();
    register(&mut f, 1000, 4, 0, 0);
    let listing = only_listing(&f.world);
    crate::game_loop::commerce::commission::handle_expiry(&mut f.world, listing.commission_id);
    assert!(f.world.commission.items.is_empty());
    let inbox = f.world.mail.inbox(SELLER);
    assert_eq!(inbox.len(), 1);
    assert_eq!(inbox[0].mail_type, MailType::CommissionItemReturned);
    assert_eq!(inbox[0].content, "Corroded Mithril Ore");
    let attached = f.world.mail.attachments.get(&inbox[0].id).unwrap();
    assert_eq!(
        attached
            .by_object_id(listing.item.object_id)
            .map(|i| i.count),
        Some(4)
    );

    // A second firing finds nothing.
    crate::game_loop::commerce::commission::handle_expiry(&mut f.world, listing.commission_id);
    assert_eq!(f.world.mail.inbox(SELLER).len(), 1);
}

#[test]
fn a_listing_that_ran_out_while_the_server_was_down_expires_at_boot() {
    let mut f = fixture();
    let now = commons::util::now_millis();
    let row = |id: i64, start_millis: i64| db::CommissionItemRow {
        commission_id: id,
        owner_id: SELLER,
        item: data::model::inventory::ItemInstance::new(9900 + id.to_i32(), ORE, 2)
            .to_row("COMMISSION".into(), 0),
        price_per_unit: 1000,
        start_millis,
        duration_days: 1,
        discount_percent: 0,
    };
    crate::game_loop::commerce::commission::on_loaded(
        &mut f.world,
        vec![row(3, now - 2 * 86_400_000), row(7, now)],
    );
    assert_eq!(
        f.world.commission.items.keys().copied().collect::<Vec<_>>(),
        vec![7]
    );
    assert_eq!(f.world.mail.inbox(SELLER).len(), 1);
    assert_eq!(f.world.commission.alloc_id(), 8);
}

#[test]
fn the_window_closes_away_from_a_commission_manager() {
    let mut f = fixture();
    f.world.objects.remove_component::<LastFolkNpc>(&SELLER);
    let out = register(&mut f, 1000, 4, 0, 0);
    assert!(got(&out, opcodes::EX_CLOSE_COMMISSION));
    assert!(f.world.commission.items.is_empty());

    // Too far is the same.
    f.world
        .objects
        .add_components(&SELLER, LastFolkNpc(MANAGER));
    f.world.position_mut(SELLER).x = 2000;
    send_ex(
        &mut f.world,
        SELLER_CID,
        exop::REQUEST_COMMISSION_REGISTRABLE_ITEM_LIST,
        &[],
    );
    assert!(got(&drain(&mut f.seller_rx), opcodes::EX_CLOSE_COMMISSION));
}

#[test]
fn the_manager_opens_the_window_and_lists_what_can_be_sold() {
    let mut f = fixture();
    bypass(
        &mut f.world,
        SELLER_CID,
        &format!("npc_{MANAGER}_show_commission"),
    );
    assert!(got(&drain(&mut f.seller_rx), opcodes::EX_SHOW_COMMISSION));

    send_ex(
        &mut f.world,
        SELLER_CID,
        exop::REQUEST_COMMISSION_REGISTRABLE_ITEM_LIST,
        &[],
    );
    let out = drain(&mut f.seller_rx);
    let lists: Vec<&Vec<u8>> = out
        .iter()
        .filter(|p| is_ex(p, opcodes::EX_RESPONSE_COMMISSION_ITEM_LIST))
        .collect();
    assert_eq!(lists.len(), 2);
    // Type 2 lists the ore and not the adena.
    assert_eq!(lists[1][3], 2);
    assert_eq!(i32::from_le_bytes(lists[1][4..8].try_into().unwrap()), 1);
}

#[test]
fn the_search_filters_by_category_grade_and_name() {
    let mut f = fixture();
    register(&mut f, 1000, 4, 0, 0);
    let search = |f: &mut Fixture, depth: i32, item_type: i32, grade: i32, query: &str| {
        let mut w = PacketWriter::new();
        w.write_i32(depth);
        w.write_i32(item_type);
        w.write_i32(0);
        w.write_i32(grade);
        w.write_string(query);
        send_ex(
            &mut f.world,
            BUYER_CID,
            exop::REQUEST_COMMISSION_LIST,
            &w.into_bytes(),
        );
        first_int(
            &drain(&mut f.buyer_rx),
            opcodes::EX_RESPONSE_COMMISSION_LIST,
        )
    };
    let found = sp::COMMISSION_LIST_AUCTIONS;
    let none = sp::COMMISSION_LIST_ITEM_DOES_NOT_EXIST;
    assert_eq!(search(&mut f, 0, 0, -1, "MITHRIL"), found);
    assert_eq!(search(&mut f, 0, 0, -1, "adamantite"), none);
    // OTHER_ITEM (59) sits under MISC (5).
    assert_eq!(search(&mut f, 1, 5, -1, ""), found);
    assert_eq!(search(&mut f, 1, 0, -1, ""), none);
    assert_eq!(search(&mut f, 2, 59, -1, ""), found);
    assert_eq!(search(&mut f, 2, 45, -1, ""), none);
    // No grade.
    assert_eq!(search(&mut f, 0, 0, 0, ""), found);
    assert_eq!(search(&mut f, 0, 0, 1, ""), none);
}

/// `COMMISSION_ITEM_TYPES` is a hand-made copy of Java's `CommissionItemType`,
/// and a name it lacks files the item under "other" without a word. Java's
/// `getEnum` would refuse the item, so every name the items use has to be in it.
#[test]
fn every_commission_item_type_in_the_dist_is_known() {
    use data::item_data::kinds::COMMISSION_ITEM_TYPES;
    let dir = std::path::Path::new(data::DIST_GAME).join("data/stats/items");
    let mut names = std::collections::BTreeSet::new();
    for path in data::xml::xml_files_in(dir) {
        let text = std::fs::read_to_string(path).unwrap();
        for part in text.split("name=\"commissionItemType\" val=\"").skip(1) {
            names.insert(part.split('"').next().unwrap().to_string());
        }
    }
    assert!(names.len() > 1, "the scan found the types");
    names.retain(|name| !COMMISSION_ITEM_TYPES.iter().any(|(known, _)| known == name));
    assert!(names.is_empty(), "unknown types: {names:?}");
}

#[test]
fn the_letters_carry_the_auction_house_blocks() {
    let mut sold = data::model::mail::Message::new_system_mail(
        5,
        SELLER,
        String::new(),
        "Corroded Mithril Ore".into(),
        MailType::CommissionItemSold,
        0,
    );
    sold.item_id = ORE;
    sold.elementals = [0, 0, 0, 0, 0, 20];
    let p = sp::ex_reply_received_post(&sold, "System", &[]);
    let ints: Vec<i32> = p[3..3 + 4 * 11]
        .chunks(4)
        .map(|c| i32::from_le_bytes(c.try_into().unwrap()))
        .collect();
    assert_eq!(
        ints,
        vec![5, ORE, 0, 0, 0, 0, 0, 0, 20, 3490, 3491],
        "type, item, enchant, six attributes, two messages"
    );

    let view = |mail_type: MailType| sp::MailListView {
        message_id: 5,
        subject: String::new(),
        counterparty: "System".into(),
        locked: false,
        expiration_seconds: 0,
        unread: true,
        has_attachments: true,
        returned: false,
        mail_type: mail_type.id(),
    };
    let list = sp::ex_show_received_post_list(0, &[view(MailType::CommissionItemReturned)]);
    // time, count, type, its message, then the message id.
    let ints: Vec<i32> = list[3..3 + 4 * 5]
        .chunks(4)
        .map(|c| i32::from_le_bytes(c.try_into().unwrap()))
        .collect();
    assert_eq!(ints, vec![0, 1, 4, 3492, 5]);
    // Not deletable: subject "" (2 bytes) and "System" (14) come before it,
    // then locked, expiration and unread.
    let deletable = 3 + 4 * 5 + 2 + 14 + 12;
    assert_eq!(&list[deletable..deletable + 4], &0i32.to_le_bytes());
}

/// `Quest.ownsAtLeastOneItem` (Raina's certificate, Hardin's essence) counts
/// a listing, a letter's attachment and the warehouse as well as the bag.
#[test]
fn owning_an_item_counts_listings_letters_and_the_warehouse() {
    use crate::game_loop::quests::ctx_items::owns_at_least_one_item as owns;
    let mut f = fixture();
    assert!(owns(&f.world, SELLER, &[ORE]));
    assert!(!owns(&f.world, BUYER, &[ORE]));

    register(&mut f, 1000, 10, 0, 0);
    assert_eq!(item_count(&f.world, SELLER, ORE), 0);
    assert!(owns(&f.world, SELLER, &[ORE]), "listed");

    let id = only_listing(&f.world).commission_id;
    crate::game_loop::commerce::commission::handle_expiry(&mut f.world, id);
    assert!(owns(&f.world, SELLER, &[ORE]), "in the returned letter");
    f.world.cfg.general.allow_mail = false;
    assert!(
        !owns(&f.world, SELLER, &[ORE]),
        "letters count only with mail on"
    );

    let mut wh = data::model::inventory::Warehouse::default();
    wh.0.insert_instance(&f.world.data.item_data, 9850, ORE, 1, 0, -1);
    f.world.objects.add_components(&BUYER, wh);
    assert!(owns(&f.world, BUYER, &[999, ORE]));
}

/// `CommissionManager.isAutoAttackable`: monsters may attack the manager.
#[test]
fn a_monster_may_attack_the_commission_manager() {
    let mut f = fixture();
    add_test_npc(&mut f.world, 8491, 20001, "Monster", 10, 60, 0, 0);
    add_test_npc(&mut f.world, 8492, 30001, "Folk", 10, 80, 0, 0);
    let attackable = crate::game_loop::combat::target::attackable::is_auto_attackable;
    assert!(attackable(&f.world, 8491, MANAGER));
    assert!(!attackable(&f.world, 8491, 8492), "a plain folk NPC is not");
    assert!(
        !attackable(&f.world, SELLER, MANAGER),
        "nor is the manager by a player"
    );
}

/// Four of these come to 2^64 + 10 000: the wrapped total looked like 10 000,
/// to the seller's checks and to the buyer's purse.
#[test]
fn a_price_whose_total_overflows_is_neither_listed_nor_bought() {
    const HUGE: i64 = (1 << 62) + 2500;
    let mut f = fixture();
    let out = register(&mut f, HUGE, 4, 0, 0);
    assert!(has_sm(
        &out,
        sm_ids::THE_ITEM_CANNOT_BE_REGISTERED_BECAUSE_REQUIREMENTS_ARE_NOT_MET
    ));
    assert!(f.world.commission.items.is_empty());

    register(&mut f, 1000, 4, 0, 0);
    let id = only_listing(&f.world).commission_id;
    for listing in f.world.commission.items.values_mut() {
        listing.price_per_unit = HUGE;
    }
    send_ex(
        &mut f.world,
        BUYER_CID,
        exop::REQUEST_COMMISSION_BUY_ITEM,
        &id_body(id),
    );
    assert_eq!(item_count(&f.world, BUYER, ORE), 0);
    assert_eq!(item_count(&f.world, BUYER, ADENA), 10_000);
}

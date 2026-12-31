//! Mail / post (G30) — slice 3: the boot load, the offline name table, and
//! the inbox/outbox/attachable listings.

use super::social_tests::players_along;
use super::*;
use crate::game_loop::character::inventory;
use commons::config::IniSection;

use data::model::inventory::Inventory;
use data::model::mail::{MailType, Message};
use network::server_packets::opcodes;
use network::server_packets::sm_ids;

const NOW: i64 = 1_700_000_000_000;

fn put_mail(world: &mut World, id: i32, sender: i32, receiver: i32, subject: &str) {
    world.mail.insert(Message::new_player_mail(
        id,
        sender,
        receiver,
        false,
        subject.into(),
        "body".into(),
        0,
        NOW,
    ));
}

/// Decode `ExShowReceivedPostList` into `(id, subject, counterparty, unread)`.
fn parse_inbox(p: &[u8]) -> Vec<(i32, String, String, bool)> {
    assert_eq!(p[0], opcodes::EX);
    assert_eq!(
        i16::from_le_bytes([p[1], p[2]]),
        opcodes::EX_SHOW_RECEIVED_POST_LIST
    );
    let mut r = commons::network::PacketReader::new(&p[3..]);
    r.read_i32().unwrap(); // now
    let count = r.read_i32().unwrap();
    let mut out = Vec::new();
    for _ in 0..count {
        r.read_i32().unwrap(); // mail type
        let id = r.read_i32().unwrap();
        let subject = r.read_string().unwrap();
        let who = r.read_string().unwrap();
        r.read_i32().unwrap(); // locked
        r.read_i32().unwrap(); // expiration
        let unread = r.read_i32().unwrap() == 1;
        r.read_i32().unwrap(); // deletable
        r.read_i32().unwrap(); // attachments
        r.read_i32().unwrap(); // returned
        r.read_i32().unwrap(); // sysstring
        out.push((id, subject, who, unread));
    }
    out
}

fn parse_outbox(p: &[u8]) -> Vec<(i32, String, String)> {
    assert_eq!(p[0], opcodes::EX);
    assert_eq!(
        i16::from_le_bytes([p[1], p[2]]),
        opcodes::EX_SHOW_SENT_POST_LIST
    );
    let mut r = commons::network::PacketReader::new(&p[3..]);
    r.read_i32().unwrap();
    let count = r.read_i32().unwrap();
    let mut out = Vec::new();
    for _ in 0..count {
        let id = r.read_i32().unwrap();
        let subject = r.read_string().unwrap();
        let who = r.read_string().unwrap();
        for _ in 0..5 {
            r.read_i32().unwrap();
        }
        out.push((id, subject, who));
    }
    out
}

fn ex_body_of(pkts: &[Vec<u8>], sub: i16) -> Option<Vec<u8>> {
    pkts.iter().find(|p| is_ex(p, sub)).cloned()
}

/// Put the player inside a peace zone, where items may be mailed.
fn stand_in_peace(world: &mut World, oid: i32) {
    world
        .comp_mut::<model::components::space::ZoneFlags>(oid)
        .mask = data::zone_data::ZoneKind::Peace.bit();
}

/// The inbox holds what was sent to the player and not deleted by them, newest
/// first. An offline sender's name comes from the `CharInfoTable` equivalent; a
/// system mail shows Java's literal "System".
#[test]
fn the_inbox_lists_mail_addressed_to_you_newest_first() {
    let (mut world, [mut rx]) = players_along([0]);
    put_mail(&mut world, 1, 9001, 3001, "first");
    put_mail(&mut world, 2, 9001, 3001, "second");
    put_mail(&mut world, 3, 9001, 4444, "not yours");
    put_mail(&mut world, 4, 9001, 3001, "deleted");
    world.mail.get_mut(4).unwrap().deleted_by_receiver = true;
    world.mail.insert(Message::new_system_mail(
        5,
        3001,
        "Happy Birthday!".into(),
        String::new(),
        MailType::Birthday,
        NOW,
    ));
    world.char_ids_by_name.insert("sender".into(), 9001);

    send_ex(
        &mut world,
        1,
        cp::ex_opcodes::REQUEST_RECEIVED_POST_LIST,
        &[],
    );

    let rows =
        parse_inbox(&ex_body_of(&drain(&mut rx), opcodes::EX_SHOW_RECEIVED_POST_LIST).unwrap());
    let rows: Vec<_> = rows
        .iter()
        .map(|(id, subject, who, unread)| (*id, subject.as_str(), who.as_str(), *unread))
        .collect();
    assert_eq!(
        rows,
        [
            (5, "Happy Birthday!", "System", true),
            (2, "second", "sender", true),
            (1, "first", "sender", true),
        ]
    );
}

#[test]
fn the_outbox_lists_mail_you_sent() {
    let (mut world, [mut rx]) = players_along([0]);
    put_mail(&mut world, 1, 3001, 9002, "to bob");
    put_mail(&mut world, 2, 9001, 3001, "inbound");
    world.char_ids_by_name.insert("bob".into(), 9002);

    send_ex(&mut world, 1, cp::ex_opcodes::REQUEST_SENT_POST_LIST, &[]);

    let rows = parse_outbox(&ex_body_of(&drain(&mut rx), opcodes::EX_SHOW_SENT_POST_LIST).unwrap());
    assert_eq!(rows.len(), 1, "inbound mail is not in the outbox");
    assert_eq!(
        (rows[0].0, rows[0].1.as_str(), rows[0].2.as_str()),
        (1, "to bob", "bob")
    );
}

/// Entering the world lights the mail indicator, with its badge, only for
/// unread mail in the inbox.
///
/// Regression: both packets were sent unconditionally, so a character with an
/// empty mailbox got the indicator lit and found nothing behind it. Java gates
/// both on `hasUnreadPost`.
#[test]
fn entering_the_world_announces_only_unread_mail() {
    type Fill = fn(&mut World);
    let cases: [(&str, Fill, Option<i32>); 4] = [
        (
            "two unread, one read",
            |world| {
                for id in 1..=3 {
                    put_mail(world, id, 9001, 3001, "a");
                }
                world.mail.get_mut(3).unwrap().unread = false;
            },
            Some(2),
        ),
        ("no mail", |_| {}, None),
        (
            "only read mail",
            |world| {
                put_mail(world, 1, 9001, 3001, "already read");
                world.mail.get_mut(1).unwrap().unread = false;
            },
            None,
        ),
        // Java's `hasUnreadPost` ignores `isDeletedByReceiver` and so *would*
        // light it here; the port uses the consistent inbox-based definition,
        // matching what the mailbox actually shows.
        (
            "mail the receiver deleted",
            |world| {
                put_mail(world, 1, 9001, 3001, "deleted");
                world.mail.get_mut(1).unwrap().deleted_by_receiver = true;
            },
            None,
        ),
    ];
    for (label, fill, unread) in cases {
        let (mut world, ..) = test_world();
        fill(&mut world);
        let mut rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
        drain(&mut rx);

        crate::game_loop::mail::on_enter_world(&world, 3001);

        let pkts = drain(&mut rx);
        let badge = ex_body_of(&pkts, opcodes::EX_UN_READ_MAIL_COUNT)
            .map(|p| i32::from_le_bytes(p[3..7].try_into().unwrap()));
        assert_eq!(badge, unread, "{label}: the badge");
        assert_eq!(
            got(&pkts, opcodes::EX_NOTICE_POST_ARRIVED),
            unread.is_some(),
            "{label}: the indicator"
        );
    }
}

#[test]
fn mail_off_suppresses_the_listings_entirely() {
    let (mut world, ..) = test_world();
    world.cfg.general.allow_mail = false;
    let mut rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    drain(&mut rx);
    put_mail(&mut world, 1, 9001, 3001, "hidden");

    send_ex(
        &mut world,
        1,
        cp::ex_opcodes::REQUEST_RECEIVED_POST_LIST,
        &[],
    );
    send_ex(&mut world, 1, cp::ex_opcodes::REQUEST_SENT_POST_LIST, &[]);
    commons::assert_empty!(drain(&mut rx));
}

#[test]
fn the_attachable_item_list_needs_a_peace_zone() {
    let (mut world, ..) = test_world();
    let mut rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    drain(&mut rx);
    // `ingame_player` spawns outside any zone, so this is the non-peace path.
    send_ex(&mut world, 1, cp::ex_opcodes::REQUEST_POST_ITEM_LIST, &[]);
    assert_eq!(
        ids_after_opcode(&drain(&mut rx), opcodes::SYSTEM_MESSAGE),
        vec![sm_ids::YOU_CANNOT_RECEIVE_OR_SEND_MAIL_WITH_ATTACHED_ITEMS_IN_NON_PEACE_ZONE_REGIONS]
    );
}

/// The compose window offers what may be mailed: adena and tradable items,
/// but nothing worn, no quest item and nothing untradable.
#[test]
fn the_attachable_item_list_returns_unequipped_non_quest_items_in_a_peace_zone() {
    use data::item_data::template::{ItemTemplate, TradeFlags};

    let (mut world, ..) = test_world();
    insert_adena_template(&mut world);
    add_quest_items(
        &mut world,
        &[
            (702, "Wolf Pelt", true),
            (41, "Cloth Cap", false),
            (42, "Leather Cap", false),
        ],
    );
    world.data.item_data.insert_for_test(ItemTemplate {
        item_id: 43,
        name: "Bound Cap".into(),
        kind: data::item_data::kinds::ItemKind::Etc,
        trade_flags: TradeFlags {
            tradable: false,
            ..Default::default()
        },
        ..ItemTemplate::for_test()
    });
    let mut rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    stand_in_peace(&mut world, 3001);
    let bag = Inventory::from_rows(&[
        item_row_at(9001, 57, 5000, "INVENTORY", 0),
        item_row(9002, 41, 1, model::inventory::PaperdollSlot::Head),
        item_row_at(9003, 702, 1, "INVENTORY", 0),
        item_row_at(9004, 43, 1, "INVENTORY", 0),
        item_row_at(9005, 42, 1, "INVENTORY", 0),
    ]);
    world.objects.add_components(&3001, bag);
    drain(&mut rx);

    send_ex(&mut world, 1, cp::ex_opcodes::REQUEST_POST_ITEM_LIST, &[]);
    let lists: Vec<_> = drain(&mut rx)
        .into_iter()
        .filter(|p| is_ex(p, opcodes::EX_REPLY_POST_ITEM_LIST))
        .collect();
    assert_eq!(lists.len(), 2, "header then items");
    assert_eq!(lists[0][3], 1);
    assert_eq!(lists[0].len(), 8, "phase 1 is the count alone");
    let mut r = commons::network::PacketReader::new(&lists[1][3..]);
    assert_eq!(r.read_u8().unwrap(), 2);
    assert_eq!(r.read_i32().unwrap(), 2);
    assert_eq!(r.read_i32().unwrap(), 2);
    // A plain item's row is 43 bytes: mask, object id, item id, …
    let offered: Vec<(i32, i32)> = lists[1][12..]
        .chunks(43)
        .map(|row| {
            let mut r = commons::network::PacketReader::new(row);
            assert_eq!(r.read_u8().unwrap(), 0, "no optional blocks");
            (r.read_i32().unwrap(), r.read_i32().unwrap())
        })
        .collect();
    assert_eq!(offered, vec![(9001, 57), (9005, 42)]);
}

#[test]
fn the_boot_load_installs_messages_attachments_and_the_name_table() {
    let (mut world, ..) = test_world();
    let rows = vec![item_row_at(7001, 57, 100, "MAIL", 5)];
    crate::game_loop::mail::on_loaded(
        &mut world,
        vec![Message::new_player_mail(
            5,
            9001,
            3001,
            true,
            "cod".into(),
            "pay up".into(),
            500,
            NOW,
        )],
        vec![(5, rows)],
        // The name as the DB stores it; the load lowercases its lookup key.
        vec![("Alice".to_string(), 9001, 0)],
        Vec::new(),
    );

    let m = world.mail.get(5).expect("message restored");
    assert!(m.is_locked() && m.req_adena == 500);
    assert_eq!(world.mail.attachments.get(&5).unwrap().items().len(), 1);
    assert_eq!(
        crate::game_loop::mail::char_id_by_name(&world, "ALICE"),
        Some(9001),
        "name lookup is case-insensitive"
    );
    assert_eq!(
        crate::game_loop::mail::char_name_by_id(&world, 9001),
        "Alice",
        "an offline character is shown under its stored spelling"
    );
}

// ---------------------------------------------------------------------------
// Slice 4 — send, read, delete
// ---------------------------------------------------------------------------

/// A world where both players are in a peace zone with real item templates and
/// an id pool, i.e. able to actually mail each other.
fn mail_world() -> (
    World,
    UnboundedReceiver<bytes::Bytes>,
    UnboundedReceiver<bytes::Bytes>,
    db::CmdRx,
) {
    let (mut world, _tx, db_rx, _link) = test_world();
    world.data.item_data = dist::items_owned();
    world.id_pool = 0x5000_0000..0x5000_1000;
    let a_rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let b_rx = ingame_player(&mut world, 2, 3002, 0, 0, 0);
    for oid in [3001, 3002] {
        stand_in_peace(&mut world, oid);
        crate::game_loop::mail::on_character_created(&mut world, &format!("P{oid}"), oid);
    }
    (world, a_rx, b_rx, db_rx)
}

/// The body of `RequestSendPost`.
pub(super) fn send_post_body(
    receiver: &str,
    is_cod: bool,
    subject: &str,
    text: &str,
    items: &[(i32, i64)],
    req_adena: i64,
) -> Vec<u8> {
    let cod = i32::from(is_cod);
    packet_body(&[&receiver, &cod, &subject, &text, &items, &req_adena])
}

/// `RequestSendPost` from client 1.
fn send_post(world: &mut World, body: &[u8]) {
    send_ex(world, 1, cp::ex_opcodes::REQUEST_SEND_POST, body);
}

fn give_adena(world: &mut World, oid: i32, count: i64) {
    inventory::add_inventory_item(world, oid, 57, count);
}

/// 3001 sends `body`; the one mail that is then in 3002's inbox.
#[track_caller]
fn the_mail_sent(world: &mut World, body: &[u8]) -> Message {
    send_post(world, body);
    let inbox = world.mail.inbox(3002);
    assert_eq!(inbox.len(), 1, "the message goes");
    inbox[0].clone()
}

#[test]
fn sending_a_mail_charges_the_flat_fee_and_reaches_the_recipient() {
    let (mut world, mut a_rx, mut b_rx, _db) = mail_world();
    give_adena(&mut world, 3001, 10_000);
    drain(&mut a_rx);
    drain(&mut b_rx);

    send_post(
        &mut world,
        &send_post_body("P3002", false, "hi", "there", &[], 0),
    );

    assert_eq!(adena_of(&world, 3001), 10_000 - 100, "flat 100 adena fee");
    let inbox = world.mail.inbox(3002);
    assert_eq!(inbox.len(), 1);
    assert_eq!(inbox[0].subject, "hi");
    assert_eq!(inbox[0].content, "there");
    assert!(inbox[0].unread && !inbox[0].has_attachments);

    let a_pkts = drain(&mut a_rx);
    assert!(has_sm(&a_pkts, sm_ids::MAIL_SUCCESSFULLY_SENT));
    assert!(got(&a_pkts, opcodes::EX_REPLY_WRITE_POST));
    // The recipient is chimed and re-badged live.
    let b_pkts = drain(&mut b_rx);
    assert!(got(&b_pkts, opcodes::EX_NOTICE_POST_ARRIVED));
    let badge = ex_body_of(&b_pkts, opcodes::EX_UN_READ_MAIL_COUNT).unwrap();
    assert_eq!(
        commons::network::PacketReader::new(&badge[3..])
            .read_i32()
            .unwrap(),
        1
    );
}

#[test]
fn each_attachment_slot_adds_a_thousand_adena_to_the_fee() {
    let (mut world, mut a_rx, _b, _db) = mail_world();
    give_adena(&mut world, 3001, 10_000);
    inventory::add_inventory_item(&mut world, 3001, 1060, 3); // healing potions
    let potion_oid = item_oid(&world, 3001, 1060);
    drain(&mut a_rx);

    send_post(
        &mut world,
        &send_post_body("P3002", false, "gift", "", &[(potion_oid, 2)], 0),
    );

    assert_eq!(
        adena_of(&world, 3001),
        10_000 - (100 + 1000),
        "100 flat + 1000 per attached slot"
    );
    let msg_id = world.mail.inbox(3002)[0].id;
    assert!(world.mail.get(msg_id).unwrap().has_attachments);
    let attached = world.mail.attachments.get(&msg_id).unwrap();
    assert_eq!(attached.items().len(), 1);
    assert_eq!(attached.items()[0].count, 2);
    // The partial stack stays with the sender under its original object id.
    let left = world.bag(3001).item_by_object_id(potion_oid);
    assert_eq!(left.map(|(_, c)| c), Some(1));
}

/// Every refusal of `RequestSendPost` tells the sender why, sends nothing and
/// charges nothing.
#[test]
fn a_refused_mail_is_not_sent_nor_charged() {
    struct Case {
        label: &'static str,
        prepare: fn(&mut World),
        adena: i64,
        to: &'static str,
        cod: bool,
        attached_adena: i64,
        price: i64,
        told: i16,
    }
    fn nothing(_: &mut World) {}
    let plain = Case {
        label: "",
        prepare: nothing,
        adena: 10_000,
        to: "P3002",
        cod: false,
        attached_adena: 0,
        price: 0,
        told: sm_ids::YOU_CANNOT_FORWARD_BECAUSE_YOU_DON_T_HAVE_ENOUGH_ADENA,
    };
    let cases = [
        Case {
            label: "50 adena for the fee of 100",
            adena: 50,
            ..plain
        },
        // 1000 adena on hand, all of it attached: the 1100 fee is unpayable.
        Case {
            label: "attached adena cannot also pay the fee",
            adena: 1_000,
            attached_adena: 1_000,
            ..plain
        },
        // `RequestSendPost` asks the static `BlockList.isInBlockList(ownerId,
        // targetId)`, which for an online addressee is `isBlocked`:
        // message-refusal mode refuses though the stored list is empty.
        Case {
            label: "an online addressee in refusal mode",
            prepare: |world| {
                let refusing = model::components::player::AdminFlags {
                    message_refusal: true,
                    ..Default::default()
                };
                world.objects.add_components(&3002, refusing);
            },
            told: sm_ids::C1_HAS_BLOCKED_YOU_YOU_CANNOT_SEND_MAIL_TO_C1,
            ..plain
        },
        Case {
            label: "an unknown name",
            to: "Nobody",
            told: sm_ids::WHEN_THE_RECIPIENT_DOESN_T_EXIST_OR_THE_CHARACTER_HAS_BEEN_DELETED_SENDING_MAIL_IS_NOT_POSSIBLE,
            ..plain
        },
        Case {
            label: "yourself",
            to: "P3001",
            told: sm_ids::YOU_CANNOT_SEND_A_MAIL_TO_YOURSELF,
            ..plain
        },
        Case {
            label: "a payment request without a price",
            cod: true,
            told: sm_ids::WHEN_NOT_ENTERING_THE_AMOUNT_FOR_THE_PAYMENT_REQUEST_YOU_CANNOT_SEND_ANY_MAIL,
            ..plain
        },
        Case {
            label: "a payment request without an item",
            cod: true,
            price: 500,
            told: sm_ids::IT_S_A_PAYMENT_REQUEST_TRANSACTION_PLEASE_ATTACH_THE_ITEM,
            ..plain
        },
        Case {
            label: "an open item window",
            prepare: |world| {
                let window = data::model::components::commerce::EnchantRequest::default();
                world.objects.add_components(&3001, window);
            },
            told: sm_ids::YOU_CANNOT_SEND_MAIL_WHILE_ENCHANTING_AN_ITEM_BESTOWING_AN_ATTRIBUTE_OR_COMBINING_JEWELS,
            ..plain
        },
        Case {
            label: "an offline GM",
            prepare: |world| {
                world
                    .data
                    .admin
                    .insert_level_for_test(data::admin_data::AccessLevel {
                        level: 100,
                        is_gm: true,
                        ..Default::default()
                    });
                crate::game_loop::mail::on_character_created(world, "Boss", 4243);
                world.char_access_levels.insert(4243, 100);
            },
            to: "Boss",
            told: sm_ids::YOUR_MESSAGE_TO_C1_DID_NOT_REACH_ITS_RECIPIENT_YOU_CANNOT_SEND_MAIL_TO_THE_GM_STAFF,
            ..plain
        },
    ];
    for case in cases {
        let label = case.label;
        let (mut world, mut a_rx, _b, _db) = mail_world();
        give_adena(&mut world, 3001, case.adena);
        (case.prepare)(&mut world);
        let adena = item_oid(&world, 3001, 57);
        let items: &[(i32, i64)] = match case.attached_adena {
            0 => &[],
            count => &[(adena, count)],
        };
        drain(&mut a_rx);

        let body = send_post_body(case.to, case.cod, "hi", "there", items, case.price);
        send_post(&mut world, &body);

        assert!(world.mail.messages.is_empty(), "{label}: sent");
        assert_eq!(adena_of(&world, 3001), case.adena, "{label}: charged");
        assert!(has_sm(&drain(&mut a_rx), case.told), "{label}: told");
    }
}

/// An access level without `allowTransaction` may not mail, and is told so.
#[test]
fn an_access_level_without_transactions_cannot_send() {
    let (mut world, mut a_rx, _b, _db) = mail_world();
    give_adena(&mut world, 3001, 10_000);
    world
        .data
        .admin
        .insert_level_for_test(data::admin_data::AccessLevel {
            level: 30,
            allow_transaction: false,
            ..Default::default()
        });
    world.player_mut(3001).access_level = 30;
    drain(&mut a_rx);
    send_post(&mut world, &send_post_body("P3002", false, "x", "", &[], 0));
    assert!(world.mail.inbox(3002).is_empty());
    assert_eq!(
        texts(&drain(&mut a_rx)),
        ["Transactions are disabled for your Access Level."]
    );
}

#[test]
fn mail_can_be_addressed_to_an_offline_character() {
    // The whole reason the CharInfoTable equivalent exists.
    let (mut world, mut a_rx, _b, _db) = mail_world();
    give_adena(&mut world, 3001, 10_000);
    crate::game_loop::mail::on_character_created(&mut world, "Ghost", 4242);
    drain(&mut a_rx);

    send_post(
        &mut world,
        &send_post_body("ghost", false, "knock", "", &[], 0),
    );
    assert_eq!(
        world.mail.inbox(4242).len(),
        1,
        "name lookup is case-insensitive and works offline"
    );
}

#[test]
fn attachments_off_still_delivers_the_message_without_them() {
    // Java coerces rather than rejecting.
    let (mut world, mut a_rx, _b, _db) = mail_world();
    world.cfg.general.allow_attachments = false;
    give_adena(&mut world, 3001, 10_000);
    let adena_oid = item_oid(&world, 3001, 57);
    drain(&mut a_rx);

    let body = send_post_body("P3002", true, "hi", "", &[(adena_oid, 500)], 500);
    let mail = the_mail_sent(&mut world, &body);
    assert!(!mail.has_attachments);
    assert_eq!(mail.req_adena, 0, "the payment request is stripped too");
    assert_eq!(adena_of(&world, 3001), 10_000 - 100, "no per-slot fee");
}

/// What `client` is sent on opening the received mail `id`.
fn open_received(
    world: &mut World,
    client: u32,
    rx: &mut UnboundedReceiver<bytes::Bytes>,
    id: i32,
) -> Vec<Vec<u8>> {
    drain(rx);
    let request = cp::ex_opcodes::REQUEST_RECEIVED_POST;
    send_ex(world, client, request, &int_body(id));
    drain(rx)
}

#[test]
fn opening_an_inbox_message_marks_it_read_without_a_badge() {
    let (mut world, _a, mut b_rx, _db) = mail_world();
    put_mail(&mut world, 77, 3001, 3002, "read me");

    let pkts = open_received(&mut world, 2, &mut b_rx, 77);
    let body = ex_body_of(&pkts, opcodes::EX_SHOW_RECEIVED_POST).expect("the opened message");
    let mut r = commons::network::PacketReader::new(&body[3..]);
    r.read_i32().unwrap(); // mail type
    assert_eq!(r.read_i32().unwrap(), 77);
    r.read_i32().unwrap(); // locked
    assert_eq!(r.read_i32().unwrap(), 0, "not a returned mail");
    assert_eq!(r.read_string().unwrap(), "P3001", "sender name");
    assert_eq!(r.read_string().unwrap(), "read me");
    assert_eq!(r.read_string().unwrap(), "body");

    assert!(!world.mail.get(77).unwrap().unread);
    assert!(got(&pkts, opcodes::EX_CHANGE_POST_STATE));
    // Java sends `ExUnReadMailCount` only at login and on arrival (round 23).
    assert!(!got(&pkts, opcodes::EX_UN_READ_MAIL_COUNT));
}

/// The opened mail's flags sit where the client reads them: `Returnd` after
/// `locked`, then `ReturnAble` and `SenderId` at the end.
#[test]
fn an_opened_mail_says_whether_it_came_back_or_can_be_returned() {
    let flags = |returned: bool, has_attachments: bool, mail_type: MailType| {
        let mut m = data::model::mail::Message::new_system_mail(
            5,
            3002,
            String::new(),
            String::new(),
            mail_type,
            0,
        );
        m.returned = returned;
        m.has_attachments = has_attachments;
        m.sender_id = 3001;
        let p = server_packets::ex_reply_received_post(&m, "", &[]);
        let int = |at: usize| i32::from_le_bytes(p[at..at + 4].try_into().unwrap());
        (int(3 + 12), int(p.len() - 8), int(p.len() - 4))
    };
    assert_eq!(flags(false, true, MailType::Regular), (0, 1, 0));
    assert_eq!(
        flags(false, false, MailType::Regular),
        (0, 0, 0),
        "no items"
    );
    assert_eq!(flags(true, true, MailType::Regular), (1, 0, 1), "came back");
    assert_eq!(flags(false, true, MailType::PrimeShopGift), (0, 0, 0));
    assert_eq!(flags(false, false, MailType::Npc), (0, 0, 3001), "the npc");
}

#[test]
fn you_cannot_open_someone_elses_message() {
    let (mut world, mut a_rx, _b, _db) = mail_world();
    put_mail(&mut world, 77, 9999, 3002, "private");

    let pkts = open_received(&mut world, 1, &mut a_rx, 77);
    // No mail packet comes back — only the illegal-action warning (the probe
    // punishes with `DefaultPunish` now, as in Java).
    assert!(!got(&pkts, opcodes::EX_SHOW_RECEIVED_POST));
    assert!(world.mail.get(77).unwrap().unread, "still unread");
    advance_ticks(&mut world, 51);
    assert!(!world.clients.contains_key(&1), "kicked for the probe");
}

#[test]
fn opening_a_sent_message_does_not_mark_it_read() {
    let (mut world, mut a_rx, _b, _db) = mail_world();
    put_mail(&mut world, 77, 3001, 3002, "sent");
    drain(&mut a_rx);

    send_ex(
        &mut world,
        1,
        cp::ex_opcodes::REQUEST_SENT_POST,
        &int_body(77),
    );
    let pkts = drain(&mut a_rx);
    assert!(got(&pkts, opcodes::EX_SHOW_SENT_POST));
    assert!(
        !got(&pkts, opcodes::EX_CHANGE_POST_STATE),
        "Java sends no state change for the outbox"
    );
    assert!(world.mail.get(77).unwrap().unread);
}

#[test]
fn deleting_from_the_inbox_hides_it_and_keeps_the_senders_copy() {
    let (mut world, _a, mut b_rx, _db) = mail_world();
    put_mail(&mut world, 77, 3001, 3002, "bye");
    drain(&mut b_rx);

    let mut w = PacketWriter::new();
    w.write_i32(1);
    w.write_i32(77);
    send_ex(
        &mut world,
        2,
        cp::ex_opcodes::REQUEST_DELETE_RECEIVED_POST,
        &w.into_bytes(),
    );

    let m = world.mail.get(77).expect("the row survives for the sender");
    assert!(m.deleted_by_receiver && !m.deleted_by_sender);
    assert!(world.mail.inbox(3002).is_empty());
    assert_eq!(world.mail.outbox(3001).len(), 1);
    assert!(got(&drain(&mut b_rx), opcodes::EX_CHANGE_POST_STATE));
}

#[test]
fn a_message_both_sides_deleted_is_dropped_entirely() {
    let (mut world, mut a_rx, mut b_rx, mut db_rx) = mail_world();
    put_mail(&mut world, 77, 3001, 3002, "bye");
    drain(&mut a_rx);
    drain(&mut b_rx);
    drain_db(&mut db_rx);

    let del = |id: i32| {
        let mut w = PacketWriter::new();
        w.write_i32(1);
        w.write_i32(id);
        w.into_bytes()
    };
    send_ex(
        &mut world,
        2,
        cp::ex_opcodes::REQUEST_DELETE_RECEIVED_POST,
        &del(77),
    );
    send_ex(
        &mut world,
        1,
        cp::ex_opcodes::REQUEST_DELETE_SENT_POST,
        &del(77),
    );

    assert!(
        world.mail.get(77).is_none(),
        "row gone once both sides drop it"
    );
    assert!(
        drain_db(&mut db_rx)
            .iter()
            .any(|c| matches!(c, db::DbCommand::DeleteMail { message_id: 77 })),
        "and the delete is persisted"
    );
}

#[test]
fn a_delete_batch_aborts_on_a_message_that_still_has_attachments() {
    let (mut world, _a, mut b_rx, _db) = mail_world();
    put_mail(&mut world, 77, 3001, 3002, "plain");
    put_mail(&mut world, 78, 3001, 3002, "with item");
    world.mail.get_mut(78).unwrap().has_attachments = true;
    drain(&mut b_rx);

    let mut w = PacketWriter::new();
    w.write_i32(2);
    w.write_i32(77);
    w.write_i32(78);
    send_ex(
        &mut world,
        2,
        cp::ex_opcodes::REQUEST_DELETE_RECEIVED_POST,
        &w.into_bytes(),
    );

    // Java returns out of the whole loop, so *neither* is deleted.
    assert!(!world.mail.get(77).unwrap().deleted_by_receiver);
    assert!(!world.mail.get(78).unwrap().deleted_by_receiver);
    commons::assert_empty!(drain(&mut b_rx));
}

// ---------------------------------------------------------------------------
// Slice 5 — attachments, COD, cancel/reject, expiry
// ---------------------------------------------------------------------------

/// Put a message carrying `count` of `item_id` in `receiver`'s inbox.
fn mail_with_item(
    world: &mut World,
    id: i32,
    sender: i32,
    receiver: i32,
    item_id: i32,
    count: i64,
    req_adena: i64,
) {
    let mut m = Message::new_player_mail(
        id,
        sender,
        receiver,
        req_adena > 0,
        "parcel".into(),
        String::new(),
        req_adena,
        commons::util::now_millis(),
    );
    m.has_attachments = true;
    world.mail.insert(m);
    let oid = world.alloc_object_id().unwrap();
    let catalog = &world.data.item_data;
    world
        .mail
        .attachments
        .entry(id)
        .or_default()
        .insert_instance(catalog, oid, item_id, count, 0, -1);
}

#[test]
fn receiving_an_attachment_moves_the_item_and_clears_the_flag() {
    let (mut world, mut a_rx, mut b_rx, _db) = mail_world();
    mail_with_item(&mut world, 77, 3001, 3002, 1060, 5, 0);
    drain(&mut a_rx);
    drain(&mut b_rx);

    send_ex(
        &mut world,
        2,
        cp::ex_opcodes::REQUEST_POST_ATTACHMENT,
        &int_body(77),
    );

    assert_eq!(
        item_count(&world, 3002, 1060),
        5,
        "the receiver got the items"
    );
    let m = world.mail.get(77).unwrap();
    assert!(!m.has_attachments);
    assert!(!world.mail.attachments.contains_key(&77));

    let b_pkts = drain(&mut b_rx);
    let sms = ids_after_opcode(&b_pkts, opcodes::SYSTEM_MESSAGE);
    assert!(sms.contains(&sm_ids::YOU_HAVE_ACQUIRED_S2_S1));
    assert!(sms.contains(&sm_ids::MAIL_SUCCESSFULLY_RECEIVED));
    assert!(
        got(&b_pkts, opcodes::EX_SHOW_RECEIVED_POST_LIST),
        "the inbox is sent again"
    );
    // The sender is told their parcel was collected.
    assert!(has_sm(
        &drain(&mut a_rx),
        sm_ids::S1_ACQUIRED_THE_ATTACHED_ITEM_TO_YOUR_MAIL
    ));
}

#[test]
fn a_cod_receiver_pays_and_the_sender_is_credited() {
    // The G30 mail gate: mail an item COD, receiver pays, sender gets adena.
    let (mut world, mut a_rx, mut b_rx, _db) = mail_world();
    mail_with_item(&mut world, 77, 3001, 3002, 1060, 1, 500);
    give_adena(&mut world, 3002, 1000);
    let sender_before = adena_of(&world, 3001);
    drain(&mut a_rx);
    drain(&mut b_rx);

    send_ex(
        &mut world,
        2,
        cp::ex_opcodes::REQUEST_POST_ATTACHMENT,
        &int_body(77),
    );

    assert_eq!(item_count(&world, 3002, 1060), 1);
    assert_eq!(adena_of(&world, 3002), 500, "the COD price was charged");
    assert_eq!(
        adena_of(&world, 3001),
        sender_before + 500,
        "and paid to the sender"
    );
    assert!(has_sm(
        &drain(&mut a_rx),
        sm_ids::S2_HAS_MADE_A_PAYMENT_OF_S1_ADENA_PER_YOUR_PAYMENT_REQUEST_MAIL
    ));
}

/// A refused take leaves the parcel in the mail and the receiver's 100 adena
/// alone.
#[test]
fn a_refused_attachment_stays_in_the_mail() {
    const RECEIVER: u32 = 2;
    fn nothing(_: &mut World) {}
    // Label, who asks, potions attached, price, change, what is told.
    type Case = (&'static str, u32, i64, i64, fn(&mut World), Option<i16>);
    let cases: [Case; 4] = [
        (
            "a payment of 500 with 100 adena",
            RECEIVER,
            1,
            500,
            nothing,
            Some(sm_ids::YOU_CANNOT_RECEIVE_BECAUSE_YOU_DON_T_HAVE_ENOUGH_ADENA),
        ),
        (
            "outside a peace zone",
            RECEIVER,
            1,
            0,
            |world| {
                world
                    .comp_mut::<model::components::space::ZoneFlags>(3002)
                    .mask = 0;
            },
            Some(sm_ids::YOU_CANNOT_RECEIVE_IN_A_NON_PEACE_ZONE_LOCATION),
        ),
        // A million potions at weight 5: far past any weight limit.
        (
            "too heavy to carry",
            RECEIVER,
            1_000_000,
            0,
            nothing,
            Some(sm_ids::YOU_COULD_NOT_RECEIVE_BECAUSE_YOUR_INVENTORY_IS_FULL),
        ),
        ("addressed to someone else", 1, 1, 0, nothing, None),
    ];
    for (label, client_id, count, price, change, told) in cases {
        let (mut world, mut a_rx, mut b_rx, _db) = mail_world();
        mail_with_item(&mut world, 77, 9999, 3002, 1060, count, price);
        give_adena(&mut world, 3002, 100);
        change(&mut world);
        drain(&mut a_rx);
        drain(&mut b_rx);

        send_ex(
            &mut world,
            client_id,
            cp::ex_opcodes::REQUEST_POST_ATTACHMENT,
            &int_body(77),
        );

        for oid in [3001, 3002] {
            assert_eq!(item_count(&world, oid, 1060), 0, "{label}: taken by {oid}");
        }
        assert_eq!(adena_of(&world, 3002), 100, "{label}: nothing was charged");
        assert!(world.mail.get(77).unwrap().has_attachments, "{label}");
        if let Some(told) = told {
            assert!(has_sm(&drain(&mut b_rx), told), "{label}: told");
        }
    }
}

#[test]
fn an_offline_senders_cod_payment_goes_into_their_stored_inventory() {
    let (mut world, _a, mut b_rx, mut db) = mail_world();
    // 4242 has a name but no session/inventory: an offline sender.
    crate::game_loop::mail::on_character_created(&mut world, "Ghost", 4242);
    mail_with_item(&mut world, 77, 4242, 3002, 1060, 1, 500);
    give_adena(&mut world, 3002, 1000);
    drain(&mut b_rx);
    drain_db(&mut db);

    send_ex(
        &mut world,
        2,
        cp::ex_opcodes::REQUEST_POST_ATTACHMENT,
        &int_body(77),
    );

    assert_eq!(adena_of(&world, 3002), 500);
    // Java writes a new adena row owned by the sender at INVENTORY.
    assert!(world.mail.inbox(4242).is_empty(), "no payout mail");
    let mut rows = Vec::new();
    for written in drain_db(&mut db) {
        if let db::DbCommand::StoreOfflineItems {
            owner_id: 4242,
            loc: "INVENTORY",
            items,
        } = written
        {
            rows.extend(items.iter().map(|i| (i.item_id, i.count)));
        }
    }
    assert_eq!(rows, [(57, 500)]);
}

#[test]
fn the_sender_can_cancel_and_take_the_items_back() {
    let (mut world, mut a_rx, mut b_rx, _db) = mail_world();
    mail_with_item(&mut world, 77, 3001, 3002, 1060, 3, 0);
    drain(&mut a_rx);
    drain(&mut b_rx);

    send_ex(
        &mut world,
        1,
        cp::ex_opcodes::REQUEST_CANCEL_POST_ATTACHMENT,
        &int_body(77),
    );

    assert_eq!(
        item_count(&world, 3001, 1060),
        3,
        "items returned to sender"
    );
    assert!(world.mail.get(77).is_none(), "the mail is gone entirely");
    assert!(has_sm(
        &drain(&mut a_rx),
        sm_ids::MAIL_SUCCESSFULLY_CANCELLED
    ));
    assert!(has_sm(&drain(&mut b_rx), sm_ids::S1_CANCELED_THE_SENT_MAIL));
}

#[test]
fn cancelling_after_the_receiver_took_the_items_is_refused() {
    let (mut world, mut a_rx, _b, _db) = mail_world();
    mail_with_item(&mut world, 77, 3001, 3002, 1060, 3, 0);
    // Receiver already collected.
    world.mail.attachments.remove(&77);
    world.mail.get_mut(77).unwrap().has_attachments = false;
    drain(&mut a_rx);

    send_ex(
        &mut world,
        1,
        cp::ex_opcodes::REQUEST_CANCEL_POST_ATTACHMENT,
        &int_body(77),
    );
    assert!(has_sm(
        &drain(&mut a_rx),
        sm_ids::YOU_CANNOT_CANCEL_SENT_MAIL_SINCE_THE_RECIPIENT_RECEIVED_IT
    ));
    assert_eq!(item_count(&world, 3001, 1060), 0);
}

#[test]
fn rejecting_returns_the_parcel_to_the_sender_as_a_new_message() {
    let (mut world, mut a_rx, mut b_rx, _db) = mail_world();
    mail_with_item(&mut world, 77, 3001, 3002, 1060, 2, 500);
    drain(&mut a_rx);
    drain(&mut b_rx);

    send_ex(
        &mut world,
        2,
        cp::ex_opcodes::REQUEST_REJECT_POST_ATTACHMENT,
        &int_body(77),
    );

    // The original loses its items but the row stays.
    let original = world.mail.get(77).expect("original row survives");
    assert!(!original.has_attachments);
    // A returned message lands in the sender's inbox holding the container.
    let back = world.mail.inbox(3001);
    assert_eq!(back.len(), 1);
    assert!(back[0].returned && back[0].has_attachments);
    let return_id = back[0].id;
    let attached = world.mail.attachments.get(&return_id).unwrap();
    assert_eq!(attached.items()[0].item_id, 1060);
    assert_eq!(attached.items()[0].count, 2);

    assert!(has_sm(
        &drain(&mut b_rx),
        sm_ids::MAIL_SUCCESSFULLY_RETURNED
    ));
    let a_pkts = drain(&mut a_rx);
    assert!(has_sm(&a_pkts, sm_ids::S1_RETURNED_THE_MAIL));
    // The sender is in game: chimed and re-badged.
    assert!(got(&a_pkts, opcodes::EX_NOTICE_POST_ARRIVED));
    assert!(got(&a_pkts, opcodes::EX_UN_READ_MAIL_COUNT));
}

#[test]
fn an_expired_mail_is_deleted_and_its_parcel_goes_to_the_senders_warehouse() {
    let (mut world, mut a_rx, mut b_rx, _db) = mail_world();
    mail_with_item(&mut world, 77, 3001, 3002, 1060, 4, 0);
    // Make it already due.
    world.mail.get_mut(77).unwrap().expiration = commons::util::now_millis() - 1;
    world
        .objects
        .add_components(&3001, model::inventory::Warehouse::default());
    drain(&mut a_rx);
    drain(&mut b_rx);

    crate::game_loop::mail::handle_expiry(&mut world, 77);

    assert!(world.mail.get(77).is_none(), "the message is dropped");
    let wh = world.comp::<model::inventory::Warehouse>(3001);
    assert_eq!(wh.0.count_of(1060), 4, "the parcel went to the warehouse");
    for rx in [&mut a_rx, &mut b_rx] {
        assert!(has_sm(
            &drain(rx),
            sm_ids::THE_MAIL_WAS_RETURNED_DUE_TO_THE_EXCEEDED_WAITING_TIME
        ));
    }
}

/// The ticks at which an expiry timer for `message_id` is due.
fn expiry_timers(world: &World, message_id: i32) -> Vec<u64> {
    use crate::game_loop::scheduler::ScheduledTask;
    world
        .scheduler
        .pending_for_test()
        .into_iter()
        .filter(
            |(_, t)| matches!(t, ScheduledTask::MailExpire { message_id: id } if *id == message_id),
        )
        .map(|(due, _)| due)
        .collect()
}

/// A timer that finds its mail not due yet arms the next one, and that one
/// deletes the mail.
#[test]
fn an_expiry_timer_that_fires_early_re_arms_instead_of_deleting() {
    use crate::game_loop::scheduler::ScheduledTask;

    let (mut world, _a, _b, _db) = mail_world();
    put_mail(&mut world, 77, 3001, 3002, "later");
    world.mail.get_mut(77).unwrap().expiration = commons::util::now_millis() + 3_600_000;
    world
        .scheduler
        .schedule(world.tick + 1, ScheduledTask::MailExpire { message_id: 77 });

    advance_ticks(&mut world, 1);
    assert!(
        world.mail.get(77).is_some(),
        "a message that is not due yet must survive its timer"
    );
    let timers = expiry_timers(&world, 77);
    assert_eq!(timers.len(), 1, "one new timer");
    // An hour is 36,000 ticks, rounded up to the next 10 s sweep; the lower
    // bound leaves room for a slow run.
    assert!(
        (35_000..=36_100).contains(&timers[0]),
        "due in an hour, not at tick {}",
        timers[0]
    );

    world.mail.get_mut(77).unwrap().expiration = commons::util::now_millis() - 1;
    world.tick = timers[0];
    apply_due_tasks(&mut world);
    assert!(world.mail.get(77).is_none(), "the new timer deletes it");
    commons::assert_empty!(expiry_timers(&world, 77));
}

#[test]
fn sending_a_mail_arms_its_expiry_timer() {
    let (mut world, mut a_rx, _b, _db) = mail_world();
    give_adena(&mut world, 3001, 10_000);
    drain(&mut a_rx);

    send_post(
        &mut world,
        &send_post_body("P3002", false, "hi", "", &[], 0),
    );
    let msg_id = world.mail.inbox(3002)[0].id;
    let timers = expiry_timers(&world, msg_id);
    assert_eq!(timers.len(), 1, "one timer");
    // 15 days are 12,960,000 ticks, rounded up to the next 10 s sweep; the
    // lower bound leaves room for a slow run.
    assert!(
        (12_959_000..=12_960_100).contains(&timers[0]),
        "due in 15 days, not at tick {}",
        timers[0]
    );
}

// ---------------------------------------------------------------------------
// Custom mail manager (`Custom/CustomMailManager.ini`)
// ---------------------------------------------------------------------------

fn custom_row(receiver: i32, items: &str) -> db::CustomMailRow {
    db::CustomMailRow {
        date: "2026-08-01 12:00:00".into(),
        receiver,
        subject: "A gift".into(),
        message: "Enjoy.".into(),
        items: items.into(),
    }
}

/// One poll of the custom mail table. A row for an **online** character becomes
/// a real message, with attachments when it lists items and as an ordinary
/// letter when it lists none, and the row is deleted. **An offline recipient's
/// row is left alone** — not delivered, not deleted — so the gift waits for
/// them to log in.
#[test]
fn custom_mail_rows_reach_only_those_in_game() {
    let (mut world, _tx, mut db_rx, _l) = test_world();
    world.id_pool = 0x4C00_0000..0x4C00_0100;
    let mut rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    insert_adena_template(&mut world);
    drain(&mut rx);
    drain_db(&mut db_rx);

    let rows = vec![
        custom_row(9999, "57 1000"),
        custom_row(3001, "57 1000"),
        custom_row(3001, ""),
    ];
    crate::game_loop::mail::custom::apply_loaded(&mut world, rows);

    let (gifts, letters): (Vec<_>, Vec<_>) = world
        .mail
        .messages
        .values()
        .partition(|m| m.has_attachments);
    let ([gift], [letter]) = (&gifts[..], &letters[..]) else {
        panic!("{} gifts and {} letters", gifts.len(), letters.len());
    };
    for m in [gift, letter] {
        assert_eq!((m.receiver_id, m.subject.as_str()), (3001, "A gift"));
    }
    let attached = world.mail.attachments.get(&gift.id).expect("attachments");
    assert_eq!(attached.items().len(), 1);
    assert_eq!(
        (attached.items()[0].item_id, attached.items()[0].count),
        (57, 1000)
    );
    assert!(!world.mail.attachments.contains_key(&letter.id));

    // The rows are removed, keyed by (date, receiver) like Java.
    let deleted: Vec<_> = drain_db(&mut db_rx)
        .into_iter()
        .filter_map(|c| match c {
            db::DbCommand::DeleteCustomMail { receiver, date } => Some((receiver, date)),
            _ => None,
        })
        .collect();
    let row = (3001, "2026-08-01 12:00:00".to_string());
    assert_eq!(deleted, [row.clone(), row], "not the offline one's");
    assert!(
        got(&drain(&mut rx), opcodes::EX_NOTICE_POST_ARRIVED),
        "the recipient is told mail arrived"
    );
}

// ---------------------------------------------------------------------------
// Birthday gifts (`TaskBirthday`)
// ---------------------------------------------------------------------------

/// The gift mail itself: the configured item as its attachment, and the two
/// substitutions Java makes in the body.
#[test]
fn a_birthday_gift_is_mailed_with_the_name_and_age_filled_in() {
    use db::BirthdayMatch;

    let (mut world, mut a_rx, _b_rx, _db) = mail_world();
    world.cfg.general.alt_birthday_gift = 736; // Scroll of Escape
    world.cfg.general.alt_birthday_mail_subject = "Happy Birthday!".into();
    world.cfg.general.alt_birthday_mail_text = "Hello $c1! You are $s1 today.".into();
    drain(&mut a_rx);

    crate::game_loop::upkeep::birthday::apply_loaded(
        &mut world,
        vec![
            BirthdayMatch {
                char_id: 3001,
                name: "P3001".into(),
                create_date: "2020-08-19".into(),
                year: 2026,
            },
            // Created *this* year: Java's `age <= 0` skip — no gift on the day
            // a character is made.
            BirthdayMatch {
                char_id: 3002,
                name: "P3002".into(),
                create_date: "2026-08-19".into(),
                year: 2026,
            },
        ],
    );

    let inbox = world.mail.inbox(3001);
    assert_eq!(inbox.len(), 1, "one gift for the character with a birthday");
    let msg = inbox[0];
    assert_eq!(msg.subject, "Happy Birthday!");
    assert_eq!(
        msg.content, "Hello P3001! You are 6 today.",
        "$c1 is the name, $s1 the age in years"
    );
    assert_eq!(msg.mail_type, data::model::mail::MailType::Birthday);
    assert!(msg.has_attachments);
    assert_eq!(
        world.mail.attachments[&msg.id].count_of(736),
        1,
        "the gift is attached"
    );
    assert!(
        world.mail.inbox(3002).is_empty(),
        "a character created this year is not one year old"
    );
    // The online recipient is told, the same two packets any arriving mail
    // sends.
    let pkts = drain(&mut a_rx);
    assert!(
        pkts.iter().any(|p| p[0] == server_packets::opcodes::EX
            && i16::from_le_bytes([p[1], p[2]]) == server_packets::opcodes::EX_NOTICE_POST_ARRIVED),
        "ExNoticePostArrived"
    );
}

// --- R12b: `RequestSendPost` re-ported -------------------------------------

#[test]
fn a_malformed_attachment_list_still_sends_the_mail_bare() {
    let (mut world, mut a_rx, _b, _db) = mail_world();
    give_adena(&mut world, 3001, 10_000);
    let sword = inventory::add_inventory_item(&mut world, 3001, 1, 1).unwrap()[0];
    drain(&mut a_rx);
    // An item line with count 0: Java stops the read, keeps the mail and
    // never reads the payment request.
    let body = send_post_body("P3002", false, "bare", "", &[(sword, 0)], 500);
    let mail = the_mail_sent(&mut world, &body);
    assert!(!mail.has_attachments);
    assert_eq!(mail.req_adena, 0);
    assert_eq!(adena_of(&world, 3001), 10_000 - 100);
}

#[test]
fn a_tradable_quest_item_can_be_attached() {
    const RELIC: i32 = 999_001;
    let (mut world, mut a_rx, _b, _db) = mail_world();
    add_quest_items(&mut world, &[(RELIC, "Relic", true)]);
    assert!(world.data.item_data.get(RELIC).unwrap().is_tradable());
    give_adena(&mut world, 3001, 10_000);
    let relic = inventory::add_inventory_item(&mut world, 3001, RELIC, 1).unwrap()[0];
    drain(&mut a_rx);
    let body = send_post_body("P3002", false, "x", "", &[(relic, 1)], 0);
    assert!(the_mail_sent(&mut world, &body).has_attachments);
}

#[test]
fn the_mail_flood_window_counts_only_mail_that_passed_its_checks() {
    let (mut world, mut a_rx, _b, _db) = mail_world();
    give_adena(&mut world, 3001, 10_000);
    world.cfg.flood_protector = data::config::flood_protector::FloodProtectorsConfig::from_parser(
        &commons::config::PropertiesParser::from_content(
            "FloodProtector.ini",
            "FloodProtectorSendMailInterval = 100\n",
        ),
    );
    drain(&mut a_rx);
    // Refused before the flood check: mailing yourself.
    send_post(&mut world, &send_post_body("P3001", false, "x", "", &[], 0));
    send_post(
        &mut world,
        &send_post_body("P3002", false, "first", "", &[], 0),
    );
    assert_eq!(world.mail.inbox(3002).len(), 1);
    drain(&mut a_rx);
    send_post(
        &mut world,
        &send_post_body("P3002", false, "second", "", &[], 0),
    );
    assert_eq!(world.mail.inbox(3002).len(), 1);
    assert!(has_sm(
        &drain(&mut a_rx),
        sm_ids::THE_PREVIOUS_MAIL_WAS_FORWARDED_LESS_THAN_1_MIN_AGO_AND_THIS_CANNOT_BE_FORWARDED
    ));
}

// --- R12b: the attachment flows re-ported ----------------------------------

#[test]
fn an_open_item_window_blocks_taking_and_cancelling() {
    let (mut world, mut a_rx, mut b_rx, _db) = mail_world();
    mail_with_item(&mut world, 77, 3001, 3002, 1060, 3, 0);
    for oid in [3001, 3002] {
        world.objects.add_components(
            &oid,
            data::model::components::commerce::EnchantRequest::default(),
        );
    }
    drain(&mut a_rx);
    drain(&mut b_rx);
    send_ex(
        &mut world,
        2,
        cp::ex_opcodes::REQUEST_POST_ATTACHMENT,
        &int_body(77),
    );
    assert!(has_sm(&drain(&mut b_rx), sm_ids::YOU_CANNOT_RECEIVE_MAIL_WHILE_ENCHANTING_AN_ITEM_BESTOWING_AN_ATTRIBUTE_OR_COMBINING_JEWELS));
    world.tick += 20; // past the transaction flood protector
    send_ex(
        &mut world,
        1,
        cp::ex_opcodes::REQUEST_CANCEL_POST_ATTACHMENT,
        &int_body(77),
    );
    assert!(has_sm(
        &drain(&mut a_rx),
        sm_ids::YOU_CANNOT_CANCEL_DURING_AN_ITEM_ENHANCEMENT_OR_ATTRIBUTE_ENHANCEMENT
    ));
    assert!(world.mail.get(77).unwrap().has_attachments);
}

/// A new `Item` stamps `_mana = template.getDuration()`: a shadow item sent
/// by system mail starts with its mana instead of being permanent.
#[test]
fn a_mailed_shadow_item_starts_with_its_mana() {
    const SHADOW: i32 = 50_001;
    let (mut world, ..) = test_world();
    world
        .data
        .item_data
        .insert_for_test(data::item_data::template::ItemTemplate {
            item_id: SHADOW,
            duration: 600,
            ..data::item_data::template::ItemTemplate::for_test()
        });
    world.id_pool = 0x4000_0000..0x4000_0100;
    assert!(crate::game_loop::mail::send_system_mail(
        &mut world,
        3001,
        "s".into(),
        "t".into(),
        MailType::Regular,
        (SHADOW, 1),
    ));
    let mana: Vec<i32> = world
        .mail
        .attachments
        .values()
        .flat_map(data::model::inventory::Inventory::items)
        .map(|it| it.mana_left)
        .collect();
    assert_eq!(mana, [600]);
}

/// Two huge lines overflowed the sum of the attached adena.
#[test]
fn attached_counts_past_the_stack_refuse_the_mail() {
    let (mut world, mut a_rx, _b, _db) = mail_world();
    give_adena(&mut world, 3001, 10_000);
    let adena = item_oid(&world, 3001, 57);
    drain(&mut a_rx);

    let huge = (adena, i64::MAX);
    let body = send_post_body("P3002", true, "hi", "there", &[huge, huge], 500);
    send_post(&mut world, &body);

    assert!(world.mail.messages.is_empty());
    assert_eq!(adena_of(&world, 3001), 10_000);
    assert!(has_sm(
        &drain(&mut a_rx),
        sm_ids::THE_ITEM_THAT_YOU_RE_TRYING_TO_SEND_CANNOT_BE_FORWARDED_BECAUSE_IT_ISN_T_PROPER
    ));
}

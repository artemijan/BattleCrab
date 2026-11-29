//! Castle war mercenaries (`ExPledgeMercenaryRecruitInfoSet` through
//! `ExPledgeMercenaryMemberJoin`).

use super::*;
use crate::db::DbCommand;
use crate::enums::ChatType;
use crate::game_loop::siege::castle_war;
use crate::game_loop::social::chat;
use crate::model::Player;
use crate::model::clan::MercenaryPledge;
use crate::model::siege::{Siege, SiegeClanType};
use crate::network::client_packets::ex_opcodes as exop;
use crate::network::server_packets::{opcodes, sm_ids};

const P: i32 = 100;
/// The hiring clan, its leader online.
const HIRER: i32 = 20;
const HIRER_LEADER: i32 = 200;
/// The player's own clan.
const HOME: i32 = 30;
const CASTLE: i32 = 1;
const ATTACKER_LIST: i16 = 0x23A;
const DEFENDER_LIST: i16 = 0x23B;
const MEMBER_LIST: i16 = 0x23C;

type Setup = (
    World,
    UnboundedReceiver<bytes::Bytes>,
    crate::db::CmdRx,
    UnboundedReceiver<bytes::Bytes>,
);

fn setup() -> Setup {
    let (mut world, _tx, db, _l) = test_world();
    world.castles = vec![castle_row(CASTLE, "Gludio")];
    world.sieges.insert(CASTLE, Siege::new(CASTLE));
    let mut hirer = test_clan(HIRER, HIRER_LEADER);
    hirer.members.push(clan_leader(HIRER_LEADER));
    world.clans.insert(HIRER, hirer);
    let mut home = test_clan(HOME, 300);
    home.members.push(clan_member_p(P));
    world.clans.insert(HOME, home);
    let rx = ingame_player(&mut world, 1, P, 0, 0, 0);
    set_level_class(&mut world, P, 40, 2);
    let leader_rx = ingame_player(&mut world, 2, HIRER_LEADER, 100, 0, 0);
    world
        .objects
        .get_component_mut::<Player>(&HIRER_LEADER)
        .unwrap()
        .clan_id = HIRER;
    (world, rx, db, leader_rx)
}

fn join_body(kind: i32, clan: i32) -> Vec<u8> {
    [P, kind, CASTLE, clan]
        .iter()
        .flat_map(|v| v.to_le_bytes())
        .collect()
}

fn send(world: &mut World, op: u16, body: &[u8]) {
    on_packet(world, 1, ex_packet(op, body));
}

fn clan_of(world: &World, oid: i32) -> i32 {
    world.objects.get_component::<Player>(&oid).unwrap().clan_id
}

/// Joining takes an alias and the hiring clan, stores both, and answers
/// with the side lists.
#[test]
fn a_player_joins_under_an_alias() {
    let (mut world, mut rx, mut db, _l) = setup();
    world
        .objects
        .get_component_mut::<Player>(&P)
        .unwrap()
        .clan_id = HOME;
    drain_db(&mut db);
    send(
        &mut world,
        exop::EX_PLEDGE_MERCENARY_MEMBER_JOIN,
        &join_body(1, HIRER),
    );

    assert!(castle_war::is_mercenary(&world, P));
    assert_eq!(castle_war::clan_id_mercenary(&world, P), HIRER);
    assert_eq!(clan_of(&world, P), HIRER);
    assert_eq!(
        world.clans[&HIRER].mercenaries,
        [MercenaryPledge {
            player_id: P,
            name: "***-001".into(),
            class_id: 2,
            clan_id: HIRER,
        }]
    );
    assert_eq!(world.mercenary_next_id, 2);
    assert_eq!(
        castle_war::shown_mercenary_name(&world, P).as_deref(),
        Some("***-001")
    );
    assert!(drain_db(&mut db).iter().any(|c| matches!(
        c,
        DbCommand::InsertClanMercenary { player_id: P, clan_id: HIRER, name, class_id: 2 }
            if name == "***-001"
    )));
    let out = drain(&mut rx);
    assert!(out.iter().any(|p| is_ex(p, ATTACKER_LIST)));
    assert!(out.iter().any(|p| is_ex(p, DEFENDER_LIST)));

    // Leaving gives the home clan back.
    send(
        &mut world,
        exop::EX_PLEDGE_MERCENARY_MEMBER_JOIN,
        &join_body(0, HIRER),
    );
    assert!(!castle_war::is_mercenary(&world, P));
    assert_eq!(clan_of(&world, P), HOME);
    assert!(world.clans[&HIRER].mercenaries.is_empty());
    assert!(
        drain_db(&mut db)
            .iter()
            .any(|c| matches!(c, DbCommand::DeleteClanMercenaryByPlayer { player_id: P }))
    );
}

/// Java's leave sets the clan from before the hire: one who never was a
/// mercenary loses their clan.
#[test]
fn leaving_without_a_hire_clears_the_clan() {
    let (mut world, _rx, _db, _l) = setup();
    {
        let p = world.objects.get_component_mut::<Player>(&P).unwrap();
        p.clan_id = HOME;
        p.title = "Knight".into();
    }
    send(
        &mut world,
        exop::EX_PLEDGE_MERCENARY_MEMBER_JOIN,
        &join_body(0, HIRER),
    );
    let p = world.objects.get_component::<Player>(&P).unwrap();
    assert_eq!((p.clan_id, p.title.as_str()), (0, ""));
}

#[test]
fn the_join_gates_refuse_in_java_order() {
    let (mut world, mut rx, _db, _l) = setup();
    let refused = |world: &mut World, rx: &mut UnboundedReceiver<bytes::Bytes>, sm: i16| {
        drain(rx);
        send(
            world,
            exop::EX_PLEDGE_MERCENARY_MEMBER_JOIN,
            &join_body(1, HIRER),
        );
        assert!(has_sm(&drain(rx), sm), "sm {sm}");
        assert!(
            !castle_war::is_mercenary(world, P)
                || sm == sm_ids::THE_CHARACTER_IS_PARTICIPATING_AS_A_MERCENARY
        );
    };
    world.objects.get_component_mut::<Player>(&P).unwrap().level = 39;
    refused(
        &mut world,
        &mut rx,
        sm_ids::YOUR_CHARACTER_DOES_NOT_MEET_THE_LEVEL_REQUIREMENTS_TO_BE_A_MERCENARY,
    );
    world.objects.get_component_mut::<Player>(&P).unwrap().level = 40;

    world
        .objects
        .get_component_mut::<Player>(&P)
        .unwrap()
        .clan_id = HIRER;
    refused(
        &mut world,
        &mut rx,
        sm_ids::YOU_CANNOT_BE_A_MERCENARY_AT_THE_CLAN_YOU_ARE_A_MEMBER_OF,
    );
    world
        .objects
        .get_component_mut::<Player>(&P)
        .unwrap()
        .clan_id = HOME;
    world
        .sieges
        .get_mut(&CASTLE)
        .unwrap()
        .add_clan(HOME, SiegeClanType::Attacker);
    refused(
        &mut world,
        &mut rx,
        sm_ids::ATTACKERS_AND_DEFENDERS_CANNOT_BE_RECRUITED_AS_MERCENARIES,
    );
    world.sieges.get_mut(&CASTLE).unwrap().clans.clear();

    send(
        &mut world,
        exop::EX_PLEDGE_MERCENARY_MEMBER_JOIN,
        &join_body(1, HIRER),
    );
    assert!(castle_war::is_mercenary(&world, P));
    refused(
        &mut world,
        &mut rx,
        sm_ids::THE_CHARACTER_IS_PARTICIPATING_AS_A_MERCENARY,
    );

    // Nothing at all while the siege runs.
    world.sieges.get_mut(&CASTLE).unwrap().in_progress = true;
    drain(&mut rx);
    send(
        &mut world,
        exop::EX_PLEDGE_MERCENARY_MEMBER_JOIN,
        &join_body(0, HIRER),
    );
    assert!(castle_war::is_mercenary(&world, P));
    assert!(drain(&mut rx).is_empty());
}

/// The recruiting flag and reward stay while the clan has mercenaries.
#[test]
fn recruit_info_is_locked_while_hiring() {
    let (mut world, _rx, _db, _l) = setup();
    let body = |recruit: i32, reward: i32| -> Vec<u8> {
        [CASTLE, 0, recruit, reward]
            .iter()
            .flat_map(|v| v.to_le_bytes())
            .collect()
    };
    on_packet(
        &mut world,
        2,
        ex_packet(exop::EX_PLEDGE_MERCENARY_RECRUIT_INFO_SET, &body(1, 30)),
    );
    let vars = &world.clans[&HIRER].vars;
    assert_eq!(vars.values["recruitMercenary"], "true");
    assert_eq!(vars.get_int("rewardMercenary"), 30);

    send(
        &mut world,
        exop::EX_PLEDGE_MERCENARY_MEMBER_JOIN,
        &join_body(1, HIRER),
    );
    on_packet(
        &mut world,
        2,
        ex_packet(exop::EX_PLEDGE_MERCENARY_RECRUIT_INFO_SET, &body(0, 5)),
    );
    assert_eq!(world.clans[&HIRER].vars.get_int("rewardMercenary"), 30);
}

/// A mercenary cannot chat, spares the hiring clan, and is spared by it.
#[test]
fn a_mercenary_is_silent_and_spares_the_hirer() {
    let (mut world, _rx, _db, mut leader_rx) = setup();
    send(
        &mut world,
        exop::EX_PLEDGE_MERCENARY_MEMBER_JOIN,
        &join_body(1, HIRER),
    );
    drain(&mut leader_rx);
    chat::handle_say2(
        &mut world,
        1,
        &say2_body("hi", ChatType::General.client_id(), None),
    );
    assert!(!drain(&mut leader_rx).iter().any(|p| p[0] == opcodes::SAY2));

    assert!(castle_war::refuses_attack(&world, P, HIRER_LEADER));
    assert!(castle_war::refuses_attack(&world, HIRER_LEADER, P));
}

/// Others see the alias for the name and no title.
#[test]
fn others_see_the_alias() {
    let (mut world, _rx, _db, mut leader_rx) = setup();
    world.objects.get_component_mut::<Player>(&P).unwrap().title = "Knight".into();
    send(
        &mut world,
        exop::EX_PLEDGE_MERCENARY_MEMBER_JOIN,
        &join_body(1, HIRER),
    );
    let view = crate::model::PlayerView::of_world(&world, P).unwrap();
    assert_eq!(view.shown_name(), "***-001");
    let info = crate::network::server_packets::ex_char_info(&view, &[], &[], &Default::default());
    let alias: Vec<u8> = "***-001"
        .encode_utf16()
        .flat_map(|u| u.to_le_bytes())
        .collect();
    let knight: Vec<u8> = "Knight"
        .encode_utf16()
        .flat_map(|u| u.to_le_bytes())
        .collect();
    assert!(info.windows(alias.len()).any(|w| w == alias));
    assert!(!info.windows(knight.len()).any(|w| w == knight));
    drain(&mut leader_rx);
}

/// The member list lists the clan's mercenaries, each marked as the
/// viewer's own.
#[test]
fn the_member_list_marks_every_row() {
    let (mut world, mut rx, _db, _l) = setup();
    world.clans.get_mut(&HIRER).unwrap().mercenaries = vec![
        MercenaryPledge {
            player_id: 25999,
            name: "***-002".into(),
            class_id: 5,
            clan_id: HIRER,
        },
        MercenaryPledge {
            player_id: 12345,
            name: "***-001".into(),
            class_id: 4,
            clan_id: HIRER,
        },
    ];
    let body: Vec<u8> = [CASTLE, HIRER]
        .iter()
        .flat_map(|v| v.to_le_bytes())
        .collect();
    send(&mut world, exop::EX_PLEDGE_MERCENARY_MEMBER_LIST, &body);
    let pkt = find_ex_opcode(&mut rx, MEMBER_LIST).unwrap();
    let mut w = commons::network::PacketWriter::new();
    w.write_u8(0xFE);
    w.write_i16(MEMBER_LIST);
    for v in [CASTLE, HIRER, 2] {
        w.write_i32(v);
    }
    // Hash order: 12345 (bucket 9) before 25999 (bucket 15).
    for (name, class) in [("***-001", 4), ("***-002", 5)] {
        w.write_i32(1);
        w.write_i32(0);
        w.write_sized_string(name);
        w.write_i32(class);
    }
    assert_eq!(pkt, w.into_bytes());

    // An unknown clan answers nothing.
    let body: Vec<u8> = [CASTLE, 999].iter().flat_map(|v| v.to_le_bytes()).collect();
    send(&mut world, exop::EX_PLEDGE_MERCENARY_MEMBER_LIST, &body);
    assert!(find_ex_opcode(&mut rx, MEMBER_LIST).is_none());
}

/// The winner pays its mercenaries from the temporary treasury, and every
/// side lets its mercenaries go.
#[test]
fn the_siege_end_pays_and_releases() {
    let (mut world, _rx, mut db, _l) = setup();
    world.id_pool = 0x5200_0000..0x5200_0100;
    world.castles[0].temp_treasury = 1000;
    send(
        &mut world,
        exop::EX_PLEDGE_MERCENARY_MEMBER_JOIN,
        &join_body(1, HIRER),
    );
    {
        let clan = world.clans.get_mut(&HIRER).unwrap();
        clan.vars.set("rewardMercenary", 30);
        clan.vars.set("recruitMercenary", true);
        clan.castle_id = CASTLE;
    }
    world
        .sieges
        .get_mut(&CASTLE)
        .unwrap()
        .add_clan(HIRER, SiegeClanType::Owner);
    drain_db(&mut db);
    let mail_before = world.mail.inbox_size(P);

    castle_war::pay_mercenaries(&mut world, CASTLE, HIRER);
    assert!(drain_db(&mut db).iter().any(|c| matches!(
        c,
        DbCommand::UpdateCastleDynamicTreasury {
            castle_id: CASTLE,
            amount: 700
        }
    )));
    assert_eq!(world.mail.inbox_size(P), mail_before + 1);
    // Memory keeps the old pot.
    assert_eq!(world.castles[0].temp_treasury, 1000);

    castle_war::release_sides(&mut world, CASTLE);
    assert!(!castle_war::is_mercenary(&world, P));
    assert_eq!(clan_of(&world, P), 0);
    assert_eq!(world.clans[&HIRER].vars.values["recruitMercenary"], "false");
    assert!(
        drain_db(&mut db)
            .iter()
            .any(|c| matches!(c, DbCommand::DeleteClanMercenaryByClan { clan_id: HIRER }))
    );
}

/// The alias counter restarts at the highest number loaded.
#[test]
fn the_alias_counter_restores_the_highest_number() {
    let (mut world, _rx, _db, _l) = setup();
    world.clans.get_mut(&HOME).unwrap().mercenaries = vec![MercenaryPledge {
        player_id: 7,
        name: "***-005".into(),
        class_id: 0,
        clan_id: HOME,
    }];
    castle_war::restore_next_id(&mut world);
    assert_eq!(world.mercenary_next_id, 5);
}

/// The HUD window answers zeros for an unknown castle; the others answer
/// nothing.
#[test]
fn an_unknown_castle_answers_zeros_or_nothing() {
    let (mut world, mut rx, _db, _l) = setup();
    let body = 99i32.to_le_bytes();
    send(
        &mut world,
        exop::EX_MERCENARY_CASTLEWAR_CASTLE_SIEGE_INFO,
        &body,
    );
    let hud = find_ex_opcode(&mut rx, 0x239).unwrap();
    assert_eq!(&hud[3..7], &99i32.to_le_bytes());
    for op in [
        exop::EX_MERCENARY_CASTLEWAR_CASTLE_INFO,
        exop::EX_MERCENARY_CASTLEWAR_CASTLE_SIEGE_ATTACKER_LIST,
        exop::EX_MERCENARY_CASTLEWAR_CASTLE_SIEGE_DEFENDER_LIST,
    ] {
        send(&mut world, op, &body);
    }
    assert!(drain(&mut rx).is_empty());

    // The castle window shows "-" for an unowned castle.
    send(
        &mut world,
        exop::EX_MERCENARY_CASTLEWAR_CASTLE_INFO,
        &CASTLE.to_le_bytes(),
    );
    assert!(find_ex_opcode(&mut rx, 0x237).is_some());
}

/// The observer start watches a running siege from a player on its field;
/// a summon or a quiet castle stops it.
#[test]
fn the_observer_watches_from_a_player_on_the_field() {
    let (mut world, mut rx, _db, _l) = setup();
    insert_siege_zone(&mut world, CASTLE, 50, 150, -50, 50);
    let body = CASTLE.to_le_bytes();
    send(&mut world, exop::EX_CASTLEWAR_OBSERVER_START, &body);
    assert!(!crate::game_loop::space::observation::is_observing(
        &world, P
    ));

    world.sieges.get_mut(&CASTLE).unwrap().in_progress = true;
    send(&mut world, exop::EX_CASTLEWAR_OBSERVER_START, &body);
    assert!(crate::game_loop::space::observation::is_observing(
        &world, P
    ));
    let pos = crate::game_loop::space::position::maybe_position(&world, P).unwrap();
    assert_eq!((pos.x, pos.y), (100, 0));
    drain(&mut rx);
}

/// `ExPvpBookList` answers Java's placeholder list.
#[test]
fn the_pvp_book_list_is_java_s_placeholder() {
    let (mut world, mut rx, _db, _l) = setup();
    world.forced_now_millis = Some(1_000_000);
    send(&mut world, exop::EX_PVPBOOK_LIST, &[]);
    let pkt = find_ex_opcode(&mut rx, 0x23D).unwrap();
    assert_eq!(&pkt[3..15], &[4, 0, 0, 0, 5, 0, 0, 0, 1, 0, 0, 0]);
    assert_eq!(&pkt[pkt.len() - 5..], &[0xE8, 0x03, 0, 0, 1]);
}

use super::*;
use crate::game_loop::net::autosave_tick;

#[test]
fn auth_then_load_reaches_lobby_with_char_list() {
    let (mut world, _db_tx, mut db_rx, mut link_rx) = test_world();
    let mut out_rx = connect(&mut world, 1);

    // AuthLogin → PlayerAuthRequest.
    let key = SessionKey::new(11, 12, 21, 22);
    handle_auth_login(&mut world, 1, &auth_login_body("Bob", key));
    assert_eq!(world.login.accounts_in_gameserver.get("bob"), Some(&1));
    assert!(matches!(
        link_rx.try_recv().unwrap(),
        LoginLinkCommand::PlayerAuthRequest { .. }
    ));

    // PlayerAuthResponse(authed) → Authenticated + LOGIN_SUCCESS + LoadCharacters.
    handle_player_auth_response(&mut world, "bob".to_string(), true);
    assert!(matches!(
        world.clients.get(&1),
        Some(ClientSession::Authenticated(_))
    ));
    assert!(matches!(
        link_rx.try_recv().unwrap(),
        LoginLinkCommand::PlayerInGame { .. }
    ));
    assert_eq!(out_rx.try_recv().unwrap(), server_packets::login_success());
    assert!(matches!(
        db_rx.try_recv().unwrap(),
        db::DbCommand::LoadCharacters { client_id: 1, .. }
    ));

    // DB returns the list → InLobby + CharSelectionInfo (opcode 0x09).
    on_characters_loaded(
        &mut world,
        1,
        "bob".to_string(),
        vec![dummy_char(0x10000000, "Hero")],
        true,
    );
    assert!(matches!(
        world.clients.get(&1),
        Some(ClientSession::InLobby(_))
    ));
    let sel = out_rx.try_recv().unwrap();
    assert_eq!(sel[0], server_packets::opcodes::CHARACTER_SELECTION_INFO);
}

#[test]
fn character_delete_marks_slot() {
    let (mut world, _db_tx, mut db_rx, _link_rx) = test_world();
    let mut out_rx = connect(&mut world, 1);
    // Fast-forward to InLobby with one character.
    let ClientSession::Connecting(s) = world.clients.remove(&1).unwrap() else {
        unreachable!()
    };
    let s = s
        .into_authenticated("bob".into(), SessionKey::new(1, 2, 3, 4))
        .into_lobby(vec![dummy_char(555, "Hero")]);
    world.clients.insert(1, ClientSession::InLobby(s));

    let mut body = PacketWriter::new();
    body.write_i32(0); // slot 0
    handle_character_delete(&mut world, 1, &body.into_bytes());

    assert_eq!(
        out_rx.try_recv().unwrap(),
        server_packets::char_delete_success()
    );
    match db_rx.try_recv().unwrap() {
        db::DbCommand::MarkDelete {
            char_id,
            delete_time,
            ..
        } => {
            assert_eq!(char_id, 555);
            assert!(delete_time > commons::util::now_millis());
        }
        _ => panic!("expected MarkDelete"),
    }
}

/// `markToDeleteChar`'s refusals: a mentor (6), a mentee (7), mail with
/// attachments in flight (8), a clan leader (3) and member (2). Each still
/// gets the selection list back.
#[test]
fn character_delete_refuses_bonds_mail_and_clans() {
    let cases: [(i32, &dyn Fn(&mut World)); 6] = [
        (6, &|w: &mut World| w.mentoring.add(555, 777)),
        (7, &|w: &mut World| w.mentoring.add(777, 555)),
        // F115: a character with a listing up.
        (5, &|w: &mut World| {
            w.commission
                .insert(crate::model::commission::CommissionItem {
                    commission_id: 1,
                    owner_id: 555,
                    item: crate::model::inventory::ItemInstance::new(9000, 1876, 1),
                    price_per_unit: 5000,
                    start_millis: 0,
                    duration_days: 1,
                    discount_percent: 0,
                });
        }),
        (8, &|w: &mut World| {
            let mut m = crate::model::mail::Message::new_system_mail(
                1,
                555,
                "s".into(),
                "t".into(),
                crate::model::mail::MailType::Regular,
                0,
            );
            m.has_attachments = true;
            w.mail.messages.insert(1, m);
        }),
        (3, &|w: &mut World| {
            w.clans.insert(42, test_clan(42, 555));
        }),
        (2, &|w: &mut World| {
            w.clans.insert(42, test_clan(42, 9));
        }),
    ];
    for (reason, setup) in cases {
        let (mut world, _db_tx, mut db_rx, _link_rx) = test_world();
        let mut out_rx = connect(&mut world, 1);
        let ClientSession::Connecting(s) = world.clients.remove(&1).unwrap() else {
            unreachable!()
        };
        let mut chr = dummy_char(555, "Hero");
        if reason <= 3 {
            chr.clan_id = 42;
        }
        let s = s
            .into_authenticated("bob".into(), SessionKey::new(1, 2, 3, 4))
            .into_lobby(vec![chr]);
        world.clients.insert(1, ClientSession::InLobby(s));
        setup(&mut world);

        let mut body = PacketWriter::new();
        body.write_i32(0);
        handle_character_delete(&mut world, 1, &body.into_bytes());
        assert_eq!(
            out_rx.try_recv().unwrap(),
            server_packets::char_delete_fail(reason)
        );
        assert!(matches!(
            db_rx.try_recv().unwrap(),
            db::DbCommand::LoadCharacters { .. }
        ));
    }
}

#[test]
fn wrong_session_key_closes_connection() {
    let (mut world, _db_tx, _db_rx, mut link_rx) = test_world();
    let mut out_rx = connect(&mut world, 1);

    handle_auth_login(
        &mut world,
        1,
        &auth_login_body("bob", SessionKey::new(1, 2, 3, 4)),
    );
    let _ = link_rx.try_recv(); // PlayerAuthRequest

    handle_player_auth_response(&mut world, "bob".to_string(), false);
    assert_eq!(out_rx.try_recv().unwrap(), server_packets::login_fail(0, 1));
    assert!(world.clients.get(&1).is_none());
    assert!(!world.login.accounts_in_gameserver.contains_key("bob"));
    assert!(matches!(
        link_rx.try_recv().unwrap(),
        LoginLinkCommand::PlayerLogout { .. }
    ));
}

#[test]
fn duplicate_account_login_is_rejected() {
    let (mut world, _db_tx, _db_rx, _link_rx) = test_world();
    world
        .login
        .accounts_in_gameserver
        .insert("bob".to_string(), 99); // already on
    connect(&mut world, 1);
    handle_auth_login(
        &mut world,
        1,
        &auth_login_body("bob", SessionKey::new(1, 2, 3, 4)),
    );
    assert!(world.clients.get(&1).is_none());
    assert_eq!(world.login.accounts_in_gameserver.get("bob"), Some(&99));
}

/// Server-shutdown save-all: every online player is persisted (level/exp/
/// position) without being despawned, so a restart doesn't revert them to
/// their last logout — the bug where a character leveled up, the server was
/// restarted, and the level was lost (skills, saved eagerly, were not).
#[test]
fn shutdown_saves_all_online_players() {
    let (mut world, _db_tx, mut db_rx, _link_rx) = test_world();
    let _o1 = ingame_player(&mut world, 1, 5001, 100, 200, 0);
    let _o2 = ingame_player(&mut world, 2, 5002, 300, 400, 0);
    {
        let p = world.objects.get_component_mut::<Player>(&5001).unwrap();
        p.level = 7;
        p.exp = 9999;
    }

    save_all_players(&mut world);

    // A StorePlayer snapshot per online player (ECS iteration order isn't
    // fixed, so collect by object id).
    let mut snaps = std::collections::HashMap::new();
    for _ in 0..2 {
        let s = expect_store_player(&mut db_rx);
        snaps.insert(s.base.object_id, s);
    }
    assert_eq!(snaps.len(), 2, "both online players saved");
    assert_eq!(
        snaps[&5001].base.level, 7,
        "the leveled-up character's level is persisted"
    );
    assert_eq!(snaps[&5001].base.exp, 9999);
    assert!(snaps.contains_key(&5002));
    // Save-all does not despawn — the players are still in the world.
    assert_eq!(world.objects.count::<Player>(), 2);
}

/// A second select → enter-world round trip works on the restarted session
/// (the original relogin bug: the restart packet was ignored entirely).
#[test]
fn restart_then_reenter_world() {
    let (mut world, _db_tx, _db_rx, _link_rx) = test_world();
    let mut out_rx = ingame_player(&mut world, 1, 5001, 100, 200, 0);
    handle_request_restart(&mut world, 1);
    on_characters_loaded(
        &mut world,
        1,
        "bob".into(),
        vec![dummy_char(5001, "P5001")],
        true,
    );
    while out_rx.try_recv().is_ok() {} // RestartResponse + CharSelectionInfo

    let mut w = PacketWriter::new();
    w.write_i32(0); // slot
    handle_character_select(&mut world, 1, &w.into_bytes());
    assert_eq!(
        out_rx.try_recv().unwrap()[0],
        server_packets::opcodes::CHAR_SELECTED
    );
    handle_enter_world(&mut world, 1);
    assert!(
        world.objects.has_component::<Player>(&5001),
        "player re-entered the world"
    );
    assert!(matches!(
        world.clients.get(&1),
        Some(ClientSession::InGame(_))
    ));
}

/// `Player.canLogout` refuses a restart while the player is in combat stance:
/// the client gets `RestartResponse.FALSE` + `ActionFailed`, the player stays
/// in the world, the session stays `InGame`, and nothing is persisted.
#[test]
fn restart_blocked_while_in_combat_stance() {
    let (mut world, _db_tx, mut db_rx, _link_rx) = test_world();
    let mut out_rx = ingame_player(&mut world, 1, 5001, 100, 200, 0);
    // In stance until 15 s from now (AttackStanceTaskManager.addAttackStanceTask).
    world
        .objects
        .get_component_mut::<model::components::combat::AttackState>(&5001)
        .unwrap()
        .stance_until_tick = world.tick + 1;

    handle_request_restart(&mut world, 1);

    assert_eq!(
        world.objects.count::<Player>(),
        1,
        "player stays in the world"
    );
    assert!(
        matches!(world.clients.get(&1), Some(ClientSession::InGame(_))),
        "still in game"
    );
    assert!(db_rx.try_recv().is_err(), "no store/reload while refused");
    let pkt = out_rx.try_recv().unwrap();
    assert_eq!(pkt[0], server_packets::opcodes::RESTART_RESPONSE);
    assert_eq!(pkt[1], 0, "RestartResponse.FALSE");
    assert_eq!(
        out_rx.try_recv().unwrap()[0],
        server_packets::opcodes::ACTION_FAIL
    );
}

/// `Player.canLogout` refuses a logout while in combat stance: `ActionFailed`
/// only, no `LeaveWorld`, and the player stays in the world.
#[test]
fn logout_blocked_while_in_combat_stance() {
    let (mut world, _db_tx, mut db_rx, _link_rx) = test_world();
    let mut out_rx = ingame_player(&mut world, 1, 5002, 100, 200, 0);
    world
        .objects
        .get_component_mut::<model::components::combat::AttackState>(&5002)
        .unwrap()
        .stance_until_tick = world.tick + 1;

    handle_logout(&mut world, 1);

    assert_eq!(
        world.objects.count::<Player>(),
        1,
        "player stays in the world"
    );
    assert!(
        matches!(world.clients.get(&1), Some(ClientSession::InGame(_))),
        "still in game"
    );
    assert!(db_rx.try_recv().is_err(), "no store while refused");
    assert_eq!(
        out_rx.try_recv().unwrap()[0],
        server_packets::opcodes::ACTION_FAIL
    );
    assert!(out_rx.try_recv().is_err(), "no LeaveWorld");
}

/// `characters.online` and `onlinetime`, which the dashboard reads: a live
/// save writes 1 and the time played so far, the leaving one writes 0.
#[test]
fn a_save_carries_the_online_flag_and_the_time_played() {
    let (mut world, _db_tx, mut db_rx, _link_rx) = test_world();
    let _out = ingame_player(&mut world, 1, 5001, 10, 20, 0);
    {
        let p = world.objects.get_component_mut::<Player>(&5001).unwrap();
        p.online_time = 3_600;
        p.online_begin_ms = commons::util::now_millis() - 90_000;
    }

    crate::game_loop::net::store_player_now(&mut world, 5001);
    let save = expect_store_player(&mut db_rx);
    assert_eq!(save.base.online, 1);
    assert!((3_690..3_700).contains(&save.base.online_time));

    crate::game_loop::net::store_and_remove_player(&mut world, 5001);
    let save = loop {
        match db_rx.try_recv() {
            Ok(db::DbCommand::StorePlayer { save }) => break *save,
            Ok(_) => {}
            Err(_) => panic!("no StorePlayer on leaving"),
        }
    };
    assert_eq!(save.base.online, 0);
    assert!(save.base.online_time >= 3_690);
}

/// The staggered periodic autosave (Java `PlayerAutoSaveTaskManager`): a due
/// player is flushed once and rescheduled one interval out, and at most one
/// player is flushed per sweep (SQL-flood throttle). The player stays in the
/// world — this is a live save, not logout.
#[test]
fn autosave_flushes_one_due_player_and_reschedules() {
    let (mut world, _db_tx, mut db_rx, _link_rx) = test_world();
    let _a = ingame_player(&mut world, 1, 5001, 10, 20, 0);
    let _b = ingame_player(&mut world, 2, 5002, 30, 40, 0);
    world.cfg.character.character_data_store_interval_ticks = 100;
    // Both due at the current tick.
    world.player_autosave_due.insert(5001, world.tick);
    world.player_autosave_due.insert(5002, world.tick);

    autosave_tick(&mut world);

    // Exactly one StorePlayer this sweep (the lowest object id), and both players
    // are still in the world.
    let save = expect_store_player(&mut db_rx);
    assert_eq!(
        save.base.object_id, 5001,
        "lowest due object id flushed first"
    );
    assert!(
        db_rx.try_recv().is_err(),
        "only one player flushed per sweep"
    );
    assert_eq!(
        world.objects.count::<Player>(),
        2,
        "autosave does not despawn"
    );
    // 5001 rescheduled one interval out; 5002 still due.
    assert_eq!(world.player_autosave_due[&5001], world.tick + 100);
    assert_eq!(world.player_autosave_due[&5002], world.tick);

    // Next sweep flushes the other player; a third finds nothing due.
    autosave_tick(&mut world);
    assert_eq!(expect_store_player(&mut db_rx).base.object_id, 5002);
    autosave_tick(&mut world);
    assert!(
        db_rx.try_recv().is_err(),
        "nothing due after both rescheduled"
    );
}

/// Entering the world exchanges `CharInfo` with players in the surrounding
/// regions (Java `spawnMe` → `World.addVisibleObject`) and with no one
/// beyond them.
#[test]
fn enter_world_exchanges_char_info_with_nearby_players_only() {
    let (mut world, ..) = test_world();
    let mut near_rx = ingame_player(&mut world, 1, 6001, 500, 500, 0);
    let mut far_rx = ingame_player(&mut world, 2, 6002, 10_000, 10_000, 0);
    let mut new_rx = entering_player(&mut world, 3, 6003, 0, 0, 0);

    handle_enter_world(&mut world, 3);

    // The nearby player learns about the newcomer — CharInfo then the paired
    // RelationChanged (Java `sendInfo`), and nothing more.
    let pkt = near_rx.try_recv().expect("nearby player must get CharInfo");
    assert_eq!(char_info_object_id(&pkt), 6003);
    let rc = near_rx
        .try_recv()
        .expect("nearby player must get the paired RelationChanged");
    assert_eq!(rc[0], server_packets::opcodes::RELATION_CHANGED);
    assert_eq!(rc[1], 0x04, "SEND_MULTI, as Java's sendInfo builds it");
    assert_eq!(i16::from_le_bytes(rc[2..4].try_into().unwrap()), 1);
    assert_eq!(i32::from_le_bytes(rc[4..8].try_into().unwrap()), 6003);
    assert!(near_rx.try_recv().is_err());
    // …the far one (regions (4,4) vs (0,0)) hears nothing…
    assert!(
        far_rx.try_recv().is_err(),
        "far player must not get CharInfo"
    );
    // …and the newcomer's burst ends with the nearby player's CharInfo only.
    let to_newcomer = drain(&mut new_rx);
    let char_infos: Vec<i32> = to_newcomer
        .iter()
        .filter(|p| p[0] == server_packets::opcodes::CHAR_INFO)
        .map(|p| char_info_object_id(p))
        .collect();
    assert_eq!(char_infos, vec![6001]);
}

/// **The key layout survives the relogin, not just the session.** A character
/// whose stored variables carry `UI_KEY_MAPPING` gets it back in the
/// enter-world burst (Java sends `ExUISetting` there from the same variable).
#[test]
fn enter_world_replays_the_saved_key_layout() {
    let (mut world, _db_tx, _db_rx, _link_rx) = test_world();
    let mut out_rx = ingame_player(&mut world, 1, 5001, 100, 200, 0);
    handle_request_restart(&mut world, 1);
    let mut ch = dummy_char(5001, "P5001");
    // 200 stored the way Java stores it: as the signed byte -56.
    ch.variables = vec![(
        model::components::player::UI_KEY_MAPPING.to_string(),
        "7\t0\t-56".to_string(),
    )];
    on_characters_loaded(&mut world, 1, "bob".into(), vec![ch], true);
    while out_rx.try_recv().is_ok() {}

    let mut w = PacketWriter::new();
    w.write_i32(0);
    handle_character_select(&mut world, 1, &w.into_bytes());
    handle_enter_world(&mut world, 1);

    let ui = find_ex_opcode(&mut out_rx, server_packets::opcodes::EX_UI_SETTING)
        .expect("the enter-world burst carries ExUISetting");
    assert_eq!(
        i32::from_le_bytes([ui[3], ui[4], ui[5], ui[6]]),
        3,
        "the stored layout, not an empty one"
    );
    assert_eq!(&ui[7..10], &[7, 0, 200], "…decoded back to the raw bytes");
}

/// Issue #68: a second login for an account already in game kicks the first
/// client the way Java's `doKickPlayer` does — "logged in to two places",
/// then the character is saved and leaves the world — so the new login loads
/// the character as it was, not the last periodic save.
#[test]
fn a_kick_from_login_saves_and_removes_the_character() {
    let (mut world, mut db_rx, mut link_rx) = combat_test_world();
    let mut out = ingame_player(&mut world, 1, 7001, 100, 200, 0);
    world
        .login
        .accounts_in_gameserver
        .insert("bob".to_string(), 1);
    while db_rx.try_recv().is_ok() {}
    while link_rx.try_recv().is_ok() {}
    drain(&mut out);

    crate::game_loop::net::handle_login_link_event(
        &mut world,
        crate::loginlink::LoginLinkEvent::KickPlayer {
            account: "bob".to_string(),
        },
    );

    assert!(
        drain(&mut out)
            .iter()
            .any(|p| p[0] == server_packets::opcodes::SYSTEM_MESSAGE
                && sm_id(p) == server_packets::sm_ids::YOU_ARE_LOGGED_IN_TO_TWO_PLACES_IF_YOU_SUSPECT_ACCOUNT_THEFT_WE_RECOMMEND_CHANGING_YOUR_PASSWORD_SCANNING_YOUR_COMPUTER_FOR_VIRUSES_AND_USING_AN_ANTI_VIRUS_SOFTWARE),
        "the old client is told why"
    );
    let save = expect_store_player(&mut db_rx);
    assert_eq!(save.base.object_id, 7001, "the character is saved");
    assert!(
        world.objects.get_component::<Player>(&7001).is_none(),
        "and leaves the world"
    );
    assert!(world.clients.get(&1).is_none());
    assert!(!world.login.accounts_in_gameserver.contains_key("bob"));
    assert!(matches!(
        link_rx.try_recv().unwrap(),
        LoginLinkCommand::PlayerLogout { .. }
    ));
}

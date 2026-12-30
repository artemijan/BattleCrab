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
    handle_player_auth_response(&mut world, "bob".to_string(), Some(key), true);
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
                .insert(data::model::commission::CommissionItem {
                    commission_id: 1,
                    owner_id: 555,
                    item: data::model::inventory::ItemInstance::new(9000, 1876, 1),
                    price_per_unit: 5000,
                    start_millis: 0,
                    duration_days: 1,
                    discount_percent: 0,
                });
        }),
        (8, &|w: &mut World| {
            let mut m = data::model::mail::Message::new_system_mail(
                1,
                555,
                "s".into(),
                "t".into(),
                data::model::mail::MailType::Regular,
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

    let key = SessionKey::new(1, 2, 3, 4);
    handle_auth_login(&mut world, 1, &auth_login_body("bob", key));
    let _ = link_rx.try_recv(); // PlayerAuthRequest

    handle_player_auth_response(&mut world, "bob".to_string(), Some(key), false);
    assert_eq!(out_rx.try_recv().unwrap(), server_packets::login_fail(0, 1));
    assert!(world.clients.get(&1).is_none());
    assert!(!world.login.accounts_in_gameserver.contains_key("bob"));
    assert!(matches!(
        link_rx.try_recv().unwrap(),
        LoginLinkCommand::PlayerLogout { .. }
    ));
}

/// One client asks and leaves, another comes in under the same account name.
/// The answers for the first one neither let the second in nor turn it away.
#[test]
fn a_login_answer_about_another_session_changes_nothing() {
    let (mut world, _db_tx, _db_rx, _link_rx) = test_world();
    let stale = SessionKey::new(1, 2, 3, 4);
    let forged = SessionKey::new(9, 9, 9, 9);
    connect(&mut world, 1);
    handle_auth_login(&mut world, 1, &auth_login_body("bob", stale));
    on_disconnect(&mut world, 1);
    connect(&mut world, 2);
    handle_auth_login(&mut world, 2, &auth_login_body("bob", forged));

    for authed in [true, false] {
        handle_player_auth_response(&mut world, "bob".to_string(), Some(stale), authed);
        assert!(
            matches!(world.clients.get(&2), Some(ClientSession::Connecting(_))),
            "authed: {authed}"
        );
    }

    // Its own answer still decides.
    handle_player_auth_response(&mut world, "bob".to_string(), Some(forged), false);
    assert!(world.clients.get(&2).is_none());
}

/// A login server that sends no key is taken by the account name.
#[test]
fn a_login_answer_without_a_key_goes_by_the_name() {
    let (mut world, _db_tx, _db_rx, _link_rx) = test_world();
    connect(&mut world, 1);
    let key = SessionKey::new(1, 2, 3, 4);
    handle_auth_login(&mut world, 1, &auth_login_body("bob", key));
    handle_player_auth_response(&mut world, "bob".to_string(), None, true);
    assert!(matches!(
        world.clients.get(&1),
        Some(ClientSession::Authenticated(_))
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
        let p = world.player_mut(5001);
        p.level = 7;
        p.exp = 9999;
    }

    save_all_players(&mut world);

    // A StorePlayer snapshot per online player (ECS iteration order isn't
    // fixed, so collect by object id).
    let mut snaps = rustc_hash::FxHashMap::default();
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

    select_unchanged(&mut world, 1, 0);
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
        .comp_mut::<model::components::combat::AttackState>(5001)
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
        .comp_mut::<model::components::combat::AttackState>(5002)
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
        let p = world.player_mut(5001);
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
/// whose stored variables carry `UI_KEY_MAPPING` gets it back when the loading
/// client asks with `RequestKeyMapping` (valid in `ENTERING`); Java's
/// `EnterWorld` itself sends no `ExUISetting`.
#[test]
fn entering_client_gets_the_saved_key_layout() {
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

    select_unchanged(&mut world, 1, 0);
    send_ex(&mut world, 1, cp::ex_opcodes::REQUEST_KEY_MAPPING, &[]);
    let ui = find_ex_opcode(&mut out_rx, server_packets::opcodes::EX_UI_SETTING)
        .expect("the loading client gets ExUISetting");
    assert_eq!(
        i32::from_le_bytes([ui[3], ui[4], ui[5], ui[6]]),
        3,
        "the stored layout, not an empty one"
    );
    assert_eq!(&ui[7..10], &[7, 0, 200], "…decoded back to the raw bytes");

    while out_rx.try_recv().is_ok() {}
    handle_enter_world(&mut world, 1);
    assert!(
        find_ex_opcode(&mut out_rx, server_packets::opcodes::EX_UI_SETTING).is_none(),
        "EnterWorld sends no ExUISetting of its own"
    );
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
        network::loginlink::LoginLinkEvent::KickPlayer {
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

/// Client `id` at the character list of account "bob", showing `chars`.
pub(super) fn at_lobby(
    world: &mut World,
    id: u32,
    chars: Vec<CharData>,
) -> UnboundedReceiver<bytes::Bytes> {
    let (out_tx, out_rx) = tokio::sync::mpsc::unbounded_channel();
    world.clients.insert(
        id,
        ClientSession::InLobby(lobby_session(id, out_tx, "bob", chars)),
    );
    out_rx
}

pub(super) fn slot_body(slot: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_i32(slot);
    w.into_bytes()
}

/// `CharacterDelete` and `CharacterRestore` end with `CharSelectionInfo(…, 0)`
/// whatever happened — an empty slot included — so the list comes back with
/// the first slot highlighted, not the last one played.
#[test]
fn delete_and_restore_resend_the_list_from_the_first_slot() {
    let (mut world, _db_tx, mut db_rx, _link_rx) = test_world();
    let mut played = dummy_char(556, "Second");
    played.last_access = 99;
    let chars = vec![dummy_char(555, "First"), played];
    let mut out_rx = at_lobby(&mut world, 1, chars.clone());
    let active_of = |world: &World| match world.clients.get(&1) {
        Some(ClientSession::InLobby(s)) => s.state.next_active_id,
        _ => panic!("still at the lobby"),
    };

    // No character in slot 5: UNKNOWN, and the list again.
    handle_character_delete(&mut world, 1, &slot_body(5));
    assert_eq!(
        out_rx.try_recv().unwrap(),
        server_packets::char_delete_fail(1)
    );
    assert!(matches!(
        db_rx.try_recv().unwrap(),
        db::DbCommand::LoadCharacters { client_id: 1, .. }
    ));
    assert_eq!(active_of(&world), 0);
    on_characters_loaded(&mut world, 1, "bob".into(), chars.clone(), true);
    let list = out_rx.try_recv().unwrap();
    let play_ok1 = match world.clients.get(&1) {
        Some(ClientSession::InLobby(s)) => s.play_ok1(),
        _ => panic!("still at the lobby"),
    };
    let ctx = server_packets::CharSelectCtx {
        max_characters: world.max_characters_per_account,
        exp: &world.data.experience,
        olympiad: &world.olympiad,
        rate_vitality_exp_multiplier: world.cfg.rates.rate_vitality_exp_multiplier,
        balthus_knights: crate::game_loop::admin::premium::may_start_balthus_knight(&world, "bob"),
    };
    assert_eq!(
        list,
        server_packets::char_selection_info("bob", play_ok1, &chars, 0, &ctx)
    );
    assert_ne!(
        list,
        server_packets::char_selection_info("bob", play_ok1, &chars, -1, &ctx),
        "not the most recently played"
    );
    assert_eq!(active_of(&world), -1, "a later list is the usual one again");

    // Restore of an empty slot: no restore, the list all the same.
    handle_character_restore(&mut world, 1, &slot_body(5));
    assert!(matches!(
        db_rx.try_recv().unwrap(),
        db::DbCommand::LoadCharacters { client_id: 1, .. }
    ));
    assert_eq!(active_of(&world), 0);
    // A real restore asks for the list with the first slot highlighted too.
    on_characters_loaded(&mut world, 1, "bob".into(), chars.clone(), true);
    handle_character_restore(&mut world, 1, &slot_body(1));
    assert!(matches!(
        db_rx.try_recv().unwrap(),
        db::DbCommand::RestoreCharacter { char_id: 556, .. }
    ));
    assert_eq!(active_of(&world), 0);
}

/// `Logout` is valid in `AUTHENTICATED` and `IN_GAME` only: one sent while
/// the character loads leaves the entering session alone.
#[test]
fn logout_while_entering_is_ignored() {
    let (mut world, _db_tx, _db_rx, _link_rx) = test_world();
    let _out_rx = at_lobby(&mut world, 1, vec![dummy_char(555, "Hero")]);
    select_unchanged(&mut world, 1, 0);
    assert!(matches!(
        world.clients.get(&1),
        Some(ClientSession::Entering(_))
    ));

    handle_logout(&mut world, 1);
    assert!(matches!(
        world.clients.get(&1),
        Some(ClientSession::Entering(_))
    ));

    // From the character list it closes the connection.
    let _out_rx = at_lobby(&mut world, 2, vec![]);
    handle_logout(&mut world, 2);
    assert!(world.clients.get(&2).is_none());
}

/// "Disconnect offline trader": selecting a character that is still in the
/// world — here one whose client dropped mid-fight and has not left yet —
/// stores and removes it first, then selects from the reloaded row, so the
/// world never holds the character twice.
#[test]
fn selecting_a_character_still_in_the_world_takes_it_over() {
    let (mut world, _db_tx, mut db_rx, _link_rx) = test_world();
    let _old = ingame_player(&mut world, 1, 5001, 100, 200, 0);
    world
        .comp_mut::<model::components::combat::AttackState>(5001)
        .stance_until_tick = world.tick + 10;
    on_disconnect(&mut world, 1);
    assert!(
        world.objects.has_component::<Player>(&5001),
        "fighting: the character stays for the combat time"
    );
    while db_rx.try_recv().is_ok() {}

    let mut out_rx = at_lobby(&mut world, 2, vec![dummy_char(5001, "P5001")]);
    handle_character_select(&mut world, 2, &slot_body(0));

    let cmds = drain_db(&mut db_rx);
    let stored = cmds
        .iter()
        .position(|c| matches!(c, db::DbCommand::StorePlayer { .. }))
        .expect("the old character is stored");
    let reload = cmds
        .iter()
        .position(|c| {
            matches!(
                c,
                db::DbCommand::LoadSelectedCharacter {
                    client_id: 2,
                    char_id: 5001,
                    ..
                }
            )
        })
        .expect("…and its row reloaded");
    assert!(stored < reload, "the reload reads what the store wrote");
    assert!(!world.objects.has_component::<Player>(&5001));
    assert!(drain(&mut out_rx).is_empty(), "nothing until the reload");

    answer_select(&mut world, 2, Some(dummy_char(5001, "P5001")));
    let pkts = drain(&mut out_rx);
    assert_eq!(pkts[0][0], server_packets::opcodes::CHAR_SELECTED);
    assert!(
        !pkts
            .iter()
            .any(|p| p[0] == server_packets::opcodes::CHARACTER_SELECTION_INFO),
        "the select carries on instead of a list"
    );
    assert!(matches!(
        world.clients.get(&2),
        Some(ClientSession::Entering(_))
    ));

    // The old disconnect's combat timer finds the character taken over.
    handle_enter_world(&mut world, 2);
    advance_ticks(&mut world, crate::game_loop::combat::COMBAT_STANCE_TICKS);
    assert!(world.objects.has_component::<Player>(&5001));
    assert!(matches!(
        world.clients.get(&2),
        Some(ClientSession::InGame(_))
    ));
}

/// `ShowIntroVideo`: a new character is marked, and its first `EnterWorld`
/// plays the Ertheia intro for other races (148), once.
#[test]
fn the_first_enter_world_plays_the_intro_video() {
    let (mut world, _db_tx, _db_rx, _link_rx) = test_world();
    world.cfg.character.show_intro_video = true;
    let mut chr = dummy_char(555, "Hero");
    chr.variables = vec![("INTRO_VIDEO".into(), "true".into())];
    let mut out_rx = at_lobby(&mut world, 1, vec![chr]);
    select_unchanged(&mut world, 1, 0);
    drain(&mut out_rx);

    handle_enter_world(&mut world, 1);
    let usm =
        find_ex_opcode(&mut out_rx, server_packets::opcodes::EX_SHOW_USM).expect("the intro plays");
    assert_eq!(i32::from_le_bytes([usm[3], usm[4], usm[5], usm[6]]), 148);
    assert_eq!(
        crate::game_loop::helpers::player_var(&world, 555, "INTRO_VIDEO"),
        None,
        "and only once"
    );
}

/// `EnterWorld`'s login notices: the clan-dismissal penalty still running,
/// the birthday countdown, and the clanless player's `ExPledgeWaitingListAlarm`.
#[test]
fn enter_world_login_notices() {
    let (mut world, _db_tx, _db_rx, _link_rx) = test_world();
    // 2026-08-16 12:00 UTC; the character was created on 2024-08-19.
    let now = 20_681 * 86_400_000 + 12 * 3_600_000;
    world.forced_now_millis = Some(now);
    let mut chr = dummy_char(555, "Hero");
    chr.create_date = "2024-08-19".into();
    chr.clan_join_expiry_time = now + 60_000;
    // A consultation still open from the last session.
    let line: Vec<u8> = vec![server_packets::opcodes::SAY2, 0x55, 0x66];
    world.petitions.pending.insert(
        3,
        data::model::petition::Petition {
            id: 3,
            ptype: data::model::petition::PetitionType::Other,
            state: data::model::petition::PetitionState::InProcess,
            content: "help".into(),
            petitioner: 555,
            petitioner_name: "Hero".into(),
            responder: Some(9),
            responder_name: Some("GM".into()),
            submit_time: 0,
            log: vec![line.clone()],
        },
    );
    let mut out_rx = at_lobby(&mut world, 1, vec![chr]);
    select_unchanged(&mut world, 1, 0);
    drain(&mut out_rx);

    handle_enter_world(&mut world, 1);
    let pkts = drain(&mut out_rx);
    let sms: Vec<&Vec<u8>> = pkts
        .iter()
        .filter(|p| p[0] == server_packets::opcodes::SYSTEM_MESSAGE)
        .collect();
    assert!(sms.iter().any(|p| sm_id(p)
        == server_packets::sm_ids::YOU_HAVE_RECENTLY_BEEN_DISMISSED_FROM_A_CLAN_YOU_ARE_NOT_ALLOWED_TO_JOIN_ANOTHER_CLAN_FOR_24_HR));
    let countdown = sms
        .iter()
        .find(|p| sm_id(p)
            == server_packets::sm_ids::THERE_ARE_S1_DAYS_REMAINING_UNTIL_YOUR_BIRTHDAY_ON_YOUR_BIRTHDAY_YOU_WILL_RECEIVE_A_GIFT_THAT_ALEGRIA_HAS_CAREFULLY_PREPARED)
        .expect("the birthday countdown");
    assert_eq!(
        **countdown,
        server_packets::system_message_with(
            server_packets::sm_ids::THERE_ARE_S1_DAYS_REMAINING_UNTIL_YOUR_BIRTHDAY_ON_YOUR_BIRTHDAY_YOU_WILL_RECEIVE_A_GIFT_THAT_ALEGRIA_HAS_CAREFULLY_PREPARED,
            &[server_packets::SmParam::Text("3".into())],
        ),
        "three days to go"
    );
    let ex = |sub: i16| {
        pkts.iter()
            .any(|p| p[0] == server_packets::opcodes::EX && i16::from_le_bytes([p[1], p[2]]) == sub)
    };
    assert!(pkts.contains(&line), "the petition log replays");
    assert!(ex(server_packets::opcodes::EX_PLEDGE_WAITING_LIST_ALARM));
    assert!(ex(server_packets::opcodes::EX_ACQUIRE_AP_SKILL_LIST));
    assert!(!ex(server_packets::opcodes::EX_UI_SETTING));
}

/// `NewCharacterSuccess` is what the client builds its creation screen from: a
/// race turned off in `Custom/AllowedPlayerRaces.ini` isn't in it.
#[test]
fn the_creation_screen_is_offered_the_allowed_races_only() {
    let offered = |allowed: [bool; 7]| -> Vec<(i32, i32)> {
        let (mut world, ..) = test_world();
        let templates = data::player_template::CREATABLE_CLASSES
            .iter()
            .map(|(class_id, _, _)| data::player_template::PlayerTemplate {
                class_id: *class_id,
                ..Default::default()
            })
            .collect();
        world.data.player_templates =
            data::player_template::PlayerTemplateData::from_vec(templates).into();
        world.cfg.allowed_races = data::config::AllowedRacesConfig::with_allowed_for_test(allowed);
        let (out_tx, mut out_rx) = tokio::sync::mpsc::unbounded_channel();
        let session = lobby_session(1, out_tx, "bob", vec![]);
        world.clients.insert(1, ClientSession::InLobby(session));
        handle_new_character(&mut world, 1);
        let packet = out_rx.try_recv().unwrap();
        assert_eq!(packet[0], server_packets::opcodes::NEW_CHARACTER_SUCCESS);
        let int = |at: usize| i32::from_le_bytes(packet[at..at + 4].try_into().unwrap());
        // Per template: race, class, then six stats of three numbers and a 99.
        let entry = (packet.len() - 5) / int(1) as usize;
        (0..int(1) as usize)
            .map(|i| (int(5 + i * entry), int(9 + i * entry)))
            .collect()
    };

    assert_eq!(offered([true; 7]).len(), 13);
    let without = offered([true, true, true, true, true, false, false]);
    assert_eq!(without.len(), 9);
    assert!(without.iter().all(|(race, _)| *race < 5));
    assert!(
        without.contains(&(3, 49)),
        "the orc mystic is still offered"
    );
}

/// Reproduction: character creation must actually insert against the real
/// characters schema and report success (the "can't create" report).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn character_create_inserts_into_real_schema() {
    // The real schema, from the migrations.
    let test_db = migration::testing::migrated_db("create").await;
    let url = test_db.url.clone();

    let (db_tx, db_cmd_rx) = tokio::sync::mpsc::unbounded_channel();
    let (db_event_tx, db_event_rx) = std::sync::mpsc::channel();
    let db_handle = db::spawn(
        url,
        1,
        7,
        db::IdManagerBoot::dist(false),
        db::GroundItemBootConfig {
            save_dropped_item: false,
            clear_dropped_item_table: false,
            empty_dropped_item_table_after_load: false,
        },
        db_cmd_rx,
        crate::game_loop::channel::db_event_tx(db_event_tx),
    );

    let (link_tx, _link_rx) = tokio::sync::mpsc::unbounded_channel();
    let data = GameData {
        root: String::new(),
        experience: data::ExperienceData::empty().into(),
        player_templates: data::PlayerTemplateData::from_vec(vec![human_fighter_template()]).into(),
        skill_trees: data::SkillTreeData::empty().into(),
        sell_buff_data: data::sell_buff_data::SellBuffData::default().into(),
        beauty_shop: Default::default(),
        seed_of_destruction: Default::default(),
        pledge_skill_trees: data::PledgeSkillTreeData::empty().into(),
        stat_bonus: data::StatBonus::empty().into(),
        action_data: data::ActionData::empty().into(),
        item_data: data::ItemData::empty().into(),
        initial_equipment: data::InitialEquipmentData::empty().into(),
        initial_shortcuts: data::InitialShortcutData::empty().into(),
        skill_data: data::SkillData::empty().into(),
        npc_data: data::NpcData::empty().into(),
        cubic_data: data::CubicData::empty().into(),
        fishing_data: data::FishingData::empty().into(),
        pet_data: Default::default(),
        npc_ai_skills: Default::default(),
        spawn_data: data::SpawnData::empty().into(),
        hit_condition_bonus: data::HitConditionBonusData::default().into(),
        karma: data::KarmaLossData::empty().into(),
        enchant_hp_bonus: data::EnchantHpBonusData::empty().into(),
        ensoul: data::EnsoulData::empty().into(),
        elemental_items: Default::default(),
        mentor_coins: Default::default(),
        combination_items: Default::default(),
        alchemy: Default::default(),
        monster_book: Default::default(),
        arena_events: Default::default(),
        appearance: Default::default(),
        item_crystallization: Default::default(),
        clan_levels: data::clan_level_data::ClanLevelData::load_from(data::DIST_GAME).into(),
        clan_masteries: Default::default(),
        clan_shop: Default::default(),
        daily_missions: Default::default(),
        agathions: data::AgathionData::empty().into(),
        experience_loss: data::ExperienceLossData::empty().into(),
        map_region: data::MapRegionData::empty().into(),
        zone_data: data::ZoneData::empty().into(),
        door_data: data::DoorData::empty().into(),
        static_object_data: data::StaticObjectData::empty().into(),
        shuttles: Default::default(),
        fences: Default::default(),
        pet_skills: Default::default(),
        buy_lists: data::BuyListData::empty().into(),
        multisells: MultisellData::empty().into(),
        instance_templates: data::instance_data::InstanceData::empty().into(),
        item_auctions: data::item_auction_data::ItemAuctionData::empty().into(),
        scheme_buffer: data::SchemeBufferData::default().into(),
        hennas: data::HennaData::empty().into(),
        manor: data::manor_data::ManorData::empty().into(),
        recipes: data::RecipeData::empty().into(),
        routes: Default::default(),
        sayune: Default::default(),
        categories: data::CategoryData::empty().into(),
        class_list: data::class_list_data::ClassListData::load_from(data::DIST_GAME).into(),
        cursed_weapons: data::CursedWeaponData::empty().into(),
        four_sepulchers: data::FourSepulchersData::empty().into(),
        siege_towers: rustc_hash::FxHashMap::default().into(),
        flame_tower_zones: rustc_hash::FxHashMap::default().into(),
        siege_settings: Default::default(),
        siege_schedule: rustc_hash::FxHashMap::default().into(),
        residence_restart_points: rustc_hash::FxHashMap::default().into(),
        fort_siege: Default::default(),
        clan_halls: rustc_hash::FxHashMap::default().into(),
        castle_siege_guards: data::castle_siege_guards::CastleSiegeGuards::empty().into(),
        residence_functions: data::residence_function_data::ResidenceFunctionData::default().into(),
        teleporters: data::TeleporterData::empty().into(),
        transforms: data::TransformData::empty().into(),
        armor_sets: data::armor_set_data::ArmorSetData::empty().into(),
        enchant: data::EnchantData::for_test().into(),
        enchant_skill_groups: data::EnchantSkillGroups::empty().into(),
        variations: data::VariationData::empty().into(),
        options: data::OptionData::empty().into(),
        admin: data::AdminData::empty().into(),
        combat_caps: data::CombatCaps::default(),
        gm: data::GmSettings::default(),
        skill_check: data::SkillCheckSettings::default(),
        default_access_level: 0,
    };
    let mut world = crate::game_loop::testutils::new_world(link_tx, 7, 3, 0, data, db_tx);
    apply_dist_general_config(&mut world);
    // As in `test_world`: fixtures drive a whole interaction from one tick.
    world.cfg.flood_protector = data::config::FloodProtectorsConfig::disabled();

    let (out_tx, _out_rx) = tokio::sync::mpsc::unbounded_channel();
    let account = format!("acct{}", std::process::id());
    let s = lobby_session(1, out_tx, &account, vec![]);
    world.clients.insert(1, ClientSession::InLobby(s));

    let name = format!("Tc{}", std::process::id() % 100000);
    handle_character_create(&mut world, 1, &character_create_body(&name, 0));

    // The DB thread pushes its boot-time loads first (id block, clans, mail,
    // …). That list grows with every milestone — enumerating it here
    // rotted more than once — so instead skip everything that is not an event
    // this test asserts on. A create that never answers still fails via the
    // recv timeout.
    let next_event = || loop {
        match db_event_rx.recv_timeout(Duration::from_secs(5)).unwrap() {
            crate::game_loop::channel::GameEvent::Db(
                e @ (DbEvent::CharacterCreated { .. } | DbEvent::CharactersLoaded { .. }),
            ) => return e,
            _ => continue,
        }
    };
    // The DB thread sends the reloaded list, then reports the insert.
    match next_event() {
        DbEvent::CharactersLoaded { chars, .. } => {
            assert_eq!(chars.len(), 1);
            assert_eq!(chars[0].name, name);
            assert_eq!(chars[0].class_id, 0);
            assert_eq!(chars[0].x, -71338);
        }
        _ => panic!("expected CharactersLoaded"),
    }
    match next_event() {
        DbEvent::CharacterCreated { result, .. } => {
            assert_eq!(
                result,
                db::CreateResult::Ok,
                "character insert failed against real schema"
            );
        }
        _ => panic!("expected CharacterCreated"),
    }

    // Clean up the copied database.
    world.db.send(db::DbCommand::Shutdown).ok();
    tokio::task::spawn_blocking(move || db_handle.join())
        .await
        .unwrap()
        .ok();
    test_db.remove().await;
}

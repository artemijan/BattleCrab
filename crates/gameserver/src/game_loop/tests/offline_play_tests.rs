//! Offline play (`OfflinePlay` voiced command, `Player.startOfflinePlay`,
//! `OfflinePlayTable`), and the `DisconnectAfterDeath` corpse clock its
//! `OfflinePlayLogoutOnDeath` rides on.

use super::*;
use crate::enums::ChatType;
use crate::game_loop::automation::{offline_play, play, use_items};
use crate::game_loop::social::chat;
use crate::model::OfflinePlay;
use crate::model::components::player::{AutoUseSettings, PlayerCorpse};
use crate::network::server_packets::sm_ids;
use crate::scheduler::ScheduledTask;

fn enable(world: &mut World) {
    let cfg = &mut world.cfg.offline_play;
    cfg.enable_command = true;
    cfg.restore_offliners = true;
    cfg.set_name_color = true;
    cfg.name_color = 0x0080_8080;
}

fn say(world: &mut World, text: &str) {
    chat::handle_say2(
        world,
        1,
        &say2_body(text, ChatType::General.client_id(), None),
    );
}

fn texts(pkts: &[Vec<u8>]) -> Vec<String> {
    pkts.iter().filter_map(|p| system_message_text(p)).collect()
}

fn answer(world: &mut World, yes: bool) {
    on_packet(
        world,
        1,
        [
            vec![cop::DLG_ANSWER],
            dlg_answer_body(server_packets::S1_3_MESSAGE_ID, i32::from(yes), 0),
        ]
        .concat(),
    );
}

fn offline_play_of(world: &World, oid: i32) -> Option<OfflinePlay> {
    offline_play::offline_play(world, oid)
}

/// The command is registered only with `EnableOfflinePlayCommand`, refuses
/// without auto play, and otherwise asks before anything happens.
#[test]
fn the_command_needs_auto_play_and_asks_first() {
    let (mut world, ..) = test_world();
    let mut rx = ingame_player(&mut world, 1, 5001, 100, 200, 0);
    let mut other = ingame_player(&mut world, 2, 5002, 150, 200, 0);
    drain(&mut rx);
    drain(&mut other);

    // Off: no handler, the line is said aloud.
    say(&mut world, ".offlineplay");
    assert!(
        drain(&mut other)
            .iter()
            .any(|p| p[0] == server_packets::opcodes::SAY2)
    );

    enable(&mut world);
    say(&mut world, ".offlineplay");
    let out = drain(&mut rx);
    assert!(texts(&out).contains(&"You need to enable auto play before exiting.".to_string()));
    assert!(
        out.iter()
            .any(|p| is_ex(p, server_packets::opcodes::EX_SHOW_SCREEN_MESSAGE))
    );
    assert!(
        !out.iter()
            .any(|p| p[0] == server_packets::opcodes::CONFIRM_DLG)
    );

    play::start_auto_play(&mut world, 5001);
    say(&mut world, ".offlineplay");
    let dlg = drain(&mut rx)
        .into_iter()
        .find(|p| p[0] == server_packets::opcodes::CONFIRM_DLG)
        .expect("the confirmation");
    assert_eq!(
        i32::from_le_bytes([dlg[1], dlg[2], dlg[3], dlg[4]]),
        server_packets::S1_3_MESSAGE_ID
    );
    assert_eq!(offline_play_of(&world, 5001), None, "asking is not leaving");

    // "No" uses the dialog up.
    answer(&mut world, false);
    answer(&mut world, true);
    assert_eq!(offline_play_of(&world, 5001), None);
}

/// "Yes" detaches the client and leaves the player in the world, auto
/// playing, recoloured, with its settings stored. The socket closing then
/// tells the login server and keeps the player and its session.
#[test]
fn yes_detaches_the_client_and_the_player_plays_on() {
    let (mut world, _db_tx, mut db_rx, mut link_rx) = test_world();
    enable(&mut world);
    let mut rx = ingame_player(&mut world, 1, 5001, 100, 200, 0);
    world.login.accounts_in_gameserver.insert("bob".into(), 1);
    play::start_auto_play(&mut world, 5001);
    use_items::add_auto_skill(&mut world, 5001, 3);
    use_items::set_auto_potion_item(&mut world, 5001, 1060);
    drain(&mut rx);
    drain_db(&mut db_rx);

    say(&mut world, ".offlineplay");
    answer(&mut world, true);

    let out = drain(&mut rx);
    assert!(
        out.iter()
            .any(|p| p[0] == server_packets::opcodes::LOG_OUT_OK),
        "the client is told to leave"
    );
    assert_eq!(offline_play_of(&world, 5001), Some(OfflinePlay::Detached));
    assert_eq!(
        world
            .objects
            .get_component::<Player>(&5001)
            .unwrap()
            .name_color,
        0x0080_8080
    );
    let stored = drain_db(&mut db_rx)
        .into_iter()
        .find_map(|c| match c {
            db::DbCommand::StoreOfflinePlay {
                char_id: 5001,
                entries,
            } => Some(entries),
            _ => None,
        })
        .expect("the settings are stored");
    assert_eq!(
        stored,
        vec![(3, 3), (5, 1060)],
        "the skill, then the potion"
    );

    on_disconnect(&mut world, 1);
    assert!(world.clients.contains_key(&1), "the detached session stays");
    assert!(world.objects.has_component::<Player>(&5001));
    assert!(
        drain_rx(&mut link_rx)
            .iter()
            .any(|c| matches!(c, LoginLinkCommand::PlayerLogout { .. }))
    );
    play::tick(&mut world);
    assert!(play::settings(&world, 5001).active, "auto play goes on");
    use_items::tick(&mut world);
    assert!(world.auto_use_players.contains(&5001), "and auto use");

    // Auto play stopping drops the stored rows.
    play::stop_auto_play(&mut world, 5001);
    assert!(
        drain_db(&mut db_rx)
            .iter()
            .any(|c| matches!(c, db::DbCommand::RemoveOfflinePlay { char_id: 5001 }))
    );
}

/// Selecting the character again takes the offline player out of the world
/// first, its rows with it.
#[test]
fn selecting_the_character_removes_the_offline_player() {
    let (mut world, _db_tx, mut db_rx, _link_rx) = test_world();
    enable(&mut world);
    let _rx = ingame_player(&mut world, 1, 5001, 100, 200, 0);
    play::start_auto_play(&mut world, 5001);
    offline_play::start_offline_play(&mut world, 1, 5001);
    drain_db(&mut db_rx);

    let evicted = offline_play::evict_on_select(&mut world, 5001);
    assert_eq!(evicted, Some((false, Some("127.0.0.1".to_string()))));
    assert!(!world.objects.has_component::<Player>(&5001));
    assert!(!world.clients.contains_key(&1));
    let cmds = drain_db(&mut db_rx);
    assert!(
        cmds.iter()
            .any(|c| matches!(c, db::DbCommand::RemoveOfflinePlay { char_id: 5001 }))
    );
    assert!(
        cmds.iter()
            .any(|c| matches!(c, db::DbCommand::StorePlayer { .. })),
        "it is stored on the way out"
    );
}

/// The per-IP cap counts offline players, refuses past it naming the cap, and
/// frees a slot on any login from the address.
#[test]
fn the_per_ip_cap_counts_offline_players() {
    let (mut world, ..) = test_world();
    enable(&mut world);
    world.cfg.dualbox.max_offline_play_per_ip = 1;
    let _a = ingame_player(&mut world, 1, 5001, 100, 200, 0);
    let mut b = ingame_player(&mut world, 2, 5002, 100, 200, 0);
    offline_play::start_offline_play(&mut world, 1, 5001);
    assert_eq!(offline_play_of(&world, 5001), Some(OfflinePlay::Detached));
    drain(&mut b);

    offline_play::start_offline_play(&mut world, 2, 5002);
    assert_eq!(offline_play_of(&world, 5002), None);
    assert!(texts(&drain(&mut b)).contains(&"Only 1 offline players allowed per IP.".to_string()));

    let _c = ingame_player(&mut world, 3, 5003, 100, 200, 0);
    offline_play::on_enter_world(&mut world, 3);
    offline_play::start_offline_play(&mut world, 2, 5002);
    assert_eq!(offline_play_of(&world, 5002), Some(OfflinePlay::Detached));
}

/// The boot restore brings the player back with no client, its settings
/// written straight into the lists, auto playing and auto using; with
/// `AssistLeader` the stored party is rebuilt, its leader unlinked as in
/// Java, and the group rows cleared.
#[test]
fn stored_players_come_back_at_boot() {
    let (mut world, _db_tx, mut db_rx, _link_rx) = test_world();
    enable(&mut world);
    world.cfg.auto_play.assist_leader = true;
    let mut leader = dummy_char(5001, "Leader");
    leader.x = 100;
    let mut member = dummy_char(5002, "Member");
    member.x = 120;

    offline_play::restore_offline_players(
        &mut world,
        vec![
            db::OfflinePlayRow {
                char: leader,
                entries: vec![(0, 1835), (3, 3), (3, 3), (4, 2), (5, 1060)],
            },
            db::OfflinePlayRow {
                char: member,
                entries: vec![(1, 728)],
            },
        ],
        vec![(5001, vec![(5002, 1)])],
    );

    assert_eq!(offline_play_of(&world, 5001), Some(OfflinePlay::Restored));
    let cid =
        crate::game_loop::helpers::client_for_player(&world, 5001).expect("a clientless session");
    assert!(cid > u32::MAX / 2);
    let s = world
        .objects
        .get_component::<AutoUseSettings>(&5001)
        .unwrap()
        .clone();
    assert_eq!(s.skills, vec![3, 3], "the skill list keeps both");
    assert_eq!(s.actions, vec![2]);
    assert_eq!(s.potion_item, 1060);
    assert_eq!(
        world
            .objects
            .get_component::<Player>(&5001)
            .unwrap()
            .auto_shots,
        vec![1835]
    );
    assert!(play::settings(&world, 5001).active);
    assert!(world.auto_use_players.contains(&5001));
    assert_ne!(
        world
            .objects
            .get_component::<Player>(&5001)
            .unwrap()
            .name_color,
        0x0080_8080,
        "the restore colours on the shops' switch, off here"
    );

    let party = |oid| {
        world
            .objects
            .get_component::<crate::model::components::social::PartyRef>(&oid)
            .map(|r| r.0)
    };
    assert!(party(5002).is_some(), "the member joined");
    assert_eq!(party(5001), None, "the leader has no link to it");
    assert!(
        drain_db(&mut db_rx)
            .iter()
            .any(|c| matches!(c, db::DbCommand::ClearOfflinePlayGroups))
    );

    // Off: nothing comes back.
    let (mut world, ..) = test_world();
    offline_play::restore_offline_players(
        &mut world,
        vec![db::OfflinePlayRow {
            char: dummy_char(5003, "NotComing"),
            entries: vec![],
        }],
        vec![],
    );
    assert!(!world.objects.has_component::<Player>(&5003));
}

/// `DisconnectAfterDeath`: the hour's clock on death, cleared on revive; run
/// out, the player is disconnected with "60 min. have passed…".
#[test]
fn disconnect_after_death_runs_the_corpse_clock() {
    let (mut world, ..) = test_world();
    world.cfg.character.disconnect_after_death = true;
    let mut rx = ingame_player(&mut world, 1, 5001, 100, 200, 0);
    drain(&mut rx);

    crate::game_loop::combat::death::player_do_die(&mut world, 5001, 0);
    let clock = drain(&mut rx)
        .into_iter()
        .find(|p| is_ex(p, server_packets::opcodes::EX_FIELD_DIE_LIMIT_TIME))
        .expect("the client's clock");
    assert_eq!(i32::from_le_bytes(clock[3..7].try_into().unwrap()), 3600);
    let due = world
        .scheduler
        .pending_for_test()
        .into_iter()
        .find_map(|(at, t)| matches!(t, ScheduledTask::PlayerDecay { .. }).then_some(at))
        .unwrap();
    assert_eq!(due, world.tick + 36_000);

    crate::game_loop::death::do_revive(&mut world, 5001);
    assert!(!world.objects.has_component::<PlayerCorpse>(&5001));
    let cleared = drain(&mut rx)
        .into_iter()
        .find(|p| is_ex(p, server_packets::opcodes::EX_FIELD_DIE_LIMIT_TIME))
        .expect("the clock cleared");
    assert_eq!(i32::from_le_bytes(cleared[3..7].try_into().unwrap()), 0);

    crate::game_loop::combat::death::player_do_die(&mut world, 5001, 0);
    let seq = world
        .objects
        .get_component::<PlayerCorpse>(&5001)
        .unwrap()
        .0;
    drain(&mut rx);
    crate::game_loop::death::handle_player_decay(&mut world, 5001, seq);
    assert!(!world.clients.contains_key(&1));
    assert!(!world.objects.has_component::<Player>(&5001));
    assert!(
        ids_after_opcode(&drain(&mut rx), server_packets::opcodes::SYSTEM_MESSAGE).contains(
            &sm_ids::SIXTY_MIN_HAVE_PASSED_AFTER_THE_DEATH_OF_YOUR_CHARACTER_SO_YOU_WERE_DISCONNECTED_FROM_THE_GAME
        )
    );
}

/// `OfflinePlayLogoutOnDeath` shortens an offline player's clock to ten
/// seconds, and only where a clock runs at all.
#[test]
fn an_offline_player_corpse_leaves_after_ten_seconds() {
    let (mut world, ..) = test_world();
    enable(&mut world);
    let _rx = ingame_player(&mut world, 1, 5001, 100, 200, 0);
    play::start_auto_play(&mut world, 5001);
    offline_play::start_offline_play(&mut world, 1, 5001);

    crate::game_loop::combat::death::player_do_die(&mut world, 5001, 0);
    assert!(
        !world.objects.has_component::<PlayerCorpse>(&5001),
        "DisconnectAfterDeath off and no timed zone: no clock"
    );
    crate::game_loop::death::do_revive(&mut world, 5001);

    world.cfg.character.disconnect_after_death = true;
    crate::game_loop::combat::death::player_do_die(&mut world, 5001, 0);
    let due = world
        .scheduler
        .pending_for_test()
        .into_iter()
        .find_map(|(at, t)| matches!(t, ScheduledTask::PlayerDecay { .. }).then_some(at))
        .unwrap();
    assert_eq!(due, world.tick + 100);
}

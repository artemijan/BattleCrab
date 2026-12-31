use super::lobby_tests::restarted;
use super::*;

use crate::game_loop::moderation::punishment;
use crate::game_loop::scheduler::ScheduledTask;
use data::model::punishment::{
    self as punishment_models, PunishmentAffect as Affect, PunishmentType,
};
use data::spawn_data::{Territory, ZoneForm};
use data::zone_data::{Zone, ZoneKind};
use db::DbCommand;

const JAIL_IN: (i32, i32) = (-114_356, -249_645);
const JAIL_OUT: (i32, i32) = (17836, 170_178);

/// Jail teleports scatter: the arrival lands within `MaxOffsetOnTeleport` of
/// the cell, not on it.
fn assert_near_jail(world: &World, oid: i32) {
    assert_near(world, oid, JAIL_IN);
}

fn assert_near(world: &World, oid: i32, (cx, cy): (i32, i32)) {
    let (x, y) = pos(world, oid);
    let offset = world.cfg.character.teleport_offset();
    assert!(
        (x - cx).abs() <= offset && (y - cy).abs() <= offset,
        "expected to land within {offset} of {:?}, got ({x}, {y})",
        (cx, cy)
    );
}

const JAIL_TELEPORT_TICKS: u64 = 2 * crate::game_loop::time::TICKS_PER_SECOND;

/// Not `insert_zone`: that one ends at z -1000, and the prison lies at -2984.
fn add_jail_zone(world: &mut World) {
    let (x, y) = JAIL_IN;
    world.data.zone_data.insert(Zone {
        id: 0,
        name: "test_jail".into(),
        sayune_map_id: -1,
        ..test_zone(
            ZoneKind::Jail,
            Territory {
                form: ZoneForm::Cuboid {
                    x1: x - 2000,
                    x2: x + 2000,
                    y1: y - 2000,
                    y2: y + 2000,
                },
                min_z: -4000,
                max_z: 0,
            },
        )
    });
}

fn store_punishment_cmds(cmds: &[DbCommand]) -> usize {
    cmds.iter()
        .filter(|c| matches!(c, DbCommand::StorePunishment { .. }))
        .count()
}

fn is_jailed_on_record(world: &World) -> bool {
    world
        .punishments
        .has_punishment("3001", Affect::Character, PunishmentType::Jail)
}

#[test]
fn a_jailing_from_the_sentence_to_the_release() {
    let (mut world, _tx, mut db_rx, _link) = test_world();
    let _rx = ingame_player(&mut world, 1, 3001, 50_000, 50_000, -3000);
    let jail =
        |world: &mut World| punishment::jail_character(world, 3001, 0, "r".into(), "gm".into());

    assert!(jail(&mut world));
    assert!(world.player(3001).jailed);
    assert_eq!(pos(&world, 3001), (50_000, 50_000), "not ported yet");
    assert!(!jail(&mut world), "a second time");
    advance_ticks(&mut world, JAIL_TELEPORT_TICKS);
    assert_near_jail(&world, 3001);
    assert!(is_jailed_on_record(&world));
    let cmds = drain_db(&mut db_rx);
    assert_eq!(store_punishment_cmds(&cmds), 1, "one StorePunishment sent");
    assert!(cmds.iter().any(|c| matches!(
        c,
        DbCommand::StorePunishment { key, affect, ptype, .. }
            if key == "3001" && affect == "CHARACTER" && ptype == "JAIL"
    )));

    assert!(punishment::unjail_character(&mut world, 3001));
    assert!(!world.player(3001).jailed);
    advance_ticks(&mut world, JAIL_TELEPORT_TICKS);
    assert_near(&world, 3001, JAIL_OUT);
    assert!(!is_jailed_on_record(&world));
    assert!(
        drain_db(&mut db_rx)
            .iter()
            .any(|c| matches!(c, DbCommand::ExpirePunishment { .. })),
        "ExpirePunishment sent on release"
    );
    assert!(
        !punishment::unjail_character(&mut world, 3001),
        "not jailed"
    );
}

#[test]
fn a_timed_jail_expires_and_releases_the_player() {
    let (mut world, _tx, mut db_rx, _link) = test_world();
    let _out = ingame_player(&mut world, 1, 3001, 50_000, 50_000, -3000);

    punishment::jail_character(&mut world, 3001, 1, "r".into(), "gm".into());
    assert!(world.player(3001).jailed);
    drain_db(&mut db_rx);

    advance_ticks(&mut world, 700);

    assert!(!world.player(3001).jailed);
    assert_near(&world, 3001, JAIL_OUT);
    assert!(!is_jailed_on_record(&world));
    assert!(
        drain_db(&mut db_rx)
            .iter()
            .any(|c| matches!(c, DbCommand::ExpirePunishment { .. }))
    );
}

#[test]
fn keep_in_teleports_a_wanderer_back_but_leaves_an_inmate() {
    let (mut world, _tx, _rx, _link) = test_world();
    add_jail_zone(&mut world);
    // Inside the zone, but further from its middle than a return may land.
    let inside = (JAIL_IN.0 + 1500, JAIL_IN.1);
    let mut out = ingame_player(&mut world, 1, 3001, inside.0, inside.1, -2984);
    world.player_mut(3001).jailed = true;
    drain(&mut out);

    punishment::enforce_jail_keep_in(&mut world, 3001, true);
    advance_ticks(&mut world, JAIL_TELEPORT_TICKS);
    assert_eq!(pos(&world, 3001), inside);
    commons::assert_empty!(texts(&drain(&mut out)));

    {
        let p = world.position_mut(3001);
        p.x = 50_000;
        p.y = 50_000;
    }
    punishment::enforce_jail_keep_in(&mut world, 3001, true);
    assert_eq!(texts(&drain(&mut out)).len(), 1, "told at once");
    advance_ticks(&mut world, JAIL_TELEPORT_TICKS - 1);
    assert_eq!(pos(&world, 3001), (50_000, 50_000), "not before 2 s");
    advance_ticks(&mut world, 1);
    assert_near_jail(&world, 3001);
}

#[test]
fn keep_in_ignores_a_free_player() {
    let (mut world, _tx, _rx, _link) = test_world();
    add_jail_zone(&mut world);
    let mut out = ingame_player(&mut world, 1, 3001, 50_000, 50_000, -3000);
    drain(&mut out);
    punishment::enforce_jail_keep_in(&mut world, 3001, true);
    advance_ticks(&mut world, JAIL_TELEPORT_TICKS);
    assert_eq!(pos(&world, 3001), (50_000, 50_000));
    commons::assert_empty!(texts(&drain(&mut out)));
}

#[test]
fn boot_load_registers_and_re_arms_a_timed_jail() {
    let (mut world, _tx, _rx, _link) = test_world();
    let now = commons::util::now_millis();
    let task = punishment_models::Punishment {
        id: 7,
        key: "3001".into(),
        affect: Affect::Character,
        ptype: PunishmentType::Jail,
        expiration: now + 60_000,
        reason: "r".into(),
        punished_by: "gm".into(),
    };
    punishment::on_loaded(&mut world, 8, vec![task]);

    assert!(is_jailed_on_record(&world));
    assert_eq!(world.punishments.next_id, 8);
    assert!(
        world
            .scheduler
            .pending_tasks_for_test()
            .iter()
            .any(|t| matches!(t, ScheduledTask::PunishmentExpire { punishment_id: 7 }))
    );
}

#[test]
fn on_enter_world_reapplies_jail_to_a_returning_inmate() {
    let (mut world, _tx, _rx, _link) = test_world();
    add_jail_zone(&mut world);
    let now = commons::util::now_millis();
    punishment::on_loaded(
        &mut world,
        1,
        vec![punishment_models::Punishment {
            id: 1,
            key: "3001".into(),
            affect: Affect::Character,
            ptype: PunishmentType::Jail,
            expiration: now + 3_600_000,
            reason: "r".into(),
            punished_by: "gm".into(),
        }],
    );
    let _out = ingame_player(&mut world, 1, 3001, 50_000, 50_000, -3000);

    punishment::on_enter_world(&mut world, 1, 3001);
    assert!(world.player(3001).jailed);
    advance_ticks(&mut world, JAIL_TELEPORT_TICKS);
    assert_near_jail(&world, 3001);
}

use data::model::components::social::PendingRequest;

fn ban(world: &mut World, key: &str, affect: Affect, ptype: PunishmentType) -> bool {
    punishment::start_punishment(
        world,
        key.to_string(),
        affect,
        ptype,
        0,
        "test".into(),
        "gm".into(),
    )
}

#[test]
fn start_punishment_guards_duplicates_and_stop_lifts() {
    let (mut world, _tx, _rx, _link) = test_world();
    assert!(ban(
        &mut world,
        "acc1",
        Affect::Account,
        PunishmentType::Ban
    ));
    assert!(!ban(
        &mut world,
        "acc1",
        Affect::Account,
        PunishmentType::Ban
    ));
    assert!(
        world
            .punishments
            .has_punishment("acc1", Affect::Account, PunishmentType::Ban)
    );
    assert!(punishment::stop_punishment(
        &mut world,
        "acc1",
        Affect::Account,
        PunishmentType::Ban
    ));
    assert!(
        !world
            .punishments
            .has_punishment("acc1", Affect::Account, PunishmentType::Ban)
    );
}

#[test]
fn ban_disconnects_the_online_player_and_flags_them() {
    let (mut world, _tx, _rx, _link) = test_world();
    let _out = ingame_player(&mut world, 1, 3001, 0, 0, 0);

    ban(&mut world, "3001", Affect::Character, PunishmentType::Ban);

    assert!(world.clients.get(&1).is_none(), "session dropped");
    assert!(
        !world.objects.has_component::<Player>(&3001),
        "player despawned"
    );
    assert!(punishment::is_banned(&world, 3001, "acc", "1.2.3.4", None));
}

#[test]
fn character_select_refuses_a_banned_character() {
    let (mut world, mut out_rx) = restarted(dummy_char(5001, "P5001"));

    ban(&mut world, "5001", Affect::Character, PunishmentType::Ban);

    select_unchanged(&mut world, 1, 0);

    assert_eq!(
        out_rx.try_recv().ok(),
        Some(server_packets::server_close().into())
    );
    assert!(
        out_rx.try_recv().is_err(),
        "no CharSelected for a banned character"
    );
    assert!(world.clients.get(&1).is_none(), "connection closed");
}

#[test]
fn chat_ban_blocks_chat_but_a_dot_command_slips_through() {
    let (mut world, _tx, _rx, _link) = test_world();
    let mut a_rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let mut b_rx = ingame_player(&mut world, 2, 3002, 500, 0, 0);
    ban(
        &mut world,
        "3001",
        Affect::Character,
        PunishmentType::ChatBan,
    );
    assert!(punishment::is_chat_banned(&world, 3001));
    drain(&mut a_rx);
    drain(&mut b_rx);

    send(&mut world, 1, cop::SAY2, say2_body("hello", 0, None));
    assert!(drain(&mut b_rx).is_empty(), "chat-banned speech is blocked");

    send(&mut world, 1, cop::SAY2, say2_body(".hi", 0, None));
    assert!(
        !drain(&mut b_rx).is_empty(),
        "a dot command is not chat-blocked"
    );

    assert!(punishment::stop_punishment(
        &mut world,
        "3001",
        Affect::Character,
        PunishmentType::ChatBan
    ));
    assert!(!punishment::is_chat_banned(&world, 3001));
    drain(&mut a_rx);
    send(&mut world, 1, cop::SAY2, say2_body("free now", 0, None));
    assert!(!drain(&mut b_rx).is_empty(), "speech works after unban");
}

#[test]
fn party_ban_blocks_a_banned_requestor_and_a_banned_target() {
    let cases = [
        (3001, "a party-banned requestor cannot invite"),
        (3002, "a party-banned target cannot be invited"),
    ];
    for (banned, label) in cases {
        let (mut world, _tx, _rx, _link) = test_world();
        let _a = ingame_player(&mut world, 1, 3001, 0, 0, 0);
        let _b = ingame_player(&mut world, 2, 3002, 100, 0, 0);
        ban(
            &mut world,
            &banned.to_string(),
            Affect::Character,
            PunishmentType::PartyBan,
        );
        assert!(punishment::is_party_banned(&world, banned), "{label}");

        let invite = join_party_body("P3002", 0);
        crate::game_loop::party::handle_request_join_party(&mut world, 1, &invite);
        assert!(
            !world.objects.has_component::<PendingRequest>(&3002),
            "{label}"
        );
    }
}

#[test]
fn illegal_action_kick_fires_after_the_five_second_delay() {
    let (mut world, _tx, _db_rx, _link) = test_world();
    let mut rx = ingame_player(&mut world, 1, 3001, 50_000, 50_000, -3000);
    drain(&mut rx);

    punishment::handle_illegal_player_action(
        &mut world,
        3001,
        "test kick",
        punishment_models::IllegalActionPunishment::Kick,
    );
    assert!(!drain(&mut rx).is_empty(), "the warning line is immediate");
    assert!(
        world.clients.contains_key(&1),
        "still connected at call time"
    );
    advance_ticks(&mut world, 51);
    assert!(
        !world.clients.contains_key(&1),
        "kicked when the task fires"
    );
}

#[test]
fn illegal_action_jail_books_a_timed_jail_punishment() {
    let (mut world, _tx, _db_rx, _link) = test_world();
    add_jail_zone(&mut world);
    let _rx = ingame_player(&mut world, 1, 3001, 50_000, 50_000, -3000);
    world.cfg.general.default_punish_param = 60;

    punishment::handle_illegal_player_action(
        &mut world,
        3001,
        "test jail",
        punishment_models::IllegalActionPunishment::Jail,
    );
    assert!(
        !world.player(3001).jailed,
        "not jailed until the task fires"
    );
    advance_ticks(&mut world, 51);
    assert!(world.player(3001).jailed);
    advance_ticks(&mut world, 20);
    assert_near_jail(&world, 3001);
    assert!(is_jailed_on_record(&world));
}

#[test]
fn illegal_action_kickban_drops_access_bans_and_disconnects() {
    let (mut world, _tx, mut db_rx, link_rx) = test_world();
    let _rx = ingame_player(&mut world, 1, 3001, 50_000, 50_000, -3000);
    drain_db(&mut db_rx);
    // A long ban: with one second, a loaded machine could expire it inside the
    // same advance, before the assert reads it.
    world.cfg.general.default_punish_param = 3600;

    punishment::handle_illegal_player_action(
        &mut world,
        3001,
        "test kickban",
        punishment_models::IllegalActionPunishment::KickBan,
    );
    assert_eq!(world.player(3001).access_level, -1);
    assert!(saved_access_levels(&mut db_rx).contains(&(3001, -1)));
    let mut link_rx = link_rx;
    assert!(matches!(
        link_rx.try_recv(),
        Ok(network::loginlink::LoginLinkCommand::SetAccountAccessLevel { level: -1, .. })
    ));

    advance_ticks(&mut world, 51);
    assert!(
        world
            .punishments
            .has_punishment("3001", Affect::Character, PunishmentType::Ban)
    );
    assert!(!world.clients.contains_key(&1), "kicked with the ban");
}

#[test]
fn illegal_action_spares_a_gm_from_the_punishment() {
    let (mut world, _tx, _db_rx, _link) = admin_world();
    let _rx = ingame_player_access(&mut world, 1, 3001, 70);

    punishment::handle_illegal_player_action(
        &mut world,
        3001,
        "gm tripped a guard",
        punishment_models::IllegalActionPunishment::Kick,
    );
    advance_ticks(&mut world, 51);
    assert!(
        world.clients.contains_key(&1),
        "the audit record is written but a GM is never punished"
    );
}

#[test]
fn destroy_item_negative_count_trips_the_default_punish() {
    let (mut world, _tx, _db_rx, _link) = test_world();
    let _rx = ingame_player(&mut world, 1, 3001, 50_000, 50_000, -3000);

    let mut body = Vec::new();
    body.extend_from_slice(&999_i32.to_le_bytes());
    body.extend_from_slice(&(-5_i64).to_le_bytes());
    items::handle_request_destroy_item(&mut world, 1, &body);

    assert!(world.clients.contains_key(&1));
    advance_ticks(&mut world, 51);
    assert!(
        !world.clients.contains_key(&1),
        "kicked for the exploit probe"
    );
}

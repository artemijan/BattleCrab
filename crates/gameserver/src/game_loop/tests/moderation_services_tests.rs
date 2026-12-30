//! Small services: bot reports, petitions, punishments, the scheme buffer's
//! table, the server restart, and the action id of a summon's cast.

use super::petition_tests::petition_body;
use super::*;

use crate::game_loop::moderation::{bot_report, petition, punishment};
use crate::game_loop::upkeep::restart;
use data::config::bot_report::BotReportConfig;
use data::model::components::combat::TargetRef;
use data::model::punishment::{Punishment, PunishmentAffect, PunishmentManager, PunishmentType};
use network::server_packets::{SmParam, sm_ids};

// --- ActionData / MagicSkillUse ---------------------------------------------

/// `MagicSkillUse` ends with `actionId >= 0 ? 1 : 0` and the id: a summon's
/// cast names the action-bar button, anyone else writes `0, 0`.
#[test]
fn magic_skill_use_writes_the_summon_action_id() {
    let with = server_packets::magic_skill_use_with_action(
        (1, 0, 0, 0),
        (2, 0, 0, 0),
        4001,
        1,
        500,
        0,
        -1,
        1011,
        None,
    );
    assert_eq!(&with[with.len() - 8..], &[1, 0, 0, 0, 0xF3, 0x03, 0, 0]);
    let without =
        server_packets::magic_skill_use_raw((1, 0, 0, 0), (2, 0, 0, 0), 4001, 1, 500, 0, None);
    assert_eq!(&without[without.len() - 8..], &[0; 8]);
    assert_eq!(with.len(), without.len());
}

/// `ActionData.getSkillActionId`: the `PetSkillUse`/`ServitorSkillUse` rows
/// map their skill (the `option`) back to the action; anything else is -1.
#[test]
fn action_data_maps_a_summon_skill_back_to_its_action() {
    let mut data = data::action_data::ActionData::empty();
    data.insert_row_for_test(1011, "ServitorSkillUse", 4001);
    data.insert_row_for_test(1201, "PetSkillUse", 4002);
    data.insert_row_for_test(10, "PrivateStore", 4003);
    assert_eq!(data.skill_action_id(4001), 1011);
    assert_eq!(data.skill_action_id(4002), 1201);
    assert_eq!(data.skill_action_id(4003), -1, "not a summon skill row");
    assert_eq!(data.skill_action_id(9999), -1);
}

// --- BotReportTable ------------------------------------------------------------

fn report_world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = test_world();
    world.cfg.bot_report = BotReportConfig {
        enabled: true,
        reset_hour: (0, 0),
        report_delay_millis: 30 * 60_000,
        allow_reports_from_same_clan_members: false,
        punishments: Vec::new(),
    };
    let rx = ingame_player(&mut world, 1, 6001, 0, 0, 0);
    let _bot_rx = ingame_player(&mut world, 2, 6002, 50, 0, 0);
    if let Some(p) = world.objects.get_component_mut::<Player>(&6002) {
        p.exp = 100_000;
    }
    world.objects.add_components(&6001, TargetRef(Some(6002)));
    (world, rx)
}

/// J, fixed: Java never calls `setStartingExp`, so its "has not acquired any
/// XP after connecting" test compared against 0. The exp at entering the
/// world is the snapshot now: unchanged → refused, gained → reportable.
#[test]
fn a_target_without_exp_since_entering_cannot_be_reported() {
    let (mut world, _rx) = report_world();
    bot_report::on_enter_world(&mut world, 6002);
    assert!(
        !bot_report::report_bot(&mut world, 1, 6001),
        "100k exp, all of it from before this session"
    );
    world.player_mut(6002).exp += 1;
    assert!(bot_report::report_bot(&mut world, 1, 6001));
}

/// Java tests `isInOlympiadMode()` only: a character waiting in the Olympiad
/// queue can be reported.
#[test]
fn an_olympiad_registrant_can_be_reported() {
    let (mut world, _rx) = report_world();
    world.olympiad.non_class_registers.insert(6002);
    assert!(bot_report::report_bot(&mut world, 1, 6001));
}

/// J, fixed: the cooldown message names the minutes *left*, not the minutes
/// since the last report.
#[test]
fn the_report_cooldown_names_the_minutes_left() {
    let (mut world, mut rx) = report_world();
    assert!(bot_report::report_bot(&mut world, 1, 6001));
    let _third = ingame_player(&mut world, 3, 6003, 60, 0, 0);
    world.player_mut(6003).exp = 5;
    world.objects.add_components(&6001, TargetRef(Some(6003)));
    // The per-address cooldown answers first; clear it so the reporter's own
    // cooldown is what refuses. Ten and a half minutes ago: 19 whole minutes
    // left of the 30.
    world.bot_reports.ip_registry.clear();
    world
        .bot_reports
        .reporters
        .get_mut(&6001)
        .unwrap()
        .last_report = commons::util::now_millis() - 10 * 60_000 - 30_000;
    drain(&mut rx);
    assert!(!bot_report::report_bot(&mut world, 1, 6001));
    let expected = server_packets::system_message_with(
        sm_ids::YOU_CAN_MAKE_ANOTHER_REPORT_IN_S1_MIN_YOU_HAVE_S2_POINT_S_REMAINING_ON_THIS_ACCOUNT,
        &[
            SmParam::Int(19),
            SmParam::Int(bot_report::DAILY_POINTS as i32 - 1),
        ],
    );
    assert!(drain(&mut rx).contains(&expected));
}

// --- PetitionManager -------------------------------------------------------------

/// `isGmOnline(false)`: a GM hidden from the GM list does not count, so the
/// petition is refused as if no GM were on.
#[test]
fn a_hidden_gm_does_not_open_the_petition_desk() {
    let (mut world, ..) = admin_world();
    let _p = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let _gm = ingame_player(&mut world, 2, 3002, 0, 0, 0);
    {
        let gm = world.player_mut(3002);
        gm.access_level = 70;
        gm.gm_hidden = true;
    }
    petition::on_request_petition(&mut world, 1, &petition_body("help", 3));
    assert_eq!(world.petitions.pending_count(), 0);

    world.player_mut(3002).gm_hidden = false;
    petition::on_request_petition(&mut world, 1, &petition_body("help", 3));
    assert_eq!(world.petitions.pending_count(), 1);
}

/// Over 255 characters Java answers "The petition can contain up to 800
/// characters." instead of dropping the request silently.
#[test]
fn an_overlong_petition_is_answered() {
    let (mut world, ..) = admin_world();
    let mut p_rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let _gm = ingame_player(&mut world, 2, 3002, 0, 0, 0);
    world.player_mut(3002).access_level = 70;
    drain(&mut p_rx);
    petition::on_request_petition(&mut world, 1, &petition_body(&"x".repeat(256), 3));
    assert_eq!(world.petitions.pending_count(), 0);
    assert!(has_sm(
        &drain(&mut p_rx),
        sm_ids::THE_PETITION_CAN_CONTAIN_UP_TO_800_CHARACTERS
    ));
}

// --- PunishmentManager -------------------------------------------------------------

fn jail(id: i32, expiration: i64) -> Punishment {
    Punishment {
        id,
        key: "42".into(),
        affect: PunishmentAffect::Character,
        ptype: PunishmentType::Jail,
        expiration,
        reason: String::new(),
        punished_by: String::new(),
    }
}

/// `PunishmentHolder.addPunishment`: one punishment per (key, affect, type) —
/// a second replaces the first — and an expired one is not registered.
#[test]
fn the_punishment_holder_keeps_one_per_type_and_skips_expired() {
    let mut m = PunishmentManager::default();
    m.add(jail(1, 0), 1_000);
    m.add(jail(2, 0), 1_000);
    assert_eq!(m.iter().count(), 1);
    assert_eq!(m.iter().next().map(|p| p.id), Some(2));
    assert!(
        m.remove("42", PunishmentAffect::Character, PunishmentType::Jail)
            .is_some()
    );
    assert!(!m.has_punishment("42", PunishmentAffect::Character, PunishmentType::Jail));

    m.add(jail(3, 500), 1_000);
    assert_eq!(m.iter().count(), 0, "expired at 500, now 1000");
}

/// `startPunishment`/`stopPunishment` BAN: a character ban writes access level
/// -1 (0 when lifted); an account ban tells the login server.
#[test]
fn a_ban_sets_and_lifts_the_access_level() {
    let (mut world, _db_tx, mut db_rx, mut link_rx) = test_world();
    world.char_access_levels.insert(7001, 0);
    assert!(punishment::start_punishment(
        &mut world,
        "7001".into(),
        PunishmentAffect::Character,
        PunishmentType::Ban,
        0,
        String::new(),
        "gm".into(),
    ));
    assert!(drain_db(&mut db_rx).iter().any(|c| matches!(
        c,
        db::DbCommand::SetAccessLevel {
            char_id: 7001,
            level: -1
        }
    )));
    assert_eq!(world.char_access_levels[&7001], -1);
    assert!(punishment::stop_punishment(
        &mut world,
        "7001",
        PunishmentAffect::Character,
        PunishmentType::Ban,
    ));
    assert!(drain_db(&mut db_rx).iter().any(|c| matches!(
        c,
        db::DbCommand::SetAccessLevel {
            char_id: 7001,
            level: 0
        }
    )));

    assert!(punishment::start_punishment(
        &mut world,
        "someacc".into(),
        PunishmentAffect::Account,
        PunishmentType::Ban,
        0,
        String::new(),
        "gm".into(),
    ));
    assert!(drain_rx(&mut link_rx).iter().any(|c| matches!(
        c,
        LoginLinkCommand::SetAccountAccessLevel { account, level: -1 } if account == "someacc"
    )));
}

/// `PunishmentTask.startPunishment`: an already expired task is neither
/// stored nor kept.
#[test]
fn an_expired_punishment_is_not_started() {
    let (mut world, _db_tx, mut db_rx, _link) = test_world();
    let _rx = ingame_player(&mut world, 1, 6001, 0, 0, 0);
    drain_db(&mut db_rx);
    let past = commons::util::now_millis() - 60_000;
    punishment::start_punishment(
        &mut world,
        "6001".to_string(),
        PunishmentAffect::Character,
        PunishmentType::ChatBan,
        past,
        "r".into(),
        "gm".into(),
    );
    assert!(!world.punishments.has_punishment(
        "6001",
        PunishmentAffect::Character,
        PunishmentType::ChatBan
    ));
    assert!(
        !drain_db(&mut db_rx)
            .iter()
            .any(|c| matches!(c, db::DbCommand::StorePunishment { .. }))
    );
}

// --- SchemeBufferTable ------------------------------------------------------------

/// Java skips a `<buff>` without a price and keeps the highest level a skill
/// is listed at across categories.
#[test]
fn the_scheme_buffer_table_keeps_the_highest_priced_level() {
    let xml = r#"<list>
            <category type="Buffs">
                <buff id="1040" level="3" price="100" desc="" />
                <buff id="1068" level="2" />
            </category>
            <category type="Songs">
                <buff id="1040" level="1" price="100" desc="" />
                <buff id="264" level="1" price="0" desc="" />
            </category>
        </list>"#;
    let data = with_datapack_files(
        &[("data/SchemeBufferSkills.xml", xml)],
        data::scheme_buffer::SchemeBufferData::load_from,
    );
    assert_eq!(data.level_of(1040), Some(3), "the higher level wins");
    assert_eq!(data.level_of(1068), None, "no price, no buff");
    assert_eq!(data.level_of(264), Some(1));
}

// --- ServerRestartManager -----------------------------------------------------------

/// `getNextRestartTime`: `HH:mm` on a daily schedule, `MMMM d'th' HH:mm` when
/// only some weekdays restart, "unknown" with no valid entry.
#[test]
fn the_next_restart_text_follows_javas_format() {
    // 2026-12-24 10:00 UTC, a Thursday.
    let now = 1_798_106_400_000;
    let schedule = vec!["06:00".to_string()];
    assert_eq!(
        restart::next_restart_time_text(now, &schedule, &[]),
        "06:00"
    );
    // Sunday only (Calendar.SUNDAY = 1): Sunday the 27th.
    assert_eq!(
        restart::next_restart_time_text(now, &schedule, &[1]),
        "December 27th 06:00"
    );
    // Friday (6): the 25th.
    assert_eq!(
        restart::next_restart_time_text(now, &schedule, &[6]),
        "December 25th 06:00"
    );
    assert_eq!(restart::next_restart_time_text(now, &[], &[]), "unknown");
}

/// The end of a restart countdown asks for Java's restart status, 2; a
/// shutdown countdown and a signal leave 0.
#[test]
fn a_restart_countdown_exits_with_status_2() {
    let (mut world, ..) = admin_world();
    let signal = crate::game_loop::Shutdown::new();
    world.shutdown_signal = Some(signal.clone());
    crate::game_loop::admin::begin_shutdown(&mut world, 1, true);
    advance_ticks(&mut world, 20);
    assert!(signal.is_requested());
    assert_eq!(signal.exit_code(), 2);

    let plain = crate::game_loop::Shutdown::new();
    plain.request();
    assert_eq!(plain.exit_code(), 0);
}

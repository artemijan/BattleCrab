//! Bot reporting (`BotReportTable`) + the `Say2` chat filters, driven through
//! the real entry points: the `/AutoHuntingReport` player action and `Say2`.

use super::*;
use crate::game_loop::moderation::bot_report::{self, DAILY_POINTS};
use commons::config::PropertiesParser;
use data::config::bot_report::{BotReportConfig, BotReportPunishment};
use data::config::chat_filter::ChatFilterConfig;
use data::model::components::combat::TargetRef;
use data::zone_data::ZoneKind;
use network::server_packets::sm_ids;

/// A world with bot reporting on, two players out in the open, and the
/// reporter targeting the other.
fn report_world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = test_world();
    world.cfg.bot_report = BotReportConfig {
        enabled: true,
        reset_hour: (0, 0),
        report_delay_millis: 30 * 60_000,
        allow_reports_from_same_clan_members: false,
        punishments: Vec::new(),
    };
    // The report arrives as `RequestActionUse`, which dispatches through
    // `ActionData.xml`'s handler table; the fixture world ships an empty one.
    world
        .data
        .action_data
        .insert_row_for_test(bot_report::BOT_REPORT_ACTION_ID, "BotReport", 0);
    let rx = ingame_player(&mut world, 1, 6001, 0, 0, 0);
    let _bot_rx = ingame_player(&mut world, 2, 6002, 50, 0, 0);
    // Java refuses a target with zero exp ("has not acquired any XP after
    // connecting"), so the suspect needs some.
    if let Some(p) = world.objects.get_component_mut::<Player>(&6002) {
        p.exp = 100_000;
    }
    world.objects.add_components(&6001, TargetRef(Some(6002)));
    (world, rx)
}

fn reports_against(world: &World, bot: i32) -> usize {
    world
        .bot_reports
        .reports
        .get(&bot)
        .map(|r| r.report_count())
        .unwrap_or(0)
}

/// The happy path, through the real action button.
#[test]
fn the_report_button_registers_a_report_and_spends_a_point() {
    let (mut world, mut rx) = report_world();
    drain(&mut rx);

    on_packet(
        &mut world,
        1,
        [
            vec![cop::REQUEST_ACTION_USE],
            action_use_body(bot_report::BOT_REPORT_ACTION_ID),
        ]
        .concat(),
    );

    assert_eq!(reports_against(&world, 6002), 1, "the report is recorded");
    assert_eq!(
        world.bot_reports.reporters[&6001].points,
        DAILY_POINTS - 1,
        "one point spent"
    );
    assert_eq!(
        drain(&mut rx).len(),
        2,
        "Java answers with two system messages: reported + points remaining"
    );
}

/// `EnableBotReportButton = False` — Java's handler answers "This feature is
/// disabled." and never touches the table.
#[test]
fn a_disabled_button_records_nothing() {
    let (mut world, mut rx) = report_world();
    world.cfg.bot_report.enabled = false;
    drain(&mut rx);

    on_packet(
        &mut world,
        1,
        [
            vec![cop::REQUEST_ACTION_USE],
            action_use_body(bot_report::BOT_REPORT_ACTION_ID),
        ]
        .concat(),
    );
    assert_eq!(reports_against(&world, 6002), 0);
    assert_eq!(texts(&drain(&mut rx)), ["This feature is disabled."]);
}

/// Every refusal of `reportBot`: its own message, no report recorded and no
/// point spent. (The per-reporter cooldown is
/// `round16_admin_services_tests::the_report_cooldown_names_the_minutes_left`.)
#[test]
fn a_refused_report_names_its_reason_and_costs_nothing() {
    let cases: [(&str, fn(&mut World), i16); 9] = [
        (
            "the target stands in a peace zone",
            |world| insert_zone(world, ZoneKind::Peace, 40, 60, -10, 10),
            sm_ids::YOU_CANNOT_REPORT_A_CHARACTER_IN_THIS_AREA,
        ),
        (
            "the target fights in the Olympiad",
            |world| start_olympiad_match(world, 6002, 6003),
            sm_ids::THIS_CHARACTER_CANNOT_MAKE_A_REPORT_YOU_CANNOT_MAKE_A_REPORT_WHILE_LOCATED_INSIDE_A_PEACE_ZONE_OR_A_BATTLEGROUND_WHILE_YOU_ARE_AN_OPPOSING_CLAN_MEMBER_DURING_A_CLAN_WAR_OR_WHILE_PARTICIPATING_IN_THE_OLYMPIAD,
        ),
        (
            "the two clans are at war",
            |world| {
                use data::model::clan::{ClanWar, ClanWarState};
                join_clan(world, 6001, 10);
                join_clan(world, 6002, 20);
                world
                    .clan_wars
                    .push(ClanWar::new(20, 10, ClanWarState::Declaration, 0));
            },
            sm_ids::YOU_CANNOT_REPORT_WHEN_A_CLAN_WAR_HAS_BEEN_DECLARED,
        ),
        (
            "the target has earned no exp",
            |world| {
                world
                    .objects
                    .get_component_mut::<Player>(&6002)
                    .unwrap()
                    .exp = 0;
            },
            sm_ids::YOU_CANNOT_REPORT_A_CHARACTER_WHO_HAS_NOT_ACQUIRED_ANY_XP_AFTER_CONNECTING,
        ),
        (
            "the reporter has been reported too",
            |world| add_report(world, 6001, 9999),
            sm_ids::YOU_HAVE_BEEN_REPORTED_AS_AN_ILLEGAL_PROGRAM_USER_AND_CANNOT_REPORT_OTHER_USERS,
        ),
        (
            "somebody at the same address has just reported",
            |world| {
                world
                    .bot_reports
                    .ip_registry
                    .insert("127.0.0.1".into(), commons::util::now_millis());
            },
            sm_ids::THIS_CHARACTER_CANNOT_MAKE_A_REPORT_THE_TARGET_HAS_ALREADY_BEEN_REPORTED_BY_EITHER_YOUR_CLAN_OR_ALLIANCE_OR_HAS_ALREADY_BEEN_REPORTED_FROM_YOUR_CURRENT_IP,
        ),
        (
            "the reporter has reported this target before",
            |world| {
                assert!(bot_report::report_bot(world, 1, 6001));
                clear_cooldowns(world);
            },
            sm_ids::YOU_CANNOT_REPORT_THIS_PERSON_AGAIN_AT_THIS_TIME,
        ),
        (
            "a clan mate has reported this target",
            |world| {
                let _mate = ingame_player(world, 3, 6003, 500, 0, 0);
                join_clan(world, 6001, 10);
                join_clan(world, 6003, 10);
                add_report(world, 6002, 6003);
            },
            sm_ids::THIS_CHARACTER_CANNOT_MAKE_A_REPORT_THE_TARGET_HAS_ALREADY_BEEN_REPORTED_BY_EITHER_YOUR_CLAN_OR_ALLIANCE_OR_HAS_ALREADY_BEEN_REPORTED_FROM_YOUR_CURRENT_IP,
        ),
        (
            "the reporter has no points left",
            |world| {
                let spent = bot_report::ReporterCharData {
                    points: 0,
                    last_report: 0,
                };
                world.bot_reports.reporters.insert(6001, spent);
            },
            sm_ids::YOU_SPENT_ALL_AVAILABLE_POINTS_THEY_WILL_BECOME_AVAILABLE_WHEN_THEY_ARE_RESET_AT_06_30_AM_EVERY_DAY,
        ),
    ];
    let points = |world: &World| world.bot_reports.reporters.get(&6001).map(|r| r.points);

    for (why, setup, message) in cases {
        let (mut world, mut rx) = report_world();
        setup(&mut world);
        drain(&mut rx);
        let before = (reports_against(&world, 6002), points(&world));

        assert!(!bot_report::report_bot(&mut world, 1, 6001), "{why}");
        assert_eq!(
            ids_after_opcode(&drain(&mut rx), server_packets::opcodes::SYSTEM_MESSAGE),
            [message],
            "{why}"
        );
        assert_eq!(
            (reports_against(&world, 6002), points(&world)),
            before,
            "{why}: nothing recorded, nothing spent"
        );
    }
}

fn join_clan(world: &mut World, oid: i32, clan_id: i32) {
    world
        .objects
        .get_component_mut::<Player>(&oid)
        .unwrap()
        .clan_id = clan_id;
}

fn add_report(world: &mut World, bot: i32, reporter: i32) {
    world
        .bot_reports
        .reports
        .entry(bot)
        .or_default()
        .reporters
        .insert(reporter, 1);
}

/// Forget when 6001 and its address last reported, so another rule answers.
fn clear_cooldowns(world: &mut World) {
    world.bot_reports.ip_registry.clear();
    if let Some(r) = world.bot_reports.reporters.get_mut(&6001) {
        r.last_report = 0;
    }
}

/// The punishment ladder: an exact-count row fires at exactly that count, a
/// negative ("range") row fires at |n| and above.
#[test]
fn the_punishment_ladder_picks_exact_and_range_rows() {
    const AT_ONE: i32 = 90_001;
    const FROM_ONE: i32 = 90_002;
    const FROM_TWO: i32 = 90_003;
    let (mut world, _rx) = report_world();
    for (needed_report_count, skill_id) in [(1, AT_ONE), (-1, FROM_ONE), (-2, FROM_TWO)] {
        world.data.skill_data.insert_for_test(Skill {
            id: skill_id,
            name: format!("Punishment {skill_id}"),
            abnormal_time: 600,
            effects: vec![model::skill::effects::SkillEffect::StatModifier(
                test_stat_modifier_effect(),
            )],
            ..Default::default()
        });
        world.cfg.bot_report.punishments.push(BotReportPunishment {
            needed_report_count,
            skill_id,
            skill_level: 1,
            sys_message_id: -1,
        });
    }

    assert!(bot_report::report_bot(&mut world, 1, 6001));
    assert_eq!(all_buff_ids(&world, 6002), [AT_ONE, FROM_ONE], "one report");

    // The second report comes from somebody else.
    world.objects.add_components(&6002, Buffs::default());
    clear_cooldowns(&mut world);
    let _second = ingame_player(&mut world, 3, 6003, 60, 0, 0);
    world.objects.add_components(&6003, TargetRef(Some(6002)));
    assert!(bot_report::report_bot(&mut world, 3, 6003));
    assert_eq!(
        all_buff_ids(&world, 6002),
        [FROM_ONE, FROM_TWO],
        "two reports: the exact row is behind, both ranges hold"
    );
}

/// The daily reset hands everybody their 7 points back.
#[test]
fn the_daily_reset_restores_every_budget() {
    let (mut world, _rx) = report_world();
    world.bot_reports.reporters.insert(
        6001,
        bot_report::ReporterCharData {
            points: 0,
            last_report: 5,
        },
    );
    bot_report::reset_report_points(&mut world);
    assert_eq!(world.bot_reports.reporters[&6001].points, DAILY_POINTS);
}

/// Boot load: a report made *after* the last daily reset has already cost its
/// reporter a point, so the budget is rebuilt from the rows rather than
/// starting fresh (Java `loadReportedCharData`'s second half).
#[test]
fn loading_rebuilds_the_reporter_budget_from_recent_rows() {
    let (mut world, _rx) = report_world();
    let last_reset = 1_000_000i64;
    bot_report::on_loaded(
        &mut world,
        vec![
            (6002, 6001, last_reset + 500), // after the reset → costs a point
            (6003, 6001, last_reset + 600), // and another
            (6004, 7777, last_reset - 500), // before it → free
        ],
        last_reset,
    );
    assert_eq!(
        world.bot_reports.reporters[&6001].points,
        DAILY_POINTS - 2,
        "two post-reset reports cost two points"
    );
    assert!(
        !world.bot_reports.reporters.contains_key(&7777),
        "a pre-reset report leaves the reporter's budget untouched"
    );
    assert_eq!(reports_against(&world, 6002), 1);
}

/// `BotReportPointsResetHour` → the most recent occurrence of that time.
#[test]
fn the_last_reset_stamp_walks_back_a_day_before_the_hour() {
    let cfg = BotReportConfig {
        reset_hour: (6, 0),
        ..Default::default()
    };
    let day = 86_400_000i64;
    // 03:00 on day 10 — the last 06:00 was on day 9.
    let now = 10 * day + 3 * 3_600_000;
    assert_eq!(
        bot_report::last_reset_millis(&cfg, now),
        9 * day + 6 * 3_600_000
    );
    // 09:00 on day 10 — today's 06:00 has passed.
    let now = 10 * day + 9 * 3_600_000;
    assert_eq!(
        bot_report::last_reset_millis(&cfg, now),
        10 * day + 6 * 3_600_000
    );
}

// ---------------------------------------------------------------------------
// Say2 chat filter
// ---------------------------------------------------------------------------

fn say2_body(chat_type: data::enums::ChatType, text: &str) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_string(text);
    w.write_i32(chat_type.client_id());
    w.into_bytes()
}

/// The filter rewrites the *broadcast* line, end to end through `Say2`.
#[test]
fn the_say_filter_rewrites_a_broadcast_line() {
    let (mut world, ..) = test_world();
    world.cfg.chat_filter = ChatFilterConfig::from_parts(
        &PropertiesParser::from_content(
            "General.ini",
            "UseChatFilter = True\nChatFilterChars = ^_^\n",
        ),
        "badword\n",
    );
    let mut rx = ingame_player(&mut world, 1, 6010, 0, 0, 0);
    drain(&mut rx);

    on_packet(
        &mut world,
        1,
        [
            vec![cop::SAY2],
            say2_body(data::enums::ChatType::General, "a badword here"),
        ]
        .concat(),
    );

    let said = drain(&mut rx);
    assert!(!said.is_empty(), "the line is still broadcast");
    assert!(
        said.iter().any(|p| contains_utf16le(p, "^_^")),
        "the replacement string is what went out"
    );
    assert!(
        !said.iter().any(|p| contains_utf16le(p, "badword")),
        "the filtered word must not reach anyone"
    );
}

/// With the filter off (the dist default) the line goes out untouched.
#[test]
fn the_say_filter_is_inert_when_disabled() {
    let (mut world, ..) = test_world();
    world.cfg.chat_filter = ChatFilterConfig::from_parts(
        &PropertiesParser::from_content("General.ini", "UseChatFilter = False\n"),
        "badword\n",
    );
    let mut rx = ingame_player(&mut world, 1, 6011, 0, 0, 0);
    drain(&mut rx);

    on_packet(
        &mut world,
        1,
        [
            vec![cop::SAY2],
            say2_body(data::enums::ChatType::General, "a badword here"),
        ]
        .concat(),
    );
    let said = drain(&mut rx);
    assert!(
        said.iter().any(|p| contains_utf16le(p, "badword")),
        "nothing is rewritten while UseChatFilter is False"
    );
}

/// Does this packet carry `needle` as a UTF-16LE string?
///
/// A byte-level subslice search rather than a decode: the packet starts with a
/// one-byte opcode, so decoding it as `u16` pairs lands on the wrong alignment
/// and silently finds nothing — which would make an "absence" assertion pass
/// for the wrong reason.
fn contains_utf16le(packet: &[u8], needle: &str) -> bool {
    let wanted: Vec<u8> = needle
        .encode_utf16()
        .flat_map(|c| c.to_le_bytes())
        .collect();
    packet.windows(wanted.len()).any(|w| w == wanted)
}

/// `BanChatChannels` decides only what a chat-banned player is *told*: the ban
/// itself covers every channel (Java's `return` in `Say2` is unconditional).
/// Both halves matter — a listed channel must explain itself, an unlisted one
/// must stay silent — and the *block* must hold either way.
#[test]
fn ban_chat_channels_gates_the_notice_not_the_block() {
    use data::model::punishment::{PunishmentAffect, PunishmentType};

    let (mut world, ..) = test_world();
    // Only GENERAL is listed, so a Shout must be blocked *silently*.
    world.cfg.chat_filter = ChatFilterConfig::from_parts(
        &PropertiesParser::from_content("General.ini", "BanChatChannels = GENERAL\n"),
        "",
    );
    let mut speaker_rx = ingame_player(&mut world, 1, 6020, 0, 0, 0);
    let mut bystander_rx = ingame_player(&mut world, 2, 6021, 100, 0, 0);
    crate::game_loop::moderation::punishment::start_punishment(
        &mut world,
        "6020".to_string(),
        PunishmentAffect::Character,
        PunishmentType::ChatBan,
        0,
        String::new(),
        "test".to_string(),
    );
    drain(&mut speaker_rx);
    drain(&mut bystander_rx);

    on_packet(
        &mut world,
        1,
        [
            vec![cop::SAY2],
            say2_body(data::enums::ChatType::General, "hello"),
        ]
        .concat(),
    );
    assert!(
        drain(&mut bystander_rx).is_empty(),
        "a listed channel is blocked"
    );
    assert!(
        !drain(&mut speaker_rx).is_empty(),
        "…and the speaker is told why"
    );

    on_packet(
        &mut world,
        1,
        [
            vec![cop::SAY2],
            say2_body(data::enums::ChatType::Shout, "hello"),
        ]
        .concat(),
    );
    assert!(
        drain(&mut bystander_rx).is_empty(),
        "an unlisted channel is blocked just the same"
    );
    assert!(
        drain(&mut speaker_rx).is_empty(),
        "…but says nothing, because Shout is not in BanChatChannels"
    );
}

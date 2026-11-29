//! `TimelineManager` and `TimelineWebServer` (`Custom/Timeline.ini`).

use super::*;

use crate::game_loop::upkeep::timeline::{
    self, CATEGORY_EPIC_BOSS, CATEGORY_EVENT, CATEGORY_OLYMPIAD, CATEGORY_RAID_BOSS,
    CATEGORY_SIEGE, TimelineEvent,
};
use crate::network::web::timeline::{TimelinePage, render_html, render_json};

const DAY: i64 = 86_400_000;
const HOUR: i64 = 3_600_000;
/// 2026-11-09 00:00 UTC, a Monday (epoch day 20766).
const MONDAY: i64 = 20_766 * DAY;

fn ev(name: &str, category: &str, start: i64, end: i64) -> TimelineEvent {
    TimelineEvent {
        name: name.into(),
        category: category.into(),
        start,
        end,
    }
}

fn quiet_world() -> World {
    let (mut world, ..) = test_world();
    world.cfg.olympiad.enabled = false;
    world
}

/// Registered events replace by name and category; daily ones repeat,
/// one from the day before when it runs past midnight.
#[test]
fn registered_and_daily_events() {
    let mut world = quiet_world();
    timeline::register_event(&mut world, "Fair", CATEGORY_EVENT, MONDAY + HOUR, MONDAY);
    timeline::register_event(
        &mut world,
        "Fair",
        CATEGORY_EVENT,
        MONDAY + 2 * HOUR,
        MONDAY + 3 * HOUR,
    );
    timeline::register_daily_event(&mut world, "Catacombs", CATEGORY_EVENT, 23, 0, 120);

    let got = timeline::events(&world, MONDAY, MONDAY + DAY);
    assert_eq!(
        got,
        vec![
            ev("Catacombs", CATEGORY_EVENT, MONDAY - HOUR, MONDAY + HOUR),
            ev("Fair", CATEGORY_EVENT, MONDAY + 2 * HOUR, MONDAY + 3 * HOUR),
            ev(
                "Catacombs",
                CATEGORY_EVENT,
                MONDAY + 23 * HOUR,
                MONDAY + 25 * HOUR
            ),
        ]
    );
}

/// Boss respawns are instants in `[from, to)`; raid bosses only with
/// `TimelineShowRaidBosses`. A grand boss with no pending respawn is alive.
#[test]
fn boss_respawns_and_the_alive_list() {
    let mut world = quiet_world();
    for (id, name) in [(29001, "Queen Ant"), (29014, "Orfen"), (25001, "Greyclaw")] {
        let mut t = crate::data::npc_data::default_template(id);
        t.name = name.into();
        world.data.npc_data.insert_for_test(t);
    }
    let boss = |id: i32, respawn_time: i64| crate::model::grand_boss::GrandBoss {
        boss_id: id,
        loc_x: 0,
        loc_y: 0,
        loc_z: 0,
        heading: 0,
        respawn_time,
        current_hp: 0.0,
        current_mp: 0.0,
        status: 0,
    };
    world
        .grand_bosses
        .insert(29001, boss(29001, MONDAY + 5 * HOUR));
    world.grand_bosses.insert(29014, boss(29014, 0));
    world.boss_respawn_times.insert(25001, MONDAY + 4 * HOUR);
    world.boss_respawn_times.insert(25002, 0);

    let got = timeline::events(&world, MONDAY, MONDAY + DAY);
    assert_eq!(
        got,
        vec![
            ev(
                "Greyclaw",
                CATEGORY_RAID_BOSS,
                MONDAY + 4 * HOUR,
                MONDAY + 4 * HOUR
            ),
            ev(
                "Queen Ant",
                CATEGORY_EPIC_BOSS,
                MONDAY + 5 * HOUR,
                MONDAY + 5 * HOUR
            ),
        ]
    );
    world.cfg.timeline.show_raid_bosses = false;
    assert_eq!(timeline::events(&world, MONDAY, MONDAY + DAY).len(), 1);
    assert_eq!(timeline::alive_grand_bosses(&world, MONDAY), vec!["Orfen"]);
}

/// A castle's siege runs `SiegeLength`; the Olympiad shows on its
/// competition days from `OlympiadStartTime` for `OlympiadCPeriod`.
#[test]
fn sieges_and_the_olympiad() {
    let mut world = quiet_world();
    world.castles = vec![castle_row(3, "Giran"), castle_row(7, "Goddard")];
    world.sieges.insert(3, crate::model::siege::Siege::new(3));
    world.sieges.insert(7, crate::model::siege::Siege::new(7));
    world.castles[0].siege_date = MONDAY + 20 * HOUR;
    world.cfg.siege.siege_length = 60;
    let cfg = &mut world.cfg.olympiad;
    cfg.enabled = true;
    cfg.start_hour = 20;
    cfg.start_minute = 0;
    cfg.comp_period_ms = 4 * HOUR;
    cfg.competition_days = vec![1]; // Monday, Sunday-first

    let got = timeline::events(&world, MONDAY, MONDAY + 2 * DAY);
    assert_eq!(
        got,
        vec![
            ev(
                "Olympiad competition",
                CATEGORY_OLYMPIAD,
                MONDAY + 20 * HOUR,
                MONDAY + 24 * HOUR
            ),
            ev(
                "Siege of Giran",
                CATEGORY_SIEGE,
                MONDAY + 20 * HOUR,
                MONDAY + 21 * HOUR
            ),
        ]
    );
}

/// `renderJson`'s exact shape, strings escaped.
#[test]
fn the_json_page() {
    let json = render_json(
        5,
        1,
        9,
        &["A\"b".into()],
        &[ev("X\\y", CATEGORY_SIEGE, 2, 3)],
    );
    assert_eq!(
        json,
        r#"{"serverTime":5,"from":1,"to":9,"aliveEpicBosses":["A\"b"],"events":[{"name":"X\\y","category":"Siege","start":2,"end":3}]}"#
    );
}

/// `renderHtml`: two lanes, sieges first; a third overlapping event is
/// dropped; past events are dimmed; instants reserve 20 minutes.
#[test]
fn the_html_strip() {
    let now = MONDAY + 12 * HOUR;
    let (from, to) = (now - 2 * HOUR - HOUR / 2, now + 2 * HOUR + HOUR / 2);
    let html = render_html(
        now,
        from,
        to,
        vec![
            ev("Raid", CATEGORY_RAID_BOSS, now - HOUR, now - HOUR),
            ev("Siege of Giran", CATEGORY_SIEGE, now - HOUR, now + HOUR),
            ev(
                "Olympiad competition",
                CATEGORY_OLYMPIAD,
                now - HOUR,
                now + HOUR,
            ),
        ],
    );
    assert!(html.contains("<div class=\"ev l0\" title=\"Siege of Giran (11:00 - 13:00)\""));
    assert!(html.contains("<div class=\"ev l1\" title=\"Olympiad competition (11:00 - 13:00)\""));
    assert!(!html.contains(">Raid<"), "no lane left for the raid");
    assert!(html.contains("left:30.000%;width:40.000%;background:#b71c1c"));
    assert!(html.contains("<div class=\"mid\">12:00</div>"));
    assert_eq!(
        html.matches("class=\"hr\"").count(),
        5,
        "09..14 → 10:00..14:00"
    );

    let past = render_html(
        now,
        from,
        to,
        vec![ev("Raid", CATEGORY_RAID_BOSS, now - HOUR, now - HOUR)],
    );
    assert!(past.contains("<div class=\"ev l0 past\" title=\"Raid (11:00)\""));
}

/// The server routes paths, refuses other methods, and asks the game
/// thread for the page.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_web_server_routes_requests() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let (tx, rx) = std::sync::mpsc::channel::<crate::events::GameEvent>();
    std::thread::spawn(move || {
        while let Ok(crate::events::GameEvent::Timeline(req)) = rx.recv() {
            let _ = req.reply.send(format!("{:?}", req.page));
        }
    });
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(crate::network::web::timeline::serve(listener, tx));

    let get = |request: &'static str| async move {
        let mut s = tokio::net::TcpStream::connect(addr).await.unwrap();
        s.write_all(request.as_bytes()).await.unwrap();
        let mut out = String::new();
        s.read_to_string(&mut out).await.unwrap();
        out
    };
    let page = get("GET /timeline?x=1 HTTP/1.1\r\nHost: a\r\n\r\n").await;
    assert!(page.starts_with("HTTP/1.1 200 OK\r\n"), "{page}");
    assert!(page.contains("Content-Type: text/html; charset=utf-8\r\n"));
    assert!(page.ends_with("\r\n\r\nHtml"), "{page}");
    let json = get("GET /timeline/events.json HTTP/1.1\r\n\r\n").await;
    assert!(
        json.contains("application/json") && json.ends_with(&format!("{:?}", TimelinePage::Json))
    );
    assert!(
        get("GET /nope HTTP/1.1\r\n\r\n")
            .await
            .starts_with("HTTP/1.1 404")
    );
    assert!(
        get("POST / HTTP/1.1\r\n\r\n")
            .await
            .starts_with("HTTP/1.1 405")
    );
    let head = get("HEAD / HTTP/1.1\r\n\r\n").await;
    assert!(head.starts_with("HTTP/1.1 200") && head.ends_with("\r\n\r\n"));
}

/// A long-time event still to end registers its period (Java `LongTimeEvent`).
#[test]
fn a_long_time_event_registers_its_period() {
    let mut world = quiet_world();
    let now = commons::util::now_millis();
    let ev = crate::game_loop::events::long_time_event::LongTimeEvent {
        name: "Test Event".into(),
        start: Some(now + DAY),
        end: Some(now + 2 * DAY),
        ..Default::default()
    };
    crate::game_loop::events::long_time_event::init_one(&mut world, ev, now);
    let got = timeline::events(&world, now, now + 3 * DAY);
    assert!(got.contains(&TimelineEvent {
        name: "Test Event".into(),
        category: CATEGORY_EVENT.into(),
        start: now + DAY,
        end: now + 2 * DAY,
    }));
}

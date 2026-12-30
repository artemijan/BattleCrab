//! The grand-boss respawn lifecycle.

use super::*;

use crate::game_loop::npc::bosses::grand_boss::{ALIVE, DEAD};

/// Queen Ant — the first boss this drives.
const QUEEN: i32 = 29001;
const QUEEN_OID: i32 = NPC_OID + 60;

fn boss_world() -> (World, db::CmdRx, UnboundedReceiver<LoginLinkCommand>) {
    let (mut world, db, l) = combat_test_world();
    register_npc_hp(&mut world, QUEEN, "GrandBoss", 40, 100_000.0);
    world.grand_bosses.insert(
        QUEEN,
        model::grand_boss::GrandBoss {
            boss_id: QUEEN,
            loc_x: -21610,
            loc_y: 181594,
            loc_z: -5734,
            heading: 0,
            respawn_time: 0,
            current_hp: 0.0,
            current_mp: 0.0,
            status: ALIVE,
        },
    );
    (world, db, l)
}

fn boss_alive_in_world(world: &mut World) -> bool {
    npc_count(world, QUEEN) > 0
}

/// Regression: grand bosses must spawn when their `grandboss_data` row lands as
/// a `DbEvent`, not from the pre-loop boot call (where `grand_bosses` is still
/// empty). This is why the Queen was never in her nest.
#[test]
fn grand_bosses_spawn_when_their_data_arrives() {
    let (mut world, _db, _l) = combat_test_world();
    let mut t = data::npc_data::default_template(QUEEN);
    t.type_name = "GrandBoss".into();
    t.base_hp_max = 100_000.0;
    world.data.npc_data.insert_for_test(t);
    assert!(world.grand_bosses.is_empty());
    assert!(
        !boss_alive_in_world(&mut world),
        "nothing spawned before the data arrives"
    );

    // The DB delivers the row; handling the event both loads it *and* resolves
    // the boot spawn.
    handle_db_event(
        &mut world,
        DbEvent::GrandBossesLoaded {
            bosses: vec![model::grand_boss::GrandBoss {
                boss_id: QUEEN,
                loc_x: -21610,
                loc_y: 181594,
                loc_z: -5734,
                heading: 0,
                respawn_time: 0,
                current_hp: 0.0,
                current_mp: 0.0,
                status: ALIVE,
            }],
        },
    );

    assert!(
        boss_alive_in_world(&mut world),
        "the Queen spawns once her data lands"
    );
}

/// Killing a grand boss marks it dead and arms a respawn window — the window
/// is randomised, so it is asserted as a range, not a value.
#[test]
fn killing_a_grand_boss_arms_a_respawn_window() {
    let (mut world, _db, _l) = boss_world();
    add_test_npc(&mut world, QUEEN_OID, QUEEN, "GrandBoss", 40, 0, 0, 0);

    crate::game_loop::npc::bosses::grand_boss::on_grand_boss_killed(&mut world, QUEEN);

    let b = world.grand_bosses.get(&QUEEN).unwrap();
    assert_eq!(b.status, DEAD);
    // Queen Ant: 36 h ± 17 h.
    let hours = (b.respawn_time - commons::util::now_millis()) as f64 / 3_600_000.0;
    assert!(
        (19.0..=53.5).contains(&hours),
        "respawn within the configured window ({hours:.1} h)"
    );
}

/// Round 6: Java draws the spread in milliseconds
/// (`getRandom(-RANDOM * 3600000, RANDOM * 3600000)`), so the boss can come back
/// at any minute, not only on the hour. Queen Ant is 36 h ± 17 h: a forced roll
/// of `r` lands at `19 h + r ms`, and the timer is armed on that tick.
#[test]
fn the_respawn_spread_is_drawn_in_milliseconds() {
    let window = data::config::grand_boss::RespawnWindow {
        interval_hours: 36,
        random_hours: 17,
    };
    let range = 17 * 3_600_000_i64;
    let mut asked = 0;
    let delay = window.delay_millis(|bound| {
        asked = bound;
        1_234_567
    });
    assert_eq!(i64::from(asked), range * 2 + 1, "inclusive on both ends");
    assert_eq!(delay, 19 * 3_600_000 + 1_234_567);

    let (mut world, _db, _l) = boss_world();
    add_test_npc(&mut world, QUEEN_OID, QUEEN, "GrandBoss", 40, 0, 0, 0);
    world.force_roll(1_234_567);
    let start = world.tick;
    crate::game_loop::npc::bosses::grand_boss::on_grand_boss_killed(&mut world, QUEEN);
    let fire_at = world
        .scheduler
        .pending_for_test()
        .into_iter()
        .find_map(|(at, t)| {
            matches!(t, crate::game_loop::scheduler::ScheduledTask::GrandBossRespawn { boss_id } if boss_id == QUEEN)
                .then_some(at)
        })
        .expect("the unlock timer is armed");
    assert_eq!(fire_at - start, data::model::ticks::ms_to_ticks(delay));
}

/// The timer firing brings the boss back, alive and in the world.
#[test]
fn the_respawn_timer_brings_the_boss_back() {
    let (mut world, _db, _l) = boss_world();
    world.grand_bosses.get_mut(&QUEEN).unwrap().status = DEAD;
    world.grand_bosses.get_mut(&QUEEN).unwrap().respawn_time = 12_345;

    crate::game_loop::npc::bosses::grand_boss::handle_grand_boss_respawn(&mut world, QUEEN);

    assert_eq!(world.grand_bosses.get(&QUEEN).unwrap().status, ALIVE);
    assert_eq!(
        world.grand_bosses.get(&QUEEN).unwrap().respawn_time,
        12_345,
        "Java's setStatus(ALIVE) keeps the old window in the row"
    );
    assert!(
        boss_alive_in_world(&mut world),
        "and it is standing in the world"
    );
}

/// A respawn for a boss that is already alive must not stack a second one —
/// a duplicate timer or an admin spawn would otherwise double the boss.
#[test]
fn respawning_an_already_alive_boss_is_a_no_op() {
    let (mut world, _db, _l) = boss_world();
    crate::game_loop::npc::bosses::grand_boss::handle_grand_boss_respawn(&mut world, QUEEN);

    let before = npc_count(&mut world, QUEEN);
    crate::game_loop::npc::bosses::grand_boss::handle_grand_boss_respawn(&mut world, QUEEN);
    assert_eq!(npc_count(&mut world, QUEEN), before, "no second boss");
}

/// Boot with a boss **alive**: it is placed at its stored location, with its
/// stored HP — a boss wounded before a restart comes back wounded.
#[test]
fn boot_spawns_a_living_boss_with_its_stored_hp() {
    let (mut world, _db, _l) = boss_world();
    world.grand_bosses.get_mut(&QUEEN).unwrap().current_hp = 4_242.0;

    crate::game_loop::npc::bosses::grand_boss::resolve_at_boot(&mut world);

    let mut hp = None;
    world
        .objects
        .for_each_mut::<(&model::npc::Npc, &Vitals)>(|(n, v)| {
            if n.npc_id == QUEEN {
                hp = Some(v.cur_hp);
            }
        });
    assert_eq!(hp, Some(4_242.0), "came back as wounded as it was left");
}

/// A living boss stands at boot where her `grandboss_data` row says, and is
/// filed under the region of that spot, so the visibility pass finds her
/// (GitHub #19: Queen Ant and Orfen were never seen).
#[test]
fn a_living_boss_stands_at_her_stored_spot_in_its_region() {
    use crate::game_loop::npc::bosses::orfen::ORFEN;
    use data::model::components::space::{Position, RegionCell};

    for (boss_id, spot) in [
        (QUEEN, (-20_000, 180_000, -5_000)),
        (ORFEN, (50_000, 20_000, -4_000)),
    ] {
        let (mut world, _db, _l) = simple_boss_world(boss_id, spot);

        crate::game_loop::npc::bosses::grand_boss::resolve_at_boot(&mut world);

        let oid = *world
            .npcs_with_id(boss_id)
            .first()
            .expect("the boss is in the id index");
        let at = world.objects.get_component::<Position>(&oid).unwrap();
        assert_eq!((at.x, at.y), (spot.0, spot.1), "boss {boss_id}");
        let region = data::model::region::region_of(at.x, at.y, at.z);
        assert_eq!(
            world.objects.get_component::<RegionCell>(&oid).unwrap().0,
            region,
            "boss {boss_id}'s region cell"
        );
        assert!(
            world
                .npc_regions
                .get(&region)
                .is_some_and(|npcs| npcs.contains(&oid)),
            "boss {boss_id} is in the region index"
        );
    }
}

/// **`//respawnall` must not leave the world without its bosses** (GitHub #19).
/// The static spawn pass defers the db-driven spawns — grand bosses to their
/// own table, raid bosses to `pending_boss_spawns` — so a command that clears
/// the world and re-runs only that pass took Orfen and Queen Ant off the map
/// until the next restart. Java's own `//respawnall` ends with
/// `DBSpawnManager.load()` for exactly this reason.
#[test]
fn respawnall_puts_the_grand_bosses_back() {
    let (mut world, ..) = boss_world();
    // The admin command table, which `combat_test_world` does not load — without
    // it the dispatch answers "command does not exist" and the test would pass
    // by never running anything.
    world.data.admin = data::AdminData::load_from(data::DIST_GAME).into();
    crate::game_loop::npc::bosses::grand_boss::resolve_at_boot(&mut world);
    assert!(
        boss_alive_in_world(&mut world),
        "the boss starts on the map"
    );

    let mut gm_rx = ingame_player_access(&mut world, 1, 7207, 100);
    drain(&mut gm_rx);
    on_packet(
        &mut world,
        1,
        [
            vec![cop::SEND_BYPASS_BUILD_CMD],
            build_cmd_body("respawnall"),
        ]
        .concat(),
    );
    // `respawnall` is `confirmDlg="true"` — answer "yes".
    on_packet(
        &mut world,
        1,
        [
            vec![cop::DLG_ANSWER],
            dlg_answer_body(server_packets::S1_3_MESSAGE_ID, 1, 0),
        ]
        .concat(),
    );

    // The command really ran: it tells the GMs so.
    let texts: Vec<String> = drain(&mut gm_rx)
        .iter()
        .filter_map(|p| system_message_text(p))
        .collect();
    assert!(
        texts.iter().any(|t| t == "NPC respawn completed!"),
        "//respawnall ran: {texts:?}"
    );
    assert!(
        boss_alive_in_world(&mut world),
        "and the boss is still there afterwards"
    );
}

/// Boot with a window that **elapsed while the server was down** spawns the
/// boss immediately. Miss this and the boss stays dead forever: nothing else
/// can bring it back, because killing it again is impossible.
#[test]
fn boot_immediately_respawns_a_boss_whose_window_elapsed() {
    let (mut world, _db, _l) = boss_world();
    {
        let b = world.grand_bosses.get_mut(&QUEEN).unwrap();
        b.status = DEAD;
        b.respawn_time = commons::util::now_millis() - 1000; // expired
    }

    crate::game_loop::npc::bosses::grand_boss::resolve_at_boot(&mut world);

    assert_eq!(world.grand_bosses.get(&QUEEN).unwrap().status, ALIVE);
    assert!(
        boss_alive_in_world(&mut world),
        "spawned rather than left dead forever"
    );
}

/// Boot with a window **still running** leaves the boss dead and waiting.
#[test]
fn boot_leaves_a_pending_boss_dead() {
    let (mut world, _db, _l) = boss_world();
    {
        let b = world.grand_bosses.get_mut(&QUEEN).unwrap();
        b.status = DEAD;
        b.respawn_time = commons::util::now_millis() + 10 * 3_600_000;
    }

    crate::game_loop::npc::bosses::grand_boss::resolve_at_boot(&mut world);

    assert_eq!(world.grand_bosses.get(&QUEEN).unwrap().status, DEAD);
    assert!(
        !boss_alive_in_world(&mut world),
        "still waiting out its window"
    );
}

/// A simple boss on the generic lifecycle, alive on its spot.
fn simple_boss_world(
    boss_id: i32,
    (x, y, z): (i32, i32, i32),
) -> (World, db::CmdRx, UnboundedReceiver<LoginLinkCommand>) {
    let (mut world, db, l) = combat_test_world();
    register_npc_hp(&mut world, boss_id, "GrandBoss", 50, 800_000.0);
    world.grand_bosses.insert(
        boss_id,
        model::grand_boss::GrandBoss {
            boss_id,
            loc_x: x,
            loc_y: y,
            loc_z: z,
            heading: 0,
            respawn_time: 0,
            current_hp: 0.0,
            current_mp: 0.0,
            status: ALIVE,
        },
    );
    (world, db, l)
}

/// The simple bosses roar: `BS01_A` broadcast on spawn, `BS02_D` on death —
/// the two `PlaySound`s Core's Java script broadcasts.
#[test]
fn a_simple_boss_roars_on_spawn_and_on_death() {
    const CORE: i32 = crate::game_loop::npc::bosses::core_boss::CORE;
    let (mut world, _db, _l) = simple_boss_world(CORE, (17726, 108915, -6480));
    let mut rx = ingame_player(&mut world, 9, 5001, 17726, 108915, -6480);

    crate::game_loop::npc::bosses::grand_boss::resolve_at_boot(&mut world);
    assert!(
        sound_names(&drain(&mut rx)).contains(&"BS01_A".to_string()),
        "the spawn roar reaches a player in the lair"
    );

    crate::game_loop::npc::bosses::grand_boss::on_grand_boss_killed(&mut world, CORE);
    assert!(
        sound_names(&drain(&mut rx)).contains(&"BS02_D".to_string()),
        "the death roar reaches a player in the lair"
    );
}

/// The cinematic bosses do NOT get the stock roar — Antharas spawns DORMANT
/// and silent; his sounds belong to his own cinematic and death tail.
#[test]
fn a_cinematic_boss_spawns_silently() {
    let (mut world, _db, _l) = combat_test_world();
    const ANTHARAS: i32 = 29068;
    register_npc_kind(&mut world, ANTHARAS, "GrandBoss");
    world.grand_bosses.insert(
        ANTHARAS,
        model::grand_boss::GrandBoss {
            boss_id: ANTHARAS,
            loc_x: 185708,
            loc_y: 114298,
            loc_z: -8221,
            heading: 0,
            respawn_time: 0,
            current_hp: 0.0,
            current_mp: 0.0,
            status: 0,
        },
    );
    let mut rx = ingame_player(&mut world, 9, 5001, 185708, 114298, -8221);

    crate::game_loop::npc::bosses::grand_boss::resolve_at_boot(&mut world);
    assert_eq!(npc_count(&mut world, ANTHARAS), 1, "he did spawn");
    assert_eq!(
        at(&world, 5001),
        crate::game_loop::npc::bosses::antharas::ANTHARAS_HOME,
        "and the player stands right by him"
    );
    assert!(
        !sound_names(&drain(&mut rx)).contains(&"BS01_A".to_string()),
        "no stock roar for a dormant cinematic boss"
    );
}

/// `IntervalOf<Boss>Spawn` and `RandomOf<Boss>Spawn` are read, and a missing
/// `Random` key keeps the default.
#[test]
fn the_respawn_windows_are_read_from_the_ini() {
    use super::effect_scope_tests::with_datapack_file;
    use data::config::GrandBossConfig;

    let cfg = with_datapack_file("grand_boss_ini", "config", "", |root| {
        std::fs::write(
            format!("{root}config/GrandBoss.ini"),
            "IntervalOfQueenAntSpawn = 11\nRandomOfQueenAntSpawn = 3\nIntervalOfCoreSpawn = 21\n",
        )
        .unwrap();
        GrandBossConfig::load_from(root)
    });

    let d = GrandBossConfig::default();
    assert_eq!(
        (cfg.queen_ant.interval_hours, cfg.queen_ant.random_hours),
        (11, 3)
    );
    assert_eq!(
        (cfg.core.interval_hours, cfg.core.random_hours),
        (21, d.core.random_hours)
    );
    assert_eq!(cfg.orfen, d.orfen, "no key of his own");
}

/// The config knows the bosses by the ids their scripts use. Antharas is the
/// trap: 29019 is an NPC template too, but his script and his
/// `grandboss_data` row are 29068, and a window under 29019 was never found.
#[test]
fn each_boss_script_finds_its_own_window() {
    use crate::game_loop::npc::bosses::{
        antharas, baium, core_boss, grand_boss, orfen, queen_ant, valakas,
    };
    use data::config::GrandBossConfig;

    let mut cfg = GrandBossConfig::default();
    cfg.antharas.interval_hours = 1;
    cfg.valakas.interval_hours = 2;
    cfg.baium.interval_hours = 3;
    cfg.core.interval_hours = 4;
    cfg.orfen.interval_hours = 5;
    cfg.queen_ant.interval_hours = 6;
    cfg.beleth.interval_hours = 7;
    cfg.trasken.interval_hours = 8;
    cfg.lindvior.interval_hours = 9;
    cfg.helios.interval_hours = 10;
    cfg.kelbim.interval_hours = 11;

    for (boss_id, hours) in [
        (antharas::ANTHARAS, 1),
        (valakas::VALAKAS, 2),
        (baium::BAIUM, 3),
        (core_boss::CORE, 4),
        (orfen::ORFEN, 5),
        (queen_ant::QUEEN, 6),
        (grand_boss::BELETH, 7),
        (grand_boss::TRASKEN, 8),
        (grand_boss::LINDVIOR, 9),
        (grand_boss::HELIOS, 10),
        (grand_boss::KELBIM, 11),
    ] {
        assert_eq!(
            cfg.window_for(boss_id).map(|w| w.interval_hours),
            Some(hours),
            "boss {boss_id}"
        );
    }
    assert!(cfg.window_for(29019).is_none(), "the other Antharas");
    assert!(cfg.window_for(12077).is_none(), "an ordinary NPC");
}

/// `GrandBossManager.storeMe` (every five minutes and at shutdown): a live
/// boss's place and health go into its row, so a restart brings it back
/// where and as hurt as it was.
#[test]
fn a_live_boss_is_stored_with_its_place_and_health() {
    let (mut world, _db, _l) = boss_world();
    crate::game_loop::npc::bosses::grand_boss::resolve_at_boot(&mut world);
    let oid = *world.npcs_with_id(QUEEN).first().expect("the Queen is up");
    {
        let p = world
            .objects
            .get_component_mut::<data::model::components::space::Position>(&oid)
            .unwrap();
        p.x = -21_000;
        p.y = 182_000;
    }
    world
        .objects
        .get_component_mut::<Vitals>(&oid)
        .unwrap()
        .cur_hp = 1_234.0;

    let before = world.scheduler.len();
    crate::game_loop::npc::bosses::grand_boss::handle_store_tick(&mut world);

    let b = world.grand_bosses.get(&QUEEN).unwrap();
    assert_eq!((b.loc_x, b.loc_y), (-21_000, 182_000));
    assert_eq!(b.current_hp, 1_234.0);
    assert_eq!(world.scheduler.len(), before + 1, "the next store is armed");
}

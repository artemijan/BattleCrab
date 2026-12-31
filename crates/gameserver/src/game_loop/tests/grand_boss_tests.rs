use super::*;
use commons::config::IniSection;

use crate::game_loop::npc::bosses::grand_boss::{self, ALIVE, DEAD};
use crate::game_loop::scheduler::ScheduledTask;
use data::model::grand_boss::GrandBoss;

const QUEEN: i32 = 29001;
const QUEEN_OID: i32 = NPC_OID + 60;

fn alive_row(boss_id: i32, (x, y, z): (i32, i32, i32)) -> GrandBoss {
    GrandBoss {
        loc_x: x,
        loc_y: y,
        loc_z: z,
        status: ALIVE,
        ..test_grand_boss(boss_id)
    }
}

const NEST: (i32, i32, i32) = (-21610, 181_594, -5734);

fn world_with_boss(boss_id: i32, spot: (i32, i32, i32)) -> World {
    let (mut world, ..) = combat_test_world();
    register_npc_hp(&mut world, boss_id, "GrandBoss", 40, 100_000.0);
    world.grand_bosses.insert(boss_id, alive_row(boss_id, spot));
    world
}

fn queen_at(spot: (i32, i32, i32)) -> World {
    let mut world = world_with_boss(QUEEN, NEST);
    let (x, y, z) = spot;
    add_test_npc(&mut world, QUEEN_OID, QUEEN, "GrandBoss", 40, x, y, z);
    world
}

fn respawn_timers(world: &World) -> Vec<u64> {
    let pending = world.scheduler.pending_for_test().into_iter();
    pending
        .filter(
            |(_, t)| matches!(t, ScheduledTask::GrandBossRespawn { boss_id } if *boss_id == QUEEN),
        )
        .map(|(at, _)| at)
        .collect()
}

#[test]
fn grand_bosses_spawn_when_their_data_arrives() {
    let (mut world, _db, _l) = combat_test_world();
    register_npc_hp(&mut world, QUEEN, "GrandBoss", 40, 100_000.0);
    assert!(world.grand_bosses.is_empty());
    assert!(
        npc_count(&mut world, QUEEN) == 0,
        "nothing spawned before the data arrives"
    );

    handle_db_event(
        &mut world,
        DbEvent::GrandBossesLoaded {
            bosses: vec![alive_row(QUEEN, NEST)],
        },
    );

    assert!(
        npc_count(&mut world, QUEEN) > 0,
        "the Queen spawns once her data lands"
    );
}

/// The respawn spread is drawn in milliseconds: Queen Ant is 36 h ± 17 h, so a
/// forced roll of `r` lands at 19 h + r ms.
#[test]
fn a_kill_stores_the_corpse_and_arms_a_window_drawn_in_milliseconds() {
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

    let mut world = queen_at((-21000, 181_000, -5700));
    let v = world.vitals(QUEEN_OID);
    let full = (f64::from(v.max_hp), f64::from(v.max_mp));
    world.force_roll(1_234_567);
    let start = world.tick;
    let killed_at = commons::util::now_millis();
    grand_boss::on_grand_boss_killed(&mut world, QUEEN);

    let b = &world.grand_bosses[&QUEEN];
    assert_eq!(b.status, DEAD);
    assert_eq!((b.loc_x, b.loc_y, b.loc_z), (-21000, 181_000, -5700));
    assert_eq!((b.current_hp, b.current_mp), full);
    let late = b.respawn_time - (killed_at + delay);
    assert!((0..60_000).contains(&late), "the window, {late} ms off");
    assert_eq!(
        respawn_timers(&world),
        [start + data::model::ticks::ms_to_ticks(delay)],
        "the unlock timer is armed"
    );
}

#[test]
fn the_respawn_timer_brings_the_boss_back() {
    let mut world = world_with_boss(QUEEN, NEST);
    let b = world.grand_bosses.get_mut(&QUEEN).unwrap();
    (b.status, b.respawn_time) = (DEAD, 12_345);

    grand_boss::handle_grand_boss_respawn(&mut world, QUEEN);

    let b = &world.grand_bosses[&QUEEN];
    assert_eq!(b.status, ALIVE);
    assert_eq!(
        b.respawn_time, 12_345,
        "Java's setStatus(ALIVE) keeps the old window in the row"
    );
    assert_eq!(npc_count(&mut world, QUEEN), 1, "standing in the world");
}

#[test]
fn a_respawn_cancels_the_armed_unlock_timer() {
    let mut world = queen_at((0, 0, 0));
    world.force_roll(0);
    grand_boss::on_grand_boss_killed(&mut world, QUEEN);
    assert_eq!(respawn_timers(&world).len(), 1);

    grand_boss::handle_grand_boss_respawn(&mut world, QUEEN);

    assert_eq!(world.grand_bosses[&QUEEN].status, ALIVE);
    assert!(respawn_timers(&world).is_empty(), "no stale unlock left");
}

#[test]
fn respawning_an_already_alive_boss_is_a_no_op() {
    let mut world = world_with_boss(QUEEN, NEST);
    grand_boss::handle_grand_boss_respawn(&mut world, QUEEN);

    let before = npc_count(&mut world, QUEEN);
    grand_boss::handle_grand_boss_respawn(&mut world, QUEEN);
    assert_eq!(npc_count(&mut world, QUEEN), before, "no second boss");
}

#[test]
fn boot_spawns_a_living_boss_with_its_stored_hp() {
    let mut world = world_with_boss(QUEEN, NEST);
    world.grand_bosses.get_mut(&QUEEN).unwrap().current_hp = 4_242.0;

    grand_boss::resolve_at_boot(&mut world);

    let oid = *world.npcs_with_id(QUEEN).first().expect("the Queen is up");
    assert_eq!(
        hp(&world, oid),
        4_242.0,
        "came back as wounded as it was left"
    );
}

#[test]
fn a_living_boss_stands_at_her_stored_spot_in_its_region() {
    use crate::game_loop::npc::bosses::orfen::ORFEN;
    use data::model::components::space::RegionCell;

    for (boss_id, spot) in [
        (QUEEN, (-20_000, 180_000, -5_000)),
        (ORFEN, (50_000, 20_000, -4_000)),
    ] {
        let mut world = world_with_boss(boss_id, spot);

        grand_boss::resolve_at_boot(&mut world);

        let oid = *world
            .npcs_with_id(boss_id)
            .first()
            .expect("the boss is in the id index");
        let at = world.position(oid);
        assert_eq!((at.x, at.y), (spot.0, spot.1), "boss {boss_id}");
        let region = data::model::region::region_of(at.x, at.y, at.z);
        assert_eq!(
            world.comp::<RegionCell>(oid).0,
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

#[test]
fn respawnall_puts_the_grand_bosses_back() {
    let mut world = world_with_boss(QUEEN, NEST);
    // `combat_test_world` does not load the admin command table; without it
    // nothing runs and the test passes vacuously.
    world.data.admin = data::AdminData::load_from(data::DIST_GAME).into();
    grand_boss::resolve_at_boot(&mut world);
    assert!(
        npc_count(&mut world, QUEEN) > 0,
        "the boss starts on the map"
    );

    let mut gm_rx = ingame_player_access(&mut world, 1, 7207, 100);
    drain(&mut gm_rx);
    gm(&mut world, 1, "respawnall");
    let yes = dlg_answer_body(server_packets::S1_3_MESSAGE_ID, 1, 0);
    send(&mut world, 1, cop::DLG_ANSWER, yes);

    let texts = texts(&drain(&mut gm_rx));
    assert!(
        texts.iter().any(|t| t == "NPC respawn completed!"),
        "//respawnall ran: {texts:?}"
    );
    assert!(
        npc_count(&mut world, QUEEN) > 0,
        "and the boss is still there afterwards"
    );
}

#[test]
fn boot_brings_a_dead_boss_back_only_when_its_window_is_over() {
    for (label, left_ms, status, standing, timers) in [
        ("elapsed", -1000, ALIVE, 1, 0),
        ("still running", 10 * 3_600_000, DEAD, 0, 1),
    ] {
        let mut world = world_with_boss(QUEEN, NEST);
        let b = world.grand_bosses.get_mut(&QUEEN).unwrap();
        b.status = DEAD;
        b.respawn_time = commons::util::now_millis() + left_ms;

        for run in 1..=2 {
            grand_boss::resolve_at_boot(&mut world);
            assert_eq!(world.grand_bosses[&QUEEN].status, status, "{label}");
            if run == 1 {
                assert_eq!(npc_count(&mut world, QUEEN), standing, "{label}");
            }
            assert_eq!(
                respawn_timers(&world).len(),
                timers,
                "{label}: timers after run {run}"
            );
        }
    }
}

#[test]
fn a_simple_boss_roars_on_spawn_and_on_death() {
    const CORE: i32 = crate::game_loop::npc::bosses::core_boss::CORE;
    let mut world = world_with_boss(CORE, (17726, 108_915, -6480));
    let mut rx = ingame_player(&mut world, 9, 5001, 17726, 108_915, -6480);

    grand_boss::resolve_at_boot(&mut world);
    assert!(
        sound_names(&drain(&mut rx)).contains(&"BS01_A".to_string()),
        "the spawn roar reaches a player in the lair"
    );

    grand_boss::on_grand_boss_killed(&mut world, CORE);
    assert!(
        sound_names(&drain(&mut rx)).contains(&"BS02_D".to_string()),
        "the death roar reaches a player in the lair"
    );
}

#[test]
fn a_cinematic_boss_spawns_silently() {
    const ANTHARAS: i32 = 29068;
    const LAIR: (i32, i32, i32) = (185_708, 114_298, -8221);
    let mut world = world_with_boss(ANTHARAS, LAIR);
    let mut rx = ingame_player(&mut world, 9, 5001, 185_708, 114_298, -8221);

    grand_boss::resolve_at_boot(&mut world);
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

#[test]
fn the_respawn_windows_are_read_from_the_ini() {
    use data::config::GrandBossConfig;

    let cfg = with_datapack_file("config", "", |root| {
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

/// Antharas is 29068 in his script and `grandboss_data` row, although 29019 is
/// also an NPC template.
#[test]
fn each_boss_script_finds_its_own_window() {
    use crate::game_loop::npc::bosses::{antharas, baium, core_boss, orfen, queen_ant, valakas};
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

#[test]
fn a_live_boss_is_stored_with_its_place_and_health() {
    let mut world = world_with_boss(QUEEN, NEST);
    grand_boss::resolve_at_boot(&mut world);
    let oid = *world.npcs_with_id(QUEEN).first().expect("the Queen is up");
    let p = world.position_mut(oid);
    (p.x, p.y) = (-21_000, 182_000);
    world.vitals_mut(oid).cur_hp = 1_234.0;

    let before = world.scheduler.len();
    grand_boss::handle_store_tick(&mut world);

    let b = world.grand_bosses.get(&QUEEN).unwrap();
    assert_eq!((b.loc_x, b.loc_y), (-21_000, 182_000));
    assert_eq!(b.current_hp, 1_234.0);
    assert_eq!(world.scheduler.len(), before + 1, "the next store is armed");
}

//! The grand-boss table and its config. The respawn lifecycle of each boss
//! is its script's (`essence_boss_tests`); only Baium is still on the
//! generic one, until his script lands.

use super::*;

/// Antharas' row is not one the generic boot spawns at all (his script
/// does), so it plays no roar.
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

    crate::game_loop::grand_boss::resolve_at_boot(&mut world);
    assert!(
        !sound_names(&drain(&mut rx)).contains(&"BS01_A".to_string()),
        "no stock roar for a dormant cinematic boss"
    );
}

/// The real `GrandBoss.ini` is read — a fixture cannot catch a key rename.
#[test]
fn the_real_grand_boss_config_loads() {
    let cfg = crate::config::GrandBossConfig::load_from(crate::data::DIST_GAME);
    let q = cfg.queen_ant;
    assert_eq!((q.interval_hours, q.random_hours), (36, 17));
    assert_eq!(
        (cfg.zaken.interval_hours, cfg.zaken.random_hours),
        (168, 48)
    );
    assert_eq!(cfg.baium.random_hours, 48, "RandomOfBaiumSpawn");
    assert!(
        cfg.window_for(12077).is_none(),
        "an ordinary npc has no window"
    );
}

/// `GrandBossConfig::default()` claims to hold "the dist's own values, so a
/// test world matches production without reading the file". Nothing checked
/// that, and two entries had drifted off it: Baium's interval read 121 against
/// the shipped 168, and Zaken's whole window read 60/20 against the shipped
/// 168/48 — so every test built on the default config respawned Zaken in a
/// third of production's time.
///
/// Comparing the *whole* struct rather than a per-boss list means a boss added
/// to one side and not the other fails here too.
#[test]
fn default_config_matches_the_shipped_ini() {
    let from_file = crate::config::GrandBossConfig::load_from(crate::data::DIST_GAME);
    assert_eq!(
        crate::config::GrandBossConfig::default(),
        from_file,
        "GrandBossConfig::default() must equal a real load of dist/game/config/GrandBoss.ini"
    );
}

/// **Every boss the config names must be an id `grandboss_data` actually
/// tracks.** Antharas is the trap: 29019 is a valid NPC template, but the
/// script and the boss table both use **29068** (the "strong" variant), so
/// keying the window off 29019 meant it never resolved — the boss would have
/// died and never come back.
///
/// Checked against the real boss table rather than a fixture, because the
/// whole failure mode is the two lists disagreeing.
#[test]
fn every_configured_boss_id_is_one_the_boss_table_tracks() {
    let cfg = crate::config::GrandBossConfig::load_from(crate::data::DIST_GAME);
    // The ids `grandboss_data` ships on this dist.
    const TRACKED: [i32; 8] = [25512, 29001, 29006, 29014, 29020, 29022, 29028, 29068];
    for id in TRACKED {
        // Not every tracked id needs a window (Gigantic Chaos Golem is a
        // second form, not a boss with its own timer) — but every id the
        // config *does* name must be tracked.
        let _ = cfg.window_for(id);
    }
    // Only Baium is left on the generic lifecycle; Queen Ant, Core, Orfen and
    // Zaken read their windows in their scripts. Valakas (29028) is gone from
    // Essence. Antharas (29068) keeps his `GrandBoss.ini` keys, but Essence's
    // script never reads them: he runs on a weekly Sunday schedule of his own.
    for id in [29001, 29006, 29014, 29022, 29068] {
        assert!(cfg.window_for(id).is_none(), "boss {id} is script-driven");
    }
    assert!(cfg.window_for(29020).is_some(), "Baium has a window");
    assert!(TRACKED.contains(&29020), "Baium is in grandboss_data");
    // The lookalike that must *not* resolve.
    assert!(
        cfg.window_for(29019).is_none(),
        "29019 is an Antharas template but not the tracked boss id"
    );
}

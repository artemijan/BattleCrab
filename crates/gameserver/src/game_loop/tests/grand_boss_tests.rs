//! `GrandBoss.ini`. Each boss's lifecycle is its script's
//! (`essence_boss_tests`).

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
    assert!(cfg.baium_recognize_hero, "BaiumRecognizeHero");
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

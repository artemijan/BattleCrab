//! `GrandBoss.ini` — the per-boss respawn windows.
//!
//! Every grand boss respawns a configured number of **hours** after death,
//! plus or minus a random spread: Java's
//! `(INTERVAL + getRandom(-RANDOM, RANDOM)) * 3600000L`. Baium ships an
//! interval with no `Random` key, so the spread defaults to 0 rather than
//! being assumed symmetric — and Java's `Config` reads no `RandomOfBaiumSpawn`
//! either, so the key is *expected* absent. The `Random` lookup therefore uses
//! [`PropertiesParser::get_int_opt`], which stays quiet on an absent key: with
//! plain `get_int` every boot logged a missing-property warning for a key that
//! is correctly missing, which is exactly the noise that trains an operator to
//! ignore the ones that matter.

use commons::config::PropertiesParser;

const GRAND_BOSS_CONFIG_FILE: &str = "config/GrandBoss.ini";

/// One boss's respawn window, in hours.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RespawnWindow {
    pub interval_hours: i32,
    /// `± this many hours`. 0 for a boss with no `RandomOf…Spawn` key.
    pub random_hours: i32,
}

impl RespawnWindow {
    const MILLIS_PER_HOUR: i64 = 3_600_000;

    /// Java's `INTERVAL * 3600000 + getRandom(-RANDOM * 3600000, RANDOM * 3600000)`:
    /// the spread is drawn in **milliseconds**, so a boss can come back at any
    /// minute, not on the hour. `roll(bound)` is `Rnd.get(bound)`, `[0, bound)`;
    /// both ends of Java's range are inclusive, hence `2r + 1`. A spread wider
    /// than an `i32` roll (about ±298 h) is clamped to it.
    ///
    /// Never below one hour, so a config with `RANDOM > INTERVAL` cannot respawn
    /// a boss before his body has gone (Java would arm a negative timer).
    pub fn delay_millis(&self, roll: impl FnOnce(i32) -> i32) -> i64 {
        let range = i64::from(self.random_hours.max(0)) * Self::MILLIS_PER_HOUR;
        let range = range.min(i64::from(i32::MAX - 1) / 2);
        let spread = if range > 0 {
            i64::from(roll((range * 2 + 1) as i32)) - range
        } else {
            0
        };
        (i64::from(self.interval_hours) * Self::MILLIS_PER_HOUR + spread).max(Self::MILLIS_PER_HOUR)
    }
}

/// Whom a gatekeeper lets through: how many, and of what levels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EntryLimits {
    pub min_players: i32,
    pub max_players: i32,
    pub min_level: i32,
    pub max_level: i32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GrandBossConfig {
    /// These two return on days of the week, not after a window.
    pub anakim: EntryLimits,
    pub lilith: EntryLimits,
    pub antharas: RespawnWindow,
    /// `AntharasWaitTime` — minutes between the first group entering the lair
    /// (WAITING) and Antharas teleporting in (`SPAWN_ANTHARAS`).
    pub antharas_wait_minutes: i32,
    /// `AntharasRecognizeHero`, `ValakasRecognizeHero`, `BaiumRecognizeHero`:
    /// whether the boss names a hero on the screen when the fight begins.
    pub antharas_recognize_hero: bool,
    pub valakas_recognize_hero: bool,
    pub baium_recognize_hero: bool,
    pub valakas: RespawnWindow,
    /// `ValakasWaitTime` — minutes between the first player entering the lair
    /// (WAITING) and the `"beginning"` cinematic/spawn.
    pub valakas_wait_minutes: i32,
    pub baium: RespawnWindow,
    pub core: RespawnWindow,
    pub orfen: RespawnWindow,
    pub queen_ant: RespawnWindow,
    pub beleth: RespawnWindow,
    /// Minutes from the first player in his chamber to Beleth.
    pub beleth_wait_minutes: i32,
    /// How many the Wormhole takes.
    pub beleth_min_players: i32,
    pub beleth_max_players: i32,
    pub trasken: RespawnWindow,
    /// How many Daichir lets in, and from what level.
    pub trasken_min_players: i32,
    pub trasken_max_players: i32,
    pub trasken_min_level: i32,
    pub lindvior: RespawnWindow,
    /// How many Kato Sicanus lets in, and from what level.
    pub lindvior_min_players: i32,
    pub lindvior_max_players: i32,
    pub lindvior_min_level: i32,
    pub helios: RespawnWindow,
    /// How long after Kekropus lets a raid up Helios shows himself.
    pub helios_wait_minutes: i32,
    pub helios_min_players: i32,
    pub helios_min_level: i32,
    pub ramona: RespawnWindow,
    /// How many must be in her room before she can be fought.
    pub ramona_min_players: i32,
    pub kelbim: RespawnWindow,
    /// How long after a raid is in the castle Kelbim comes.
    pub kelbim_wait_minutes: i32,
    pub kelbim_min_players: i32,
    pub kelbim_max_players: i32,
}

impl Default for GrandBossConfig {
    fn default() -> Self {
        // The dist's own values, so a test world matches production without
        // reading the file. Held to that claim by
        // `grand_boss_tests::default_config_matches_the_shipped_ini`, which
        // compares the whole struct against a real load — Baium's interval and
        // Zaken's whole window had both drifted off the shipped values while
        // this comment went on asserting they had not.
        Self {
            anakim: EntryLimits {
                min_players: 98,
                max_players: 120,
                min_level: 90,
                max_level: 94,
            },
            lilith: EntryLimits {
                min_players: 98,
                max_players: 120,
                min_level: 85,
                max_level: 89,
            },
            antharas: RespawnWindow {
                interval_hours: 264,
                random_hours: 72,
            },
            antharas_wait_minutes: 20,
            antharas_recognize_hero: true,
            valakas_recognize_hero: true,
            baium_recognize_hero: true,
            valakas: RespawnWindow {
                interval_hours: 264,
                random_hours: 72,
            },
            valakas_wait_minutes: 30,
            baium: RespawnWindow {
                interval_hours: 168,
                random_hours: 48,
            },
            core: RespawnWindow {
                interval_hours: 60,
                random_hours: 24,
            },
            orfen: RespawnWindow {
                interval_hours: 48,
                random_hours: 20,
            },
            queen_ant: RespawnWindow {
                interval_hours: 36,
                random_hours: 17,
            },
            beleth: RespawnWindow {
                interval_hours: 192,
                random_hours: 148,
            },
            beleth_wait_minutes: 5,
            beleth_min_players: 49,
            beleth_max_players: 350,
            trasken: RespawnWindow {
                interval_hours: 264,
                random_hours: 72,
            },
            trasken_min_players: 49,
            trasken_max_players: 112,
            trasken_min_level: 85,
            lindvior: RespawnWindow {
                interval_hours: 264,
                random_hours: 72,
            },
            lindvior_min_players: 49,
            lindvior_max_players: 112,
            lindvior_min_level: 99,
            helios: RespawnWindow {
                interval_hours: 264,
                random_hours: 72,
            },
            helios_wait_minutes: 10,
            helios_min_players: 70,
            helios_min_level: 99,
            ramona: RespawnWindow {
                interval_hours: 72,
                random_hours: 48,
            },
            ramona_min_players: 7,
            kelbim: RespawnWindow {
                interval_hours: 48,
                random_hours: 24,
            },
            kelbim_wait_minutes: 5,
            kelbim_min_players: 21,
            kelbim_max_players: 35,
        }
    }
}

impl GrandBossConfig {
    pub fn load() -> Self {
        Self::load_from("")
    }

    pub fn load_from(base: &str) -> Self {
        let d = Self::default();
        let p = PropertiesParser::load_rel(base, GRAND_BOSS_CONFIG_FILE);
        let w = |name: &str, def: RespawnWindow| RespawnWindow {
            interval_hours: p.get_int(&format!("IntervalOf{name}Spawn"), def.interval_hours),
            random_hours: p
                .get_int_opt(&format!("RandomOf{name}Spawn"))
                .unwrap_or(def.random_hours),
        };
        Self {
            anakim: EntryLimits {
                min_players: p.get_int("AnakimMinPlayers", d.anakim.min_players),
                max_players: p.get_int("AnakimMaxPlayers", d.anakim.max_players),
                min_level: p.get_int("AnakimMinPlayerLvl", d.anakim.min_level),
                max_level: p.get_int("AnakimMaxPlayerLvl", d.anakim.max_level),
            },
            lilith: EntryLimits {
                min_players: p.get_int("LilithMinPlayers", d.lilith.min_players),
                max_players: p.get_int("LilithMaxPlayers", d.lilith.max_players),
                min_level: p.get_int("LilithMinPlayerLvl", d.lilith.min_level),
                max_level: p.get_int("LilithMaxPlayerLvl", d.lilith.max_level),
            },
            antharas: w("Antharas", d.antharas),
            antharas_wait_minutes: p.get_int("AntharasWaitTime", d.antharas_wait_minutes),
            antharas_recognize_hero: p.get_bool("AntharasRecognizeHero", d.antharas_recognize_hero),
            valakas_recognize_hero: p.get_bool("ValakasRecognizeHero", d.valakas_recognize_hero),
            baium_recognize_hero: p.get_bool("BaiumRecognizeHero", d.baium_recognize_hero),
            valakas: w("Valakas", d.valakas),
            valakas_wait_minutes: p.get_int("ValakasWaitTime", d.valakas_wait_minutes),
            baium: w("Baium", d.baium),
            core: w("Core", d.core),
            orfen: w("Orfen", d.orfen),
            queen_ant: w("QueenAnt", d.queen_ant),
            beleth: w("Beleth", d.beleth),
            beleth_wait_minutes: p.get_int("BelethWaitTime", d.beleth_wait_minutes),
            beleth_min_players: p.get_int("BelethMinPlayers", d.beleth_min_players),
            beleth_max_players: p.get_int("BelethMaxPlayers", d.beleth_max_players),
            trasken: w("Trasken", d.trasken),
            trasken_min_players: p.get_int("TraskenMinPlayers", d.trasken_min_players),
            trasken_max_players: p.get_int("TraskenMaxPlayers", d.trasken_max_players),
            trasken_min_level: p.get_int("TraskenMinPlayerLvl", d.trasken_min_level),
            lindvior: w("Lindvior", d.lindvior),
            lindvior_min_players: p.get_int("LindviorMinPlayers", d.lindvior_min_players),
            lindvior_max_players: p.get_int("LindviorMaxPlayers", d.lindvior_max_players),
            lindvior_min_level: p.get_int("LindviorMinPlayerLvl", d.lindvior_min_level),
            helios: w("Helios", d.helios),
            helios_wait_minutes: p.get_int("HeliosWaitTime", d.helios_wait_minutes),
            helios_min_players: p.get_int("HeliosMinPlayers", d.helios_min_players),
            helios_min_level: p.get_int("HeliosMinPlayerLvl", d.helios_min_level),
            ramona: w("Ramona", d.ramona),
            ramona_min_players: p.get_int("RamonaMinPlayers", d.ramona_min_players),
            kelbim: w("Kelbim", d.kelbim),
            kelbim_wait_minutes: p.get_int("KelbimWaitTime", d.kelbim_wait_minutes),
            kelbim_min_players: p.get_int("KelbimMinPlayers", d.kelbim_min_players),
            kelbim_max_players: p.get_int("KelbimMaxPlayers", d.kelbim_max_players),
        }
    }

    /// The window for a boss NPC id, or `None` for an id with no configured
    /// window — which is how a non-grand-boss reaches this by mistake.
    ///
    /// **The ids here are the ones `grandboss_data` tracks, which are not
    /// always the obvious ones.** Antharas is **29068** (the "strong" variant
    /// the script actually uses), not 29019 — that id exists as an NPC
    /// template but has no boss row, so keying off it meant Antharas's respawn
    /// window never resolved at all. Verified against both
    /// `Antharas.java`'s `ANTHARAS = 29068` and the `grandboss_data` rows.
    pub fn window_for(&self, boss_npc_id: i32) -> Option<RespawnWindow> {
        Some(match boss_npc_id {
            29068 => self.antharas,
            29028 => self.valakas,
            29020 => self.baium,
            29006 => self.core,
            29014 => self.orfen,
            29001 => self.queen_ant,
            29118 => self.beleth,
            29197 => self.trasken,
            29240 => self.lindvior,
            29305 => self.helios,
            26124 => self.kelbim,
            _ => return None,
        })
    }
}

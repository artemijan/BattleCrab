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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GrandBossConfig {
    pub antharas: RespawnWindow,
    /// `AntharasWaitTime` — minutes between the first group entering the lair
    /// (WAITING) and Antharas teleporting in (`SPAWN_ANTHARAS`).
    pub antharas_wait_minutes: i32,
    pub baium: RespawnWindow,
    pub core: RespawnWindow,
    pub orfen: RespawnWindow,
    pub queen_ant: RespawnWindow,
    /// `BalokTime`'s hour and minute: the daily start of the Balok battle.
    pub balok_hour: i32,
    pub balok_minute: i32,
    /// `BalokPointsPerMonster`.
    pub balok_points_per_monster: i32,
    /// `DisableRaidBossHealFromPlayers` — a player's heal passes over raid
    /// bosses (`SkillCaster.callSkill`).
    pub disable_raidboss_heal_from_players: bool,
    /// `DisableRaidBossBuffFromPlayers` — likewise for a buff.
    pub disable_raidboss_buff_from_players: bool,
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
            antharas: RespawnWindow {
                interval_hours: 264,
                random_hours: 72,
            },
            antharas_wait_minutes: 20,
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
            balok_hour: 20,
            balok_minute: 30,
            balok_points_per_monster: 10,
            disable_raidboss_heal_from_players: false,
            disable_raidboss_buff_from_players: false,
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
        // `BalokTime`: "HH:MM". Java throws on a malformed value; here the
        // half that does not parse keeps the default.
        let balok_time = p.get_string("BalokTime", "20:30");
        let mut balok = balok_time.trim().split(':');
        let mut part = |def: i32| {
            balok
                .next()
                .and_then(|v| v.trim().parse().ok())
                .unwrap_or(def)
        };
        let balok_hour = part(d.balok_hour);
        let balok_minute = part(d.balok_minute);
        Self {
            antharas: w("Antharas", d.antharas),
            antharas_wait_minutes: p.get_int("AntharasWaitTime", d.antharas_wait_minutes),
            baium: w("Baium", d.baium),
            core: w("Core", d.core),
            orfen: w("Orfen", d.orfen),
            queen_ant: w("QueenAnt", d.queen_ant),
            balok_hour,
            balok_minute,
            balok_points_per_monster: p
                .get_int("BalokPointsPerMonster", d.balok_points_per_monster),
            disable_raidboss_heal_from_players: p.get_bool(
                "DisableRaidBossHealFromPlayers",
                d.disable_raidboss_heal_from_players,
            ),
            disable_raidboss_buff_from_players: p.get_bool(
                "DisableRaidBossBuffFromPlayers",
                d.disable_raidboss_buff_from_players,
            ),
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
            29020 => self.baium,
            29006 => self.core,
            29014 => self.orfen,
            29001 => self.queen_ant,
            _ => return None,
        })
    }
}

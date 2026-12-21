//! `Custom/Captcha.ini` — the bot check: after enough monster kills a player
//! is shown a picture and has to type what it says
//! (`game_loop::moderation::captcha`). Off on this dist.

use commons::config::PropertiesParser;

pub const CAPTCHA_CONFIG_FILE: &str = "config/Custom/Captcha.ini";

#[derive(Debug, Clone)]
pub struct CaptchaConfig {
    /// `EnableCaptcha`.
    pub enabled: bool,
    /// `KillCounter` — kills before a check, plus a roll below
    /// [`Self::kill_counter_randomization`].
    pub kill_counter: i32,
    pub kill_counter_randomization: i32,
    /// `KillCounterReset` / `KillCounterResetTime` (minutes in the file,
    /// milliseconds here): a pause this long starts the count over.
    pub kill_counter_reset: bool,
    pub kill_counter_reset_ms: i64,
    /// `ValidationTime` — seconds to answer.
    pub validation_time: i32,
    /// `CaptchaAttempts` — wrong answers allowed, the last one included.
    pub attempts: i32,
    /// `Punishment` — 0 to town, 1 kick, 2 jail, 3 ban.
    pub punishment: i32,
    /// `JailTime` in minutes, 0 for ever; `DoubleJailTime` doubles it for each
    /// jailing inside 24 hours.
    pub jail_time: i32,
    pub double_jail_time: bool,
}

impl Default for CaptchaConfig {
    fn default() -> Self {
        // Java's defaults, spelled out: reading them off an empty parser would
        // warn about every key each time a default config is built.
        Self {
            enabled: false,
            kill_counter: 100,
            kill_counter_randomization: 50,
            kill_counter_reset: false,
            kill_counter_reset_ms: 20 * 60_000,
            validation_time: 60,
            attempts: 2,
            punishment: 0,
            jail_time: 2,
            double_jail_time: false,
        }
    }
}

impl CaptchaConfig {
    pub fn load_from(root: &str) -> Self {
        Self::from_parser(&PropertiesParser::load_rel(root, CAPTCHA_CONFIG_FILE))
    }

    pub fn from_parser(p: &PropertiesParser) -> Self {
        Self {
            enabled: p.get_bool("EnableCaptcha", false),
            kill_counter: p.get_int("KillCounter", 100),
            kill_counter_randomization: p.get_int("KillCounterRandomization", 50),
            kill_counter_reset: p.get_bool("KillCounterReset", false),
            kill_counter_reset_ms: i64::from(p.get_int("KillCounterResetTime", 20)) * 60_000,
            validation_time: p.get_int("ValidationTime", 60),
            attempts: p.get_int("CaptchaAttempts", 2),
            punishment: p.get_int("Punishment", 0),
            jail_time: p.get_int("JailTime", 2),
            double_jail_time: p.get_bool("DoubleJailTime", false),
        }
    }
}

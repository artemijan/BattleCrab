//! `Custom/Captcha.ini` (Java `CaptchaConfig`): the anti-bot captcha
//! (`game_loop::character::captcha`). Off in this dist.

use commons::config::PropertiesParser;

pub const CAPTCHA_CONFIG_FILE: &str = "config/Custom/Captcha.ini";

#[derive(Debug, Clone)]
pub struct CaptchaConfig {
    /// `EnableCaptcha` (False here): the kill counter.
    pub enabled: bool,
    /// `KillCounter`: the kills before a captcha.
    pub kill_counter: i32,
    /// `KillCounterRandomization`: up to this many more.
    pub kill_counter_randomization: i32,
    /// `KillCounterReset`: a pause in the killing restarts the count.
    pub kill_counter_reset: bool,
    /// `KillCounterResetTime`, read in minutes and kept in ms (an int, as
    /// Java's `* 60000`).
    pub kill_counter_reset_time_ms: i32,
    /// `ValidationTime`, minutes to answer.
    pub validation_minutes: i32,
}

impl Default for CaptchaConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            kill_counter: 100,
            kill_counter_randomization: 50,
            kill_counter_reset: false,
            kill_counter_reset_time_ms: 20 * 60_000,
            validation_minutes: 60,
        }
    }
}

impl CaptchaConfig {
    pub fn load_from(root: &str) -> Self {
        let p = PropertiesParser::load_rel(root, CAPTCHA_CONFIG_FILE);
        Self {
            enabled: p.get_bool("EnableCaptcha", false),
            kill_counter: p.get_int("KillCounter", 100),
            kill_counter_randomization: p.get_int("KillCounterRandomization", 50),
            kill_counter_reset: p.get_bool("KillCounterReset", false),
            kill_counter_reset_time_ms: p.get_int("KillCounterResetTime", 20).wrapping_mul(60_000),
            validation_minutes: p.get_int("ValidationTime", 60),
        }
    }
}

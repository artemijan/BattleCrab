use commons::config::{IniSection, PropertiesParser};

#[derive(Debug, Clone)]
pub struct CaptchaConfig {
    pub enabled: bool,
    pub kill_counter: i32,
    pub kill_counter_randomization: i32,
    /// The ini gives minutes; milliseconds here.
    pub kill_counter_reset: bool,
    pub kill_counter_reset_ms: i64,
    pub validation_time: i32,
    pub attempts: i32,
    /// 0 to town, 1 kick, 2 jail, 3 ban.
    pub punishment: i32,
    /// Minutes, 0 for ever.
    pub jail_time: i32,
    pub double_jail_time: bool,
}

impl Default for CaptchaConfig {
    fn default() -> Self {
        // Spelled out: reading them off an empty parser would warn about every
        // key.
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

impl IniSection for CaptchaConfig {
    const FILE: &'static str = "config/Custom/Captcha.ini";

    fn from_parser(p: &PropertiesParser) -> Self {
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

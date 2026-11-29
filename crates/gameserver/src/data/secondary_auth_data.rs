//! `config/SecondaryAuth.xml`, as Java's `SecondaryAuthData` reads it: the
//! second-password switch, the wrong-attempt limit, the ban length in
//! minutes, the recovery link and the forbidden passwords. The client side
//! is `game_loop::client::secondary_auth`.
//!
//! As Java reads it, each value is the element's raw text: `enabled` is
//! `Boolean.parseBoolean`, so only `true` in any case enables it.

use std::collections::BTreeSet;

use crate::data::xml;
use quick_xml::events::Event;
use tracing::info;

pub const SECONDARY_AUTH_FILE: &str = "config/SecondaryAuth.xml";

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct SecondaryAuthData {
    pub enabled: bool,
    pub max_attempts: i32,
    /// Minutes.
    pub ban_time: i32,
    pub recovery_link: String,
    pub forbidden_passwords: BTreeSet<String>,
}

impl Default for SecondaryAuthData {
    fn default() -> Self {
        Self {
            enabled: false,
            max_attempts: 5,
            ban_time: 480,
            recovery_link: String::new(),
            forbidden_passwords: BTreeSet::new(),
        }
    }
}

impl SecondaryAuthData {
    pub fn load_from(root: &str) -> Self {
        let mut data = Self::default();
        if let Ok(content) = std::fs::read_to_string(format!("{root}{SECONDARY_AUTH_FILE}")) {
            data.parse(&content);
        }
        info!(
            "SecondaryAuthData: Loaded {} forbidden passwords.",
            data.forbidden_passwords.len()
        );
        data
    }

    fn parse(&mut self, content: &str) {
        let mut path: Vec<String> = Vec::new();
        for event in xml::events(content) {
            match event {
                Event::Start(e) => path.push(e.name().as_ref().to_ascii_lowercase()),
                Event::End(_) => {
                    path.pop();
                }
                Event::Text(t) => {
                    let text = t.into_inner().into_owned();
                    let at: Vec<&str> = path.iter().map(String::as_str).collect();
                    match at.as_slice() {
                        ["list", "enabled"] => self.enabled = text.eq_ignore_ascii_case("true"),
                        ["list", "maxattempts"] => {
                            if let Ok(v) = text.parse() {
                                self.max_attempts = v;
                            }
                        }
                        ["list", "bantime"] => {
                            if let Ok(v) = text.parse() {
                                self.ban_time = v;
                            }
                        }
                        ["list", "recoverylink"] => self.recovery_link = text,
                        ["list", "forbiddenpasswords", "password"] => {
                            self.forbidden_passwords.insert(text);
                        }
                        _ => {}
                    }
                }
                _ => {}
            }
        }
    }

    /// `isForbiddenPassword`.
    pub fn is_forbidden_password(&self, password: &str) -> bool {
        self.forbidden_passwords.contains(password)
    }
}

#[cfg(test)]
mod tests {
    /// The dist's file: off, five attempts, an eight-hour ban.
    #[test]
    fn loads_the_dist_settings() {
        let data = super::SecondaryAuthData::load_from(crate::data::DIST_GAME);
        assert!(!data.enabled);
        assert_eq!((data.max_attempts, data.ban_time), (5, 480));
        assert_eq!(data.recovery_link, "http://www.google.com");
        assert!(data.is_forbidden_password("123456"));
        assert!(!data.is_forbidden_password("192837"));
    }
}

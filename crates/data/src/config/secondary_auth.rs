//! `config/SecondaryAuth.xml` — port of `data/xml/SecondaryAuthData`: the
//! character-select PIN (`SecondaryPasswordAuth`). Off on this dist
//! (`<enabled>false</enabled>`); the whole path runs when an operator turns
//! it on.

use rustc_hash::FxHashSet;

pub const SECONDARY_AUTH_FILE: &str = "config/SecondaryAuth.xml";

#[derive(Debug, Clone)]
pub struct SecondaryAuthConfig {
    /// `<enabled>` — `CharacterSelect` asks for the PIN first.
    pub enabled: bool,
    /// `<maxAttempts>` — the wrong tries that end in a temporary ban.
    pub max_attempts: i32,
    /// `<banTime>` — that ban, in minutes (`sendTempBan`).
    pub ban_time: i32,
    /// `<recoveryLink>` — passed to the login server's ban mail.
    pub recovery_link: String,
    /// `<forbiddenPasswords>` — PINs `validatePassword` refuses.
    pub forbidden_passwords: FxHashSet<String>,
}

impl Default for SecondaryAuthConfig {
    /// `SecondaryAuthData`'s field initialisers (the file absent).
    fn default() -> Self {
        Self {
            enabled: false,
            max_attempts: 5,
            ban_time: 480,
            recovery_link: String::new(),
            forbidden_passwords: FxHashSet::default(),
        }
    }
}

impl SecondaryAuthConfig {
    pub fn load_from(root: &str) -> Self {
        match std::fs::read_to_string(format!("{root}{SECONDARY_AUTH_FILE}")) {
            Ok(xml) => Self::parse(&xml),
            Err(e) => {
                tracing::warn!("SecondaryAuthData: could not read {SECONDARY_AUTH_FILE}: {e}");
                Self::default()
            }
        }
    }

    /// `SecondaryAuthData.parseDocument`: the children of `<list>`, by their
    /// text content. A value that does not parse stops the read there, as
    /// Java's single `try` around the walk does, keeping what came before.
    pub fn parse(xml: &str) -> Self {
        use quick_xml::events::Event;
        let mut out = Self::default();
        let mut reader = quick_xml::Reader::from_str(xml);
        let mut buf = Vec::new();
        // Whether the text being read sits in `<forbiddenPasswords>`.
        let mut in_forbidden = false;
        let mut text = String::new();
        loop {
            match reader.read_event_into(&mut buf) {
                Ok(Event::Start(e)) => {
                    let name = e.name().as_ref().to_lowercase();
                    if name == "forbiddenpasswords" {
                        in_forbidden = true;
                    }
                    text.clear();
                }
                Ok(Event::Text(t)) => {
                    text.push_str(t.as_ref());
                }
                Ok(Event::End(e)) => {
                    let name = e.name().as_ref().to_lowercase();
                    let value = text.trim().to_string();
                    let ok = match name.as_str() {
                        "enabled" => {
                            // `Boolean.parseBoolean`: "true" in any case, else false.
                            out.enabled = value.eq_ignore_ascii_case("true");
                            true
                        }
                        "maxattempts" => value.parse().map(|v| out.max_attempts = v).is_ok(),
                        "bantime" => value.parse().map(|v| out.ban_time = v).is_ok(),
                        "recoverylink" => {
                            out.recovery_link = value;
                            true
                        }
                        "password" if in_forbidden => {
                            out.forbidden_passwords.insert(value);
                            true
                        }
                        "forbiddenpasswords" => {
                            in_forbidden = false;
                            true
                        }
                        _ => true,
                    };
                    if !ok {
                        tracing::warn!("SecondaryAuthData: bad <{name}> value; stopping the read.");
                        break;
                    }
                    text.clear();
                }
                Ok(Event::Eof) => break,
                Err(e) => {
                    tracing::warn!("SecondaryAuthData: parse error: {e}");
                    break;
                }
                _ => {}
            }
            buf.clear();
        }
        out
    }

    /// `SecondaryAuthData.isForbiddenPassword`.
    #[must_use]
    pub fn is_forbidden_password(&self, password: &str) -> bool {
        self.forbidden_passwords.contains(password)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A bad number stops the read there and keeps what came before; a
    /// `<password>` counts only inside `<forbiddenPasswords>`.
    #[test]
    fn the_read_stops_at_a_bad_value_and_keeps_what_came_before() {
        let c = SecondaryAuthConfig::parse(
            "<list>\
             <enabled>TRUE</enabled>\
             <maxAttempts>3</maxAttempts>\
             <forbiddenPasswords><password> 1234 </password></forbiddenPasswords>\
             <password>5678</password>\
             <banTime>soon</banTime>\
             <recoveryLink>http://example.com</recoveryLink>\
             </list>",
        );
        assert!(c.enabled, "`true` in any case");
        assert_eq!(c.max_attempts, 3);
        assert!(c.is_forbidden_password("1234"), "trimmed");
        assert!(!c.is_forbidden_password("5678"), "outside the list");
        assert_eq!(c.ban_time, 480, "the bad value leaves the default");
        assert_eq!(c.recovery_link, "", "nothing is read after it");
    }
}

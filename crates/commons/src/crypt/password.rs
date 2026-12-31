use std::sync::LazyLock;

use base64::Engine;
use base64::engine::general_purpose::{STANDARD, STANDARD_NO_PAD};
use hmac::{Hmac, KeyInit, Mac};
use sha1::{Digest, Sha1};
use sha2::Sha256;
use subtle::ConstantTimeEq;
use tokio::sync::Semaphore;

const SCHEME: &str = "pbkdf2-sha256";
const SALT_LEN: usize = 16;

const ITERATIONS: u32 = if cfg!(debug_assertions) {
    1_000
} else {
    600_000
};

static HASHING: LazyLock<Semaphore> = LazyLock::new(|| {
    let cores = std::thread::available_parallelism().map_or(1, usize::from);
    Semaphore::new((cores / 2).max(1))
});

fn pbkdf2(password: &[u8], salt: &[u8], iterations: u32) -> [u8; 32] {
    let keyed = Hmac::<Sha256>::new_from_slice(password).expect("HMAC takes a key of any length");
    let mut first = keyed.clone();
    first.update(salt);
    first.update(&1u32.to_be_bytes());
    let mut block: [u8; 32] = first.finalize().into_bytes().into();
    let mut key = block;
    for _ in 1..iterations {
        let mut next = keyed.clone();
        next.update(&block);
        block = next.finalize().into_bytes().into();
        for (k, b) in key.iter_mut().zip(block) {
            *k ^= b;
        }
    }
    key
}

fn parse(stored: &str) -> Option<(u32, Vec<u8>, Vec<u8>)> {
    let mut parts = stored.split('$');
    if parts.next()? != SCHEME {
        return None;
    }
    let iterations = parts.next()?.parse().ok()?;
    let salt = STANDARD_NO_PAD.decode(parts.next()?).ok()?;
    let key = STANDARD_NO_PAD.decode(parts.next()?).ok()?;
    parts.next().is_none().then_some((iterations, salt, key))
}

#[must_use]
pub fn hash_password(password: &str) -> String {
    let mut salt = [0u8; SALT_LEN];
    crate::util::rnd::fill_bytes(&mut salt);
    let key = pbkdf2(password.as_bytes(), &salt, ITERATIONS);
    format!(
        "{SCHEME}${ITERATIONS}${}${}",
        STANDARD_NO_PAD.encode(salt),
        STANDARD_NO_PAD.encode(key)
    )
}

/// An empty `stored` (no such account) matches nothing. Every call costs a full
/// hash, also then: a quick answer would tell which accounts exist.
#[must_use]
pub fn verify_password(password: &str, stored: &str) -> bool {
    if let Some((iterations, salt, key)) = parse(stored) {
        pbkdf2(password.as_bytes(), &salt, iterations)
            .ct_eq(&key)
            .into()
    } else {
        std::hint::black_box(pbkdf2(password.as_bytes(), &[0; SALT_LEN], ITERATIONS));
        sha1_password(password)
            .as_bytes()
            .ct_eq(stored.as_bytes())
            .into()
    }
}

#[must_use]
pub fn password_needs_upgrade(stored: &str) -> bool {
    parse(stored).is_none_or(|(iterations, ..)| iterations < ITERATIONS)
}

/// Unsalted SHA-1: only for old rows and the second password's PIN, never for a
/// new account password.
#[must_use]
pub fn sha1_password(password: &str) -> String {
    STANDARD.encode(Sha1::digest(password.as_bytes()))
}

/// Runs password hashing on a blocking thread, a few at a time; on an async
/// worker it would stall its connections.
///
/// # Panics
///
/// When `work` does.
pub async fn run_password_hashing<T, F>(work: F) -> T
where
    T: Send + 'static,
    F: FnOnce() -> T + Send + 'static,
{
    let slot = HASHING
        .acquire()
        .await
        .expect("the semaphore is never closed");
    // The permit moves into the task: the work runs on when the caller is
    // dropped.
    tokio::task::spawn_blocking(move || {
        let _slot = slot;
        work()
    })
    .await
    .expect("password hashing does not panic")
}

#[must_use]
pub fn trim_credential(typed: &str) -> &str {
    typed.trim_matches(|c: char| {
        c.is_whitespace() || c.is_control() || matches!(c, '\u{200b}' | '\u{feff}')
    })
}

const MAX_ACCOUNT_NAME: usize = 64;

/// Refuses control characters, which would forge log lines. Both servers ask,
/// so a name one accepts works on the other.
pub fn is_account_name(name: &str) -> bool {
    name.chars().count() <= MAX_ACCOUNT_NAME && !name.chars().any(char::is_control)
}

#[cfg(test)]
mod tests {
    #[test]
    fn credentials_lose_the_blanks_around_them_only() {
        use super::trim_credential;
        for typed in [
            "tester",
            " tester ",
            "\u{a0}tester",
            "tester\u{a0}\0\0",
            "\u{feff}\ttester\u{200b}\r\n",
        ] {
            assert_eq!(trim_credential(typed), "tester", "{typed:?}");
        }
        assert_eq!(trim_credential(" my\u{a0}pass word "), "my\u{a0}pass word");
        assert_eq!(trim_credential(" \u{a0}\0"), "");
    }

    #[test]
    fn account_names_are_short_and_hold_no_control_characters() {
        use super::is_account_name;
        for good in [
            "tester",
            "my name",
            "\u{438}\u{433}\u{440}\u{43e}\u{43a}",
            "a".repeat(64).as_str(),
        ] {
            assert!(is_account_name(good), "{good:?}");
        }
        for bad in [
            "a\nb",
            "a\0b",
            "a\u{1b}[31m",
            "a\u{85}b",
            "a".repeat(65).as_str(),
        ] {
            assert!(!is_account_name(bad), "{bad:?}");
        }
    }

    #[test]
    fn pbkdf2_matches_the_published_vectors() {
        let hex = |key: [u8; 32]| crate::util::hex_string(&key);
        assert_eq!(
            hex(super::pbkdf2(b"passwd", b"salt", 1)),
            "55ac046e56e3089fec1691c22544b605f94185216dde0465e68b9d57c20dacbc"
        );
        assert_eq!(
            hex(super::pbkdf2(b"Password", b"NaCl", 80_000)),
            "4ddcd8f60b98be21830cee5ef22701f9641a4418d04c0414aeff08876b34ab56"
        );
    }

    #[test]
    fn a_stored_password_is_salted_and_verifies() {
        use super::{hash_password, password_needs_upgrade, verify_password};
        let stored = hash_password("secret");
        assert_ne!(stored, hash_password("secret"), "a salt of its own");
        assert!(stored.starts_with("pbkdf2-sha256$"));
        assert!(stored.len() <= 100, "fits accounts.password");
        assert!(verify_password("secret", &stored));
        assert!(!verify_password("Secret", &stored));
        assert!(!password_needs_upgrade(&stored));
    }

    #[test]
    fn the_old_hash_verifies_and_asks_for_an_upgrade() {
        use super::{password_needs_upgrade, sha1_password, verify_password};
        let old = "qUqP5cyxm6YcTAhz05Hph5gvu9M=";
        assert_eq!(sha1_password("test"), old);
        assert!(verify_password("test", old));
        assert!(!verify_password("Test", old));
        assert!(password_needs_upgrade(old));
        assert!(password_needs_upgrade("pbkdf2-sha256$1$AAAA$AAAA"), "cheap");
    }

    #[test]
    fn a_missing_or_broken_hash_matches_nothing() {
        use super::verify_password;
        for stored in ["", "x", "pbkdf2-sha256$", "pbkdf2-sha256$1000$AAAA$"] {
            assert!(!verify_password("", stored), "{stored:?}");
            assert!(!verify_password("x", stored), "{stored:?}");
        }
    }
}

//! Account passwords: how they are stored and checked.
//!
//! Java stores `Base64(SHA-1(password))` (`LoginController.retriveAccountInfo`),
//! which a leaked table gives away: there is no salt and a guess costs nothing.
//! Here a password is stored as PBKDF2-HMAC-SHA256 with a salt of its own, a
//! deliberate difference. Rows with the old hash still verify, and the login
//! that proves the password replaces it ([`password_needs_upgrade`]).
//!
//! The stored text names its scheme and cost, so the cost can go up later:
//! `pbkdf2-sha256$<iterations>$<salt>$<key>`, both in Base64, 87 characters.
//!
//! One hash takes a noticeable part of a second of CPU on purpose. Async code
//! goes through [`run_password_hashing`].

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

/// The OWASP figure for PBKDF2-HMAC-SHA256. Debug builds, which run the tests,
/// use a token cost: a row they wrote is upgraded by a release build.
const ITERATIONS: u32 = if cfg!(debug_assertions) {
    1_000
} else {
    600_000
};

/// Hashes computed at the same time: half the cores, so that a wave of logins
/// waits in line and leaves the rest of the machine alone.
static HASHING: LazyLock<Semaphore> = LazyLock::new(|| {
    let cores = std::thread::available_parallelism().map_or(1, usize::from);
    Semaphore::new((cores / 2).max(1))
});

/// PBKDF2-HMAC-SHA256 (RFC 8018) for a key of one block, 32 bytes.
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

/// `(iterations, salt, key)` of a stored password, or `None` for the old hash
/// and for anything else that is not in this scheme.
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

/// What to store for `password`. Different at every call: compare with
/// [`verify_password`], never with `==`.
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

/// Whether `password` is the stored one, in either format. An empty `stored`
/// (no such account) matches nothing.
///
/// Every call costs a full hash, also where the old one or nothing is stored:
/// a quick answer would tell which accounts exist.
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

/// Whether a verified password should be stored anew: it is still in the old
/// format, or costs less than one stored today.
#[must_use]
pub fn password_needs_upgrade(stored: &str) -> bool {
    parse(stored).is_none_or(|(iterations, ..)| iterations < ITERATIONS)
}

/// Java's hash, `Base64(SHA-1(password))`. For rows from before the salted one,
/// and for the second password's PIN; never for a new account password.
#[must_use]
pub fn sha1_password(password: &str) -> String {
    STANDARD.encode(Sha1::digest(password.as_bytes()))
}

/// Runs `work`, which hashes passwords, on a blocking thread, a few at a time.
/// On an async worker it would stall every connection that worker serves.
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
    // The slot goes along: the work runs on when the caller is dropped, as for
    // a web request whose client hangs up.
    tokio::task::spawn_blocking(move || {
        let _slot = slot;
        work()
    })
    .await
    .expect("password hashing does not panic")
}

/// A typed login or password without the blanks around it: every Unicode space,
/// control characters (the packets' NUL padding) and the zero-width characters
/// a paste brings along. Blanks inside are kept.
///
/// Java's `String.trim()` strips only chars `<= ' '`, so an account typed after
/// a no-break space (Option+Space on a Mac) was a new account; a deliberate
/// difference.
#[must_use]
pub fn trim_credential(typed: &str) -> &str {
    typed.trim_matches(|c: char| {
        c.is_whitespace() || c.is_control() || matches!(c, '\u{200b}' | '\u{feff}')
    })
}

/// The most characters an account name can have. The login packet holds 64
/// bytes of name, so no player can log in with, or auto-create, a longer one;
/// the website stops at 45.
const MAX_ACCOUNT_NAME: usize = 64;

/// Whether a trimmed account name from a client may be used at all: not too
/// long, and without control characters, which would forge log lines. Both
/// servers ask, so a name one accepts works on the other. Java checks neither.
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

    /// RFC 7914, section 11: the first block of its PBKDF2-HMAC-SHA256 vectors.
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
        // Java: Base64(SHA("test")), a well-known vector.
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

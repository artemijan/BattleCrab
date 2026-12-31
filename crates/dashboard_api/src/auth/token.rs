use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;

use super::{SigningKey, now_unix};

pub const RESET_TTL_SECS: i64 = 3600;
pub const VERIFY_EMAIL_TTL_SECS: i64 = 24 * 3600;

const PURPOSE_RESET: &str = "reset";
const PURPOSE_VERIFY: &str = "verify";

/// `signed` is what the signature covers in the payload's place: a reset link
/// must not carry the password hash it is signed over.
fn encode(
    key: &SigningKey,
    purpose: &str,
    login: &str,
    payload: &str,
    signed: &str,
    ttl: i64,
) -> String {
    let expiry = (now_unix() + ttl).to_string();
    let sig = key.sign(&[
        purpose.as_bytes(),
        login.as_bytes(),
        signed.as_bytes(),
        expiry.as_bytes(),
    ]);
    let joined = format!("{purpose}|{login}|{payload}|{expiry}|{sig}");
    URL_SAFE_NO_PAD.encode(joined)
}

fn decode(
    key: &SigningKey,
    want_purpose: &str,
    raw: &str,
    signed: Option<&str>,
) -> Option<(String, String)> {
    let decoded = URL_SAFE_NO_PAD.decode(raw).ok()?;
    let joined = String::from_utf8(decoded).ok()?;
    let mut parts = joined.splitn(5, '|');

    let purpose = parts.next()?;
    let login = parts.next()?;
    let payload = parts.next()?;
    let expiry_s = parts.next()?;
    let sig = parts.next()?;

    if purpose != want_purpose {
        return None;
    }
    if expiry_s.parse::<i64>().ok()? <= now_unix() {
        return None;
    }
    if !key.verify(
        &[
            purpose.as_bytes(),
            login.as_bytes(),
            signed.unwrap_or(payload).as_bytes(),
            expiry_s.as_bytes(),
        ],
        sig,
    ) {
        return None;
    }
    Some((login.to_string(), payload.to_string()))
}

/// Signed over the current password hash, which makes it single-use; the link
/// does not carry it.
#[must_use]
pub fn issue_reset(key: &SigningKey, login: &str, current_password_hash: &str) -> String {
    encode(
        key,
        PURPOSE_RESET,
        login,
        "",
        current_password_hash,
        RESET_TTL_SECS,
    )
}

#[must_use]
pub fn verify_reset(key: &SigningKey, raw: &str, current_password_hash: &str) -> Option<String> {
    let (login, payload) = decode(key, PURPOSE_RESET, raw, Some(current_password_hash))?;
    payload.is_empty().then_some(login)
}

#[must_use]
pub fn issue_verify_email(key: &SigningKey, email: &str) -> String {
    encode(
        key,
        PURPOSE_VERIFY,
        email,
        email,
        email,
        VERIFY_EMAIL_TTL_SECS,
    )
}

/// Both addresses must be equal: old change-email tokens named two and must not
/// work.
#[must_use]
pub fn verify_email(key: &SigningKey, raw: &str) -> Option<String> {
    let (subject, payload) = decode(key, PURPOSE_VERIFY, raw, None)?;
    (payload == subject).then_some(subject)
}

#[cfg(test)]
mod tests {
    use super::*;

    const HASH: &str = "qUqP5cyxm6YcTAhz05Hph5gvu9M=";

    fn key() -> SigningKey {
        SigningKey::new("test-secret")
    }

    #[test]
    fn reset_token_roundtrips() {
        let t = issue_reset(&key(), "alice", HASH);
        assert_eq!(verify_reset(&key(), &t, HASH).as_deref(), Some("alice"));
    }

    #[test]
    fn reset_token_is_single_use_via_the_password_hash() {
        let t = issue_reset(&key(), "alice", HASH);
        assert!(verify_reset(&key(), &t, "NewHashAfterReset=").is_none());
    }

    #[test]
    fn a_reset_token_does_not_carry_the_password_hash() {
        let text = |hash: &str| {
            let raw = issue_reset(&key(), "alice", hash);
            String::from_utf8(URL_SAFE_NO_PAD.decode(raw).unwrap()).unwrap()
        };
        let token = text(HASH);
        assert!(!token.contains(HASH), "{token}");
        let parts: Vec<&str> = token.split('|').collect();
        assert_eq!((parts[0], parts[1], parts[2]), ("reset", "alice", ""));
        assert_eq!(parts.len(), 5, "purpose, login, nothing, expiry, signature");
    }

    #[test]
    fn a_reset_token_that_carries_the_hash_is_refused() {
        let old = encode(&key(), PURPOSE_RESET, "alice", HASH, HASH, RESET_TTL_SECS);
        assert!(verify_reset(&key(), &old, HASH).is_none());
    }

    #[test]
    fn an_expired_reset_token_is_refused() {
        let expired = encode(&key(), PURPOSE_RESET, "alice", "", HASH, -1);
        assert!(verify_reset(&key(), &expired, HASH).is_none());
    }

    #[test]
    fn a_verify_token_cannot_be_used_as_a_reset_token() {
        let t = issue_verify_email(&key(), "a@b.c");
        assert!(verify_reset(&key(), &t, HASH).is_none());
    }

    #[test]
    fn a_reset_token_cannot_be_used_as_a_verify_token() {
        let t = issue_reset(&key(), "alice", HASH);
        assert!(verify_email(&key(), &t).is_none());
    }

    #[test]
    fn verify_email_roundtrips_the_address() {
        let t = issue_verify_email(&key(), "alice@example.com");
        assert_eq!(
            verify_email(&key(), &t).as_deref(),
            Some("alice@example.com")
        );
    }

    #[test]
    fn a_token_naming_two_addresses_is_refused() {
        let forged = encode(
            &key(),
            PURPOSE_VERIFY,
            "alice@example.com",
            "attacker@example.com",
            "attacker@example.com",
            VERIFY_EMAIL_TTL_SECS,
        );
        assert!(verify_email(&key(), &forged).is_none());
    }

    #[test]
    fn tokens_from_another_key_are_rejected() {
        let t = issue_reset(&SigningKey::new("other"), "alice", HASH);
        assert!(verify_reset(&key(), &t, HASH).is_none());
    }

    #[test]
    fn garbage_is_rejected_without_panicking() {
        for raw in ["", "!!!!", "YWJj", "YXxifGN8ZA"] {
            assert!(verify_reset(&key(), raw, HASH).is_none());
            assert!(verify_email(&key(), raw).is_none());
        }
    }
}

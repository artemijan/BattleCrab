//! Stateless auth. There is no session table and no token table — v1 writes
//! nothing but `accounts.password` / `accounts.email` (DASHBOARD.md §5).
//!
//! Sessions are signed cookies; reset/verify links are signed tokens. Both are
//! HMAC-SHA256 over the `DASHBOARD_SESSION_SECRET` signing key.

pub mod cookie;
pub mod ratelimit;
pub mod token;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use hmac::{Hmac, Mac};
use sha2::Sha256;
use subtle::ConstantTimeEq;

type HmacSha256 = Hmac<Sha256>;

/// Signing key derived from config. Cloneable so handlers can hold it in state.
#[derive(Clone)]
pub struct SigningKey(Vec<u8>);

impl SigningKey {
    pub fn new(secret: &str) -> Self {
        Self(secret.as_bytes().to_vec())
    }

    fn mac(&self, parts: &[&[u8]]) -> Vec<u8> {
        let mut mac = HmacSha256::new_from_slice(&self.0).expect("hmac accepts any key length");
        // Length-prefix each part so ("ab","c") and ("a","bc") can't collide.
        for part in parts {
            mac.update(&(part.len() as u64).to_be_bytes());
            mac.update(part);
        }
        mac.finalize().into_bytes().to_vec()
    }

    pub fn sign(&self, parts: &[&[u8]]) -> String {
        URL_SAFE_NO_PAD.encode(self.mac(parts))
    }

    /// Constant-time verification — a timing-variable compare here leaks the
    /// signature one byte at a time.
    pub fn verify(&self, parts: &[&[u8]], signature: &str) -> bool {
        let Ok(provided) = URL_SAFE_NO_PAD.decode(signature) else {
            return false;
        };
        let expected = self.mac(parts);
        expected.ct_eq(&provided).into()
    }
}

/// Verify a plaintext password against the stored hash, of either kind (§3.1),
/// away from the async workers: it is slow on purpose.
///
/// The password is trimmed as when it is set. It is tried as typed too: one
/// set before the trim may have a space at its end in the hash. Whether both
/// are tried depends on what was typed only, so the time taken says nothing
/// about the account.
pub async fn verify_password(plaintext: &str, stored_hash: &str) -> bool {
    let (typed, stored) = (plaintext.to_string(), stored_hash.to_string());
    commons::crypt::run_password_hashing(move || {
        let trimmed = commons::crypt::trim_credential(&typed);
        let as_set_now = commons::crypt::verify_password(trimmed, &stored);
        let as_typed = trimmed != typed && commons::crypt::verify_password(&typed, &stored);
        as_set_now || as_typed
    })
    .await
}

/// What to store for `password`: its trimmed form, as the login server compares
/// it. Away from the async workers, like [`verify_password`].
pub async fn hash_password(password: &str) -> String {
    let password = commons::crypt::trim_credential(password).to_string();
    commons::crypt::run_password_hashing(move || commons::crypt::hash_password(&password)).await
}

pub fn now_unix() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn verifies_against_the_game_hash() {
        // Same vector commons::crypt asserts, reached through our wrapper.
        let old = "qUqP5cyxm6YcTAhz05Hph5gvu9M=";
        for stored in [old, &hash_password(" test").await] {
            assert!(verify_password("test", stored).await);
            assert!(!verify_password("Test", stored).await);
            assert!(verify_password("\u{a0}test ", stored).await);
        }
        let set_before_the_trim = commons::crypt::sha1_password("test ");
        assert!(verify_password("test ", &set_before_the_trim).await);
    }

    #[test]
    fn signature_roundtrips_and_rejects_tampering() {
        let key = SigningKey::new("secret");
        let sig = key.sign(&[b"alice", b"42"]);
        assert!(key.verify(&[b"alice", b"42"], &sig));
        assert!(!key.verify(&[b"alice", b"43"], &sig));
        assert!(!key.verify(&[b"bob", b"42"], &sig));
    }

    #[test]
    fn length_prefixing_prevents_field_confusion() {
        let key = SigningKey::new("secret");
        // Without length prefixes these two would produce the same MAC.
        assert_ne!(key.sign(&[b"ab", b"c"]), key.sign(&[b"a", b"bc"]));
    }

    #[test]
    fn a_different_key_does_not_verify() {
        let a = SigningKey::new("secret-a");
        let b = SigningKey::new("secret-b");
        let sig = a.sign(&[b"alice"]);
        assert!(!b.verify(&[b"alice"], &sig));
    }
}

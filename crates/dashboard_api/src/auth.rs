pub mod cookie;
pub mod ratelimit;
pub mod token;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;
use subtle::ConstantTimeEq;

type HmacSha256 = Hmac<Sha256>;

#[derive(Clone)]
pub struct SigningKey(Vec<u8>);

impl SigningKey {
    #[must_use]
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

    #[must_use]
    pub fn sign(&self, parts: &[&[u8]]) -> String {
        URL_SAFE_NO_PAD.encode(self.mac(parts))
    }

    /// Constant-time: a timing-variable compare leaks the signature byte by
    /// byte.
    #[must_use]
    pub fn verify(&self, parts: &[&[u8]], signature: &str) -> bool {
        let Ok(provided) = URL_SAFE_NO_PAD.decode(signature) else {
            return false;
        };
        let expected = self.mac(parts);
        expected.ct_eq(&provided).into()
    }
}

/// Tries the trimmed password and also as typed (old hashes may hold a trailing
/// space). How many are tried depends on the input only, so timing says nothing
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

/// Stores the trimmed form, as the login server compares it.
pub async fn hash_password(password: &str) -> String {
    let password = commons::crypt::trim_credential(password).to_string();
    commons::crypt::run_password_hashing(move || commons::crypt::hash_password(&password)).await
}

#[must_use]
pub fn now_unix() -> i64 {
    commons::util::now_millis() / 1000
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn verifies_against_the_game_hash() {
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

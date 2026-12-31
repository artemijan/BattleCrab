//! Ports of `loginserver/crypt` and related crypto: the link between the two
//! servers (L2's little-endian Blowfish, packet checksum, raw RSA) and the
//! account password hash. Players' connections use [`crate::tls`].

pub mod gs_link;
mod new_crypt;
mod password;
mod raw_rsa;

pub use gs_link::{GS_STATIC_BLOWFISH_KEY, RsaPublicModulus, gs_decrypt, gs_encrypt};
pub use new_crypt::NewCrypt;
pub use password::{
    hash_password, is_account_name, password_needs_upgrade, run_password_hashing, sha1_password,
    trim_credential, verify_password,
};
pub use raw_rsa::RawRsaKeyPair;

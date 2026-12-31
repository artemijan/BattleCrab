//! TLS for the client ports of the login and the game server.
//!
//! TLS 1.3 only: X25519, an Ed25519 server key, AES-128-GCM or
//! ChaCha20-Poly1305. The client knows the server by the SHA-256 fingerprint of
//! its public key, so the certificate around that key is made anew at every
//! start and says nothing: no name, no authority, no date that matters.
//!
//! The key file is made by hand ([`key_command`]) and never by a server: one
//! that replaced a lost key by itself would lock out every client.

use std::io::{Error, ErrorKind, Write};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use rcgen::{CertificateParams, KeyPair, PKCS_ED25519, PublicKeyData};
use sha2::{Digest, Sha256};
use tokio::net::TcpStream;
pub use tokio_rustls::TlsAcceptor;
use tokio_rustls::rustls::crypto::{CryptoProvider, ring};
use tokio_rustls::rustls::pki_types::PrivatePkcs8KeyDer;
use tokio_rustls::rustls::server::NoServerSessionStorage;
use tokio_rustls::rustls::{ServerConfig, version::TLS13};
use tokio_rustls::server::TlsStream;

/// How long a client may take for the handshake.
pub const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(5);

/// The longest record sent. It fits one TCP segment, so a lost segment holds
/// up no more than the records it carried.
const MAX_RECORD: usize = 1400;

/// The algorithms of both servers, the preferred one first.
///
/// ring has no post-quantum key exchange, hence the deprecation. Neither has
/// the OpenSSL 1.1.1 of the client.
#[expect(deprecated)]
#[must_use]
pub fn provider() -> CryptoProvider {
    CryptoProvider {
        cipher_suites: vec![
            ring::cipher_suite::TLS13_AES_128_GCM_SHA256,
            ring::cipher_suite::TLS13_CHACHA20_POLY1305_SHA256,
        ],
        kx_groups: vec![ring::kx_group::X25519],
        ..ring::default_provider()
    }
}

/// The SHA-256 of a public key (its DER `SubjectPublicKeyInfo`), in hex.
#[must_use]
pub fn fingerprint(public_key_info: &[u8]) -> String {
    let hash = Sha256::digest(public_key_info);
    crate::util::hex_string(&hash)
}

/// The server's private key.
pub struct ServerKey(KeyPair);

impl ServerKey {
    /// A new random key.
    ///
    /// # Panics
    ///
    /// When the system has no randomness to give.
    #[must_use]
    pub fn generate() -> Self {
        Self(KeyPair::generate_for(&PKCS_ED25519).expect("the system has randomness"))
    }

    /// Reads the key file. The error says what to do about it.
    ///
    /// # Errors
    ///
    /// When the file is missing, cannot be read or holds no Ed25519 key.
    pub fn load(path: &Path) -> Result<Self, String> {
        let at = path.display();
        let pem = std::fs::read_to_string(path).map_err(|e| match e.kind() {
            ErrorKind::NotFound => format!(
                "there is no TLS key at {at}. Without it no client can connect. \
                 Put the key there that the clients know, or make a new one with \
                 `loginserver --make-tls-key {at}` (see docs/RUNNING.md)"
            ),
            _ => format!("the TLS key {at} cannot be read: {e}"),
        })?;
        KeyPair::from_pem_and_sign_algo(&pem, &PKCS_ED25519)
            .map(Self)
            .map_err(|e| format!("{at} is not an Ed25519 key in PEM: {e}"))
    }

    /// Writes the key to a new file that only its owner can read. A file that
    /// exists is left alone: it may be the key the clients know.
    ///
    /// # Errors
    ///
    /// When the file exists or cannot be written.
    pub fn save_new(&self, path: &Path) -> std::io::Result<()> {
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        options
            .open(path)?
            .write_all(self.0.serialize_pem().as_bytes())
    }

    /// What the client knows the server by.
    #[must_use]
    pub fn fingerprint(&self) -> String {
        fingerprint(&self.0.subject_public_key_info())
    }

    /// What a listener needs to serve TLS under this key.
    ///
    /// # Panics
    ///
    /// When the TLS library refuses the key or our settings.
    #[must_use]
    pub fn acceptor(&self) -> TlsAcceptor {
        let certificate = CertificateParams::default()
            .self_signed(&self.0)
            .expect("the key signs its own certificate");
        let key = PrivatePkcs8KeyDer::from(self.0.serialize_der());
        let mut config = ServerConfig::builder_with_provider(Arc::new(provider()))
            .with_protocol_versions(&[&TLS13])
            .expect("the provider has TLS 1.3")
            .with_no_client_auth()
            .with_single_cert(vec![certificate.der().clone()], key.into())
            .expect("the certificate is of this key");
        config.max_fragment_size = Some(MAX_RECORD);
        // Every connection makes its own keys: nothing to resume, nothing kept.
        config.send_tls13_tickets = 0;
        config.session_storage = Arc::new(NoServerSessionStorage {});
        TlsAcceptor::from(Arc::new(config))
    }
}

/// A client's connection, as a server sees it.
pub type ServerStream = TlsStream<TcpStream>;

/// The server's half of the handshake, within [`HANDSHAKE_TIMEOUT`].
///
/// # Errors
///
/// When the handshake fails or takes too long.
pub async fn accept(acceptor: &TlsAcceptor, stream: TcpStream) -> std::io::Result<ServerStream> {
    tokio::time::timeout(HANDSHAKE_TIMEOUT, acceptor.accept(stream))
        .await
        .unwrap_or_else(|_| {
            Err(Error::new(
                ErrorKind::TimedOut,
                "the TLS handshake took too long",
            ))
        })
}

/// The login server's key commands: `--make-tls-key FILE` and
/// `--tls-fingerprint FILE`. `None` when `args` hold neither.
#[must_use]
pub fn key_command(args: &[String]) -> Option<Result<String, String>> {
    let [command, file] = args else {
        return None;
    };
    let path = Path::new(file);
    let key = match command.as_str() {
        "--make-tls-key" => {
            let key = ServerKey::generate();
            key.save_new(path)
                .map_err(|e| format!("{file} is not written: {e}"))
                .map(|()| key)
        }
        "--tls-fingerprint" => ServerKey::load(path),
        _ => return None,
    };
    Some(key.map(|key| key.fingerprint()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(command: &str, file: &Path) -> Result<String, String> {
        key_command(&[command.into(), file.display().to_string()]).expect("a key command")
    }

    #[test]
    fn a_key_is_made_once_and_never_replaced() {
        let dir = std::env::temp_dir().join(format!("l2r_tls_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("tls.key");

        let missing = run("--tls-fingerprint", &file).unwrap_err();
        assert!(missing.contains("--make-tls-key"), "{missing}");
        assert!(!file.exists(), "asking for a key does not make one");

        let made = run("--make-tls-key", &file).unwrap();
        assert_eq!(made.len(), 64, "a SHA-256 in hex");
        assert_eq!(run("--tls-fingerprint", &file).unwrap(), made);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let permissions = std::fs::metadata(&file).unwrap().permissions().mode();
            assert_eq!(permissions & 0o777, 0o600, "nobody else reads it");
        }

        assert!(run("--make-tls-key", &file).is_err(), "the file exists");
        assert_eq!(run("--tls-fingerprint", &file).unwrap(), made);

        std::fs::write(&file, "nonsense").unwrap();
        assert!(run("--tls-fingerprint", &file).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

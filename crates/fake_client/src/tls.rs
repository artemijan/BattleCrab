use std::io::{Error, ErrorKind, Result};
use std::net::SocketAddr;
use std::sync::{Arc, OnceLock};

use commons::tls::{ServerKey, fingerprint, provider};
use tokio::net::{TcpStream, ToSocketAddrs};
use tokio_rustls::TlsConnector;
use tokio_rustls::client::TlsStream;
use tokio_rustls::rustls::client::danger::{
    HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier,
};
use tokio_rustls::rustls::crypto::{WebPkiSupportedAlgorithms, verify_tls13_signature};
use tokio_rustls::rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use tokio_rustls::rustls::server::ParsedCertificate;
use tokio_rustls::rustls::version::TLS13;
use tokio_rustls::rustls::{
    CertificateError, ClientConfig, DigitallySignedStruct, Error as TlsError, SignatureScheme,
};

pub type Stream = TlsStream<TcpStream>;

/// # Errors
///
/// When there is no connection, or [`shake_hands`] fails.
pub async fn connect(server: impl ToSocketAddrs, server_key: &str) -> Result<Stream> {
    shake_hands(TcpStream::connect(server).await?, server_key).await
}

/// # Errors
///
/// When the connection breaks, or the server has another key.
pub async fn shake_hands(stream: TcpStream, server_key: &str) -> Result<Stream> {
    let address = stream.peer_addr()?.ip();
    stream.set_nodelay(true)?;
    let provider = provider();
    let pinned = PinnedKey {
        fingerprint: server_key.to_lowercase(),
        algorithms: provider.signature_verification_algorithms,
    };
    let config = ClientConfig::builder_with_provider(Arc::new(provider))
        .with_protocol_versions(&[&TLS13])
        .map_err(Error::other)?
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(pinned))
        .with_no_client_auth();
    TlsConnector::from(Arc::new(config))
        .connect(ServerName::from(address), stream)
        .await
        .map_err(|e| Error::new(ErrorKind::ConnectionRefused, format!("TLS: {e}")))
}

/// The key of the servers a test starts, one for the whole process.
#[must_use]
pub fn test_key() -> &'static ServerKey {
    static KEY: OnceLock<ServerKey> = OnceLock::new();
    KEY.get_or_init(ServerKey::generate)
}

/// Connects to a server that holds the [`test_key`].
///
/// # Panics
///
/// When the handshake fails.
pub async fn connect_to_test_server(server: SocketAddr) -> Stream {
    let connected = connect(server, &test_key().fingerprint()).await;
    connected.expect("the handshake succeeds")
}

#[derive(Debug)]
struct PinnedKey {
    fingerprint: String,
    algorithms: WebPkiSupportedAlgorithms,
}

impl ServerCertVerifier for PinnedKey {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> std::result::Result<ServerCertVerified, TlsError> {
        let key = ParsedCertificate::try_from(end_entity)?.subject_public_key_info();
        if fingerprint(&key) == self.fingerprint {
            Ok(ServerCertVerified::assertion())
        } else {
            Err(CertificateError::ApplicationVerificationFailure.into())
        }
    }

    fn verify_tls12_signature(
        &self,
        _message: &[u8],
        _cert: &CertificateDer<'_>,
        _dss: &DigitallySignedStruct,
    ) -> std::result::Result<HandshakeSignatureValid, TlsError> {
        Err(TlsError::General("TLS 1.2 is not offered".into()))
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> std::result::Result<HandshakeSignatureValid, TlsError> {
        verify_tls13_signature(message, cert, dss, &self.algorithms)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.algorithms.supported_schemes()
    }
}

//! Immutable process-wide state: config, the clients' TLS and the RSA keypair
//! cache of the game-server link (`LoginController` constructor, minus mutable
//! state, which is the controller actor's).

use std::sync::Arc;
use std::time::Duration;

use commons::crypt::RawRsaKeyPair;
use commons::tls::TlsAcceptor;
use commons::unsigned::ToUnsigned;
use commons::util::rnd;
use entities::sea_orm::DatabaseConnection;
use tracing::info;

use crate::config::LoginConfig;
use crate::controller::ControllerHandle;

const GS_KEYPAIRS: usize = 10;

/// How long a connection may take to say who it is. Not Java, which has
/// only the five minutes of a whole login session: a game-server link that
/// never registered stayed open for good.
#[derive(Debug, Clone, Copy)]
pub struct Timeouts {
    /// From connecting to a good login. The client connects when the player has
    /// typed the password, so nobody is thinking meanwhile.
    pub client_login: Duration,
    /// From connecting to a registered game server. One already registered may
    /// be silent: with nobody online there is nothing to say.
    pub game_server_auth: Duration,
}

impl Default for Timeouts {
    fn default() -> Self {
        Self {
            client_login: Duration::from_secs(30),
            game_server_auth: Duration::from_secs(30),
        }
    }
}

pub struct LoginContext {
    pub config: LoginConfig,
    pub timeouts: Timeouts,
    pub db: DatabaseConnection,
    pub controller: ControllerHandle,
    /// Serves the client port under the server's key.
    pub tls: TlsAcceptor,
    gs_keypairs: Vec<Arc<RawRsaKeyPair>>,
}

impl LoginContext {
    /// # Panics
    ///
    /// When a thread that makes an RSA key dies.
    pub fn new(
        config: LoginConfig,
        db: DatabaseConnection,
        controller: ControllerHandle,
        tls: TlsAcceptor,
    ) -> Self {
        // GameServerTable.initRSAKeys: 512-bit pairs for the GS link. Keygen is
        // the dominant boot cost (prime hunting), so one thread per key.
        let gs_keypairs = std::thread::scope(|s| {
            let pairs: Vec<_> = (0..GS_KEYPAIRS)
                .map(|_| s.spawn(|| Arc::new(RawRsaKeyPair::generate(512))))
                .collect();
            pairs
                .into_iter()
                .map(|h| h.join().expect("RSA keygen thread panicked"))
                .collect()
        });
        info!("Cached {GS_KEYPAIRS} RSA keys for Game Server communication.");

        Self {
            config,
            timeouts: Timeouts::default(),
            db,
            controller,
            tls,
            gs_keypairs,
        }
    }

    #[must_use]
    pub fn random_gs_keypair(&self) -> Arc<RawRsaKeyPair> {
        self.gs_keypairs[rnd::get(GS_KEYPAIRS as i32).to_usize()].clone()
    }
}

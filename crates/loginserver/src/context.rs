//! Immutable process-wide state: config, the RSA keypair cache, and the
//! Blowfish key cache (`LoginController` constructor, minus mutable state —
//! that part becomes the controller actor in M3).

use std::sync::Arc;
use std::time::Duration;

use commons::crypt::{RawRsaKeyPair, ScrambledKeyPair};
use commons::tls::TlsAcceptor;
use commons::util::rnd;
use entities::sea_orm::DatabaseConnection;
use tracing::info;

use crate::config::LoginConfig;
use crate::controller::ControllerHandle;

const KEYPAIRS: usize = 10;
const BLOWFISH_KEYS: usize = 20;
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
    keypairs: Vec<Arc<ScrambledKeyPair>>,
    blowfish_keys: Vec<[u8; 16]>,
    gs_keypairs: Vec<Arc<RawRsaKeyPair>>,
}

impl LoginContext {
    pub fn new(
        config: LoginConfig,
        db: DatabaseConnection,
        controller: ControllerHandle,
        tls: TlsAcceptor,
    ) -> Self {
        // Keygen is the dominant boot cost (prime hunting), so generate all
        // pairs in parallel — one thread per key, wall time ≈ the slowest
        // single key (Java generates the same caches sequentially).
        let (keypairs, gs_keypairs) = std::thread::scope(|s| {
            let client: Vec<_> = (0..KEYPAIRS)
                .map(|_| s.spawn(|| Arc::new(ScrambledKeyPair::generate())))
                .collect();
            // GameServerTable.initRSAKeys: 512-bit pairs for the GS link.
            let gs: Vec<_> = (0..GS_KEYPAIRS)
                .map(|_| s.spawn(|| Arc::new(RawRsaKeyPair::generate(512))))
                .collect();
            (
                client
                    .into_iter()
                    .map(|h| h.join().expect("RSA keygen thread panicked"))
                    .collect::<Vec<_>>(),
                gs.into_iter()
                    .map(|h| h.join().expect("RSA keygen thread panicked"))
                    .collect::<Vec<_>>(),
            )
        });
        info!("Cached {KEYPAIRS} KeyPairs for RSA communication.");

        let blowfish_keys: Vec<[u8; 16]> = (0..BLOWFISH_KEYS)
            .map(|_| {
                let mut key = [0u8; 16];
                rnd::fill_bytes(&mut key);
                key
            })
            .collect();
        info!("Stored {BLOWFISH_KEYS} keys for Blowfish communication.");

        info!("Cached {GS_KEYPAIRS} RSA keys for Game Server communication.");

        Self {
            config,
            timeouts: Timeouts::default(),
            db,
            controller,
            tls,
            keypairs,
            blowfish_keys,
            gs_keypairs,
        }
    }

    pub fn random_keypair(&self) -> Arc<ScrambledKeyPair> {
        self.keypairs[rnd::get(KEYPAIRS as i32) as usize].clone()
    }

    pub fn random_gs_keypair(&self) -> Arc<RawRsaKeyPair> {
        self.gs_keypairs[rnd::get(GS_KEYPAIRS as i32) as usize].clone()
    }

    pub fn random_blowfish_key(&self) -> [u8; 16] {
        self.blowfish_keys[rnd::get(BLOWFISH_KEYS as i32) as usize]
    }
}

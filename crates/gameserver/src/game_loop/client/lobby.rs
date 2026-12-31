//! Lobby / character-management handlers: the `AuthLogin` → `EnterWorld` stretch
//! (character list, name check, create/delete/restore/select).

use crate::game_loop::session::ClientSession;
use crate::game_loop::world::{WaitingClient, World};
use network::client_packets::session::AuthLogin;
use network::loginlink::LoginLinkCommand;
use network::loginlink::SessionKey;

pub(crate) mod create;
pub(crate) mod delete;
pub(crate) mod enter_world;
pub(crate) mod select;

/// `PlayerVariables.INTRO_VIDEO`: set on a new character under
/// `ShowIntroVideo`, consumed by its first `EnterWorld`.
const INTRO_VIDEO_VAR: &str = "INTRO_VIDEO";

/// Port of `clientpackets/AuthLogin.runImpl`: register the account on this game
/// server and ask the login server to validate the session key.
pub(crate) fn handle_auth_login(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(pkt) = AuthLogin::read(body) else {
        return;
    };
    if pkt.login_name.is_empty() {
        world.clients.remove(&client_id); // closeNow
        return;
    }
    // Only valid once, from a still-connecting client (Java: accountName == null).
    if !matches!(
        world.clients.get(&client_id),
        Some(ClientSession::Connecting(_))
    ) {
        return;
    }
    let account = pkt.login_name;
    // addGameServerLogin: reject a duplicate login for the account.
    if world.login.accounts_in_gameserver.contains_key(&account) {
        world.clients.remove(&client_id); // close(null)
        return;
    }
    world
        .login
        .accounts_in_gameserver
        .insert(account.clone(), client_id);
    let key = SessionKey::new(pkt.login_key1, pkt.login_key2, pkt.play_key1, pkt.play_key2);
    world.login.waiting.insert(
        account.clone(),
        WaitingClient {
            client_id,
            session_key: key,
        },
    );
    let _ = world
        .login
        .link
        .send(LoginLinkCommand::PlayerAuthRequest { account, key });
}

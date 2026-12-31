use crate::game_loop::session::ClientSession;
use crate::game_loop::world::{WaitingClient, World};
use network::client_packets::session::AuthLogin;
use network::loginlink::LoginLinkCommand;
use network::loginlink::SessionKey;

pub(crate) mod create;
pub(crate) mod delete;
pub(crate) mod enter_world;
pub(crate) mod select;

const INTRO_VIDEO_VAR: &str = "INTRO_VIDEO";

pub(crate) fn handle_auth_login(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(pkt) = AuthLogin::read(body) else {
        return;
    };
    if pkt.login_name.is_empty() {
        world.clients.remove(&client_id);
        return;
    }
    if !matches!(
        world.clients.get(&client_id),
        Some(ClientSession::Connecting(_))
    ) {
        return;
    }
    let account = pkt.login_name;
    if world.login.accounts_in_gameserver.contains_key(&account) {
        world.clients.remove(&client_id);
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

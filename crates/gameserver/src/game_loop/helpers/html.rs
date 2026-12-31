use super::lookup::is_gm;
use super::send::send_to_player;
use data::htm_cache::read_htm;

/// Escapes player-written text so it cannot open a tag or plant a bypass that a
/// GM would click. Insert it after the page's other `%token%`s, or a token
/// inside the text is filled in too.
pub(crate) fn html_text(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

pub(crate) fn read_htm_for(
    world: &crate::game_loop::world::World,
    player_object_id: i32,
    path: impl AsRef<std::path::Path>,
) -> Option<String> {
    let content = read_htm(&path);
    if world.cfg.general.gm_debug_html_paths && is_gm(world, player_object_id) {
        let full = path.as_ref().to_string_lossy().into_owned();
        let shown = match full
            .strip_prefix(world.data.root.as_str())
            .and_then(|rel| rel.strip_prefix("data/"))
        {
            Some(rel) => rel.to_string(),
            None => match full.rfind("data/") {
                Some(i) => full[i + "data/".len()..].to_string(),
                None => full,
            },
        };
        send_to_player(
            world,
            player_object_id,
            network::server_packets::creature_say(
                0,
                data::enums::ChatType::General,
                "HTML",
                &shown,
                None,
            ),
        );
    }
    content
}

pub(crate) fn read_htm_for_client(
    world: &crate::game_loop::world::World,
    client_id: u32,
    path: impl AsRef<std::path::Path>,
) -> Option<String> {
    match world.player_oid(client_id) {
        Some(oid) => read_htm_for(world, oid, path),
        None => read_htm(path),
    }
}

pub(crate) fn read_npc_page(
    world: &crate::game_loop::world::World,
    client_id: u32,
    npc_oid: i32,
    path: String,
) -> String {
    read_htm_for_client(world, client_id, path)
        .unwrap_or_else(|| "<html><body>My Text is missing:<br></body></html>".to_string())
        .replace("%objectId%", &npc_oid.to_string())
}

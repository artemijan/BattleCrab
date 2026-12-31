//! Serving a datapack html file to a player — the cache read plus what the
//! recipient adds to it (Java `HtmCache.getHtm(player, path)`). The cache
//! itself is [`data::htm_cache`].

use super::lookup::is_gm;
use super::send::send_to_player;
use data::htm_cache::read_htm;

/// Text a player (or their client) wrote, for an html page: `& < > "` become
/// the entities the client turns back **after** it has split the page into
/// tags, so the text reads as typed and cannot open a tag, close an attribute
/// or start one of the client's `&$n;` / `&@n;` / `&#n;` lookups.
///
/// Not in Java, which pastes such text raw: a petition holding a `<button
/// action="bypass admin_…">` ran that command with the rights of the GM who
/// clicked it. Names need none of this (`is_alpha_numeric` at creation). Put
/// the result in **after** the page's other `%token%`s, or a `%token%` in the
/// text is filled in too.
pub(crate) fn html_text(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// [`read_htm`] for a file being served **to a player** — Java's
/// `HtmCache.getHtm(player, path)`, as opposed to the `getHtm(null, path)` the
/// loaders and scans use.
///
/// The recipient is the whole difference: it carries `Config.GM_DEBUG_HTML_PATHS`
/// (**True** on this dist), which sends a GM the path of every html the server
/// hands them. It is how a GM answers "which file is this dialog?" without
/// grepping the datapack, and it is why the parameter exists in Java's
/// signature at all.
///
/// Java prints `newPath.substring(5)`, dropping the leading `data/` — the
/// path as the datapack author would write it.
pub(crate) fn read_htm_for(
    world: &crate::game_loop::world::World,
    player_object_id: i32,
    path: impl AsRef<std::path::Path>,
) -> Option<String> {
    let content = read_htm(&path);
    if world.cfg.general.gm_debug_html_paths && is_gm(world, player_object_id) {
        let full = path.as_ref().to_string_lossy().into_owned();
        // The port reads under the datapack root rather than Java's cache key:
        // drop the root, then Java's fixed `data/`. A path outside the root
        // falls back to the text after its last `data/`.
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
        // `new CreatureSay(null, ChatType.GENERAL, "HTML", path)`: a chat line
        // from "HTML", not a system message.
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

/// [`read_htm_for`] keyed by client id, for the many handlers that hold one
/// rather than an object id. A client with no in-game player reads the file
/// with no debug line, which is Java's `getHtm(null, path)`.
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

/// `NpcHtmlMessage.setFile` with the NPC's id filled in: a page of an NPC, or
/// Java's "My Text is missing" for a file that isn't there.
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

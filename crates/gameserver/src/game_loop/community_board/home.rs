use super::finalize_custom;
use super::read_html;
use super::send_cb_html;
use crate::game_loop::world::World;
use tracing::warn;
pub(super) fn show_shell(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    file: &str,
    title: &str,
    command: &str,
) {
    world
        .cb_last_bypass
        .insert(object_id, (title.to_string(), command.to_string()));
    if let Some(html) = read_html(
        world,
        client_id,
        &format!("data/html/CommunityBoard/{file}"),
    ) {
        send_cb_html(world, client_id, &html);
    }
}

pub(crate) fn open_home_for_admin(world: &mut World, client_id: u32, object_id: i32) {
    show_home(world, client_id, object_id, "_bbshome");
}

pub(super) fn show_home(world: &mut World, client_id: u32, object_id: i32, command: &str) {
    let custom = world.cfg.community_board.custom_enabled;

    #[expect(
        clippy::case_sensitive_file_extension_comparisons,
        reason = "our own page names are lower case"
    )]
    let page = command
        .strip_prefix("_bbstop;")
        .filter(|p| p.ends_with(".html"));
    if page.is_none() {
        world
            .cb_last_bypass
            .insert(object_id, ("Home".to_string(), command.to_string()));
    }
    let rel = match page {
        Some(p) if custom => format!("data/html/CommunityBoard/Custom/{p}"),
        Some(p) => format!("data/html/CommunityBoard/{p}"),
        None if custom => "data/html/CommunityBoard/Custom/home.html".to_string(),
        None => "data/html/CommunityBoard/home.html".to_string(),
    };

    let Some(mut html) = read_html(world, client_id, &rel) else {
        warn!("CommunityBoard: missing html [{rel}].");
        return;
    };

    if custom {
        html = finalize_custom(world, object_id, &html, "");
    } else {
        let favs = world
            .bbs_favorites
            .get(&object_id)
            .map_or(0, std::vec::Vec::len);
        html = html.replace("%fav_count%", &favs.to_string());
        html = html.replace("%region_count%", "0");
        html = html.replace("%clan_count%", &world.clans.len().to_string());
    }

    send_cb_html(world, client_id, &html);
}

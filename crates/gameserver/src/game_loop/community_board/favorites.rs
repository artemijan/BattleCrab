use super::read_html;
use super::send_cb_html;
use crate::game_loop::world::World;
use tracing::warn;
pub(super) fn show_homepage(world: &World, client_id: u32) {
    let Some(html) = read_html(world, client_id, "data/html/CommunityBoard/homepage.html") else {
        warn!("CommunityBoard: missing html [homepage.html].");
        return;
    };
    send_cb_html(world, client_id, &html);
}

pub(super) fn show_favorites(world: &World, client_id: u32, object_id: i32) {
    let (Some(page), Some(row_tpl)) = (
        read_html(world, client_id, "data/html/CommunityBoard/favorite.html"),
        read_html(
            world,
            client_id,
            "data/html/CommunityBoard/favorite_list.html",
        ),
    ) else {
        warn!("CommunityBoard: missing favorite html.");
        return;
    };
    let mut list = String::new();
    if let Some(favs) = world.bbs_favorites.get(&object_id) {
        for fav in favs {
            let row = row_tpl
                .replace("%fav_bypass%", &fav.bypass)
                .replace("%fav_title%", &fav.title)
                .replace("%fav_add_date%", &fav.add_date)
                .replace("%fav_id%", &fav.fav_id.to_string());
            list.push_str(&row);
        }
    }
    send_cb_html(world, client_id, &page.replace("%fav_list%", &list));
}

pub(super) fn add_favorite(world: &mut World, client_id: u32, object_id: i32) {
    let Some((title, bypass)) = world.cb_last_bypass.remove(&object_id) else {
        return;
    };
    let fav_id = world.next_fav_id;
    world.next_fav_id += 1;
    let add_date = commons::util::format_datetime(commons::util::now_millis());
    world.bbs_favorites.entry(object_id).or_default().insert(
        0,
        crate::game_loop::world::Favorite {
            fav_id,
            title: title.clone(),
            bypass: bypass.clone(),
            add_date: add_date.clone(),
        },
    );
    let _ = world.db.send(db::DbCommand::StoreFavorite {
        fav_id,
        player_id: object_id,
        title,
        bypass,
        add_date,
    });
    show_favorites(world, client_id, object_id);
}

pub(super) fn del_favorite(world: &mut World, client_id: u32, object_id: i32, command: &str) {
    let Some(fav_id) = command
        .strip_prefix("_bbsdelfav_")
        .and_then(|s| s.parse::<i32>().ok())
    else {
        warn!("CommunityBoard: [{command}] is not a valid favorite id.");
        return;
    };
    if let Some(favs) = world.bbs_favorites.get_mut(&object_id) {
        favs.retain(|f| f.fav_id != fav_id);
    }
    let _ = world.db.send(db::DbCommand::DeleteFavorite {
        player_id: object_id,
        fav_id,
    });
    show_favorites(world, client_id, object_id);
}

use super::send_cb_html;
use crate::game_loop::character::inventory;
use crate::game_loop::client::user_commands::in_combat;
use crate::game_loop::helpers::is_alike_dead;
use crate::game_loop::helpers::send_message;
use crate::game_loop::session::ClientSession;
use crate::game_loop::world::World;
use data::model::Player;
use data::model::components::combat::Casting;
use data::model::inventory::Inventory;
use tracing::warn;

pub(super) fn custom_page_path(page: Option<&str>) -> Option<String> {
    let page = page.filter(|p| !p.is_empty())?;
    // Buff and heal pass a bare tail; scheme and premium paths already end in
    // `.html`.
    #[expect(
        clippy::case_sensitive_file_extension_comparisons,
        reason = "our own page names are lower case"
    )]
    let file = if page.ends_with(".html") {
        page.to_string()
    } else {
        format!("{page}.html")
    };
    Some(format!("data/html/CommunityBoard/Custom/{file}"))
}

pub(super) fn serve_page(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    page: Option<&str>,
    error_message: &str,
) {
    let Some(rel) = custom_page_path(page) else {
        return;
    };
    let Some(html) = read_html(world, client_id, &rel) else {
        warn!("CommunityBoard: missing sub-page [{rel}].");
        return;
    };
    let html = finalize_custom(world, object_id, &html, error_message);
    send_cb_html(world, client_id, &html);
}

pub(super) fn finalize_custom(
    world: &World,
    object_id: i32,
    html: &str,
    error_message: &str,
) -> String {
    let navigation = read_html_for(
        world,
        object_id,
        "data/html/CommunityBoard/Custom/navigation.html",
    )
    .unwrap_or_default();
    html.replace("%navigation%", &navigation)
        .replace("%errorMessage%", error_message)
}

pub(super) fn is_custom_action(command: &str) -> bool {
    let c = first_token(command);
    matches!(
        c,
        "_bbspremium"
            | "_bbsexcmultisell"
            | "_bbsmultisell"
            | "_bbssell"
            | "_bbsteleport"
            | "_bbsbuff"
            | "_bbsheal"
            | "_bbsdelevel"
    ) || c.starts_with("_bbs_buff_scheme")
}

pub(super) fn first_token(command: &str) -> &str {
    command.split([';', ' ']).next().unwrap_or(command)
}

pub(super) fn is_busy(world: &World, object_id: i32) -> bool {
    let casting = world.objects.has_component::<Casting>(&object_id);
    let pvp = world
        .objects
        .get_component::<data::model::components::combat::PvpState>(&object_id)
        .is_some_and(|s| s.flag > 0);
    let dead = is_alike_dead(world, object_id);
    let is_in_combat = in_combat(world, object_id);
    let in_duel = crate::game_loop::combat::duel::is_in_duel(world, object_id);
    let in_olympiad = world.olympiad.in_mode.contains(&object_id);
    let in_pvp_zone = crate::game_loop::combat::pvp::active_siege_residence(world, object_id)
        .is_some()
        || crate::game_loop::space::zones::has_zone_flag(
            world,
            object_id,
            data::zone_data::ZoneKind::Pvp,
        );
    let on_event = crate::game_loop::events::tvt::is_on_event(world, object_id);
    let in_store_mode = world
        .objects
        .get_component::<data::model::Player>(&object_id)
        .is_some_and(|p| p.store_type != 0);
    casting
        || pvp
        || dead
        || is_in_combat
        || in_duel
        || in_olympiad
        || in_pvp_zone
        || on_event
        || in_store_mode
}

pub(super) fn reputation(world: &World, object_id: i32) -> i32 {
    world.comp_or(object_id, 0, |p: &Player| p.reputation)
}

pub(super) fn account_of(world: &World, client_id: u32) -> Option<String> {
    match world.clients.get(&client_id) {
        Some(ClientSession::InGame(s)) => Some(s.account().to_string()),
        _ => None,
    }
}

pub(super) fn charge(world: &mut World, client_id: u32, object_id: i32, price: i64) -> bool {
    let currency = world.cfg.community_board.currency_id;
    charge_item(world, client_id, object_id, currency, price)
}

/// A zero or negative price is free.
pub(super) fn charge_item(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    item_id: i32,
    price: i64,
) -> bool {
    if price <= 0 {
        return true;
    }
    let have = world
        .objects
        .get_component::<Inventory>(&object_id)
        .map_or(0, |inv| inv.count_of(item_id));
    if have < price || !inventory::take_items(world, client_id, object_id, item_id, price) {
        send_message(world, client_id, "Not enough currency!");
        return false;
    }
    true
}

pub(crate) fn read_html(world: &World, client_id: u32, rel: &str) -> Option<String> {
    crate::game_loop::helpers::read_htm_for_client(
        world,
        client_id,
        format!("{}{rel}", world.data.root),
    )
}

pub(super) fn read_html_for(world: &World, object_id: i32, rel: &str) -> Option<String> {
    crate::game_loop::helpers::read_htm_for(world, object_id, format!("{}{rel}", world.data.root))
}

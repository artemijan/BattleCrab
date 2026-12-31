//! Shared board plumbing: busy/zone/reputation gates, adena and item
//! charges, html loading and the custom-page renderer.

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

/// The file of a Custom sub-page, `None` for a missing or empty tail.
pub(super) fn custom_page_path(page: Option<&str>) -> Option<String> {
    let page = page.filter(|p| !p.is_empty())?;
    // Java's `_bbsbuff`/`_bbsheal` pass a bare tail (`buffer/main`) and append
    // ".html" unconditionally; the scheme/premium paths already carry it.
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

/// Re-render a Custom sub-page after an action (the `page` tail the action
/// bypasses carry, e.g. `buffer/main` or `buffer/schemes.html`), with an
/// optional error banner. No-op if the tail is missing.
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

/// Port of `HomeBoard`'s post-build custom substitution: inject the navigation
/// panel, the `%errorMessage%` banner, and the `%schemenames%` scheme buttons.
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

/// The `_bbs*` commands `HomeBoard.CUSTOM_COMMANDS` guards behind the combat
/// check (everything but `_bbshome`/`_bbstop`).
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

/// The command word up to the first `;` or space (`_bbsteleport;1 2 3` →
/// `_bbsteleport`).
pub(super) fn first_token(command: &str) -> &str {
    command.split([';', ' ']).next().unwrap_or(command)
}

/// `HomeBoard.COMBAT_CHECK`'s player half: every busy state of Java's
/// predicate.
pub(super) fn is_busy(world: &World, object_id: i32) -> bool {
    let casting = world.objects.has_component::<Casting>(&object_id);
    let pvp = world
        .objects
        .get_component::<data::model::components::combat::PvpState>(&object_id)
        .is_some_and(|s| s.flag > 0);
    // `isAlikeDead()` — dead, or playing dead.
    let dead = is_alike_dead(world, object_id);
    // `isInCombat()` — the 15 s attack stance, not merely mid-swing.
    let is_in_combat = in_combat(world, object_id);
    let in_duel = crate::game_loop::combat::duel::is_in_duel(world, object_id);
    // `isInOlympiadMode()` — the set the match runner maintains.
    let in_olympiad = world.olympiad.in_mode.contains(&object_id);
    // `isInsideZone(SIEGE) || isInsideZone(PVP)`. Java's `SiegeZone` raises
    // `ZoneId.SIEGE` on a creature only while its siege runs
    // (`isActiveSiege`), so the siege half is the position + siege-state
    // lookup, not the zone's static flag: standing in a castle's siege area
    // in peacetime does not block the board.
    let in_pvp_zone = crate::game_loop::combat::pvp::active_siege_residence(world, object_id)
        .is_some()
        || crate::game_loop::space::zones::has_zone_flag(
            world,
            object_id,
            data::zone_data::ZoneKind::Pvp,
        );
    let on_event = crate::game_loop::events::tvt::is_on_event(world, object_id);
    // `isInStoreMode()` — Salvation's addition to the predicate.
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

/// The account name behind a client (Java `player.getAccountName()`), for the
/// account-scoped premium store.
pub(super) fn account_of(world: &World, client_id: u32) -> Option<String> {
    match world.clients.get(&client_id) {
        Some(ClientSession::InGame(s)) => Some(s.account().to_string()),
        _ => None,
    }
}

/// `player.destroyItemByItemId(currency, price)` on the board currency with the
/// "not enough" guard.
pub(super) fn charge(world: &mut World, client_id: u32, object_id: i32, price: i64) -> bool {
    let currency = world.cfg.community_board.currency_id;
    charge_item(world, client_id, object_id, currency, price)
}

/// `player.destroyItemByItemId(item_id, price)` with the "not enough" guard.
/// A zero/negative price is free (no inventory touch). Returns whether the
/// action may proceed.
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

/// A community-board page, served **to a client** — Java's board handlers all
/// pass the player to `HtmCache.getHtm`, which is what carries
/// `GMDebugHtmlPaths`. The datapack root comes off `world` rather than being
/// threaded separately; the old `(root, rel)` signature had no recipient to
/// give the debug line to.
pub(crate) fn read_html(world: &World, client_id: u32, rel: &str) -> Option<String> {
    crate::game_loop::helpers::read_htm_for_client(
        world,
        client_id,
        format!("{}{rel}", world.data.root),
    )
}

/// [`read_html`] for the handlers that hold the viewer's object id instead.
pub(super) fn read_html_for(world: &World, object_id: i32, rel: &str) -> Option<String> {
    crate::game_loop::helpers::read_htm_for(world, object_id, format!("{}{rel}", world.data.root))
}

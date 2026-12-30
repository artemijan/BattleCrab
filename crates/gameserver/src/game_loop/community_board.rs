//! Community board (BBS) — the runtime side of `CommunityBoardHandler` plus
//! the `HomeBoard` handler from `dist/game/data/scripts/handlers/communityboard`.
//!
//! This dist runs `CustomCommunityBoard = True`, so the live board is the
//! custom navigation board. Ported so far:
//!   - the board window plumbing (`RequestShowBoard` → `_bbshome`, the
//!     `_bbs*` bypass routing, and the chunked `ShowBoard` sender);
//!   - `HomeBoard` home rendering (`_bbshome`/`_bbstop`) with the navigation
//!     panel injected;
//!   - the cheap, already-portable actions: `_bbsheal`, `_bbsteleport`,
//!     `_bbsbuff` (direct buff list);
//!   - `_bbspremium` — buy account premium (reuses the `PremiumManager` store
//!     also driving `//premium_*`);
//!   - the `FavoriteBoard` (`_bbsgetfav`/`bbs_add_fav`/`_bbsdelfav_`) backed by
//!     the `bbs_favorites` table, and the `HomepageBoard` (`_bbslink`) — the two
//!     client-toolbar buttons that live outside `HomeBoard`;
//!   - the `DropSearchBoard` (`_bbs_search_item`/`_bbs_search_drop`/
//!     `_bbs_npc_trace`): item-name search over the drop index, the per-item
//!     drop/spoil list at server rates, and the `RadarControl` world-map trace.
//!
//!   - the merchant actions (`_bbsmultisell`/`_bbsexcmultisell`/`_bbssell`)
//!     over the multisell/buy-list systems, and `_bbsdelevel` (config-off on
//!     this dist, ported per the config-disabled rule);
//!   - the `_bbsteleport` 3 s skill lock (`SkillsDisabled` + a timed
//!     re-enable) and the retail home's favorite counter.
//!
//! The retail boards are ported to the reference's own depth — which is
//! shallower than their names suggest: `_bbsloc` renders the region list off
//! the castles and `_bbsloc;<id>` one region's detail page,
//! `_maillist`/`_bbsmemo`/`_friendlist` serve their html shells
//! (their writes are Java TODOs too), and the home page's `%region_count%`
//! is 0 because Java's `getRegionCount` returns 0. The one board with real
//! machinery is the clan board: the paginated clan list, the clan home page,
//! and the clan notice (edit / enable / disable + the `Notice Set` write),
//! stored in `clan_notices` and popped up to members at login while enabled.
//! All of it unreachable in production — `CustomCommunityBoard = True` never
//! links here — ported per the config-disabled rule.

use crate::game_loop::helpers::send_message;
use crate::game_loop::helpers::send_to_client;
use crate::game_loop::world::World;
use network::server_packets as sp;

/// `Util.sendCBHtml`'s single-packet chunk size (client reassembles 101/102/103).
const CHUNK: usize = 16250;

/// Entry point for `RequestShowBoard` and every `_bbs*` bypass — port of
/// `CommunityBoardHandler.handleParseCommand` + `HomeBoard.parseCommunityBoardCommand`.
pub(crate) fn handle_parse_command(world: &mut World, client_id: u32, command: &str) {
    let Some(object_id) = world.player_oid(client_id) else {
        return;
    };

    if !world.cfg.community_board.enabled {
        send_to_client(
            world,
            client_id,
            sp::system_message_with(sp::sm_ids::THE_COMMUNITY_SERVER_IS_CURRENTLY_OFFLINE, &[]),
        );
        return;
    }

    // `FavoriteBoard` / `HomepageBoard` / `DropSearchBoard` are their own
    // handlers in the Java datapack (not `HomeBoard`), so they skip the combat +
    // karma gates below.
    match first_token(command) {
        "_bbslink" => return show_homepage(world, client_id),
        "_bbsgetfav" => return show_favorites(world, client_id, object_id),
        "bbs_add_fav" => return add_favorite(world, client_id, object_id),
        t if t.starts_with("_bbsdelfav_") => return del_favorite(world, client_id, object_id, t),
        "_bbs_search_item" | "_bbs_search_drop" | "_bbs_npc_trace" => {
            return do_drop_search(world, client_id, command);
        }
        _ => {}
    }

    // The retail tabs are their own handlers too (`RegionBoard`, `ClanBoard`,
    // `MailBoard`, `MemoBoard`, `FriendsBoard`): the combat, karma and
    // peace-zone gates below are `HomeBoard.onCommand`'s and never run for
    // them. Java picks a handler by command prefix, so every `_bbsclan*`
    // command is the clan board's.
    match first_token(command) {
        "_bbsloc" => return show_region_board(world, client_id, object_id, command),
        t if t.starts_with("_bbsclan") => {
            return show_clan_board(world, client_id, object_id, command);
        }
        "_maillist" => {
            return show_shell(
                world,
                client_id,
                object_id,
                "mail.html",
                "Mail Command",
                command,
            );
        }
        // J, fixed: `MemoBoard` lists `_bbstopics` too, but Java picks the
        // first handler in its command `FxHashMap` with a matching prefix, and
        // `HomeBoard`'s `_bbstop` comes first there, so the command fell
        // past `HomeBoard`'s gates and matched none of its branches. It is
        // the memo board's.
        "_bbsmemo" | "_bbstopics" => {
            return show_shell(
                world,
                client_id,
                object_id,
                "memo.html",
                "Memo Command",
                command,
            );
        }
        // `FriendsBoard` serves its pages on an exact `equals` only; any
        // other command it was picked for does nothing.
        "_friendlist" | "_friendblocklist" => {
            let (file, title) = match command {
                "_friendlist" => ("friends_list.html", "Friends List"),
                "_friendblocklist" => ("friends_block_list.html", "Ignore list"),
                _ => return,
            };
            return show_shell(world, client_id, object_id, file, title, command);
        }
        _ => {}
    }

    // `HomeBoard.COMBAT_CHECK`, behind `CommunityCombatDisabled`: the custom
    // action commands are refused while the player is busy — every clause of
    // Java's predicate, see `is_busy`.
    if world.cfg.community_board.combat_disabled
        && is_custom_action(command)
        && is_busy(world, object_id)
    {
        send_message(
            world,
            client_id,
            "You can't use the Community Board right now.",
        );
        return;
    }

    // `HomeBoard.KARMA_CHECK`.
    if world.cfg.community_board.karma_disabled && reputation(world, object_id) < 0 {
        send_message(
            world,
            client_id,
            "Players with Karma cannot use the Community Board.",
        );
        return;
    }

    // `COMMUNITYBOARD_PEACE_ONLY && !player.isInsideZone(ZoneId.PEACE)`.
    if world.cfg.community_board.peace_only
        && !crate::game_loop::space::zones::has_zone_flag(
            world,
            object_id,
            data::zone_data::ZoneKind::Peace,
        )
    {
        send_message(
            world,
            client_id,
            "Community Board cannot be used out of peace zone.",
        );
        return;
    }

    match first_token(command) {
        "_bbshome" | "_bbstop" => show_home(world, client_id, object_id, command),
        "_bbsheal" => do_heal(world, client_id, object_id, command),
        "_bbsteleport" => do_teleport(world, client_id, object_id, command),
        "_bbsbuff" => do_buff(world, client_id, object_id, command),
        "_bbspremium" => do_premium(world, client_id, object_id, command),
        // `HomeBoard`'s merchant branches: open a multisell (`_bbsmultisell`
        // full / `_bbsexcmultisell` exchange) or the sell window (`_bbssell`),
        // re-rendering the accompanying Custom page when one is named.
        "_bbsmultisell" => do_multisell(world, client_id, object_id, command, false),
        "_bbsexcmultisell" => do_multisell(world, client_id, object_id, command, true),
        "_bbssell" => do_sell(world, client_id, object_id, command),
        "_bbsdelevel" => do_delevel(world, client_id, object_id),
        // The client names the command and chooses how often: a probe.
        _ => crate::game_loop::client::dispatch::report_probe(
            world,
            client_id,
            crate::game_loop::client::probes::Probe::Bypass(command),
        ),
    }
}

/// `CommunityBoardHandler.isCommunityBoardCommand`: a bypass some board
/// lists a (case-insensitive) prefix of. Every board command but four starts
/// with `_bbs`; the other four are the toolbar's mail, friends and
/// add-to-favorites buttons, which the router would otherwise miss.
pub(crate) fn is_board_command(command: &str) -> bool {
    let lower = command.to_ascii_lowercase();
    [
        "_bbs",
        "_maillist",
        "_friendlist",
        "_friendblocklist",
        "bbs_add_fav",
    ]
    .iter()
    .any(|prefix| lower.starts_with(prefix))
}

/// Port of `CommunityBoardHandler.handleWriteCommand` — the `RequestBBSwrite`
/// submit. Java maps `url` → a `_bbs*` write command (Topic/Post/Region/
/// Notice); only the clan board's notice write does anything.
pub(crate) fn handle_write_command(
    world: &mut World,
    client_id: u32,
    url: &str,
    args: &[String; 5],
) {
    if !world.cfg.community_board.enabled {
        send_to_client(
            world,
            client_id,
            sp::system_message_with(sp::sm_ids::THE_COMMUNITY_SERVER_IS_CURRENTLY_OFFLINE, &[]),
        );
        return;
    }
    // `url` "Notice" is `ClanBoard.writeCommunityBoardCommand` — "the only
    // Write bypass that comes to this handler is `Write Notice Set _ Content
    // Content Content`": arg3 is the notice text (Java does not look at
    // arg1). It answers with SM 1556 and renders nothing.
    if url == "Notice" {
        let Some(object_id) = world.player_oid(client_id) else {
            return;
        };
        write_clan_notice(world, client_id, object_id, &args[2]);
        return;
    }
    // "Topic", "Post" and "Region" resolve to handlers with no write side
    // (`HomeBoard` is parse-only, `_bbspos` is unregistered, and
    // `RegionBoard`'s write is a TODO): Java sends nothing for them. Every
    // other `url` gets the "not implemented yet" page.
    if matches!(url, "Topic" | "Post" | "Region") {
        return;
    }
    let html = format!(
        "<html><body><br><br><center>The command: {url} is not implemented yet.</center><br><br></body></html>"
    );
    send_cb_html(world, client_id, &html);
}

mod actions;
mod clan;
pub(crate) mod drop_search;
mod favorites;
mod home;
mod merchant;
mod util;

use actions::{do_buff, do_delevel, do_heal, do_premium, do_teleport};
use clan::{show_clan_board, show_region_board, write_clan_notice};
use drop_search::do_drop_search;
use favorites::{add_favorite, del_favorite, show_favorites, show_homepage};
pub(crate) use home::open_home_for_admin;
use home::{show_home, show_shell};
use merchant::{do_multisell, do_sell};
use util::{
    account_of, charge, charge_item, finalize_custom, first_token, is_busy, is_custom_action,
    read_html, reputation, serve_page,
};

/// Port of `Util.sendCBHtml`: split the html into ≤3 chunks tagged 101/102/103
/// and send each as a `ShowBoard`. Split by char boundaries (htmls are ASCII,
/// so this matches Java's UTF-16-length branches for the content we serve).
pub(crate) fn send_cb_html(world: &World, client_id: u32, html: &str) {
    record_cb_html(world, client_id, html);
    for packet in build_cb_packets(html) {
        send_to_client(world, client_id, packet);
    }
}

/// `HtmlUtil.sendCBHtml`'s `clearHtmlActions(COMM_BOARD_HTML)` and
/// `buildHtmlActionCache(player, COMM_BOARD_HTML, 0, html)`: a board page's
/// actions are bound to no NPC.
pub(crate) fn record_cb_html(world: &World, client_id: u32, html: &str) {
    use network::html_actions::HtmlActionScope;
    if let Some(cache) = world
        .clients
        .get(&client_id)
        .and_then(|cs| cs.html_actions())
    {
        let mut cache = cache.borrow_mut();
        cache.clear(HtmlActionScope::CommBoardHtml);
        cache.build(HtmlActionScope::CommBoardHtml, 0, html);
    }
}

/// The chunk packets for one board html (pure, so it's unit-testable).
fn build_cb_packets(html: &str) -> Vec<Vec<u8>> {
    let chars: Vec<char> = html.chars().collect();
    let n = chars.len();
    let take = |from: usize, to: usize| -> String { chars[from..to.min(n)].iter().collect() };
    if n < CHUNK {
        vec![
            sp::show_board("101", Some(html)),
            sp::show_board("102", None),
            sp::show_board("103", None),
        ]
    } else if n < CHUNK * 2 {
        vec![
            sp::show_board("101", Some(&take(0, CHUNK))),
            sp::show_board("102", Some(&take(CHUNK, n))),
            sp::show_board("103", None),
        ]
    } else if n < CHUNK * 3 {
        vec![
            sp::show_board("101", Some(&take(0, CHUNK))),
            sp::show_board("102", Some(&take(CHUNK, CHUNK * 2))),
            sp::show_board("103", Some(&take(CHUNK * 2, n))),
        ]
    } else {
        vec![
            sp::show_board(
                "101",
                Some("<html><body><br><center>Error: HTML was too long!</center></body></html>"),
            ),
            sp::show_board("102", None),
            sp::show_board("103", None),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Decode a `ShowBoard` packet's content string (skip the opcode, the
    /// show/hide byte and the 8 fixed nav strings).
    fn cb_content(pkt: &[u8]) -> String {
        assert_eq!(pkt[0], sp::opcodes::SHOW_BOARD);
        let mut r = commons::network::PacketReader::new(&pkt[2..]);
        for _ in 0..8 {
            r.read_string().unwrap();
        }
        r.read_string().unwrap()
    }

    /// Three packets whatever the length, tagged 101 to 103; an empty chunk
    /// reproduces Java's literal `null`.
    #[test]
    fn a_page_is_cut_into_three_chunks() {
        const EMPTY: &str = "null";
        const TOO_LONG: &str =
            "<html><body><br><center>Error: HTML was too long!</center></body></html>";
        // No two stretches alike, so that a wrong cut shows.
        let page: String = (0..)
            .flat_map(|n: u32| format!("{n} ").into_bytes())
            .take(CHUNK * 3)
            .map(char::from)
            .collect();
        let cases = [
            ("short", 28, [&page[..28], EMPTY, EMPTY]),
            ("one chunk full", CHUNK, [&page[..CHUNK], "", EMPTY]),
            (
                "two chunks",
                CHUNK + 500,
                [&page[..CHUNK], &page[CHUNK..CHUNK + 500], EMPTY],
            ),
            (
                "three chunks",
                CHUNK * 3 - 1,
                [
                    &page[..CHUNK],
                    &page[CHUNK..CHUNK * 2],
                    &page[CHUNK * 2..CHUNK * 3 - 1],
                ],
            ),
            ("too long", CHUNK * 3, [TOO_LONG, EMPTY, EMPTY]),
        ];
        for (label, len, chunks) in cases {
            let pkts = build_cb_packets(&page[..len]);
            assert_eq!(pkts.len(), 3, "{label}");
            for (i, (pkt, chunk)) in pkts.iter().zip(chunks).enumerate() {
                let expected = format!("{}\u{8}{chunk}", 101 + i);
                assert!(cb_content(pkt) == expected, "{label}: chunk {i}");
            }
        }
    }
}

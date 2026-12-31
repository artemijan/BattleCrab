use crate::game_loop::helpers::send_message;
use crate::game_loop::helpers::send_to_client;
use crate::game_loop::world::World;
use network::server_packets as sp;

/// Size of one `ShowBoard` chunk; the client reassembles chunks 101, 102 and
/// 103.
const CHUNK: usize = 16250;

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

    // These boards have their own handlers, so they skip the combat and karma
    // gates below.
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

    // The retail tabs skip the combat, karma and peace-zone gates below; every
    // `_bbsclan*` command is the clan board's.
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
        // `_bbstopics` belongs to the memo board although `_bbstop` prefixes
        // it.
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

    if world.cfg.community_board.karma_disabled && reputation(world, object_id) < 0 {
        send_message(
            world,
            client_id,
            "Players with Karma cannot use the Community Board.",
        );
        return;
    }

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
        "_bbsmultisell" => do_multisell(world, client_id, object_id, command, false),
        "_bbsexcmultisell" => do_multisell(world, client_id, object_id, command, true),
        "_bbssell" => do_sell(world, client_id, object_id, command),
        "_bbsdelevel" => do_delevel(world, client_id, object_id),
        _ => crate::game_loop::client::dispatch::report_probe(
            world,
            client_id,
            crate::game_loop::client::probes::Probe::Bypass(command),
        ),
    }
}

/// Matched by prefix, case-insensitive. Four toolbar commands (mail, friends,
/// add to favorites) do not start with `_bbs`.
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
    // The notice text is the third argument; the first is ignored.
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
pub(crate) mod util;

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

pub(crate) fn send_cb_html(world: &World, client_id: u32, html: &str) {
    record_cb_html(world, client_id, html);
    for packet in build_cb_packets(html) {
        send_to_client(world, client_id, packet);
    }
}

/// A board page's actions are bound to no NPC.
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
    use crate::game_loop::testutils::cb_content;

    /// An empty chunk is sent as the literal text `null`.
    #[test]
    fn a_page_is_cut_into_three_chunks() {
        const EMPTY: &str = "null";
        const TOO_LONG: &str =
            "<html><body><br><center>Error: HTML was too long!</center></body></html>";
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

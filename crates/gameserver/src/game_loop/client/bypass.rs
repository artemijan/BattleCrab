//! `RequestBypassToServer` (0x23) routing — the server side of every HTML
//! `action="bypass -h …"` button. Port of
//! `clientpackets/RequestBypassToServer.runImpl` narrowed to the command
//! families this slice serves: `npc_<objectId>_<command>` (dialog verbs on a
//! specific NPC) and the bare `Script …` links the quest htmls use.
//!
//! A command outside [`POSSIBLE_NON_HTML_COMMANDS`] must be one the player
//! was offered by an html page (`Player.validateHtmlAction`, see
//! `network::html_actions`); the page's origin NPC is range-checked and is
//! the NPC the bare `Script` and `Link` handlers act on.
//!
//! Deliberate deviations from Java (documented in the G11 plan):
//! - An empty bypass logs and drops instead of force-disconnecting (the
//!   G10 `Say2` precedent for malformed-but-harmless client input).
//! - Unhandled commands log-and-drop (Java logs too; `admin_`, `_bbs`,
//!   `item_`, menu/manor selects and the rest of the prefix zoo wait for
//!   their systems).

use crate::game_loop::combat::target::attackable::can_interact;
use crate::game_loop::helpers::send_action_failed;
use crate::game_loop::helpers::send_to_client;
use crate::game_loop::items::{augment, item_auction};
use crate::game_loop::npc::npc_template;
use crate::game_loop::npc::{teleporter, view};
use crate::game_loop::space::position;
use crate::game_loop::world::World;
use data::model::components::player::LastFolkNpc;
use network::client_packets as cp;
use network::server_packets;
use tracing::warn;

pub(crate) fn handle_request_bypass_to_server(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(command) = cp::social::read_bypass_command(body) else {
        return;
    };
    let Some(object_id) = world.player_oid(client_id) else {
        return;
    };

    if command.is_empty() {
        crate::game_loop::client::dispatch::report_refused(
            world,
            client_id,
            "bypass",
            &format!("Bypass: client {client_id} sent empty bypass, dropped."),
        );
        return;
    }
    // `validateHtmlAction`, then `isInsideRangeOfObjectId(origin,
    // INTERACTION_DISTANCE)` for a page bound to an NPC. Neither logs: a page
    // left open while walking away is the common case.
    let mut bypass_origin = 0;
    if !POSSIBLE_NON_HTML_COMMANDS
        .iter()
        .any(|prefix| command.starts_with(prefix))
    {
        bypass_origin = validate_html_action(world, client_id, &command);
        if bypass_origin == -1 {
            return;
        }
        if bypass_origin > 0 && !inside_range_of_object(world, object_id, bypass_origin) {
            return;
        }
    }
    // `canUseServerBypass()`, after the empty-bypass refusal: a dropped
    // packet charges nothing.
    if !crate::game_loop::client::flood::gate(
        world,
        client_id,
        data::config::flood_protector::FloodAction::ServerBypass,
    ) {
        return;
    }

    // `ON_PLAYER_BYPASS` (no shipped listener terminates the routing).
    crate::game_loop::quests::dispatch::notify_player_bypass(world, client_id, object_id, &command);

    // `BypassHandler.getHandler`'s key: the first word, matched lower-cased.
    let first_word = command.split(' ').next().unwrap_or("").to_owned();

    if let Some(rest) = command.strip_prefix("npc_") {
        // `npc_<objectId>_<command>`: Java parses the id between the two
        // underscores and requires a command tail to act at all (the
        // ActionFailed terminator is sent regardless).
        if let Some((id_str, npc_command)) = rest.split_once('_')
            && let Ok(npc_object_id) = id_str.parse::<i32>()
            && world
                .objects
                .has_component::<data::model::npc::Npc>(&npc_object_id)
            && can_interact(world, object_id, npc_object_id)
        {
            npc_bypass(world, client_id, object_id, npc_object_id, npc_command);
        }
        send_action_failed(world, client_id);
    } else if let Some(rest) = command.strip_prefix("item_") {
        // `item_<objectId>_Script <Name> [<event>]` → `Item.onBypassFeedback`
        // on an item of the player's. Without an event it is the template's
        // `ON_ITEM_TALK`; with one, `ON_ITEM_BYPASS_EVENT`, for which
        // Salvation ships no listener (the Name Change Ticket acts through
        // `ON_PLAYER_BYPASS` above).
        if let Some((id, tail)) = rest.split_once('_')
            && let Some(name) = tail.strip_prefix("Script")
            && !name.trim().contains(' ')
            && let Ok(item_oid) = id.parse::<i32>()
            && let Some(item_id) = world
                .objects
                .get_component::<data::model::inventory::Inventory>(&object_id)
                .and_then(|inv| inv.items().iter().find(|i| i.object_id == item_oid))
                .map(|i| i.item_id)
        {
            crate::game_loop::quests::dispatch::notify_item_talk(
                world, client_id, object_id, item_id,
            );
        }
        send_action_failed(world, client_id);
    } else if first_word.eq_ignore_ascii_case("script") {
        // Bare script link (`bypass -h Script <Name> [<event>]`) — the form
        // the quest/script htmls use. An event resolves its own NPC
        // (`processScriptEvent`), which has to be the script's own or the
        // bypass origin; the chooser and talk forms act on the bypass origin
        // (`target.asNpc()`), the NPC whose page offered the button.
        if let Some((name, event)) = command[first_word.len()..].trim().split_once(' ') {
            crate::game_loop::quests::process_page_event(
                world,
                client_id,
                object_id,
                bypass_origin,
                name,
                event.trim(),
            );
            return;
        }
        let npc_object_id = bypass_origin;
        if npc_object_id > 0
            && world
                .objects
                .has_component::<data::model::npc::Npc>(&npc_object_id)
            && can_interact(world, object_id, npc_object_id)
        {
            npc_bypass(world, client_id, object_id, npc_object_id, &command);
        }
    } else if let Some(html_path) = strip_handler_word(&command, "Link") {
        // `BypassHandler.getHandler` lower-cases the first word, so `link x`
        // and `LINK x` reach `Link` too, with the same dialog anchor: the
        // bypass origin when it is still in the world, else 0.
        let npc_object_id = Some(bypass_origin)
            .filter(|id| world.objects.has_component::<data::model::npc::Npc>(id))
            .unwrap_or(0);
        handle_link(world, client_id, npc_object_id, html_path.trim());
    } else if strip_handler_word(&command, "player_help").is_some() {
        // `bypasshandlers/PlayerHelp` — the in-game help book. 92 pages under
        // `data/html/help/` link to each other through it, and the `Book` item
        // handler opens the first one.
        handle_player_help(world, client_id, &command);
    } else if command == "NpcViewMod" || command.starts_with("NpcViewMod ") {
        // `bypasshandlers/NpcViewMod`: the shift-click NPC info window's own
        // buttons (Show Drop / pages). Java resolves the target by object id
        // with no range check, so no `can_interact` gate here.
        view::handle_npc_view_bypass(world, client_id, object_id, &command);
    } else if command.starts_with("admin_") {
        // Admin HTML-menu buttons (Java `RequestBypassToServer`'s `admin_`
        // branch) → the same entry as the `//command` bar, confirm enabled.
        crate::game_loop::admin::use_admin_command(world, client_id, &command, true);
    } else if command.starts_with("sellbuff") {
        // `custom/SellBuff`'s bypass family — the buff shop's own menus. Java
        // registers these only when `SellBuffEnable` is on, which
        // `sell_buffs::handle_bypass` re-checks.
        let (cmd, rest) = command.split_once(' ').unwrap_or((command.as_str(), ""));
        crate::game_loop::commerce::sell_buffs::handle_bypass(
            world, client_id, object_id, cmd, rest,
        );
    } else if command == "pledgegame?command=apply" {
        // The invitation to the Ceremony of Chaos.
        crate::game_loop::events::ceremony_of_chaos::handle_join(world, client_id);
    } else if crate::game_loop::community_board::is_board_command(&command) {
        // Community-board buttons (`RequestBypassToServer`'s
        // `isCommunityBoardCommand` branch) — home, buffs, heal, teleport,
        // the mail/friends tabs and the add-to-favorites button.
        crate::game_loop::community_board::handle_parse_command(world, client_id, &command);
    } else if command == "watchmatch" {
        // Olympiad spectate: the OlyManager's "watch a match" → the arena list.
        crate::game_loop::olympiad::watch_match(world, client_id);
    } else if let Some(arg) = command.strip_prefix("arenachange ") {
        // Jump to (or between) an arena's spectator stand.
        if let Ok(arena) = arg.trim().parse::<usize>() {
            crate::game_loop::olympiad::change_arena(world, client_id, object_id, arena);
        }
    } else if let Some(field) = command.strip_prefix("_olympiad?command=move_op_field&field=") {
        // The match-list window's arena buttons (Java translates `field N` to
        // `arenachange N-1`).
        if let Some(arena) = field
            .trim()
            .parse::<usize>()
            .ok()
            .and_then(|n| n.checked_sub(1))
        {
            crate::game_loop::olympiad::change_arena(world, client_id, object_id, arena);
        }
    } else if let Some(args) = command.strip_prefix("_match") {
        // The hero's bouts (Java `Hero.showHeroFights`).
        crate::game_loop::olympiad::show_hero_fights(world, client_id, args);
    } else if let Some(args) = command.strip_prefix("_diary") {
        // The hero-diary window (Java `Hero.showHeroDiary`): a hero-list link
        // `_diary?class=<classId>&page=<n>`.
        crate::game_loop::olympiad::show_hero_diary(world, client_id, args);
    } else if command.starts_with("menu_select") {
        // Java: the last folk NPC, `canInteract`, and an `ON_NPC_MENU_SELECT`
        // listener on it.
        if let Some(&LastFolkNpc(npc_object_id)) =
            world.objects.get_component::<LastFolkNpc>(&object_id)
            && can_interact(world, object_id, npc_object_id)
        {
            crate::game_loop::quests::dispatch::notify_menu_select(
                world,
                client_id,
                object_id,
                npc_object_id,
                &command,
            );
        }
    } else if command.starts_with("report") {
        // The captcha's two buttons.
        crate::game_loop::moderation::captcha::on_bypass(world, client_id, object_id, &command);
    } else if command
        .split(' ')
        .next()
        .is_some_and(|word| word.eq_ignore_ascii_case("voice"))
    {
        // `bypass/npc/VoiceCommand` (`BypassHandler` keys on the first word,
        // lowercased): the auto-play and sell-buff pages' buttons.
        voice_command(world, client_id, object_id, &command);
    } else if command == "come_here" && crate::game_loop::helpers::is_gm(world, object_id) {
        come_here(world, object_id);
    } else if command.starts_with("pccafe") {
        // `pccafe_buy <listId>` (`data/html/pccafe.htm`): Java parses
        // `substring(10)`, so the list id follows the ten-letter verb.
        if world.cfg.premium.pc_cafe_enabled
            && let Some(list_id) = command.get(10..).and_then(|s| s.trim().parse::<i32>().ok())
        {
            crate::game_loop::commerce::multisell::separate_and_send(
                world, client_id, object_id, None, list_id, false,
            );
        }
    } else if command.starts_with("manor_menu_select") {
        // The chamberlain's manor.html buttons (Java `RequestBypassToServer`'s
        // `manor_menu_select` branch → `OnNpcManorBypass`). The folk NPC and
        // interaction range are re-derived/re-checked inside.
        crate::game_loop::manor::handle_manor_menu_select(world, client_id, object_id, &command);
    } else if !run_targetless_handler(world, client_id, object_id, &command) {
        // Client-controlled, so the echo is bounded and deduped per connection
        // rather than written per request (see `super::probes`).
        super::dispatch::report_probe(world, client_id, super::probes::Probe::Bypass(&command));
    }
}

/// `RequestBypassToServer._possibleNonHtmlCommands`: commands the client
/// sends from its own windows (the item, board, mail, friend, hero and
/// olympiad windows, the menu and manor selects, the PC café and the captcha),
/// which no html page offered and which skip `validateHtmlAction`.
///
/// `pledgegame?command=apply` (J, fixed): the Ceremony of Chaos invitation's
/// button. Java routes it but leaves it out of this list, so its own branch is
/// unreachable behind the validation; the port lets it through.
const POSSIBLE_NON_HTML_COMMANDS: &[&str] = &[
    "item_",
    "_bbs",
    "bbs",
    "_mail",
    "_friend",
    "_match",
    "_diary",
    "_olympiad?command",
    "menu_select",
    "manor_menu_select",
    "pccafe",
    "report",
    "pledgegame?command=apply",
];

/// `Player.validateHtmlAction(action)`: the origin object id of the page that
/// offered `action` (0 = no NPC), or -1 when no page did.
fn validate_html_action(world: &World, client_id: u32, action: &str) -> i32 {
    world
        .clients
        .get(&client_id)
        .and_then(|cs| cs.html_actions())
        .map_or(-1, |cache| cache.borrow_mut().validate(action))
}

/// Whether the page in the player's tutorial window offered `action`, as a
/// bypass or as a link.
pub(in crate::game_loop) fn tutorial_page_offers(
    world: &World,
    client_id: u32,
    action: &str,
) -> bool {
    let scope = network::html_actions::HtmlActionScope::TutorialHtml;
    world
        .clients
        .get(&client_id)
        .and_then(|cs| cs.html_actions())
        .is_some_and(|cache| {
            let cache = cache.borrow();
            cache.offered_in(scope, action) || cache.offered_in(scope, &format!("link {action}"))
        })
}

/// `LocationUtil.isInsideRangeOfObjectId(player, origin,
/// Npc.INTERACTION_DISTANCE)`: the origin is in the world and within 3D
/// range.
fn inside_range_of_object(world: &World, object_id: i32, origin: i32) -> bool {
    crate::game_loop::space::distance::within_3d(
        world,
        object_id,
        origin,
        crate::game_loop::combat::target::INTERACTION_DISTANCE,
    )
}

/// The tail after `word` when `command`'s first space-delimited word is
/// `word` in any casing (Java `BypassHandler.getHandler`'s lower-cased lookup)
/// and a space follows it.
fn strip_handler_word<'a>(command: &'a str, word: &str) -> Option<&'a str> {
    let (first, rest) = command.split_once(' ')?;
    first.eq_ignore_ascii_case(word).then_some(rest)
}

/// `RequestBypassToServer.comeHere`: a GM's `come_here` makes the NPC they
/// target walk to where they stand. (Java also points the NPC's own target at
/// the GM; NPCs here keep no target outside their aggro list, so that half has
/// nothing to set.)
fn come_here(world: &mut World, object_id: i32) {
    let Some(target) = crate::game_loop::combat::target::current(world, object_id) else {
        return;
    };
    if !world
        .objects
        .has_component::<data::model::npc::Npc>(&target)
    {
        return;
    }
    let Some((x, y, z)) = position::pos_of(world, object_id) else {
        return;
    };
    crate::game_loop::npc::ai::set_move_to_intention(world, target, x, y, z);
}

/// `BypassHandler.getHandler(command).onCommand(command, player, null)`: a
/// handler run with no NPC behind it — the tutorial window's two packets, and
/// a bare `RequestBypassToServer` command the routes above did not take (the
/// tutorial htmls' `tutorial_close`). The handler is picked by the first word,
/// lower-cased, as `BypassHandler` does. Only the handlers that do anything
/// without a target are here; the NPC ones (`Chat`, `TerritoryStatus`, the
/// windows) answer `!target.isNpc()` on a null target, which throws and is
/// swallowed. Returns whether a handler took the command.
pub(in crate::game_loop) fn run_targetless_handler(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    command: &str,
) -> bool {
    let word = command.split(' ').next().unwrap_or("").to_ascii_lowercase();
    match word.as_str() {
        // `TutorialClose`.
        "tutorial_close" => {
            send_to_client(world, client_id, server_packets::tutorial_close_html());
            clear_html_actions(
                world,
                client_id,
                network::html_actions::HtmlActionScope::TutorialHtml,
            );
        }
        // `ScriptLink`: only the event form needs no NPC
        // (`processScriptEvent` finds its own); the chooser and talk forms
        // read `target.asNpc()`.
        "script" => {
            if let Some((name, event)) = command[word.len()..].trim().split_once(' ') {
                crate::game_loop::quests::process_script_event(
                    world,
                    client_id,
                    object_id,
                    name,
                    event.trim(),
                );
            }
        }
        // `Link` answers with object id 0.
        "link" => handle_link(world, client_id, 0, command[word.len()..].trim()),
        "player_help" => handle_player_help(world, client_id, command),
        "npcviewmod" => view::handle_npc_view_bypass(world, client_id, object_id, command),
        "voice" => voice_command(world, client_id, object_id, command),
        _ => return false,
    }
    true
}

/// `Player.clearHtmlActions(scope)`.
pub(crate) fn clear_html_actions(
    world: &World,
    client_id: u32,
    scope: network::html_actions::HtmlActionScope,
) {
    if let Some(cache) = world
        .clients
        .get(&client_id)
        .and_then(|cs| cs.html_actions())
    {
        cache.borrow_mut().clear(scope);
    }
}

/// Port of `bypass/npc/VoiceCommand`: `voice .<command> [params]` runs the
/// voiced command as if typed in general chat. Only a `.` right after
/// `voice ` counts, and an empty command name does nothing.
fn voice_command(world: &mut World, client_id: u32, object_id: i32, command: &str) {
    if command.len() <= 7 || command.as_bytes()[6] != b'.' {
        return;
    }
    // Byte 6 is the ASCII '.', so byte 7 starts a character.
    let tail = &command[7..];
    let (vc, params) = match tail.find(' ') {
        Some(end) => (tail[..end].trim(), Some(tail[end..].trim())),
        None => (tail.trim(), None),
    };
    // `vc.isEmpty()`: `voice . x` names no command.
    if vc.is_empty() {
        return;
    }
    // Straight to the handler with Java's own split: `voice .play ` runs
    // `.play` with "" (re-joined into a chat line it would name no command).
    crate::game_loop::social::chat::voiced::run_voiced(world, client_id, object_id, vc, params);
}

/// The `Link.java` whitelist: only these files may be served through the
/// generic `Link <file>` bypass (everything else answers the empty-html
/// window, like Java's null content).
const VALID_LINKS: &[&str] = &[
    "common/attribute_info.htm",
    "common/augmentation_01.htm",
    "common/augmentation_02.htm",
    "common/augmentation_exchange.htm",
    "common/crafting_01.htm",
    "common/crafting_02.htm",
    "common/crafting_03.htm",
    "common/cursed_to_unidentified.htm",
    "common/duals_01.htm",
    "common/duals_02.htm",
    "common/duals_03.htm",
    "common/g_cube_warehouse001.htm",
    "common/skill_enchant_help.htm",
    "common/skill_enchant_help_01.htm",
    "common/skill_enchant_help_02.htm",
    "common/skill_enchant_help_03.htm",
    "common/smelting_trade001.htm",
    "common/weapon_sa_01.htm",
    "common/welcomeback002.htm",
    "common/welcomeback003.htm",
    "default/BlessingOfProtection.htm",
    "default/SupportMagic.htm",
    "default/SupportMagicServitor.htm",
    "fisherman/exchange_old_items.htm",
    "fisherman/fish_appearance_exchange.htm",
    "fisherman/fishing_manual001.htm",
    "fisherman/fishing_manual002.htm",
    "fisherman/fishing_manual003.htm",
    "fisherman/fishing_manual004.htm",
    "fisherman/fishing_manual008.htm",
    "fisherman/fishing_manual009.htm",
    "fisherman/fishing_manual010.htm",
    "fortress/foreman.htm",
    "guard/kamaloka_help.htm",
    "guard/kamaloka_level.htm",
    "petmanager/evolve.htm",
    "petmanager/exchange.htm",
    "petmanager/instructions.htm",
    "teleporter/separatedsoul.htm",
    "warehouse/clanwh.htm",
    "warehouse/privatewh.htm",
    "teleporter/30006.htm",
    "teleporter/30006-Q561.htm",
    "teleporter/30006-Q561-1.htm",
    "teleporter/30006-Q561-2.htm",
    "teleporter/30134.htm",
    "teleporter/30134-Q562.htm",
    "teleporter/30134-Q562-1.htm",
    "teleporter/30134-Q562-2.htm",
    "teleporter/30256.htm",
    "teleporter/30256-Q562.htm",
    "teleporter/30256-Q562-1.htm",
    "teleporter/30256-Q562-2.htm",
    "teleporter/30848.htm",
    "teleporter/30848-Q561-Q562.htm",
    "teleporter/30848-Q561-Q562-1.htm",
    "teleporter/30848-Q561-Q562-2.htm",
];

/// Port of `bypasshandlers/Link.java`: serve a whitelisted `data/html/`
/// page through a plain `NpcHtmlMessage`. The dialog anchor (`%objectId%`
/// and the html window's owner) is `useBypass`'s `target` — the NPC the
/// bypass was invoked on for the `npc_<id>_Link` form, and the last clicked
/// NPC (Java: the `validateHtmlAction` origin, 0 when there is none) for the
/// bare form. A `teleporter/` page is only served while the player targets a
/// teleporter (Java's "precaution").
fn handle_link(world: &mut World, client_id: u32, npc_object_id: i32, html_path: &str) {
    if html_path.is_empty() || html_path.contains("..") {
        crate::game_loop::client::dispatch::report_refused(
            world,
            client_id,
            "link",
            &format!("Bypass: client {client_id} sent invalid link html [{html_path}]."),
        );
        return;
    }
    let targets_teleporter = || {
        world
            .player_oid(client_id)
            .and_then(|player| crate::game_loop::combat::target::current(world, player))
            .and_then(|target| crate::game_loop::npc::npc_template(world, target))
            .is_some_and(|t| t.type_name == "Teleporter")
    };
    let allowed = VALID_LINKS.contains(&html_path)
        && (!html_path.starts_with("teleporter/") || targets_teleporter());
    let content = if allowed {
        crate::game_loop::helpers::read_htm_for_client(
            world,
            client_id,
            format!("{}data/html/{html_path}", world.data.root),
        )
    } else {
        None
    };
    let html = content
        .map(|c| c.replace("%objectId%", &npc_object_id.to_string()))
        .unwrap_or_default();
    send_to_client(
        world,
        client_id,
        server_packets::npc_html_message(npc_object_id, &html),
    );
}

/// Port of `bypasshandlers/PlayerHelp` — `bypass -h player_help <page>`.
///
/// The page name may carry an `#<itemId>` suffix, which Java turns into
/// `NpcHtmlMessage(0, itemId)`: an item-bound dialog the client does **not**
/// close when a button inside it is pressed, which is what lets the help book
/// page through its own "Next Page" links.
fn handle_player_help(world: &mut World, client_id: u32, command: &str) {
    // `if (command.length() < 13) return false;` then `command.substring(12)`
    // — everything past `player_help `.
    let Some(path) = command.get(12..).filter(|p| !p.is_empty()) else {
        return;
    };
    // Java's own traversal guard, verbatim.
    if path.contains("..") {
        return;
    }
    // `new StringTokenizer(path).nextToken()` — the first whitespace-delimited
    // token, then split on `#`. A token of blanks, or an item id that does
    // not parse, throws inside Java's `try` and nothing is sent.
    let Some(token) = path.split_whitespace().next() else {
        return;
    };
    // `String.split` drops trailing empty pieces: `page#` is a bare page.
    let mut parts: Vec<&str> = token.split('#').collect();
    while parts.last() == Some(&"") {
        parts.pop();
    }
    let (page, item_id) = match parts.as_slice() {
        [page] => (*page, 0),
        [page, id, ..] => {
            let Ok(id) = id.parse::<i32>() else {
                return;
            };
            (*page, id)
        }
        [] => return,
    };
    // `setFile`'s missing-page text.
    let html = crate::game_loop::helpers::read_htm_for_client(
        world,
        client_id,
        format!("{}data/html/help/{page}", world.data.root),
    )
    .unwrap_or_else(|| {
        format!("<html><body>My Text is missing:<br>data/html/help/{page}</body></html>")
    });
    send_to_client(
        world,
        client_id,
        server_packets::npc_html_message_item(0, item_id, &html),
    );
}

/// Port of `bypasshandlers/TerritoryStatus` — the "local lord and tax rate"
/// button. 254 htm files carry it: fishermen, pet managers, warehouse keepers
/// and the `default/` folk pages.
///
/// `npc.getCastle()` is `findNearestCastle`, **not** the siege zone the NPC
/// stands in — which is why a fisherman in the middle of a town can answer at
/// all. `nearest_castle_at` is that lookup.
fn handle_territory_status(world: &mut World, client_id: u32, npc_object_id: i32) {
    let Some(pos) = position::maybe_position(world, npc_object_id) else {
        return;
    };
    let Some(castle_id) = world.data.zone_data.nearest_castle_at(pos.x, pos.y, pos.z) else {
        return;
    };
    let owner = crate::game_loop::siege::owner_clan_id_opt(world, castle_id);
    let file = if owner.is_some() {
        "territorystatus.htm"
    } else {
        "territorynoclan.htm"
    };
    let Some(mut html) = crate::game_loop::helpers::read_htm_for_client(
        world,
        client_id,
        format!("{}data/html/{file}", world.data.root),
    ) else {
        return;
    };
    if let Some(clan_id) = owner
        && let Some(clan) = world.clans.get(&clan_id)
    {
        let leader = clan
            .members
            .iter()
            .find(|m| m.char_id == clan.leader_id)
            .map(|m| m.name.clone())
            .unwrap_or_default();
        html = html
            .replace("%clanname%", &clan.name)
            .replace("%clanleadername%", &leader);
    }
    let castle_name = world
        .castle(castle_id)
        .map(|c| c.name.clone())
        .unwrap_or_default();
    let tax = crate::game_loop::siege::treasury::tax_percent(
        world,
        castle_id,
        data::model::castle::TaxType::Buy,
    );
    // Castles 1..=6 are Aden, 7..=9 (Goddard, Rune, Schuttgart) are Elmore.
    let territory = if castle_id > 6 {
        "The Kingdom of Elmore"
    } else {
        "The Kingdom of Aden"
    };
    let html = html
        .replace("%castlename%", &castle_name)
        .replace("%taxpercent%", &tax.to_string())
        .replace("%objectId%", &npc_object_id.to_string())
        .replace("%territory%", territory);
    send_to_client(
        world,
        client_id,
        server_packets::npc_html_message(npc_object_id, &html),
    );
}

/// Port of `Npc.onBypassFeedback` + the `VillageMaster` override: route an
/// NPC-scoped command by its first token. The caller has already verified
/// the NPC exists and is within `INTERACTION_DISTANCE`.
fn npc_bypass(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    npc_object_id: i32,
    command: &str,
) {
    if crate::game_loop::fort::console::bypass(world, client_id, npc_object_id, command) {
        return;
    }
    if crate::game_loop::events::npc_bypass(world, client_id, object_id, npc_object_id, command) {
        return;
    }
    let raw_verb = command.split(' ').next().unwrap_or("");
    // `BypassHandler` registers every handler verb lower-cased *and* lower-cases
    // the incoming one before the map lookup, so the whole `bypasshandlers/` set
    // is case-insensitive in Java — and the dist leans on it. Fold any casing
    // back onto the spelling the arms below use; verbs answered by an NPC
    // subclass override (`VillageMaster`, `Teleporter`, `PetManager`,
    // `RaceManager`, `SymbolMaker`) are deliberately absent from the table
    // because Java matches those with a case-sensitive `startsWith`.
    let verb = canonical_handler_verb(raw_verb).unwrap_or(raw_verb);
    // Re-case the whole command too: the arms below (and the handlers they call)
    // cut their argument tail with `strip_prefix(verb)`, which would miss on a
    // differently-spelled original.
    let recased;
    let command = if verb == raw_verb {
        command
    } else {
        recased = format!("{verb}{}", &command[raw_verb.len()..]);
        recased.as_str()
    };
    match verb {
        // `Teleporter.onBypassFeedback` opens with the epic-transformation
        // check, ahead of its own verbs (`chat` among them) and of everything
        // it passes on to `Npc.onBypassFeedback`.
        _ if teleporter::refuse_epic_transformed(world, client_id, object_id, npc_object_id) => {}
        "Script" => crate::game_loop::quests::quest_link(
            world,
            client_id,
            object_id,
            npc_object_id,
            command,
        ),
        // `bypasshandlers/Link.java` in its NPC-scoped form: the fisherman
        // manuals, warehouse/pet-manager info pages, craft and skill-enchant
        // help. Java routes both `Link <page>` and `npc_<id>_Link <page>` to
        // the same handler; here the NPC is the one that was clicked.
        "Link" => {
            let html_path = command.strip_prefix("Link").unwrap_or("").trim();
            handle_link(world, client_id, npc_object_id, html_path);
        }
        // `bypasshandlers/TerritoryStatus.java` — "See the local lord and tax
        // rate", on 254 of the dist's folk pages.
        "TerritoryStatus" => handle_territory_status(world, client_id, npc_object_id),
        // `bypasshandlers/Observation.java` — the Broadcasting Tower's seats.
        "observe" | "observesiege" | "observeoracle" => {
            let args = command.strip_prefix(verb).unwrap_or("").trim();
            crate::game_loop::space::observation::handle_bypass(
                world,
                client_id,
                object_id,
                npc_object_id,
                verb,
                args,
            );
        }
        // `bypasshandlers/ItemAuctionLink.java` — the auctioneer NPC (G30.5).
        "ItemAuction" => {
            item_auction::link_bypass(world, client_id, object_id, npc_object_id, command)
        }
        // `RaceManager` NPC — the Monster Race Track betting dialog (G26.5).
        "BuyTicket" | "ShowOdds" | "ShowInfo" | "ShowTickets" | "ShowTicket" | "CalculateWin"
        | "ViewHistory" => crate::game_loop::activities::monster_race::race_bypass(
            world,
            client_id,
            object_id,
            npc_object_id,
            command,
        ),
        // `bypasshandlers/ChatLink.java`: the follow-up dialog pages every
        // folk html walks through (`Chat 1` → `<npcId>-1.htm`). Java parses
        // the tail with `Integer.parseInt`, falling back to page 0 — and a
        // `Chat 0` on an NPC with an `ON_NPC_FIRST_TALK` listener fires that
        // quest event instead of the static page.
        "Chat" => {
            let value = command
                .strip_prefix("Chat")
                .and_then(|s| s.trim().parse::<i32>().ok())
                .unwrap_or(0);
            let npc_id = world
                .objects
                .get_component::<data::model::npc::Npc>(&npc_object_id)
                .map_or(0, |n| n.npc_id);
            if value == 0
                && crate::game_loop::quests::notify_first_talk(
                    world,
                    client_id,
                    object_id,
                    npc_object_id,
                    npc_id,
                )
            {
                return;
            }
            crate::game_loop::combat::target::npc_chat::show_chat_window(
                world,
                client_id,
                npc_object_id,
                value,
            );
        }
        // `VillageMaster.onBypassFeedback` verbs — gated on the instance
        // class like Java's subclass override (`type_name` check stands in
        // for `instanceof VillageMaster`).
        "create_clan" if is_village_master(world, npc_object_id) => {
            let args = command.strip_prefix("create_clan").unwrap_or("").trim();
            crate::game_loop::clans::handle_create_clan(world, client_id, object_id, args);
        }
        // `VillageMaster.onBypassFeedback`: leader-requested clan dissolution
        // (delayed 7 days) and its cancellation.
        "dissolve_clan" if is_village_master(world, npc_object_id) => {
            crate::game_loop::clans::handle_dissolve_clan(world, client_id, object_id);
        }
        "recover_clan" if is_village_master(world, npc_object_id) => {
            crate::game_loop::clans::handle_recover_clan(world, client_id, object_id);
        }
        // `VillageMaster`: clan level-up (SP + adena/Blood Mark ladder).
        "increase_clan_level" if is_village_master(world, npc_object_id) => {
            crate::game_loop::clans::handle_increase_clan_level(world, client_id, object_id);
        }
        // `VillageMaster`: the delegated leader transfer and its cancellation.
        // Delivery is `daily_tasks::clan_leader_apply`, gated on the weekly
        // (Wednesday) reset like Java's `DailyTaskManager.onReset`.
        "change_clan_leader" if is_village_master(world, npc_object_id) => {
            let args = command
                .strip_prefix("change_clan_leader")
                .unwrap_or("")
                .trim();
            crate::game_loop::clans::handle_change_clan_leader(
                world,
                client_id,
                object_id,
                npc_object_id,
                args,
            );
        }
        "cancel_clan_leader_change" if is_village_master(world, npc_object_id) => {
            crate::game_loop::clans::handle_cancel_clan_leader_change(
                world,
                client_id,
                object_id,
                npc_object_id,
            );
        }
        // `VillageMaster`: alliance creation/dissolution (`Clan.createAlly`/
        // `dissolveAlly`).
        "create_ally" if is_village_master(world, npc_object_id) => {
            let args = command.strip_prefix("create_ally").unwrap_or("").trim();
            crate::game_loop::clans::handle_create_ally(world, client_id, object_id, args);
        }
        "dissolve_ally" if is_village_master(world, npc_object_id) => {
            crate::game_loop::clans::handle_dissolve_ally(world, client_id, object_id);
        }
        // `bypasshandlers/PrivateWarehouse.java` / `ClanWarehouse.java`: all
        // four open with `if (!Config.ALLOW_WAREHOUSE) return false;`, which
        // refuses the *bypass* — the keeper still shows the button and the
        // click does nothing, rather than the link disappearing. So does an
        // open item window (`hasItemRequest()`).
        "WithdrawP" | "DepositP" | "WithdrawC" | "DepositC"
            if !world.cfg.general.allow_warehouse
                || crate::game_loop::helpers::has_item_request(world, object_id) => {}
        "WithdrawP" => {
            crate::game_loop::commerce::warehouse::set_active(
                world,
                object_id,
                data::model::components::commerce::ActiveWarehouse::Private,
            );
            crate::game_loop::commerce::warehouse::open_withdraw_window(world, client_id);
        }
        "DepositP" => {
            crate::game_loop::commerce::warehouse::set_active(
                world,
                object_id,
                data::model::components::commerce::ActiveWarehouse::Private,
            );
            crate::game_loop::commerce::warehouse::open_deposit_window(world, client_id);
        }
        // `bypasshandlers/ClanWarehouse.java`: the shared clan warehouse.
        "WithdrawC" => {
            crate::game_loop::commerce::warehouse::open_clan(world, client_id, object_id, true)
        }
        "DepositC" => {
            crate::game_loop::commerce::warehouse::open_clan(world, client_id, object_id, false)
        }
        // `bypasshandlers/Freight.java`: the account-package warehouse — the
        // withdraw half, and the cross-character send (`package_deposit` →
        // `PackageToList` → `RequestPackageSend`).
        "package_withdraw" => {
            crate::game_loop::commerce::warehouse::open_freight_withdraw(world, client_id)
        }
        "package_deposit" => {
            crate::game_loop::commerce::warehouse::open_freight_send(world, client_id)
        }
        // `bypasshandlers/Augment.java`: `Augment 1` = make window, `Augment 2`
        // = cancel window.
        "Augment" => {
            let make = command
                .split(' ')
                .nth(1)
                .map(|a| a.trim() != "2")
                .unwrap_or(true);
            augment::open_window(world, client_id, make);
        }
        // `bypass/npc/ReleaseAttribute.java`: the attribute removal window.
        "ReleaseAttribute" => {
            crate::game_loop::items::attributes::show_cancel_window(world, client_id, object_id)
        }
        // `bypass/npc/EnsoulWindow.java`. Java matches with `startsWith` on the
        // lower-cased command, so trailing text is ignored.
        "show_ensoul_window" => {
            send_to_client(world, client_id, server_packets::ex_show_ensoul_window())
        }
        "show_extract_ensoul_window" => send_to_client(
            world,
            client_id,
            server_packets::ex_show_ensoul_extraction_window(),
        ),
        // `Teleporter.onBypassFeedback` (G15.5): the gatekeeper verbs —
        // list windows + the actual teleport, gated on the instance class
        // like Java's subclass override.
        "showTeleports" | "showTeleportsHunting" | "teleport" | "showNoblesSelect"
            if teleporter::is_teleporter(world, npc_object_id) =>
        {
            teleporter::handle_bypass(world, client_id, object_id, npc_object_id, command);
        }
        // `bypasshandlers/Buy.java`: merchants only.
        "Buy" if crate::game_loop::commerce::shop::is_merchant(world, npc_object_id) => {
            if let Some(list_id) = command
                .strip_prefix("Buy")
                .and_then(|s| s.trim().parse::<i32>().ok())
            {
                crate::game_loop::commerce::shop::show_buy_window(
                    world,
                    client_id,
                    object_id,
                    npc_object_id,
                    list_id,
                );
            }
        }
        // `bypass/npc/Wear.java`: the try-on window (`Wear <buy list>`), any
        // NPC, refused outright without `AllowWear`. A missing or non-numeric
        // list id is Java's `return false` / swallowed exception.
        "Wear" if world.cfg.general.allow_wear => {
            if let Some(list_id) = command
                .split_whitespace()
                .nth(1)
                .and_then(|s| s.parse::<i32>().ok())
            {
                crate::game_loop::commerce::shop::show_wear_window(
                    world, client_id, object_id, list_id,
                );
            }
        }
        // `bypasshandlers/Multisell.java`: the exchange windows every merchant,
        // pet manager, fisherman and Mammon html opens (`multisell <id>` full /
        // `exc_multisell <id>` inventory-only). Java parses the id off a fixed
        // offset (`substring(9)`/`substring(13)`) — the token split is the same
        // cut, and a non-numeric tail is Java's swallowed `NumberFormatException`.
        "multisell" | "exc_multisell" => {
            if let Some(list_id) = command
                .split_once(' ')
                .and_then(|(_, rest)| rest.trim().parse::<i32>().ok())
            {
                crate::game_loop::commerce::multisell::separate_and_send(
                    world,
                    client_id,
                    object_id,
                    Some(npc_object_id),
                    list_id,
                    verb == "exc_multisell",
                );
            } else {
                warn!("Bypass: bad multisell command [{command}].");
            }
        }
        // `PetManager.onBypassFeedback` — the pet manager's three verbs. Its
        // `evolve.htm`/`exchange.htm` pages are already in the Link whitelist
        // above, so without these the buttons render and do nothing.
        "exchange" => crate::game_loop::servitor::evolve::handle_exchange(
            world,
            client_id,
            object_id,
            npc_object_id,
            command,
        ),
        "evolve" | "restore" => crate::game_loop::servitor::evolve::handle_evolve_or_restore(
            world,
            client_id,
            object_id,
            npc_object_id,
            command,
        ),
        // `ai/others/SymbolMaker`: the dye-symbol NPC's "Draw"/"Remove" buttons
        // (only that script's htms emit these verbs).
        // `bypasshandlers/npc/SkillList.java` → `Folk.showSkillList`.
        "SkillList" => {
            crate::game_loop::skills::acquire::show_skill_list(world, object_id, npc_object_id)
        }
        // `Fisherman.onBypassFeedback` (`equalsIgnoreCase`).
        v if v.eq_ignore_ascii_case("FishSkillList")
            && npc_template(world, npc_object_id).is_some_and(|t| t.type_name == "Fisherman") =>
        {
            crate::game_loop::skills::acquire::show_list_of(
                world,
                object_id,
                data::skill_tree::AcquireSkillType::Fishing,
            )
        }
        // `CommissionManager.onBypassFeedback` (`equalsIgnoreCase`).
        v if v.eq_ignore_ascii_case("show_commission")
            && npc_template(world, npc_object_id)
                .is_some_and(|t| t.type_name == "CommissionManager") =>
        {
            crate::game_loop::commerce::commission::show_commission(world, client_id)
        }
        "Draw" => crate::game_loop::character::henna::handle_item_list(world, client_id),
        "Remove" => crate::game_loop::character::henna::handle_remove_list(world, client_id),
        // Same treatment as the top-level router's fallback: an unrecognised
        // verb is a client statement, deduped and bounded per connection.
        _ => super::dispatch::report_probe(world, client_id, super::probes::Probe::Bypass(command)),
    }
}

/// The `bypasshandlers/` verbs this module answers, in the spelling
/// [`npc_bypass`]'s match arms use. `BypassHandler.registerHandler` lower-cases
/// each `getBypassList()` entry and `getHandler` lower-cases the command, so a
/// html may spell them any way it likes — this dist does: Giran's luxury shop
/// (`30097` Galladucci / `30098` Alexandria) and six other merchant htmls emit
/// `Multisell`, and `ClanHallManager-10.html` emits `withdrawc`.
///
/// Verbs handled by an NPC `onBypassFeedback` override are *not* here: those go
/// through case-sensitive `startsWith` checks in Java, so they stay exact.
fn canonical_handler_verb(verb: &str) -> Option<&'static str> {
    const HANDLER_VERBS: &[&str] = &[
        "Script",
        "Link",
        "Chat",
        "ItemAuction",
        "TerritoryStatus",
        "observe",
        "observesiege",
        "observeoracle",
        "Buy",
        "Wear",
        "Augment",
        "ReleaseAttribute",
        "show_ensoul_window",
        "show_extract_ensoul_window",
        "multisell",
        "exc_multisell",
        "WithdrawP",
        "DepositP",
        "WithdrawC",
        "DepositC",
        "package_withdraw",
        "package_deposit",
        "SkillList",
    ];
    HANDLER_VERBS
        .iter()
        .find(|v| v.eq_ignore_ascii_case(verb))
        .copied()
}

fn is_village_master(world: &World, npc_object_id: i32) -> bool {
    npc_template(world, npc_object_id).is_some_and(|t| t.type_name == "VillageMaster")
}

/// `RequestLinkHtml` (0x22) — an html `<a action="link ...">`, which serves a
/// page straight out of `data/html/` instead of running a bypass command.
///
/// The two input guards are Java's and both matter: an empty link is dropped,
/// and a link containing `..` is refused before it can escape the html root.
///
/// The link must be one a page offered (`validateHtmlAction("link " +
/// link)`); the page's origin NPC is then range-checked with
/// `isInsideRangeOfObjectId`, a bare 3D `INTERACTION_DISTANCE` test (not
/// `canInteract` — a casting or seated player still gets the page).
///
/// A missing page answers `setFile`'s "My Text is missing" window, as Java
/// does. `%objectId%` is filled in (J, fixed): Java's `setFile` leaves it
/// literal, which breaks every `npc_%objectId%_…` button on the page.
pub(crate) fn handle_request_link_html(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let mut r = commons::network::PacketReader::new(body);
    let Some(link) = r.read_string() else {
        return;
    };
    if link.is_empty() {
        crate::game_loop::client::dispatch::report_refused(
            world,
            client_id,
            "link",
            &format!("Player {player} sent empty html link!"),
        );
        return;
    }
    // Path traversal — Java's own check, and the only thing between the
    // client and the rest of the filesystem.
    if link.contains("..") {
        crate::game_loop::client::dispatch::report_refused(
            world,
            client_id,
            "link",
            &format!("Player {player} sent invalid html link: link {link}"),
        );
        return;
    }
    // Java's origin id: 0 when the page came from no NPC, which skips the
    // range check entirely.
    let npc_object_id = validate_html_action(world, client_id, &format!("link {link}"));
    if npc_object_id == -1 {
        crate::game_loop::client::dispatch::report_refused(
            world,
            client_id,
            "link",
            &format!("Player {player} sent non cached html link: link {link}"),
        );
        return;
    }
    if npc_object_id > 0 && !inside_range_of_object(world, player, npc_object_id) {
        // Java logs nothing here — "this could be a common case".
        return;
    }
    let path = format!("{}data/html/{link}", world.data.root);
    let html = match crate::game_loop::helpers::read_htm_for_client(world, client_id, path) {
        Some(html) => html.replace("%objectId%", &npc_object_id.to_string()),
        None => {
            warn!("NpcHtmlMessage: Missing html page data/html/{link}");
            format!("<html><body>My Text is missing:<br>data/html/{link}</body></html>")
        }
    };
    send_to_client(
        world,
        client_id,
        server_packets::npc_html_message(npc_object_id, &html),
    );
}

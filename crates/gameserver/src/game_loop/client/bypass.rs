//! `RequestBypassToServer` (0x23) and `RequestLinkHtml` (0x22): the server
//! side of every html `action="bypass -h …"` and `action="link …"`. Port of
//! `clientpackets/RequestBypassToServer`, `RequestLinkHtml`, the
//! `BypassHandler` table (`handlers/bypass/npc/*` plus the script-registered
//! `OlyManager` and `SellBuff` handlers) and `Npc.onBypassFeedback` with the
//! NPC classes that override it.
//!
//! The order of `RequestBypassToServer.runImpl`:
//! - An empty bypass disconnects the client.
//! - Unless it starts with one of Java's non-html prefixes, the bypass must
//!   be one an html window sent (`validateHtmlAction`, see
//!   [`super::html_actions`]). The window's origin, when it has one, must be
//!   within `INTERACTION_DISTANCE` (3D, inclusive), and becomes the target
//!   the handler gets.
//! - The `ServerBypass` flood protector is charged only then.
//! - `ON_PLAYER_BYPASS` (no shipped listener terminates the routing).
//! - The routing: `admin_`, community board, `come_here` (GMs), `npc_`,
//!   `item_`, `_match`, `_diary`, `_olympiad?command`, `menu_select`,
//!   `manor_menu_select`, `pccafe`, and last the handler table.
//!
//! `npc_<id>_<command>` needs the NPC within `INTERACTION_DISTANCE` in 2D
//! (strict). The NPC class's own override then runs, and the shared handlers
//! run only when the NPC `canInteract` (`Npc.onBypassFeedback`).
//!
//! Java quirks kept:
//! - Most handlers dereference their target without a null check. A bare
//!   bypass with no origin throws there, which Java's catch turns into
//!   nothing for a player; here those handlers do nothing.
//! - A number in `npc_` too large for an `int` throws past the ActionFailed;
//!   a GM gets Java's error page ([`bypass_error`]).
//! - `menu_select` needs an `ON_NPC_MENU_SELECT` listener, and no script
//!   registers one, so it does nothing.
//! - `item_` reaches `Item.onBypassFeedback`, whose two events have no
//!   listener either: only the ActionFailed is left.
//!
//! Not kept: the error page's stack trace (the port has no exception to
//! print).
//!
//! The NPC classes' `onBypassFeedback` overrides not ported, because Essence
//! never reaches them:
//! - `Doorman` (and `FortDoorman`), `CommissionManager` and `FortLogistics`:
//!   no NPC template has these types, so Java never creates one.
//! - `FortManager`: its one NPC, the Orc Fortress gatekeeper (34146), has its
//!   first talk taken by the `GateKeeper` script, which shows no page to the
//!   owners. None of its bypasses is on any page, so validation drops them.
//! - `Fisherman`'s `FishSkillList`: no page offers it.
//! - `VillageMaster`'s `Subclass` command and its `SubClass*.htm` flow
//!   (with `AltSubclassEverywhere`, which only it reads): the only entry
//!   buttons, in `30109.htm` and `30685.htm`, are commented out, so no page
//!   ever offers the first `Subclass 0`.

use crate::config::flood_protector::FloodAction;
use crate::game_loop::combat::target::{INTERACTION_DISTANCE, can_interact};
use crate::game_loop::helpers::send_action_failed;
use crate::game_loop::helpers::send_to_client;
use crate::game_loop::items::{augment, item_auction};
use crate::game_loop::npc::npc_template;
use crate::game_loop::npc::{teleporter, view};
use crate::game_loop::space::position;
use crate::network::client_packets as cp;
use crate::network::server_packets;
use crate::world::World;
use tracing::warn;

/// `RequestBypassToServer._possibleNonHtmlCommands`: bypasses that skip
/// validation, because the client sends them from windows that are not html.
const NON_HTML_COMMANDS: &[&str] = &[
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
];

pub(crate) fn handle_request_bypass_to_server(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(command) = cp::social::read_bypass_command(body) else {
        return;
    };
    let Some(object_id) = world.player_oid(client_id) else {
        return;
    };

    if command.is_empty() {
        warn!("Bypass: player {object_id} sent empty bypass!");
        crate::game_loop::helpers::kick_client(world, client_id);
        return;
    }

    let mut origin = 0;
    if !NON_HTML_COMMANDS.iter().any(|p| command.starts_with(p)) {
        origin = super::html_actions::validate(world, client_id, &command);
        if origin == -1 {
            return;
        }
        // `isInsideRangeOfObjectId`: no logging, the player may simply have
        // walked away with the window still open.
        if origin > 0
            && !crate::geo::distance::within_3d(world, object_id, origin, INTERACTION_DISTANCE)
        {
            return;
        }
    }

    if !super::flood::gate(world, client_id, FloodAction::ServerBypass) {
        return;
    }

    // `ON_PLAYER_BYPASS` (no shipped listener terminates the routing).
    crate::game_loop::quests::dispatch::notify_player_bypass(world, client_id, object_id, &command);

    route(world, client_id, object_id, origin, &command);
}

/// The `try` block of `RequestBypassToServer.runImpl`.
fn route(world: &mut World, client_id: u32, object_id: i32, origin: i32, command: &str) {
    if command.starts_with("admin_") {
        crate::game_loop::admin::use_admin_command(world, client_id, command, true);
    } else if crate::game_loop::community_board::is_community_board_command(world, command) {
        crate::game_loop::community_board::handle_parse_command(world, client_id, command);
    } else if command == "come_here" && crate::game_loop::helpers::is_gm(world, object_id) {
        come_here(world, object_id);
    } else if command.starts_with("npc_") {
        npc_command(world, client_id, object_id, command);
    } else if command.starts_with("item_") {
        item_command(world, client_id, command);
    } else if command.starts_with("_match") {
        // `Hero.showHeroFights` needs the fight history `Hero.loadFights`
        // reads, which comes with the Olympiad UI (E13 batch 7).
        super::dispatch::report_probe(world, client_id, super::probes::Probe::Bypass(command));
    } else if let Some(args) = command.strip_prefix("_diary") {
        // The hero-diary window (Java `Hero.showHeroDiary`): a hero-list link
        // `_diary?class=<classId>&page=<n>`.
        crate::game_loop::olympiad::show_hero_diary(world, client_id, args);
    } else if command.starts_with("_olympiad?command") {
        // The match-list window's arena buttons: Java takes the third
        // `=`-separated part and runs `arenachange <n - 1>` with no origin.
        match command.split('=').nth(2).map(|n| n.parse::<i32>()) {
            Some(Ok(n)) => crate::game_loop::olympiad::enter_observer(world, object_id, n - 1),
            _ => bypass_error(world, client_id, object_id, command),
        }
    } else if command.starts_with("menu_select") {
        // `ON_NPC_MENU_SELECT` has no listener in this dist.
    } else if command.starts_with("manor_menu_select") {
        // The chamberlain's manor.html buttons (Java `OnNpcManorBypass`). The
        // folk NPC and interaction range are re-derived/re-checked inside.
        crate::game_loop::manor::handle_manor_menu_select(world, client_id, object_id, command);
    } else if command.starts_with("pccafe") {
        if !world.cfg.premium.pc_cafe_enabled {
            return;
        }
        // `Integer.parseInt(_command.substring(10).trim())`.
        match command.get(10..).map(|s| s.trim().parse::<i32>()) {
            Some(Ok(list_id)) => crate::game_loop::commerce::multisell::separate_and_send(
                world, client_id, object_id, None, list_id, false,
            ),
            _ => bypass_error(world, client_id, object_id, command),
        }
    } else {
        // The handler gets the origin when it is a creature, else none.
        let target =
            (origin > 0 && crate::game_loop::npc::is_creature(world, origin)).then_some(origin);
        if !use_bypass_handler(world, client_id, object_id, target, command) {
            // Client-controlled, so the echo is bounded and deduped per
            // connection rather than written per request (see `super::probes`).
            super::dispatch::report_probe(world, client_id, super::probes::Probe::Bypass(command));
        }
    }
}

/// Java's `catch` around the routing: logged, and a GM gets the error page
/// (`NpcHtmlMessage(0, 1, …)`, `disableValidation`).
fn bypass_error(world: &mut World, client_id: u32, object_id: i32, command: &str) {
    warn!("Exception processing bypass from player {object_id}: {command}");
    if crate::game_loop::helpers::is_gm(world, object_id) {
        let html = format!(
            "<html><body>Bypass error: java.lang.NumberFormatException<br1>Bypass command: {command}<br1>StackTrace:<br1></body></html>"
        );
        super::html_actions::send_unvalidated(
            world,
            client_id,
            server_packets::npc_html_message_item(0, 1, &html),
        );
    }
}

/// `RequestBypassToServer.comeHere`: the GM's target NPC walks to the GM.
/// (`temp.setTarget(player)` has nothing to set: an NPC's target here is its
/// hate list.)
fn come_here(world: &mut World, object_id: i32) {
    let Some(target) = world
        .objects
        .get_component::<crate::model::components::combat::TargetRef>(&object_id)
        .and_then(|t| t.0)
    else {
        return;
    };
    if !crate::game_loop::helpers::is_npc(world, target) {
        return;
    }
    let Some(pos) = position::maybe_position(world, object_id) else {
        return;
    };
    crate::game_loop::npc::ai::set_move_to_intention(world, target, pos.x, pos.y, pos.z);
}

/// `indexOf('_', from)` on a command, as a byte offset.
fn underscore_from(command: &str, from: usize) -> Option<usize> {
    command.get(from..)?.find('_').map(|i| i + from)
}

/// The `npc_<objectId>_<command>` branch.
fn npc_command(world: &mut World, client_id: u32, object_id: i32, command: &str) {
    let end_of_id = underscore_from(command, 5);
    let id = match end_of_id {
        Some(end) => &command[4..end],
        None => &command[4..],
    };
    if commons::util::is_numeric(id) {
        let Ok(npc_object_id) = id.parse::<i32>() else {
            return bypass_error(world, client_id, object_id, command);
        };
        if let Some(end) = end_of_id
            && crate::game_loop::helpers::is_npc(world, npc_object_id)
            && crate::geo::distance::distance_2d(world, object_id, npc_object_id)
                .is_some_and(|d| d < INTERACTION_DISTANCE)
        {
            npc_bypass(
                world,
                client_id,
                object_id,
                npc_object_id,
                &command[end + 1..],
            );
        }
    }
    send_action_failed(world, client_id);
}

/// The `item_<objectId>_<command>` branch. `Item.onBypassFeedback` only
/// notifies `ON_ITEM_BYPASS_EVENT`/`ON_ITEM_TALK`, which no script listens to.
fn item_command(world: &mut World, client_id: u32, command: &str) {
    let end_of_id = underscore_from(command, 5);
    let id = match end_of_id {
        Some(end) => &command[5..end],
        None => &command[5..],
    };
    if id.parse::<i32>().is_err() {
        warn!("NFE for command [{command}]");
        return;
    }
    send_action_failed(world, client_id);
}

/// The `Link.java` whitelist: only these files may be served through the
/// generic `Link <file>` bypass (everything else answers the empty-html
/// window, like Java's null content).
const VALID_LINKS: &[&str] = &[
    "common/craft_01.htm",
    "common/craft_02.htm",
    "common/skill_enchant_help_01.htm",
    "common/skill_enchant_help_02.htm",
    "common/skill_enchant_help_03.htm",
    "common/weapon_sa_01.htm",
    "default/BlessingOfProtection.htm",
    "default/SupportMagic.htm",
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
    "petmanager/evolve.htm",
    "petmanager/exchange.htm",
    "petmanager/evolve_no.htm",
    "petmanager/exchange_no.htm",
    "petmanager/instructions.htm",
    "petmanager/restore_no.htm",
    "warehouse/clanwh.htm",
    "warehouse/privatewh.htm",
];

/// Port of `bypasshandlers/Link.java`: serve a whitelisted `data/html/`
/// page through a plain `NpcHtmlMessage`. The dialog anchor (`%objectId%`
/// and the html window's owner) is `useBypass`'s `target` — the NPC the
/// bypass was invoked on for the `npc_<id>_Link` form, and the last clicked
/// NPC (Java: the `validateHtmlAction` origin, 0 when there is none) for the
/// bare form. The teleporter precaution is skipped (no teleporter pages are
/// in the whitelist).
fn handle_link(world: &mut World, client_id: u32, npc_object_id: i32, html_path: &str) {
    if html_path.is_empty() || html_path.contains("..") {
        warn!("Bypass: client {client_id} sent invalid link html [{html_path}].");
        return;
    }
    let content = if VALID_LINKS.contains(&html_path) {
        crate::data::htm_cache::read_htm_for_client(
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
    // `command.substring(12)` — everything past `player_help `.
    let path = &command["player_help ".len()..];
    // Java's own traversal guard, verbatim.
    if path.is_empty() || path.contains("..") {
        return;
    }
    // `new StringTokenizer(path).nextToken()` — the first whitespace-delimited
    // token, then split on `#`.
    let token = path.split_whitespace().next().unwrap_or("");
    let (page, item_id) = match token.split_once('#') {
        Some((page, id)) => (page, id.parse::<i32>().unwrap_or(0)),
        None => (token, 0),
    };
    let html = crate::data::htm_cache::read_htm_for_client(
        world,
        client_id,
        format!("{}data/html/help/{page}", world.data.root),
    )
    .unwrap_or_default();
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
    let Some(mut html) = crate::data::htm_cache::read_htm_for_client(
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
        crate::game_loop::siege::treasury::TaxType::Buy,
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

/// `Npc.onBypassFeedback` as the NPC's class overrides it, for the
/// `npc_<id>_<command>` form. `VillageMaster`, `Teleporter`, `RaceManager`,
/// `PetManager` and `SchemeBuffer` answer their own verbs first, without
/// `canInteract`;
/// anything else reaches `Npc.onBypassFeedback`, which runs the handler table
/// only when the NPC `canInteract`.
fn npc_bypass(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    npc_object_id: i32,
    command: &str,
) {
    let verb = command.split(' ').next().unwrap_or("");
    let village_master = is_village_master(world, npc_object_id);
    let pet_manager = is_npc_type(world, npc_object_id, "PetManager");
    match verb {
        // `VillageMaster.onBypassFeedback`: clan creation, dissolution and
        // recovery. Creation only opens the client's dialog
        // (`ExShowCreatePledge`); the name comes back as `RequestCreatePledge`.
        "create_clan" if village_master => {
            send_to_client(world, client_id, server_packets::ex_show_create_pledge());
        }
        "dissolve_clan" if village_master => {
            crate::game_loop::clans::handle_dissolve_clan(world, client_id, object_id);
        }
        "recover_clan" if village_master => {
            crate::game_loop::clans::handle_recover_clan(world, client_id, object_id);
        }
        // `VillageMaster`: clan level-up (SP + adena/Blood Mark ladder) and the
        // leader's learnable pledge-skill window.
        "increase_clan_level" if village_master => {
            crate::game_loop::clans::handle_increase_clan_level(world, client_id, object_id);
        }
        "learn_clan_skills" if village_master => {
            crate::game_loop::clans::show_pledge_skill_list(world, client_id, object_id);
        }
        // `VillageMaster`: the delegated leader transfer and its cancellation.
        // Delivery is `daily_tasks::clan_leader_apply`, gated on the weekly
        // (Wednesday) reset like Java's `DailyTaskManager.onReset`.
        "change_clan_leader" if village_master => {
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
        "cancel_clan_leader_change" if village_master => {
            crate::game_loop::clans::handle_cancel_clan_leader_change(
                world,
                client_id,
                object_id,
                npc_object_id,
            );
        }
        // `VillageMaster`: alliance creation/dissolution (`Clan.createAlly`/
        // `dissolveAlly`).
        "create_ally" if village_master => {
            let args = command.strip_prefix("create_ally").unwrap_or("").trim();
            crate::game_loop::clans::handle_create_ally(world, client_id, object_id, args);
        }
        "dissolve_ally" if village_master => {
            crate::game_loop::clans::handle_dissolve_ally(world, client_id, object_id);
        }
        // `VillageMaster`: sub-pledge (academy/royal-guard/knight-order)
        // creation, renaming, and captain assignment.
        "create_academy" if village_master => {
            let args = command.strip_prefix("create_academy").unwrap_or("").trim();
            crate::game_loop::clans::handle_create_academy(world, client_id, object_id, args);
        }
        "create_royal" if village_master => {
            let args = command.strip_prefix("create_royal").unwrap_or("").trim();
            crate::game_loop::clans::handle_create_royal(world, client_id, object_id, args);
        }
        "create_knight" if village_master => {
            let args = command.strip_prefix("create_knight").unwrap_or("").trim();
            crate::game_loop::clans::handle_create_knight(world, client_id, object_id, args);
        }
        "rename_pledge" if village_master => {
            let args = command.strip_prefix("rename_pledge").unwrap_or("").trim();
            crate::game_loop::clans::handle_rename_pledge(world, client_id, object_id, args);
        }
        "assign_subpl_leader" if village_master => {
            let args = command
                .strip_prefix("assign_subpl_leader")
                .unwrap_or("")
                .trim();
            crate::game_loop::clans::handle_assign_subpledge_leader(
                world, client_id, object_id, args,
            );
        }
        // `Teleporter.onBypassFeedback`: the gatekeeper's list windows and the
        // teleport itself.
        "showTeleports" | "showTeleportsHunting" | "teleport" | "showNoblesSelect"
            if teleporter::is_teleporter(world, npc_object_id) =>
        {
            teleporter::handle_bypass(world, client_id, object_id, npc_object_id, command);
        }
        // `RaceManager.onBypassFeedback`: the Monster Race Track betting dialog.
        "BuyTicket" | "ShowOdds" | "ShowInfo" | "ShowTickets" | "ShowTicket" | "CalculateWin"
        | "ViewHistory"
            if is_npc_type(world, npc_object_id, "RaceManager") =>
        {
            crate::game_loop::activities::monster_race::race_bypass(
                world,
                client_id,
                object_id,
                npc_object_id,
                command,
            )
        }
        // `PetManager.onBypassFeedback`: the pet manager's three verbs.
        "exchange" if pet_manager => crate::game_loop::servitor::evolve::handle_exchange(
            world,
            client_id,
            object_id,
            npc_object_id,
            command,
        ),
        "evolve" if pet_manager => crate::game_loop::servitor::evolve::handle_evolve(
            world,
            client_id,
            object_id,
            npc_object_id,
            command,
        ),
        "restore" if pet_manager => crate::game_loop::servitor::evolve::handle_restore(
            world,
            client_id,
            object_id,
            npc_object_id,
            command,
        ),
        // `SchemeBuffer.onBypassFeedback`: the scheme buffer's pages.
        _ if is_npc_type(world, npc_object_id, "SchemeBuffer")
            && crate::game_loop::npc::scheme_buffer::bypass(
                world,
                client_id,
                object_id,
                npc_object_id,
                command,
            ) => {}
        _ => {
            if can_interact(world, object_id, npc_object_id)
                && !use_bypass_handler(world, client_id, object_id, Some(npc_object_id), command)
            {
                // Java logs "Unknown NPC bypass".
                super::dispatch::report_probe(
                    world,
                    client_id,
                    super::probes::Probe::Bypass(command),
                );
            }
        }
    }
}

/// `BypassHandler.getHandler(command).onCommand(command, player, target)`:
/// the handler is found by the command's first word, compared lower-cased.
/// `false` when no handler is registered for that word.
///
/// Most handlers open with `target.isNpc()` (or `instanceof` a class) and
/// do nothing without one. `Link`, `PlayerHelp`, `NpcViewMod`, `VoiceCommand`,
/// `TutorialClose`, `OlyManager` and `SellBuff` work without a target, and
/// `ScriptLink` does for its event form.
///
/// `SkillList` and `Wear` are registered too, but no html in the dist emits
/// either, so validation drops them before they get here. No html emits
/// `ReleaseAttribute` either; it is ported all the same, since its window
/// is the one the attribute cancel request answers. `Rebirth` works with
/// any target or none, its window going out under the target's id or 0.
fn use_bypass_handler(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    target: Option<i32>,
    command: &str,
) -> bool {
    let raw_verb = command.split(' ').next().unwrap_or("");
    let Some(verb) = canonical_handler_verb(raw_verb) else {
        return false;
    };
    // Re-case the command too: the arms below (and the handlers they call)
    // cut their argument tail with `strip_prefix(verb)`, which would miss on a
    // differently-spelled original.
    let recased;
    let command = if verb == raw_verb {
        command
    } else {
        recased = format!("{verb}{}", &command[raw_verb.len()..]);
        recased.as_str()
    };
    let npc = target.filter(|&t| crate::game_loop::helpers::is_npc(world, t));
    match (verb, npc) {
        // `ScriptLink`: the event form needs no NPC, the quest windows do.
        ("Script", Some(npc)) => {
            crate::game_loop::quests::quest_link(world, client_id, object_id, npc, command)
        }
        ("Script", None) => {
            let script = command.get(6..).unwrap_or("").trim();
            if script.contains(' ') {
                crate::game_loop::quests::quest_link(world, client_id, object_id, 0, command);
            }
        }
        // `Link`: the window's owner is the target, 0 without one.
        ("Link", _) => {
            let html_path = command.strip_prefix("Link").unwrap_or("").trim();
            handle_link(world, client_id, target.unwrap_or(0), html_path);
        }
        // `TerritoryStatus`: "See the local lord and tax rate".
        ("TerritoryStatus", Some(npc)) => handle_territory_status(world, client_id, npc),
        // `Observation`: the Broadcasting Tower's seats.
        ("observe" | "observesiege" | "observeoracle", Some(npc)) => {
            let args = command.strip_prefix(verb).unwrap_or("").trim();
            crate::game_loop::space::observation::handle_bypass(
                world, client_id, object_id, npc, verb, args,
            );
        }
        // `ItemAuctionLink`: the auctioneer.
        ("ItemAuction", Some(npc)) => {
            item_auction::link_bypass(world, client_id, object_id, npc, command)
        }
        // `ChatLink`: the follow-up dialog pages every folk html walks through
        // (`Chat 1` → `<npcId>-1.htm`). Java parses the tail with
        // `Integer.parseInt`, falling back to page 0, and a `Chat 0` on an NPC
        // with an `ON_NPC_FIRST_TALK` listener fires that event instead.
        ("Chat", Some(npc)) => {
            let value = command
                .strip_prefix("Chat")
                .and_then(|s| s.trim().parse::<i32>().ok())
                .unwrap_or(0);
            let npc_id = crate::game_loop::npc::npc_id_of(world, npc).unwrap_or(0);
            if value == 0
                && crate::game_loop::quests::notify_first_talk(
                    world, client_id, object_id, npc, npc_id,
                )
            {
                return true;
            }
            crate::game_loop::combat::target::show_chat_window(world, client_id, npc, value);
        }
        // `PrivateWarehouse` / `ClanWarehouse` open with
        // `if (!Config.ALLOW_WAREHOUSE) return false;`: the keeper still shows
        // the button and the click does nothing.
        ("WithdrawP" | "DepositP" | "WithdrawC" | "DepositC", _)
            if !world.cfg.general.allow_warehouse => {}
        ("WithdrawP", Some(_)) => {
            crate::game_loop::commerce::warehouse::set_active(
                world,
                object_id,
                crate::model::components::commerce::ActiveWarehouse::Private,
            );
            crate::game_loop::commerce::warehouse::open_withdraw_window(world, client_id);
        }
        ("DepositP", Some(_)) => {
            crate::game_loop::commerce::warehouse::set_active(
                world,
                object_id,
                crate::model::components::commerce::ActiveWarehouse::Private,
            );
            crate::game_loop::commerce::warehouse::open_deposit_window(world, client_id);
        }
        ("WithdrawC", Some(_)) => {
            crate::game_loop::commerce::warehouse::open_clan(world, client_id, object_id, true)
        }
        ("DepositC", Some(_)) => {
            crate::game_loop::commerce::warehouse::open_clan(world, client_id, object_id, false)
        }
        // `Freight`: the account-package warehouse — the withdraw half, and the
        // cross-character send (`package_deposit` → `PackageToList`).
        ("package_withdraw", Some(_)) => {
            crate::game_loop::commerce::warehouse::open_freight_withdraw(world, client_id)
        }
        ("package_deposit", Some(_)) => {
            crate::game_loop::commerce::warehouse::open_freight_send(world, client_id)
        }
        // `Augment`: `Augment 1` = make window, `Augment 2` = cancel window.
        ("Augment", Some(_)) => {
            let make = command
                .split(' ')
                .nth(1)
                .map(|a| a.trim() != "2")
                .unwrap_or(true);
            augment::open_window(world, client_id, make);
        }
        // `EnsoulWindow`. Java matches with `startsWith` on the lower-cased
        // command, so trailing text is ignored.
        ("show_ensoul_window", Some(_)) => {
            crate::game_loop::items::ensoul::open_window(world, client_id, false)
        }
        ("show_extract_ensoul_window", Some(_)) => {
            crate::game_loop::items::ensoul::open_window(world, client_id, true)
        }
        // `Buy`: `target instanceof Merchant`.
        ("Buy", Some(npc)) if crate::game_loop::commerce::shop::is_merchant(world, npc) => {
            if let Some(list_id) = command
                .strip_prefix("Buy")
                .and_then(|s| s.trim().parse::<i32>().ok())
            {
                crate::game_loop::commerce::shop::show_buy_window(
                    world, client_id, object_id, npc, list_id,
                );
            }
        }
        // `SupportBlessing`: the Newbie Helper / Gatekeeper Blessing of
        // Protection.
        ("GiveBlessing", Some(npc)) => {
            crate::game_loop::npc::support_magic::give_blessing(world, client_id, object_id, npc)
        }
        // `SupportMagic`: the newbie support buffs.
        ("SupportMagic", Some(npc)) => crate::game_loop::npc::support_magic::support_magic(
            world, client_id, object_id, npc, false,
        ),
        ("SupportMagicServitor", Some(npc)) => crate::game_loop::npc::support_magic::support_magic(
            world, client_id, object_id, npc, true,
        ),
        // `Multisell`: `multisell <id>` full / `exc_multisell <id>`
        // inventory-only. A non-numeric tail is Java's swallowed
        // `NumberFormatException`.
        ("multisell" | "exc_multisell", Some(npc)) => {
            if let Some(list_id) = command
                .split_once(' ')
                .and_then(|(_, rest)| rest.trim().parse::<i32>().ok())
            {
                crate::game_loop::commerce::multisell::separate_and_send(
                    world,
                    client_id,
                    object_id,
                    Some(npc),
                    list_id,
                    verb == "exc_multisell",
                );
            } else {
                warn!("Bypass: bad multisell command [{command}].");
            }
        }
        // `ReleaseAttribute`: the attribute cancel window.
        ("ReleaseAttribute", Some(_)) => {
            crate::game_loop::items::attribute::show_cancel_window(world, client_id, object_id)
        }
        // `PetExtractWindow`: the pet extraction window.
        ("pet_extract_window", Some(_)) => {
            send_to_client(world, client_id, server_packets::show_pet_extract_system())
        }
        // `UpgradeEquipment`: only Ferris (30847) opens the upgrade window.
        ("UpgradeEquipment", Some(npc))
            if crate::game_loop::npc::npc_id_of(world, npc) == Some(UPGRADE_EQUIPMENT_NPC) =>
        {
            send_to_client(world, client_id, server_packets::ex_show_upgrade_system())
        }
        // `PlayerHelp`: the in-game help book.
        ("player_help", _) => handle_player_help(world, client_id, command),
        // `NpcViewMod`: the shift-click NPC info window's own buttons. Java
        // resolves the target by object id with no range check.
        ("NpcViewMod", _) => view::handle_npc_view_bypass(world, client_id, object_id, command),
        ("voice", _) => voice_command(world, client_id, object_id, command),
        // `TutorialClose`.
        ("tutorial_close", _) => {
            send_to_client(world, client_id, server_packets::tutorial_close_html());
            super::html_actions::with_actions(world, client_id, |a| {
                a.clear(super::html_actions::HtmlActionScope::Tutorial)
            });
        }
        // `OlyManager`'s two handler verbs: the match list, and a jump to (or
        // between) an arena's spectator stand.
        ("watchmatch", _) => {
            crate::game_loop::olympiad::observer::handle_watch_match(world, client_id, object_id)
        }
        ("arenachange", _) => {
            if let Ok(arena) = command.get(12..).unwrap_or("").trim().parse::<i32>() {
                crate::game_loop::olympiad::enter_observer(world, object_id, arena);
            }
        }
        // `custom/SellBuff`'s bypass family — the buff shop's own menus.
        // `sell_buffs::handle_bypass` re-checks `SellBuffEnable`.
        (sell_buff, _) if sell_buff.starts_with("sellbuff") => {
            let rest = command.split_once(' ').map_or("", |(_, rest)| rest);
            crate::game_loop::commerce::sell_buffs::handle_bypass(
                world, client_id, object_id, sell_buff, rest,
            );
        }
        // `FindPvP`: `!target.isNpc()` returns early.
        ("FindPvP", Some(npc)) => {
            crate::game_loop::combat::find_pvp::handle_bypass(world, client_id, object_id, npc)
        }
        (verb, _) if crate::game_loop::character::rebirth::COMMANDS.contains(&verb) => {
            crate::game_loop::character::rebirth::bypass(
                world, client_id, object_id, target, command,
            );
        }
        // A handler that needs an NPC, with none: Java's dereference throws.
        _ => {}
    }
    true
}

/// Ferris, the only NPC `UpgradeEquipment` answers for.
const UPGRADE_EQUIPMENT_NPC: i32 = 30847;

/// `VoiceCommand`: `voice .<command> [params]` runs a voiced command. Java
/// needs the `.` at index 6 and a command after it.
fn voice_command(world: &mut World, client_id: u32, object_id: i32, command: &str) {
    if command.len() <= 7 || command.as_bytes()[6] != b'.' {
        return;
    }
    let (vc, params) = match command[7..].find(' ').map(|i| i + 7) {
        Some(end) => (command[7..end].trim(), Some(command[end..].trim())),
        None => (command[7..].trim(), None),
    };
    if !vc.is_empty() {
        crate::game_loop::social::chat::use_voiced_command(world, client_id, object_id, vc, params);
    }
}

/// The handler table's words, in the spelling [`use_bypass_handler`]'s arms
/// use. `BypassHandler.registerHandler` lower-cases each command and
/// `getHandler` lower-cases the lookup, so a html may spell them any way it
/// likes — this dist does: Giran's luxury shop (`30097` Galladucci / `30098`
/// Alexandria) and six other merchant htmls emit `Multisell`, and
/// `ClanHallManager-10.html` emits `withdrawc`.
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
        "Augment",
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
        "GiveBlessing",
        "SupportMagic",
        "SupportMagicServitor",
        "pet_extract_window",
        "UpgradeEquipment",
        "ReleaseAttribute",
        "player_help",
        "NpcViewMod",
        "voice",
        "tutorial_close",
        "watchmatch",
        "arenachange",
        "sellbuffadd",
        "sellbuffaddskill",
        "sellbuffedit",
        "sellbuffchangeprice",
        "sellbuffremove",
        "sellbuffbuymenu",
        "sellbuffbuyskill",
        "sellbuffstart",
        "sellbuffstop",
        "FindPvP",
        "rebirth_openmenu",
        "rebirth_confirmrequest",
        "rebirth_selectskills",
        "rebirth_previewSkill",
        "rebirth_confirmSkill",
        "rebirth_resetSkill",
    ];
    HANDLER_VERBS
        .iter()
        .find(|v| v.eq_ignore_ascii_case(verb))
        .copied()
}

/// The NPC's instance class, by its template `type`.
fn is_npc_type(world: &World, npc_object_id: i32, type_name: &str) -> bool {
    npc_template(world, npc_object_id).is_some_and(|t| t.type_name == type_name)
}

fn is_village_master(world: &World, npc_object_id: i32) -> bool {
    npc_template(world, npc_object_id)
        .is_some_and(|t| crate::game_loop::npc::is_village_master_type(&t.type_name))
}

/// `RequestLinkHtml` (0x22) — an html `<a action="link ...">`, which serves a
/// page straight out of `data/html/` instead of running a bypass command.
///
/// The two input guards are Java's and both matter: an empty link is dropped,
/// and a link containing `..` is refused before it can escape the html root.
/// Then the link must be one an html window sent (`link <path>` in the
/// action cache), and that window's origin, if any, within
/// `INTERACTION_DISTANCE`. The page goes out under the origin's id with no
/// `%objectId%` substitution, and a missing file sends Java's "My Text is
/// missing" page.
pub(crate) fn handle_request_link_html(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    let mut r = commons::network::PacketReader::new(body);
    let Some(link) = r.read_string() else {
        return;
    };
    if link.is_empty() {
        warn!("Player {player} sent empty html link!");
        return;
    }
    if link.contains("..") {
        warn!("Player {player} sent invalid html link: link {link}");
        return;
    }
    let origin = super::html_actions::validate(world, client_id, &format!("link {link}"));
    if origin == -1 {
        warn!("Player {player} sent non cached html link: link {link}");
        return;
    }
    // Java logs nothing here — "this could be a common case".
    if origin > 0 && !crate::geo::distance::within_3d(world, player, origin, INTERACTION_DISTANCE) {
        return;
    }
    let path = format!("data/html/{link}");
    let html = crate::data::htm_cache::read_htm_for_client(
        world,
        client_id,
        format!("{}{path}", world.data.root),
    )
    .unwrap_or_else(|| {
        warn!("NpcHtmlMessage: Missing html page {path}");
        format!("<html><body>My Text is missing:<br>{path}</body></html>")
    });
    send_to_client(
        world,
        client_id,
        server_packets::npc_html_message(origin, &html),
    );
}

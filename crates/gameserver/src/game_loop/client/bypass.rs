//! A command outside [`POSSIBLE_NON_HTML_COMMANDS`] is accepted only if an html
//! page offered it to this player.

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
    // After the empty-bypass refusal, so that a dropped packet charges no flood
    // time.
    if !crate::game_loop::client::flood::gate(
        world,
        client_id,
        data::config::flood_protector::FloodAction::ServerBypass,
    ) {
        return;
    }

    let player = (client_id, object_id, 0);
    crate::game_loop::quests::dispatch::tell_everyone(world, player, |script, ctx| {
        script.on_player_bypass(ctx, &command);
    });

    let first_word = command.split(' ').next().unwrap_or("").to_owned();

    if let Some(rest) = command.strip_prefix("npc_") {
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
        let npc_object_id = Some(bypass_origin)
            .filter(|id| world.objects.has_component::<data::model::npc::Npc>(id))
            .unwrap_or(0);
        handle_link(world, client_id, npc_object_id, html_path.trim());
    } else if strip_handler_word(&command, "player_help").is_some() {
        handle_player_help(world, client_id, &command);
    } else if command == "NpcViewMod" || command.starts_with("NpcViewMod ") {
        view::handle_npc_view_bypass(world, client_id, object_id, &command);
    } else if command.starts_with("admin_") {
        crate::game_loop::admin::use_admin_command(world, client_id, &command, true);
    } else if command.starts_with("sellbuff") {
        let (cmd, rest) = command.split_once(' ').unwrap_or((command.as_str(), ""));
        crate::game_loop::commerce::sell_buffs::handle_bypass(
            world, client_id, object_id, cmd, rest,
        );
    } else if command == "pledgegame?command=apply" {
        crate::game_loop::events::ceremony_of_chaos::handle_join(world, client_id);
    } else if crate::game_loop::community_board::is_board_command(&command) {
        crate::game_loop::community_board::handle_parse_command(world, client_id, &command);
    } else if command == "watchmatch" {
        crate::game_loop::olympiad::watch_match(world, client_id);
    } else if let Some(arg) = command.strip_prefix("arenachange ") {
        if let Ok(arena) = arg.trim().parse::<usize>() {
            crate::game_loop::olympiad::change_arena(world, client_id, object_id, arena);
        }
    } else if let Some(field) = command.strip_prefix("_olympiad?command=move_op_field&field=") {
        if let Some(arena) = field
            .trim()
            .parse::<usize>()
            .ok()
            .and_then(|n| n.checked_sub(1))
        {
            crate::game_loop::olympiad::change_arena(world, client_id, object_id, arena);
        }
    } else if let Some(args) = command.strip_prefix("_match") {
        crate::game_loop::olympiad::show_hero_fights(world, client_id, args);
    } else if let Some(args) = command.strip_prefix("_diary") {
        crate::game_loop::olympiad::show_hero_diary(world, client_id, args);
    } else if command.starts_with("menu_select") {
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
        crate::game_loop::moderation::captcha::on_bypass(world, client_id, object_id, &command);
    } else if command
        .split(' ')
        .next()
        .is_some_and(|word| word.eq_ignore_ascii_case("voice"))
    {
        voice_command(world, client_id, object_id, &command);
    } else if command == "come_here" && crate::game_loop::helpers::is_gm(world, object_id) {
        come_here(world, object_id);
    } else if command.starts_with("pccafe") {
        if world.cfg.premium.pc_cafe_enabled
            && let Some(list_id) = command.get(10..).and_then(|s| s.trim().parse::<i32>().ok())
        {
            crate::game_loop::commerce::multisell::separate_and_send(
                world, client_id, object_id, None, list_id, false,
            );
        }
    } else if command.starts_with("manor_menu_select") {
        crate::game_loop::manor::handle_manor_menu_select(world, client_id, object_id, &command);
    } else if !run_targetless_handler(world, client_id, object_id, &command) {
        super::dispatch::report_probe(world, client_id, super::probes::Probe::Bypass(&command));
    }
}

/// Commands the client sends from its own windows: no html page offers them, so
/// they skip validation.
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

/// Returns the object id of the NPC whose page offered `action` (0 = no NPC),
/// or -1 when no page did.
fn validate_html_action(world: &World, client_id: u32, action: &str) -> i32 {
    world
        .clients
        .get(&client_id)
        .and_then(|cs| cs.html_actions())
        .map_or(-1, |cache| cache.borrow_mut().validate(action))
}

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

fn inside_range_of_object(world: &World, object_id: i32, origin: i32) -> bool {
    crate::game_loop::space::distance::within_3d(
        world,
        object_id,
        origin,
        crate::game_loop::combat::target::INTERACTION_DISTANCE,
    )
}

fn strip_handler_word<'a>(command: &'a str, word: &str) -> Option<&'a str> {
    let (first, rest) = command.split_once(' ')?;
    first.eq_ignore_ascii_case(word).then_some(rest)
}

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

pub(in crate::game_loop) fn run_targetless_handler(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    command: &str,
) -> bool {
    let keyword = command.split(' ').next().unwrap_or("").to_ascii_lowercase();
    match keyword.as_str() {
        "tutorial_close" => {
            send_to_client(world, client_id, server_packets::tutorial_close_html());
            clear_html_actions(
                world,
                client_id,
                network::html_actions::HtmlActionScope::TutorialHtml,
            );
        }
        "script" => {
            if let Some((name, event)) = command[keyword.len()..].trim().split_once(' ') {
                crate::game_loop::quests::process_script_event(
                    world,
                    client_id,
                    object_id,
                    name,
                    event.trim(),
                );
            }
        }
        "link" => handle_link(world, client_id, 0, command[keyword.len()..].trim()),
        "player_help" => handle_player_help(world, client_id, command),
        "npcviewmod" => view::handle_npc_view_bypass(world, client_id, object_id, command),
        "voice" => voice_command(world, client_id, object_id, command),
        _ => return false,
    }
    true
}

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
    if vc.is_empty() {
        return;
    }
    crate::game_loop::social::chat::voiced::run_voiced(world, client_id, object_id, vc, params);
}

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

/// A `teleporter/` page is served only while the player targets a teleporter.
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
    let html = content.map_or_default(|c| c.replace("%objectId%", &npc_object_id.to_string()));
    send_to_client(
        world,
        client_id,
        server_packets::npc_html_message(npc_object_id, &html),
    );
}

/// The page name may carry an `#<itemId>` suffix: it makes an item-bound dialog
/// that the client does not close when a button in it is pressed, so the help
/// book can page.
fn handle_player_help(world: &mut World, client_id: u32, command: &str) {
    let Some(path) = command.get(12..).filter(|p| !p.is_empty()) else {
        return;
    };
    if path.contains("..") {
        return;
    }
    let Some(token) = path.split_whitespace().next() else {
        return;
    };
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

/// The castle is the nearest one, not the siege zone the NPC stands in.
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
            .map_or_default(|m| m.name.clone());
        html = html
            .replace("%clanname%", &clan.name)
            .replace("%clanleadername%", &leader);
    }
    let castle_name = world.castle(castle_id).map_or_default(|c| c.name.clone());
    let tax = crate::game_loop::siege::treasury::tax_percent(
        world,
        castle_id,
        data::model::castle::TaxType::Buy,
    );
    // Castles 1-6 are Aden, 7-9 Elmore.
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
    let verb = canonical_handler_verb(raw_verb).unwrap_or(raw_verb);
    let recased;
    let command = if verb == raw_verb {
        command
    } else {
        recased = format!("{verb}{}", &command[raw_verb.len()..]);
        recased.as_str()
    };
    match verb {
        // The epic-transformation check comes ahead of every teleporter verb,
        // `chat` included.
        _ if teleporter::refuse_epic_transformed(world, client_id, object_id, npc_object_id) => {}
        "Script" => crate::game_loop::quests::quest_link(
            world,
            client_id,
            object_id,
            npc_object_id,
            command,
        ),
        "Link" => {
            let html_path = command.strip_prefix("Link").unwrap_or("").trim();
            handle_link(world, client_id, npc_object_id, html_path);
        }
        "TerritoryStatus" => handle_territory_status(world, client_id, npc_object_id),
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
        "ItemAuction" => {
            item_auction::link_bypass(world, client_id, object_id, npc_object_id, command);
        }
        "BuyTicket" | "ShowOdds" | "ShowInfo" | "ShowTickets" | "ShowTicket" | "CalculateWin"
        | "ViewHistory" => crate::game_loop::activities::monster_race::race_bypass(
            world,
            client_id,
            object_id,
            npc_object_id,
            command,
        ),
        // A bad page number is page 0, and `Chat 0` on an NPC with a first-talk
        // listener fires that quest event instead of the page.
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
        "create_clan" if is_village_master(world, npc_object_id) => {
            let args = command.strip_prefix("create_clan").unwrap_or("").trim();
            crate::game_loop::clans::handle_create_clan(world, client_id, object_id, args);
        }
        "dissolve_clan" if is_village_master(world, npc_object_id) => {
            crate::game_loop::clans::handle_dissolve_clan(world, client_id, object_id);
        }
        "recover_clan" if is_village_master(world, npc_object_id) => {
            crate::game_loop::clans::handle_recover_clan(world, client_id, object_id);
        }
        "increase_clan_level" if is_village_master(world, npc_object_id) => {
            crate::game_loop::clans::handle_increase_clan_level(world, client_id, object_id);
        }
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
        "create_ally" if is_village_master(world, npc_object_id) => {
            let args = command.strip_prefix("create_ally").unwrap_or("").trim();
            crate::game_loop::clans::handle_create_ally(world, client_id, object_id, args);
        }
        "dissolve_ally" if is_village_master(world, npc_object_id) => {
            crate::game_loop::clans::handle_dissolve_ally(world, client_id, object_id);
        }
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
        "WithdrawC" => {
            crate::game_loop::commerce::warehouse::open_clan(world, client_id, object_id, true);
        }
        "DepositC" => {
            crate::game_loop::commerce::warehouse::open_clan(world, client_id, object_id, false);
        }
        "package_withdraw" => {
            crate::game_loop::commerce::warehouse::open_freight_withdraw(world, client_id);
        }
        "package_deposit" => {
            crate::game_loop::commerce::warehouse::open_freight_send(world, client_id);
        }
        "Augment" => {
            let make = command.split(' ').nth(1).is_none_or(|a| a.trim() != "2");
            augment::open_window(world, client_id, make);
        }
        "ReleaseAttribute" => {
            crate::game_loop::items::attributes::show_cancel_window(world, client_id, object_id);
        }
        "show_ensoul_window" => {
            send_to_client(world, client_id, server_packets::ex_show_ensoul_window());
        }
        "show_extract_ensoul_window" => send_to_client(
            world,
            client_id,
            server_packets::ex_show_ensoul_extraction_window(),
        ),
        "showTeleports" | "showTeleportsHunting" | "teleport" | "showNoblesSelect"
            if teleporter::is_teleporter(world, npc_object_id) =>
        {
            teleporter::handle_bypass(world, client_id, object_id, npc_object_id, command);
        }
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
        "SkillList" => {
            crate::game_loop::skills::acquire::show_skill_list(world, object_id, npc_object_id);
        }
        v if v.eq_ignore_ascii_case("FishSkillList")
            && npc_template(world, npc_object_id).is_some_and(|t| t.type_name == "Fisherman") =>
        {
            crate::game_loop::skills::acquire::show_list_of(
                world,
                object_id,
                data::skill_tree::AcquireSkillType::Fishing,
            );
        }
        v if v.eq_ignore_ascii_case("show_commission")
            && npc_template(world, npc_object_id)
                .is_some_and(|t| t.type_name == "CommissionManager") =>
        {
            crate::game_loop::commerce::commission::show_commission(world, client_id);
        }
        "Draw" => crate::game_loop::character::henna::handle_item_list(world, client_id),
        "Remove" => crate::game_loop::character::henna::handle_remove_list(world, client_id),
        _ => super::dispatch::report_probe(world, client_id, super::probes::Probe::Bypass(command)),
    }
}

/// Handler verbs match in any casing, and some htmls rely on it. Verbs of
/// NPC-type overrides are case-sensitive and are not listed here.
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

/// The link must be one a page offered. The range check is bare 3D distance, so
/// a casting or seated player still gets the page.
pub(crate) fn handle_request_link_html(world: &mut World, client_id: u32, body: &[u8]) {
    let Some((player, link)) =
        crate::game_loop::helpers::player_and_fields::<String>(world, client_id, body)
    else {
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
    // Path traversal guard: the only thing between the client and the rest of
    // the filesystem.
    if link.contains("..") {
        crate::game_loop::client::dispatch::report_refused(
            world,
            client_id,
            "link",
            &format!("Player {player} sent invalid html link: link {link}"),
        );
        return;
    }
    // Origin 0 means the page came from no NPC and skips the range check.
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
        return;
    }
    let path = format!("{}data/html/{link}", world.data.root);
    let html = if let Some(html) =
        crate::game_loop::helpers::read_htm_for_client(world, client_id, path)
    {
        html.replace("%objectId%", &npc_object_id.to_string())
    } else {
        warn!("NpcHtmlMessage: Missing html page data/html/{link}");
        format!("<html><body>My Text is missing:<br>data/html/{link}</body></html>")
    };
    send_to_client(
        world,
        client_id,
        server_packets::npc_html_message(npc_object_id, &html),
    );
}

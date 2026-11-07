//! GM utility, comms and session commands — `AdminAdmin` (GM list, diet,
//! world-chat), `AdminOnline`, `AdminTargetSay`, `AdminMessages`,
//! `AdminAnnouncements`, `AdminHtml`, `AdminDebug`, `AdminTest`, the
//! `AdminMenu` action buttons, and `AdminKick`'s `//kick_non_gm`.
//!
//! `AdminAdmin` is complete: the GM menu pages (`menu.rs`), the GM list,
//! `//silence` (`flags.rs`), the olympiad page and its start/stop/participant
//! controls, the hero commands (`hero.rs`), diet, trade refusal, the live
//! rates panel and world chat. `//gmon`, `//set` and `//set_mod` do nothing,
//! as in Java.

use crate::game_loop::admin::find_online_player;
use crate::game_loop::combat::target;
use crate::game_loop::helpers::{send_sm_bare_to_client, send_sys_message};
use crate::game_loop::net::broadcast;
use crate::game_loop::space::position::maybe_position;
use crate::game_loop::{clans, helpers, npc, skills};
use crate::model::Player;
use crate::model::components::player::AdminFlags;
use crate::model::components::social::PartyRef;
use crate::network::server_packets::{self, sm_ids};
use crate::session::ClientSession;
use crate::world::World;

/// `AdminAdmin`'s `//gmliston` / `//gmlistoff` — Java `AdminData.addGm(gm,
/// hidden)`: re-registers the GM shown (`gmliston`) or hidden (`gmlistoff`)
/// on the `/gmlist` served by [`super::handle_request_gm_list`].
pub(super) fn admin_gmlist(world: &mut World, client_id: u32, object_id: i32, on: bool) {
    if let Some(p) = world.objects.get_component_mut::<Player>(&object_id) {
        p.gm_hidden = !on;
    }
    send_sys_message(
        world,
        client_id,
        if on {
            "Registered into GM list."
        } else {
            "Removed from GM list."
        },
    );
    super::menu::show_admin_html(world, client_id, "gm_menu.htm");
}

/// `AdminAdmin`'s `//diet` — weight-overload immunity (`AdminFlags.diet`),
/// honoured by `weight::penalty_level` and `weight::is_overloaded`.
///
/// Java reads a second token for the `off` test, so `//diet off` (one word)
/// runs out of tokens and lands in the `catch`, which toggles — as does a
/// bare `//diet`. `//diet x off` turns it off, and `//diet x y` changes
/// nothing. The load is refreshed and the GM menu shown every time.
pub(super) fn admin_diet(world: &mut World, client_id: u32, object_id: i32, full: &str) {
    let mut flags = world
        .objects
        .get_component::<AdminFlags>(&object_id)
        .copied()
        .unwrap_or_default();
    let mut st = full.split_whitespace().skip(1);
    let set = match st.next() {
        Some(t) if t.eq_ignore_ascii_case("on") => Some(true),
        Some(_) => match st.next() {
            Some(t) if t.eq_ignore_ascii_case("off") => Some(false),
            Some(_) => None,
            None => Some(!flags.diet),
        },
        None => Some(!flags.diet),
    };
    if let Some(on) = set {
        flags.diet = on;
        world.objects.add_components(&object_id, flags);
        send_sys_message(
            world,
            client_id,
            if on {
                "Diet mode on."
            } else {
                "Diet mode off."
            },
        );
    }
    crate::game_loop::stats::weight::refresh_weight_penalty(world, object_id);
    super::menu::show_admin_html(world, client_id, "gm_menu.htm");
}

/// `AdminAdmin`'s `//worldchat`: `shout <text>` says it on world chat to
/// everyone online who does not block the GM (each word followed by a space,
/// as Java's builder leaves it, and with no quota or level check), `see`
/// and `set <times used>` read and change the target's count, anything else
/// lists the three.
pub(super) fn admin_worldchat(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    use crate::game_loop::social::chat;
    match args.first().copied().unwrap_or("") {
        "shout" => {
            let text: String = args[1..].iter().map(|t| format!("{t} ")).collect();
            let name = helpers::player_name_or_empty(world, object_id);
            let say = chat::say_packet(
                world,
                object_id,
                crate::enums::ChatType::World,
                &name,
                &text,
                false,
            );
            let listeners: Vec<i32> = world
                .in_game_player_oids()
                .filter(|&p| chat::block_list::is_not_blocked(world, p, object_id))
                .collect();
            for p in listeners {
                helpers::send_to_player(world, p, say.clone());
            }
        }
        sub @ ("see" | "set") => {
            let Some(target) = target::current_player(world, object_id) else {
                send_sm_bare_to_client(world, client_id, sm_ids::THAT_IS_AN_INCORRECT_TARGET);
                return;
            };
            let min = world.cfg.general.world_chat_min_level;
            let (level, name) = world
                .objects
                .get_component::<Player>(&target)
                .map(|p| (p.level, p.name.clone()))
                .unwrap_or_default();
            if level < min {
                send_sys_message(
                    world,
                    client_id,
                    &format!("Your target's level is below the minimum: {min}"),
                );
                return;
            }
            let points = chat::world_chat_points(world, target);
            if sub == "see" {
                let used = chat::get_used_world_chat(world, target);
                send_sys_message(
                    world,
                    client_id,
                    &format!(
                        "{name}: has used world chat {used} times out of maximum {points} times."
                    ),
                );
                return;
            }
            let Some(value) = args.get(1).filter(|v| commons::util::is_numeric(v)) else {
                send_sys_message(
                    world,
                    client_id,
                    "Incorrect syntax, use: //worldchat set <times used>",
                );
                return;
            };
            // Java prints the maximum as the "from" value.
            send_sys_message(
                world,
                client_id,
                &format!("{name}: times used changed from {points} to {value}"),
            );
            let Ok(used) = value.parse::<i32>() else {
                return; // `Integer.parseInt` throws past i32.
            };
            helpers::set_player_var_int(
                world,
                target,
                crate::model::components::player::WORLD_CHAT_USED,
                used,
            );
            if world.cfg.general.world_chat_enabled {
                let left = chat::world_chat_points_left(world, target);
                helpers::send_to_player(world, target, server_packets::ex_world_chat_cnt(left));
            }
        }
        _ => {
            for line in [
                "Possible commands:",
                " - Send message: //worldchat shout <text>",
                " - See your target's points: //worldchat see",
                " - Change your target's points: //worldchat set <points>",
            ] {
                send_sys_message(world, client_id, line);
            }
        }
    }
}

/// `AdminOnline`'s `//online` (an `equalsIgnoreCase` match) — the ten-line
/// report over every player in the world, offline shops and offline play
/// included.
///
/// * The IP is `Player._ip`, which starts as `"N/A"` and is set when a client
///   attaches. The port reads it off the live connection, so every player
///   without one counts under `"N/A"`; Java keeps the old address for a
///   player who went offline this session.
/// * `World.MAX_CONNECTED_COUNT` is only raised by Java's Swing status
///   panel, so a headless server, like this one, always reports 0.
/// * "In combat" is the attack stance, a PvP flag, or a PvP or active siege
///   zone.
pub(super) fn admin_online(world: &mut World, client_id: u32, full: &str) {
    use crate::data::zone_data::ZoneKind;
    use crate::game_loop::space::zones::has_zone_flag;
    if !full.eq_ignore_ascii_case("admin_online") {
        return;
    }
    let mut ips: Vec<String> = Vec::new();
    let (mut total, mut online, mut offline) = (0, 0, 0);
    let (mut peace, mut not_peace, mut instanced, mut combat) = (0, 0, 0, 0);
    for oid in super::moderation::world_player_oids(world) {
        let ip = helpers::client_for_player(world, oid)
            .and_then(|cid| world.clients.get(&cid))
            .map_or_else(|| "N/A".to_string(), |cs| cs.addr().ip().to_string());
        if !ips.contains(&ip) {
            ips.push(ip);
        }
        total += 1;
        if crate::game_loop::net::is_in_offline_mode(world, oid) {
            offline += 1;
        } else if world.objects.has_component::<Player>(&oid) {
            online += 1;
        }
        if has_zone_flag(world, oid, ZoneKind::Peace) {
            peace += 1;
        } else {
            not_peace += 1;
        }
        if helpers::instance_of(world, oid) > 0 {
            instanced += 1;
        }
        let pvp_flag = world
            .objects
            .get_component::<crate::model::components::combat::PvpState>(&oid)
            .map_or(0, |s| s.flag);
        if crate::game_loop::combat::has_attack_stance(world, oid)
            || pvp_flag > 0
            || has_zone_flag(world, oid, ZoneKind::Pvp)
            || has_zone_flag(world, oid, ZoneKind::Siege)
        {
            combat += 1;
        }
    }
    for line in [
        "Online Player Report".to_string(),
        format!("Total count: {total}"),
        format!("Total online: {online}"),
        format!("Total offline: {offline}"),
        "Max connected: 0".to_string(),
        format!("Unique IPs: {}", ips.len()),
        format!("In peace zone: {peace}"),
        format!("Not in peace zone: {not_peace}"),
        format!("In instances: {instanced}"),
        format!("In combat: {combat}"),
    ] {
        send_sys_message(world, client_id, &line);
    }
}

/// `AdminTargetSay`'s `//targetsay <text>` — the target says `substring(16)`
/// in General chat (a player) or NPC General (any other creature), heard by
/// everyone around it.
///
/// With nothing targeted Java's `obj.isCreature()` throws a
/// `NullPointerException` the `catch` (which only takes
/// `StringIndexOutOfBoundsException`) lets through, so nothing is said or
/// sent. A static object or a non-creature is `INVALID_TARGET`; a bare
/// `//targetsay` is the usage line, and `//targetsay ` says an empty line.
pub(super) fn admin_targetsay(world: &mut World, client_id: u32, object_id: i32, full: &str) {
    let Some(target) = target::current(world, object_id) else {
        return;
    };
    // The port's static objects carry no vitals, so they fail the creature
    // test that Java's explicit `instanceof StaticObject` adds to.
    if !super::editchar::is_creature(world, target) {
        send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
        return;
    }
    let Some(text) = full.get(16..) else {
        send_sys_message(world, client_id, "Usage: //targetsay <text>");
        return;
    };
    let chat_type = if world.objects.has_component::<Player>(&target) {
        crate::enums::ChatType::General
    } else {
        crate::enums::ChatType::NpcGeneral
    };
    let name = helpers::object_name(world, target);
    let say = server_packets::creature_say(
        target,
        chat_type,
        &name,
        text,
        None,
        crate::game_loop::social::chat::player_say_tail(world, target, chat_type),
    );
    broadcast::broadcast_including_self(world, target, &say);
}

/// `AdminMessages`' `//msg <id>` — matched on `startsWith("admin_msg ")`, so
/// a bare `//msg` does nothing. The id is `Integer.parseInt` of the trimmed
/// rest, written as Java's `writeShort` writes it (truncated to 16 bits).
///
/// Java sizes the parameter block from the message's declared `$s` count
/// and leaves the slots empty, which the client reads as a malformed
/// packet; the port sends the message with no parameters.
pub(super) fn admin_msg(world: &mut World, client_id: u32, full: &str) {
    let Some(rest) = full.strip_prefix("admin_msg ") else {
        return;
    };
    match rest.trim().parse::<i32>() {
        Ok(id) => send_sm_bare_to_client(world, client_id, id as i16),
        Err(_) => send_sys_message(world, client_id, "Command format: //msg <SYSTEM_MSG_ID>"),
    }
}

/// `AdminMessages`' `//msgx <id> [item:Id] [skill:Id] [npc:Id] [zone:x,y,z]
/// [castle:Id] [str:'text']` — a system message with typed parameters. Not
/// in `AdminCommands.xml`, so only the master access level reaches it.
///
/// Ported as written:
/// * the tokens are `command.split(" ")`, so a doubled space is an empty
///   token, which matches no prefix and adds nothing;
/// * an id past `int` passes `isNumeric` and then throws out of the handler
///   uncaught: nothing is sent;
/// * each `str:` takes the next `'…'` pair in the **whole command** rather
///   than its own token, so `str:'two words'` works and two `str:`s walk the
///   quotes in order;
/// * a bad parameter prints `"Exception: "` with the Java exception message
///   and the rest still go out.
pub(super) fn admin_msgx(world: &mut World, client_id: u32, full: &str) {
    use crate::network::server_packets::SmParam;
    if !full.starts_with("admin_msgx ") {
        return;
    }
    let tokens = commons::util::java_split(full, " ");
    if tokens.len() <= 2 || !commons::util::is_numeric(tokens[1]) {
        send_sys_message(
            world,
            client_id,
            "Command format: //msgx <SYSTEM_MSG_ID> [item:Id] [skill:Id] [npc:Id] [zone:x,y,x] [castle:Id] [str:'text']",
        );
        return;
    }
    let Ok(id) = tokens[1].parse::<i32>() else {
        return;
    };
    let parse = |v: &str| {
        v.parse::<i32>()
            .map_err(|_| format!("For input string: \"{v}\""))
    };
    let substring = |s: &str, begin: i64, end: i64| -> Result<String, String> {
        let units: Vec<u16> = s.encode_utf16().collect();
        let len = units.len() as i64;
        if begin < 0 || end > len || begin > end {
            return Err(format!("begin {begin}, end {end}, length {len}"));
        }
        Ok(String::from_utf16_lossy(
            &units[begin as usize..end as usize],
        ))
    };
    let index_of = |s: &str, ch: char, from: i64| -> i64 {
        let units: Vec<u16> = s.encode_utf16().collect();
        let from = from.max(0) as usize;
        units
            .iter()
            .skip(from)
            .position(|&u| u == ch as u16)
            .map_or(-1, |p| (p + from) as i64)
    };
    let last_index_of = |s: &str, ch: char| -> i64 {
        s.encode_utf16()
            .collect::<Vec<u16>>()
            .iter()
            .rposition(|&u| u == ch as u16)
            .map_or(-1, |p| p as i64)
    };
    let mut params = Vec::new();
    let mut last_pos: i64 = 0;
    for val in &tokens[2..] {
        let len = val.encode_utf16().count() as i64;
        let result: Result<(), String> = (|| {
            if let Some(v) = val.strip_prefix("item:") {
                params.push(SmParam::ItemName(parse(v)?));
            } else if let Some(v) = val.strip_prefix("skill:") {
                params.push(SmParam::SkillName {
                    id: parse(v)?,
                    level: 1,
                });
            } else if let Some(v) = val.strip_prefix("npc:") {
                params.push(SmParam::NpcName(parse(v)?));
            } else if val.starts_with("zone:") {
                let first = index_of(val, ',', 0);
                let last = last_index_of(val, ',');
                let x = parse(&substring(val, 5, first)?)?;
                let y = parse(&substring(val, first + 1, last)?)?;
                let z = parse(&substring(val, last + 1, len)?)?;
                params.push(SmParam::ZoneName { x, y, z });
            } else if let Some(v) = val.strip_prefix("castle:") {
                params.push(SmParam::CastleName(parse(v)?));
            } else if val.starts_with("str:") {
                let pos = index_of(full, '\'', last_pos + 1);
                last_pos = index_of(full, '\'', pos + 1);
                params.push(SmParam::Text(substring(full, pos + 1, last_pos)?));
            }
            Ok(())
        })();
        if let Err(message) = result {
            send_sys_message(world, client_id, &format!("Exception: {message}"));
        }
    }
    helpers::send_to_client(
        world,
        client_id,
        server_packets::system_message_with(id as i16, &params),
    );
}

/// `AdminAnnouncements`'s `//announce`, `//announce_crit` and
/// `//announce_screen <text>`: everyone online gets an `ANNOUNCEMENT` (or
/// `CRITICAL_ANNOUNCE`) line, or the text on screen for ten seconds, and the
/// GM gets `gm_menu.htm` back. Java appends the GM's name on the chat forms
/// only.
pub(super) fn admin_announce(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    cmd: &str,
    args: &[&str],
) {
    if args.is_empty() {
        send_sys_message(
            world,
            client_id,
            "Syntax: //announce <text to announce here>",
        );
        return;
    }
    let text = args.join(" ");
    if cmd == "admin_announce_screen" {
        // `broadcastToAllOnlinePlayersOnScreen`: `ExShowScreenMessage(text,
        // 10000)`, top centre.
        broadcast_packet(
            world,
            server_packets::ex_show_screen_message(&text, 2, 10_000),
        );
    } else {
        let text = with_announcer_name(world, object_id, text);
        let chat = if cmd == "admin_announce_crit" {
            crate::enums::ChatType::CriticalAnnounce
        } else {
            crate::enums::ChatType::Announcement
        };
        broadcast_packet(
            world,
            server_packets::creature_say(0, chat, "", &text, None, None),
        );
    }
    super::menu::show_admin_html(world, client_id, "gm_menu.htm");
}

/// `Config.GM_ANNOUNCER_NAME` (**False** here): Java's
/// `announce = announce + " [" + activeChar.getName() + "]"`.
///
/// Off on this dist, so today it returns the text unchanged — the point of
/// wiring it is that an operator who turns it on gets the attribution instead
/// of nothing.
pub(super) fn with_announcer_name(world: &World, object_id: i32, text: String) -> String {
    if !world.cfg.general.gm_announcer_name {
        return text;
    }
    match world.objects.get_component::<Player>(&object_id) {
        Some(p) => format!("{text} [{}]", p.name),
        None => text,
    }
}

/// `AdminHtml`'s `//html <path>` — `showAdminHtml`, a page under
/// `data/html/admin/` from the cache (localised for the GM's language).
/// The path is the first space-separated token.
pub(super) fn admin_html(world: &mut World, client_id: u32, full: &str) {
    let Some(path) = full.split(' ').skip(1).find(|t| !t.is_empty()) else {
        send_sys_message(world, client_id, "Usage: //html path");
        return;
    };
    super::menu::show_admin_html(world, client_id, path);
}

/// `AdminHtml`'s `//loadhtml <path>` — `showHtml(path, true)`: the file under
/// the datapack root is re-read from disk (`HtmCache.loadFile`, which also
/// refreshes the cache) and shown unlocalised. A missing file, a directory or
/// a non-html name shows the "text is missing" page with the path as typed.
pub(super) fn admin_loadhtml(world: &mut World, client_id: u32, full: &str) {
    use crate::data::htm_cache;
    let Some(path) = full.split(' ').skip(1).find(|t| !t.is_empty()) else {
        send_sys_message(world, client_id, "Usage: //loadhtml path");
        return;
    };
    let file = std::path::PathBuf::from(format!("{}{path}", world.data.root));
    let name = file
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let content = (file.is_file() && (name.ends_with(".htm") || name.ends_with(".html")))
        .then(|| {
            htm_cache::reload_cache_path(&file);
            htm_cache::read_htm(&file)
        })
        .flatten()
        .unwrap_or_else(|| format!("<html><body>My text is missing:<br>{path}</body></html>"));
    super::menu::send_admin_html_content(world, client_id, &content);
}

/// `AdminDebug`'s `//debug [packets|doors|geodata|movement] [on|off]` —
/// Java tokenizes the lower-cased command: with no state word a switch
/// toggles, `on` turns it on and any other word turns it off. The panel is
/// re-shown after an explicit state when the raw command contains `menu`
/// anywhere (the panel's buttons append it).
pub(super) fn admin_debug(world: &mut World, client_id: u32, object_id: i32, full: &str) {
    let lower = full.to_lowercase();
    let mut st = lower.split(' ').filter(|t| !t.is_empty()).skip(1);
    let Some(sub) = st.next() else {
        return show_debug_menu(world, client_id, object_id);
    };
    let state = st.next().map(|t| t == "on");
    let kind = match sub {
        "packet" | "packets" => "packets",
        "door" | "doors" => "doors",
        "geo" | "geodata" => "geodata",
        "move" | "movement" | "path" | "pathfind" => "movement",
        _ => {
            send_sys_message(world, client_id, "Usage: //debug <parameter> <value>");
            return;
        }
    };
    if kind == "packets" {
        let on = state.unwrap_or(!world.debug_packets);
        world.debug_packets = on;
        send_sys_message(
            world,
            client_id,
            &format!(
                "Packet debugging on console is {}",
                if on { "enabled." } else { "disabled." }
            ),
        );
    } else {
        let (doors, geo, movement) = super::debug_draw::flags(world, object_id);
        let current = match kind {
            "doors" => doors,
            "geodata" => geo,
            _ => movement,
        };
        super::debug_draw::set_debug(world, client_id, object_id, kind, state.unwrap_or(!current));
    }
    if state.is_some() && full.contains("menu") {
        show_debug_menu(world, client_id, object_id);
    }
}

/// Java `AdminDebug.showMenu` — `debug.htm` with each `%token%` pair swapped
/// for the live state (`Disable`+`… off` when active, `Enable`+`… on` when
/// not).
fn show_debug_menu(world: &World, client_id: u32, object_id: i32) {
    let toggle = |on: bool, noun: &str| {
        if on {
            ("Disable", format!("{noun} off"))
        } else {
            ("Enable", format!("{noun} on"))
        }
    };
    let (doors, geo, movement) = super::debug_draw::flags(world, object_id);
    let (packets_status, packets_cmd) = toggle(world.debug_packets, "packets");
    let (doors_status, doors_cmd) = toggle(doors, "doors");
    let (geo_status, geo_cmd) = toggle(geo, "geodata");
    let (move_status, move_cmd) = toggle(movement, "movement");
    let path = format!("{}data/html/admin/debug.htm", world.data.root);
    // Java's `content.replace` on a missing file throws; nothing is sent.
    let Some(mut content) = crate::data::htm_cache::read_htm_for_client(world, client_id, &path)
    else {
        return;
    };
    for (token, value) in [
        ("packets_status", packets_status.to_string()),
        ("packets", packets_cmd),
        ("doors_status", doors_status.to_string()),
        ("doors", doors_cmd),
        ("geodata_status", geo_status.to_string()),
        ("geodata", geo_cmd),
        ("movement_status", move_status.to_string()),
        ("movement", move_cmd),
    ] {
        content = content.replace(&format!("%{token}%"), &value);
    }
    // `new NpcHtmlMessage()`: item id 0.
    helpers::send_to_client(
        world,
        client_id,
        server_packets::npc_html_message(0, &content),
    );
}

/// `AdminTest`'s `//stats` — server-wide counts.
pub(super) fn admin_stats(world: &mut World, client_id: u32) {
    let online = world
        .clients
        .values()
        .filter(|c| matches!(c, ClientSession::InGame(_)))
        .count();
    let npcs: usize = world.npc_regions.values().map(|v| v.len()).sum();
    send_sys_message(world, client_id, "=== Stats ===");
    send_sys_message(
        world,
        client_id,
        &format!(
            "Online: {online}  NPCs: {npcs}  Parties: {}  Tick: {}",
            world.parties.len(),
            world.tick
        ),
    );
}

/// The `AdminMenu` character-panel convention: the button carries the name of
/// the character already chosen on the previous page, so the name argument wins
/// and the GM's own selection is only a fallback for a blank QuickBox.
fn resolve_named_or_target(world: &World, object_id: i32, args: &[&str]) -> Option<i32> {
    match args.first() {
        Some(name) => find_online_player(world, name),
        None => target::current_player(world, object_id),
    }
}

/// `AdminMenu`'s `//recall_party_menu <name>` — recall the named character's
/// whole party to the GM. Like the "Go To" button, the Character panel passes
/// the character chosen on the previous page (`$qbox`), and Java resolves it
/// with `World.getPlayer(command.substring(24))`; only a blank name falls back
/// to the GM's current target. A character with no party is simply recalled
/// alone (Java sends "Player is not in party." and still teleports them).
pub(super) fn admin_recall_party(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    let Some(target) = resolve_named_or_target(world, object_id, args) else {
        send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
        return;
    };
    let Some(PartyRef(pid)) = world.objects.get_component::<PartyRef>(&target).copied() else {
        send_sys_message(world, client_id, "Player is not in party.");
        recall_all(world, object_id, &[target]);
        return;
    };
    let members = world
        .parties
        .get(&pid)
        .map(|p| p.members.clone())
        .unwrap_or_default();
    recall_all(world, object_id, &members);
    send_sys_message(
        world,
        client_id,
        &format!("Recalled {} party member(s).", members.len()),
    );
}

/// `AdminMenu`'s `//recall_clan_menu <name>` — recall the named character's
/// online clan members to the GM. Name resolution matches
/// [`admin_recall_party`] (Java `command.substring(23)`), and a clanless
/// character is recalled alone.
pub(super) fn admin_recall_clan(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    let Some(target) = resolve_named_or_target(world, object_id, args) else {
        send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
        return;
    };
    let Some(clan_id) = clans::clan_of(world, target) else {
        send_sys_message(world, client_id, "Player is not in a clan.");
        recall_all(world, object_id, &[target]);
        return;
    };
    let members: Vec<i32> = world
        .in_game_player_oids()
        .filter(|oid| {
            world
                .objects
                .get_component::<Player>(oid)
                .map(|p| p.clan_id)
                == Some(clan_id)
        })
        .collect();
    recall_all(world, object_id, &members);
    send_sys_message(
        world,
        client_id,
        &format!("Recalled {} clan member(s).", members.len()),
    );
}

/// Teleport each of `members` to the GM's position.
fn recall_all(world: &mut World, gm_oid: i32, members: &[i32]) {
    let Some(pos) = maybe_position(world, gm_oid) else {
        return;
    };
    for &oid in members {
        super::death::teleport_player(world, oid, pos.x, pos.y, pos.z);
    }
}

/// Send one prebuilt packet to every online player (Java
/// `Broadcast.toAllOnlinePlayers`).
fn broadcast_packet(world: &World, packet: Vec<u8>) {
    world.broadcast_to_all_online(&packet);
}

// ---------------------------------------------------------------------------
// Panel commands (category-4 sweep)
// ---------------------------------------------------------------------------

/// `AdminEffects`' `//play_sounds [page]` — the jukebox pages
/// (`songs/songs.htm`, `songs/songs2.htm`, …); each button fires the already-
/// wired `//play_sound <name>`.
pub(super) fn admin_play_sounds(world: &World, client_id: u32, args: &[&str]) {
    let page = args.first().copied().unwrap_or("");
    let file = if page.is_empty() {
        "songs/songs.htm".to_string()
    } else {
        format!("songs/songs{page}.htm")
    };
    super::menu::show_admin_html(world, client_id, &file);
}

/// `//bbs` — open the community board home for the GM (Java routes it into
/// the CB parse loop).
pub(super) fn admin_bbs(world: &mut World, client_id: u32, object_id: i32) {
    crate::game_loop::community_board::open_home_for_admin(world, client_id, object_id);
}

/// `AdminBuffs`' `//viewblockedeffects` — list the abnormal slots currently
/// blocked on the target by live `BlockAbnormalSlot` effects.
pub(super) fn admin_viewblockedeffects(world: &mut World, client_id: u32, object_id: i32) {
    let Some(target) = target::current(world, object_id).or(Some(object_id)) else {
        return;
    };
    let mut blocked: Vec<String> = Vec::new();
    if let Some(buffs) = world
        .objects
        .get_component::<crate::model::components::skills::Buffs>(&target)
    {
        for b in buffs.0.iter() {
            if let Some(skill) = world.data.skill_data.get(b.skill_id, b.skill_level) {
                for eff in &skill.effects {
                    if let crate::model::skill::effects::SkillEffect::BlockAbnormalSlot { slots } =
                        eff
                    {
                        blocked.extend(slots.iter().cloned());
                    }
                }
            }
        }
    }
    let text = if blocked.is_empty() {
        "No abnormal slots are blocked on the target.".to_string()
    } else {
        format!("Blocked abnormal slots: {}.", blocked.join(", "))
    };
    send_sys_message(world, client_id, &text);
}

// ---------------------------------------------------------------------------
// Tail polish: tradeoff, quest_info, clanhall, reload,
// switch_gm_buffs
// ---------------------------------------------------------------------------

/// `AdminAdmin`'s `//tradeoff` — reads `command.substring(15)`: `on` or
/// `off` (any case) sets the refusal, a bare `//tradeoff` (too short to cut)
/// toggles it, and anything else — `//tradeoff  on` included — changes
/// nothing. The GM menu is shown every time.
pub(super) fn admin_tradeoff(world: &mut World, client_id: u32, object_id: i32, full: &str) {
    let current = world
        .objects
        .get_component::<Player>(&object_id)
        .is_some_and(|p| p.trade_refusal);
    let set = match full.get(15..) {
        Some(mode) if mode.eq_ignore_ascii_case("on") => Some(true),
        Some(mode) if mode.eq_ignore_ascii_case("off") => Some(false),
        Some(_) => None,
        None => Some(!current),
    };
    if let Some(on) = set {
        if let Some(p) = world.objects.get_component_mut::<Player>(&object_id) {
            p.trade_refusal = on;
        }
        send_sys_message(
            world,
            client_id,
            if on {
                "Trade refusal enabled."
            } else {
                "Trade refusal disabled."
            },
        );
    }
    super::menu::show_admin_html(world, client_id, "gm_menu.htm");
}

/// `AdminQuest`'s `//show_quests` — the quest scripts registered on the
/// **current target**, each a link into `//quest_info`. This is the `Quests`
/// button on the shift-click admin `npcinfo.htm` (whose `%tmplid%` argument
/// Java ignores: it reads `activeChar.getTarget()`).
///
/// Java walks every `EventType`'s listeners on the target creature and
/// dedups by quest name through a `TreeSet` (hence alphabetical); the port
/// asks its compiled-in registry which scripts name this npc id in any of
/// their hook lists — the same question, one indirection earlier.
///
/// Not to be confused with `AdminShowQuests`' `//charquestmenu`, the *player*
/// quest-state editor — the two were aliased here, so this button used to open
/// the player menu and answer `INVALID_TARGET` on an NPC.
pub(super) fn admin_show_quests(world: &mut World, client_id: u32, object_id: i32) {
    let Some(target) = target::current(world, object_id) else {
        send_sys_message(world, client_id, "Get a target first.");
        return;
    };
    // Java's gate is `isCreature()` — an NPC or a player, not a door/item.
    let npc_id = npc::npc_id_of(world, target);
    if npc_id.is_none() && !world.objects.has_component::<Player>(&target) {
        send_sys_message(world, client_id, "Invalid Target.");
        return;
    }
    // A player target has no quest *listeners* in this port (quest state lives
    // on the player, hooks live on NPCs), so the list is empty — as in Java,
    // where a player carries listeners only in exotic cases.
    let mut rows = String::new();
    if let Some(npc_id) = npc_id {
        for name in world.quests.clone().scripts_for_npc(npc_id) {
            rows.push_str(&format!(
                "<tr><td colspan=\"4\"><font color=\"LEVEL\">\
                 <a action=\"bypass -h admin_quest_info {name}\">{name}</a></font></td></tr>"
            ));
        }
    }
    super::menu::show_admin_html_replace(
        world,
        client_id,
        "npc-quests.htm",
        &[
            ("quests", rows),
            ("objid", target.to_string()),
            ("questName", String::new()),
        ],
    );
}

/// `//quest_info [name]` — the registered quest scripts (bare: list; with a
/// name: its registration detail from the compiled-in registry).
pub(super) fn admin_quest_info(world: &mut World, client_id: u32, args: &[&str]) {
    let quests = world.quests.clone();
    if let Some(&name) = args.first() {
        let Some(script) = quests.by_name(name) else {
            send_sys_message(
                world,
                client_id,
                &format!("Couldn't find quest or script: {name}"),
            );
            return;
        };
        let html = format!(
            "<html><title>{}</title><body>ID: {}<br>Start NPCs: {:?}<br>Talk NPCs: {:?}<br>\
             First-talk NPCs: {:?}<br></body></html>",
            script.name(),
            script.id(),
            script.start_npcs(),
            script.talk_npcs(),
            script.first_talk_npcs(),
        );
        super::menu::send_admin_html_content(world, client_id, &html);
        return;
    }
    let mut rows = String::new();
    for name in quests.names() {
        rows.push_str(&format!(
            "<tr><td><a action=\"bypass -h admin_quest_info {name}\">{name}</a></td></tr>"
        ));
    }
    let html = format!(
        "<html><title>Quest scripts</title><body><table width=270>{rows}</table></body></html>"
    );
    super::menu::send_admin_html_content(world, client_id, &html);
}

/// `//clanhall [id [give|take]]` — list halls with owners; `give` hands the
/// hall to the targeted player's clan, `take` frees it (the panel half of
/// Java `AdminClanHall`; doors/teleport have their own commands).
pub(super) fn admin_clanhall(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    let Some(hall_id) = helpers::nth_arg::<i32>(args, 0) else {
        let mut halls: Vec<_> = world.clan_halls.values().collect();
        halls.sort_by_key(|h| h.id);
        let rows: String = halls
            .iter()
            .map(|h| {
                let owner = if h.owner_id == 0 {
                    "free".to_string()
                } else {
                    world
                        .clans
                        .get(&h.owner_id)
                        .map(|c| c.name.clone())
                        .unwrap_or_else(|| h.owner_id.to_string())
                };
                format!(
                    "<tr><td>{}</td><td>{}</td><td>{owner}</td></tr>",
                    h.id, h.name
                )
            })
            .collect();
        let html = format!(
            "<html><title>Clan Halls</title><body><table width=270>\
             <tr><td>Id</td><td>Name</td><td>Owner</td></tr>{rows}</table>\
             <br>//clanhall &lt;id&gt; give|take</body></html>"
        );
        super::menu::send_admin_html_content(world, client_id, &html);
        return;
    };
    if !world.clan_halls.contains_key(&hall_id) {
        send_sys_message(world, client_id, "No such clan hall.");
        return;
    }
    match args.get(1).copied() {
        Some("give") => {
            let clan_id =
                target::current(world, object_id).and_then(|oid| clans::clan_of(world, oid));
            let Some(clan_id) = clan_id else {
                send_sys_message(world, client_id, "Target a member of the receiving clan.");
                return;
            };
            clans::hall_auction::set_hall_owner(world, hall_id, clan_id);
            send_sys_message(
                world,
                client_id,
                &format!("Clan hall {hall_id} given to clan {clan_id}."),
            );
        }
        Some("take") => {
            clans::hall_auction::revoke_hall(world, hall_id);
            send_sys_message(
                world,
                client_id,
                &format!("Clan hall {hall_id} is now free."),
            );
        }
        _ => send_sys_message(world, client_id, "Usage: //clanhall <id> give|take"),
    }
}

/// `//reload <section>` — re-read a data section from disk (Java
/// `AdminReload`, narrowed to the loaders this port has; scripts are
/// compiled in).
pub(super) fn admin_reload(world: &mut World, client_id: u32, args: &[&str]) {
    let Some(&what) = args.first() else {
        send_sys_message(
            world,
            client_id,
            "Usage: //reload <config|access|npc|skill|item|multisell|buylist|teleport|fishing|html>",
        );
        return;
    };
    let root = world.data.root.clone();
    let msg = match what {
        "config" => {
            world.cfg = crate::config::Config::load_from(&root).combat();
            "Configs reloaded."
        }
        "access" => {
            world.data.admin = crate::data::AdminData::load_from(&root);
            "Access levels reloaded."
        }
        "npc" => {
            world.data.npc_data = crate::data::NpcData::load_from_with(
                &root,
                world.cfg.general.custom_npc_data,
                world.cfg.fake_players.enabled,
            );
            "NPC templates reloaded (respawn with //respawnall to apply)."
        }
        "skill" => {
            world.data.skill_data = crate::data::SkillData::load_from(&root);
            "Skill data reloaded."
        }
        "item" => {
            world.data.item_data = crate::data::ItemData::load_from(&root);
            "Item templates reloaded."
        }
        "multisell" => {
            world.data.multisells = crate::data::MultisellData::load_from(
                &root,
                &world.data.item_data,
                world.cfg.general.custom_multisell_load,
                world.cfg.general.correct_prices,
            );
            "Multisell lists reloaded."
        }
        "buylist" => {
            world.data.buy_lists = crate::data::BuyListData::load_from(
                &root,
                &world.data.item_data,
                world.cfg.general.custom_buylist_load,
                world.cfg.general.correct_prices,
            );
            "Buylists reloaded."
        }
        "teleport" => {
            world.data.teleporters = crate::data::TeleporterData::load_from(&root);
            "Teleporter lists reloaded."
        }
        "fishing" => {
            world.data.fishing_data = crate::data::FishingData::load_from(&root);
            "Fishing data reloaded."
        }
        // `SystemMessageId`/`NpcStringId.loadLocalisations` and the two
        // `*LocalisationData.load`, which read nothing with `MultiLangEnable`
        // off. In-game clients take the new tables at once.
        "localisations" => {
            let tables =
                std::sync::Arc::new(world.localisations.reload(&root, &world.cfg.multilingual));
            crate::game_loop::social::lang::install_tables(world, tables);
            let name = crate::game_loop::helpers::player_of(world, client_id)
                .map(|oid| crate::game_loop::helpers::player_name_or_empty(world, oid))
                .unwrap_or_default();
            send_sys_message(
                world,
                client_id,
                &format!("{name}: Reloaded Localisation data."),
            );
            return;
        }
        // `FakePlayerChatManager.load()`: re-read only with the fake players
        // and their chat on.
        "fakeplayerchat" => {
            world.data.fake_player_chat =
                crate::data::fake_player_data::FakePlayerChatData::load_from(
                    &root,
                    world.cfg.fake_players.enabled && world.cfg.fake_players.chat,
                );
            "Reloaded Fake Player Chat data."
        }
        "quest" | "script" => "Scripts are compiled in — rebuild and restart to change them.",
        "htm" | "html" => {
            admin_reload_html(world, client_id, &root, args.get(1).copied());
            return;
        }
        _ => {
            send_sys_message(
                world,
                client_id,
                &format!("Unknown reload section '{what}'."),
            );
            return;
        }
    };
    send_sys_message(world, client_id, msg);
}

/// `//reload html [path]` — Java `AdminReload`'s `htm`/`html` branch. With a
/// path, re-read that file or directory under `data/html/` into the cache;
/// without, `HtmCache.reload()`: the eager cache reloads the whole tree, the
/// lazy one forgets what it read.
fn admin_reload_html(world: &World, client_id: u32, root: &str, path: Option<&str>) {
    use crate::data::htm_cache;
    let Some(path) = path else {
        let stats = htm_cache::reload_cache(root);
        send_sys_message(
            world,
            client_id,
            &format!(
                "Cache[HTML]: {:.3} megabytes on {} files loaded",
                stats.megabytes(),
                stats.files
            ),
        );
        return;
    };
    let file = std::path::PathBuf::from(format!("{root}data/html/{path}"));
    let msg = match htm_cache::reload_cache_path(&file) {
        Some(_) => format!(
            "Reloaded Htm File:{}.",
            file.file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default()
        ),
        None => "File or Directory does not exist.".to_string(),
    };
    send_sys_message(world, client_id, &msg);
}

/// `//switch_gm_buffs` — Java swaps the GM special-skill tree for the aura
/// variant only when `GmGiveSpecialSkills != GmGiveSpecialAuraSkills`; both
/// default False on this dist, so Java answers exactly this.
pub(super) fn admin_switch_gm_buffs(world: &World, client_id: u32) {
    send_sys_message(world, client_id, "There is nothing to switch.");
}

/// `AdminAdmin.showConfigPage` — `//config_server`, the three-row live-rates
/// panel: each row prints the value in force and offers an edit box that posts
/// back through `//setconfig`.
///
/// The page is assembled here rather than read from `data/html/admin` because
/// Java assembles it too: the values are interpolated into the markup, so
/// there is no file to read.
pub(super) fn admin_config_server(world: &World, client_id: u32) {
    let r = &world.cfg.rates;
    let row = |label: &str, value: f64, var: &str, key: &str| {
        // `RatesConfig` holds these as `float`.
        let value = helpers::java_float(value as f32);
        format!(
            "<tr><td><font color=\"LEVEL\">{label}</font> = {value}</td>\
             <td><edit var=\"{var}\" width=40 height=15></td>\
             <td><button value=\"Set\" action=\"bypass -h admin_setconfig {key} ${var}\" \
             width=40 height=25 back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"></td></tr>"
        )
    };
    let html = format!(
        "<html><title>L2J :: Config</title><body>\
         <center><table width=270><tr>\
         <td width=60><button value=\"Main\" action=\"bypass admin_admin\" width=60 height=25 \
         back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"></td>\
         <td width=150>Config Server Panel</td>\
         <td width=60><button value=\"Back\" action=\"bypass admin_admin4\" width=60 height=25 \
         back=\"L2UI_ct1.button_df\" fore=\"L2UI_ct1.button_df\"></td></tr></table></center><br>\
         <center><table width=260><tr><td width=140></td><td width=40></td><td width=40></td></tr>\
         <tr><td><font color=\"00AA00\">Drop:</font></td><td></td><td></td></tr>\
         {}{}{}\
         <tr><td width=140></td><td width=40></td><td width=40></td></tr>\
         </table></body></html>",
        row("Rate EXP", r.rate_xp, "param1", "RateXp"),
        row("Rate SP", r.rate_sp, "param2", "RateSp"),
        row(
            "Rate Drop Spoil",
            r.spoil_drop_chance_multiplier,
            "param4",
            "RateDropSpoil"
        ),
    );
    // A plain `new NpcHtmlMessage()` in Java: item id 0, unlike the file pages.
    helpers::send_to_client(world, client_id, server_packets::npc_html_message(0, &html));
}

/// `AdminAdmin`'s `//setconfig <parameter> <value>` — the setter behind the
/// panel above, and **only** these three parameters: Java's `switch` has three
/// cases and no default, so any other name is accepted, announced as set, and
/// silently does nothing.
///
/// Java validates with `Float.valueOf(pValue) == null`, which never fires (the
/// method throws instead of returning null) — the `NumberFormatException`
/// lands in the surrounding `catch` and prints the usage line. The rates are
/// `float`s in Java, so the value is kept at `float` precision; the message
/// echoes the text typed.
pub(super) fn admin_setconfig(world: &mut World, client_id: u32, full: &str) {
    let mut st = full.split_whitespace().skip(1);
    let parsed = match (st.next(), st.next()) {
        (Some(name), Some(raw)) => super::editchar::java_parse_double(raw)
            .map(|v| (name.to_string(), raw.to_string(), f64::from(v as f32))),
        _ => None,
    };
    match parsed {
        Some((name, raw, value)) => {
            match name.as_str() {
                "RateXp" => world.cfg.rates.rate_xp = value,
                "RateSp" => world.cfg.rates.rate_sp = value,
                "RateDropSpoil" => world.cfg.rates.spoil_drop_chance_multiplier = value,
                _ => {}
            }
            send_sys_message(
                world,
                client_id,
                &format!("Config parameter {name} set to {raw}"),
            );
        }
        None => send_sys_message(world, client_id, "Usage: //setconfig <parameter> <value>"),
    }
    // Java's `finally`: the panel is re-shown whatever happened.
    admin_config_server(world, client_id);
}

/// `AdminAdmin`'s `//checkolympiad` page (`showOlympiadInfo`): the server
/// time, the period end and the next weekly change with the time left to
/// each, the competition state with Start/End buttons, and the minimum
/// participant counts with a form posting to `//olympiad_participants`.
///
/// The time-left strings are `TimeUtil.formatDuration` with Java's two
/// `replaceAll(",? \\d+ seconds?")` passes, which need a space before the
/// number: a lone `30 seconds` or `0 milliseconds` (an end already passed)
/// survives them.
pub(super) fn show_olympiad_info(world: &World, client_id: u32) {
    let now = commons::util::now_millis();
    let o = &world.olympiad;
    let olympiad_end_millis = o.olympiad_end - now;
    let weekly_change_millis = if o.next_weekly_change > now {
        o.next_weekly_change - now
    } else {
        10
    };
    let date = super::moderation::format_expiration;
    let time_left = |ms: i64| {
        let s = helpers::format_duration(ms);
        let s = SECONDS_RE.replace_all(&s, "");
        MILLIS_RE.replace_all(&s, "").into_owned()
    };
    let in_comp = o.in_comp_period;
    let comp_time = if in_comp {
        o.comp_end_ms
    } else {
        o.comp_start_ms
    };
    let cfg = &world.cfg.olympiad;
    let mut sb = String::new();
    sb.push_str("<html><title>Olympiad Period</title><body>");
    sb.push_str("<center><table width=280>");
    sb.push_str("<tr><td width=60><button value=\"Main\" action=\"bypass admin_admin\" width=60 height=15 back=\"sek.cbui94\" fore=\"sek.cbui92\"></td>");
    sb.push_str("<td width=150><center>Olympiad Info</center></td>");
    sb.push_str("<td width=60><button value=\"Back\" action=\"bypass admin_admin2\" width=60 height=15 back=\"sek.cbui94\" fore=\"sek.cbui92\"></td></tr>");
    sb.push_str("</table></center><br>");
    sb.push_str("<center><table width=280 bgcolor=\"000000\">");
    sb.push_str("<tr><td width=120>Current Time:</td><td width=140><font color=\"LEVEL\">");
    sb.push_str(&date(now));
    sb.push_str("</font></td></tr></table></center><br><br>");
    sb.push_str("<center><table width=280 bgcolor=\"000000\">");
    sb.push_str("<tr><td width=120>Olympiad Period Ends:</td><td width=120><font color=\"LEVEL\">");
    sb.push_str(&date(now + olympiad_end_millis));
    sb.push_str("</font></td></tr>");
    sb.push_str("<tr><td width=120>Time Left:</td><td width=120><font color=\"LEVEL\">");
    sb.push_str(&time_left(olympiad_end_millis));
    sb.push_str("</font></td></tr></table></center><br>");
    sb.push_str("<center><table width=280 bgcolor=\"000000\">");
    sb.push_str("<tr><td width=120>Next Weekly Change:</td><td width=120><font color=\"LEVEL\">");
    sb.push_str(&date(now + weekly_change_millis));
    sb.push_str("</font></td></tr>");
    sb.push_str("<tr><td width=120>Time Left:</td><td width=120><font color=\"LEVEL\">");
    sb.push_str(&time_left(weekly_change_millis));
    sb.push_str("</font></td></tr></table></center><br>");
    sb.push_str("<center><table width=280 bgcolor=\"000000\">");
    sb.push_str("<tr><td width=120>Competition:</td><td width=140>");
    sb.push_str(if in_comp {
        "<font color=\"00FF00\">Running"
    } else if o.period != 0 {
        "<font color=\"FF0000\">Validation period"
    } else {
        "<font color=\"LEVEL\">Not running"
    });
    sb.push_str("</font></td></tr>");
    sb.push_str("<tr><td width=120>");
    sb.push_str(if in_comp { "Ends:" } else { "Next Start:" });
    sb.push_str("</td><td width=140><font color=\"LEVEL\">");
    sb.push_str(&if comp_time > 0 {
        date(comp_time)
    } else {
        "-".to_string()
    });
    sb.push_str("</font></td></tr></table>");
    sb.push_str("<table width=280><tr>");
    sb.push_str("<td><button value=\"Start Now\" action=\"bypass admin_olympiad_start\" width=130 height=21 back=\"L2UI_CT1.Button_DF_Down\" fore=\"L2UI_CT1.Button_DF\"></td>");
    sb.push_str("<td><button value=\"End Now\" action=\"bypass admin_olympiad_stop\" width=130 height=21 back=\"L2UI_CT1.Button_DF_Down\" fore=\"L2UI_CT1.Button_DF\"></td>");
    sb.push_str("</tr></table></center><br>");
    sb.push_str("<center><table width=280 bgcolor=\"000000\">");
    sb.push_str("<tr><td width=280 colspan=3>Minimum participants to start matches:</td></tr>");
    sb.push_str("<tr><td width=120>Class based:</td><td width=60><font color=\"LEVEL\">");
    sb.push_str(&cfg.classed_participants.to_string());
    sb.push_str(
        "</font></td><td width=100><edit var=\"classed\" width=60 type=number length=3></td></tr>",
    );
    sb.push_str("<tr><td width=120>Non class based:</td><td width=60><font color=\"LEVEL\">");
    sb.push_str(&cfg.nonclassed_participants.to_string());
    sb.push_str("</font></td><td width=100><edit var=\"nonclassed\" width=60 type=number length=3></td></tr>");
    sb.push_str("</table>");
    sb.push_str("<button value=\"Set\" action=\"bypass admin_olympiad_participants $classed $nonclassed\" width=130 height=21 back=\"L2UI_CT1.Button_DF_Down\" fore=\"L2UI_CT1.Button_DF\">");
    sb.push_str("<font color=\"808080\">Until restart. Minimum is 2.</font></center><br>");
    sb.push_str("</body></html>");
    helpers::send_to_client(world, client_id, server_packets::npc_html_message(0, &sb));
}

static SECONDS_RE: std::sync::LazyLock<regex::Regex> =
    std::sync::LazyLock::new(|| regex::Regex::new(r",? \d+ seconds?").expect("valid regex"));
static MILLIS_RE: std::sync::LazyLock<regex::Regex> =
    std::sync::LazyLock::new(|| regex::Regex::new(r",? \d+ milliseconds?").expect("valid regex"));

/// `//olympiad_start` / `//olympiad_stop` — exact `equals` in Java, so any
/// trailing text makes them do nothing. Both re-show the info page.
pub(super) fn admin_olympiad_start_stop(
    world: &mut World,
    client_id: u32,
    full: &str,
    start: bool,
) {
    if start {
        if full != "admin_olympiad_start" {
            return;
        }
        let ok = crate::game_loop::olympiad::start_competition_now(world);
        send_sys_message(
            world,
            client_id,
            if ok {
                "Olympiad competition started."
            } else {
                "Olympiad competition cannot be started (already running, disabled or validation period)."
            },
        );
    } else {
        if full != "admin_olympiad_stop" {
            return;
        }
        let ok = crate::game_loop::olympiad::end_competition_now(world);
        send_sys_message(
            world,
            client_id,
            if ok {
                "Olympiad competition ended. Games in progress will finish first."
            } else {
                "Olympiad competition is not running."
            },
        );
    }
    show_olympiad_info(world, client_id);
}

/// `//olympiad_participants <class based> <non class based>` — the minimum
/// registrants a match-making sweep needs, until restart.
pub(super) fn admin_olympiad_participants(world: &mut World, client_id: u32, full: &str) {
    let mut st = full.split_whitespace().skip(1);
    let parsed = st.next().and_then(|t| t.parse::<i32>().ok()).and_then(|c| {
        st.next()
            .and_then(|t| t.parse::<i32>().ok())
            .map(|n| (c, n))
    });
    match parsed {
        Some((c, n)) if c < 2 || n < 2 => {
            send_sys_message(world, client_id, "Minimum participants must be 2 or more.")
        }
        Some((c, n)) => {
            world.cfg.olympiad.classed_participants = c as usize;
            world.cfg.olympiad.nonclassed_participants = n as usize;
            send_sys_message(
                world,
                client_id,
                &format!(
                    "Olympiad minimum participants set to {c} (class based) and {n} (non class based)."
                ),
            );
        }
        None => send_sys_message(
            world,
            client_id,
            "Usage: //olympiad_participants <class based> <non class based>",
        ),
    }
    show_olympiad_info(world, client_id);
}

/// `AdminTest`'s `//skill_test <id>` — play a skill's cast animation, from the
/// **targeted** creature if there is one and from the GM otherwise, aimed at
/// the GM either way. A builder's eyeball on what a skill looks like.
///
/// Two things about Java's version are ported as written:
///
/// * it only ever **animates**. The handler picks between `MagicSkillUse` and
///   `doCast` on `command.startsWith("admin_skill_test")` — inside the branch
///   that already matched that prefix — so the `doCast` arm is unreachable and
///   the skill is never actually cast.
/// * the packet carries the skill's hit time but not its reuse delay, which
///   Java also writes (the port's raw `MagicSkillUse` writer sends 0);
/// * with **no target** it answers with the usage line: `activeChar.getTarget()`
///   is null, `target.isCreature()` throws, and the surrounding `catch` prints
///   `Command format is //skill_test <ID>`.
pub(super) fn admin_skill_test(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    let usage = "Command format is //skill_test <ID>";
    let target = target::current(world, object_id);
    let (Some(skill_id), Some(target_oid)) = (helpers::nth_arg::<i32>(args, 0), target) else {
        send_sys_message(world, client_id, usage);
        return;
    };
    // Java's `target.isCreature() ? target : activeChar` — a targeted *item*
    // or door falls back to the GM as the animation's source.
    let caster_oid = if helpers::is_playable(world, target_oid)
        || crate::game_loop::combat::is_npc_oid(target_oid)
    {
        target_oid
    } else {
        object_id
    };
    // An unknown skill id does nothing (Java's `if (skill != null)`).
    let Some(skill) = skills::skill_by_id(world, skill_id, 1) else {
        return;
    };
    let (Some(caster_pos), Some(gm_pos)) = (
        maybe_position(world, caster_oid),
        maybe_position(world, object_id),
    ) else {
        return;
    };
    // `caster.setTarget(activeChar)` before the broadcast: the animation's
    // source looks at the GM. `Creature.setTarget` is a plain assignment for
    // an NPC and the broadcasting override for a player, so the GM-as-caster
    // case goes through the player path.
    if caster_oid == object_id {
        target::set_target(world, client_id, object_id, Some(object_id));
    } else {
        world.objects.add_components(
            &caster_oid,
            crate::model::components::combat::TargetRef(Some(object_id)),
        );
    }
    let pkt = server_packets::magic_skill_use_raw(
        (caster_oid, caster_pos.x, caster_pos.y, caster_pos.z),
        (object_id, gm_pos.x, gm_pos.y, gm_pos.z),
        skill_id,
        1,
        skill.hit_time,
    );
    broadcast::broadcast_including_self(world, caster_oid, &pkt);
}

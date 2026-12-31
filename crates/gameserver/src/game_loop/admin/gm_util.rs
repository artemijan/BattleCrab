//! GM utility, comms and session commands — `AdminAdmin` (GM list, diet,
//! world chat, trade refusal, `//checkolympiad`, the live-rates panel),
//! `AdminOnline`, `AdminTargetSay`, `AdminMessages`, `AdminHtml`,
//! `AdminDebug`, `AdminTest`, `AdminReload` and `AdminFakePlayers`. Round 18 compared the
//! `AdminAdmin`/`Online`/`TargetSay`/`Messages`/`Html`/`Test`/`Reload` parts
//! against Java.

use crate::game_loop::combat::target;
use crate::game_loop::helpers::{send_message, send_sm_bare_to_client};
use crate::game_loop::net::broadcast;
use crate::game_loop::space::position::maybe_position;
use crate::game_loop::world::World;
use crate::game_loop::{helpers, npc, skills};
use data::model::Player;
use data::model::components::player::AdminFlags;
use data::model::npc::Npc;
use network::server_packets::{self, sm_ids};
use std::fmt::Write as _;

/// `AdminAdmin`'s `//gmliston` / `//gmlistoff` — register/unregister from the
/// GM list. Both are **message-only in Java too**: neither calls `showGm` or
/// `hideGm` (which have no callers at all), so the `hidden` flag stays whatever
/// enter-world set it to. The list itself is served by the `/gmlist` packet —
/// see [`super::handle_request_gm_list`].
pub(super) fn admin_gmlist(world: &mut World, client_id: u32, on: bool) {
    send_message(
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

/// `AdminFakePlayers`' `//fakechat <player> <fpc> <message>`: the fake
/// player whispers the message to `player` (`FakePlayerChatManager.
/// sendChat`). `MasterHandler` registers the command whatever
/// `EnableFakePlayers` says; with the system off (this dist) `FakePlayerData`
/// holds no names, so every well-formed line ends at "Fake player not found."
pub(super) fn admin_fakechat(world: &mut World, client_id: u32, full: &str) {
    // `command.substring(15)`: Java throws on a bare `//fakechat` (14
    // characters) and reports the exception (J, fixed: the usage line).
    let tail = full.get(15..).unwrap_or("");
    // Java `split(" ")`: empty words kept, trailing ones dropped.
    let mut words: Vec<&str> = tail.split(' ').collect();
    while words.len() > 1 && words.last() == Some(&"") {
        words.pop();
    }
    if words.len() < 3 {
        send_message(
            world,
            client_id,
            "Usage: //fakechat playername fpcname message",
        );
        return;
    }
    let Some((_, player)) = crate::game_loop::party::find_player_by_name(world, words[0]) else {
        send_message(world, client_id, "Player not found.");
        return;
    };
    let Some(fpc_name) = world
        .data
        .npc_data
        .fake_player_proper_name(words[1])
        .map(str::to_string)
    else {
        send_message(world, client_id, "Fake player not found.");
        return;
    };
    let message = spaced(&words[2..]);
    crate::game_loop::npc::fake_player::send_chat(world, player, &fpc_name, &message);
    send_message(world, client_id, "Your message has been sent.");
}

/// The words, each followed by a space, the last one too, as Java appends them.
fn spaced(words: &[&str]) -> String {
    words.iter().flat_map(|word| [*word, " "]).collect()
}

/// `AdminAdmin`'s `//diet [on|off]` — weight-overload immunity
/// (`AdminFlags.diet`), honoured by `weight::penalty_level` and
/// `weight::is_overloaded`. Anything but `on`/`off` toggles; the overload is
/// re-evaluated and `gm_menu.htm` comes back either way.
///
/// **J, fixed:** Java reads a *second* token for the `off` test, so
/// `//diet off` threw and fell into the toggle — off turned diet *on* when it
/// was off. `off` here always turns it off.
pub(super) fn admin_diet(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    let mut flags = world
        .objects
        .get_component::<AdminFlags>(&object_id)
        .copied()
        .unwrap_or_default();
    flags.diet = match args.first() {
        Some(a) if a.eq_ignore_ascii_case("on") => true,
        Some(a) if a.eq_ignore_ascii_case("off") => false,
        _ => !flags.diet,
    };
    world.objects.add_components(&object_id, flags);
    send_message(
        world,
        client_id,
        if flags.diet {
            "Diet mode on."
        } else {
            "Diet mode off."
        },
    );
    crate::game_loop::stats::weight::refresh_weight_penalty(world, object_id);
    super::menu::show_admin_html(world, client_id, "gm_menu.htm");
}

/// `AdminAdmin`'s `//worldchat shout|see|set` — speak on the world channel
/// as the GM (to everyone who does not block him, no quota), read or set the
/// targeted player's used count; anything else lists the three forms.
pub(super) fn admin_worldchat(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    use crate::game_loop::social::chat;
    match args.first().copied().unwrap_or("") {
        "shout" => {
            let text = spaced(&args[1..]);
            let name = helpers::player_name_or_empty(world, object_id);
            let say = server_packets::creature_say(
                object_id,
                data::enums::ChatType::World,
                &name,
                &text,
                None,
            );
            for listener in world.in_game_player_oids().collect::<Vec<_>>() {
                if chat::block_list::is_not_blocked(world, listener, object_id) {
                    helpers::send_to_player(world, listener, say.clone());
                    chat::snoop::mirror_say(world, listener, &say);
                }
            }
        }
        sub @ ("see" | "set") => {
            let Some(target) = target::current_player(world, object_id) else {
                send_sm_bare_to_client(world, client_id, sm_ids::THAT_IS_AN_INCORRECT_TARGET);
                return;
            };
            let min = world.cfg.general.world_chat_min_level;
            let (name, level) = world
                .objects
                .get_component::<Player>(&target)
                .map_or_default(|p| (p.name.clone(), p.level));
            if level < min {
                send_message(
                    world,
                    client_id,
                    &format!("Your target's level is below the minimum: {min}"),
                );
                return;
            }
            let points = chat::channels::world_chat_points(world, target);
            if sub == "see" {
                let used = helpers::player_var_int(
                    world,
                    target,
                    data::model::components::player::WORLD_CHAT_USED,
                    0,
                );
                send_message(
                    world,
                    client_id,
                    &format!(
                        "{name}: has used world chat {used} times out of maximum {points} times."
                    ),
                );
                return;
            }
            let Some(value) = args
                .get(1)
                .filter(|v| !v.is_empty() && v.chars().all(|c| c.is_ascii_digit()))
                .and_then(|v| v.parse::<i32>().ok().map(|n| (*v, n)))
            else {
                send_message(
                    world,
                    client_id,
                    "Incorrect syntax, use: //worldchat set <times used>",
                );
                return;
            };
            // Java prints the *maximum* as the "from" value.
            send_message(
                world,
                client_id,
                &format!("{name}: times used changed from {points} to {}", value.0),
            );
            helpers::set_player_var_int(
                world,
                target,
                data::model::components::player::WORLD_CHAT_USED,
                value.1,
            );
            if world.cfg.general.world_chat_enabled {
                let left = chat::channels::world_chat_points_left(world, target);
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
                send_message(world, client_id, line);
            }
        }
    }
}

/// `AdminOnline`'s `//online` — Java's ten-line report over every player
/// object, offline shops included.
pub(super) fn admin_online(world: &mut World, client_id: u32) {
    use crate::game_loop::space::zones::has_zone_flag;
    use data::zone_data::ZoneKind;

    let mut ips = rustc_hash::FxHashSet::default();
    let (mut total, mut online, mut offline) = (0, 0, 0);
    let (mut peace, mut not_peace, mut instanced, mut combat) = (0, 0, 0, 0);
    for oid in super::editchar::find::online_players(world) {
        total += 1;
        if let Some(addr) = helpers::client_for_player(world, oid)
            .and_then(|cid| world.clients.get(&cid))
            .map(|cs| cs.addr().ip())
        {
            ips.insert(addr);
        }
        if crate::game_loop::commerce::offline_trade::is_offline_trader(world, oid) {
            offline += 1;
        } else {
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
        let flagged = world
            .objects
            .get_component::<data::model::components::combat::PvpState>(&oid)
            .is_some_and(|s| s.flag > 0);
        if crate::game_loop::combat::has_attack_stance(world, oid)
            || flagged
            || has_zone_flag(world, oid, ZoneKind::Pvp)
            || has_zone_flag(world, oid, ZoneKind::Siege)
        {
            combat += 1;
        }
    }
    let lines = [
        "Online Player Report".to_string(),
        format!("Total count: {total}"),
        format!("Total online: {online}"),
        format!("Total offline: {offline}"),
        format!("Max connected: {}", world.max_connected),
        format!("Unique IPs: {}", ips.len()),
        format!("In peace zone: {peace}"),
        format!("Not in peace zone: {not_peace}"),
        format!("In instances: {instanced}"),
        format!("In combat: {combat}"),
    ];
    for line in lines {
        send_message(world, client_id, &line);
    }
}

/// Java's once-a-second `World.MAX_CONNECTED_COUNT` update (`SystemPanel`'s
/// timer): the peak of `World.getPlayers().size()` — offline shops included.
/// J, fixed: Java runs it only with the GUI panel up, so a headless server
/// reads 0; the port samples it always.
pub(crate) fn sample_max_connected(world: &mut World) {
    let count = world.in_game_player_oids().count() + world.offline_traders.len();
    if count > world.max_connected {
        world.max_connected = count;
        if count > 1 {
            tracing::info!("New maximum connected count of {count}!");
        }
    }
}

/// `AdminTargetSay`'s `//targetsay <text>` (`substring(16)`, spaces kept) —
/// the targeted creature says it (`GENERAL` for a player, `NPC_GENERAL` for
/// anything else). A static object or non-creature is `INVALID_TARGET`; no
/// target at all, or no text, is the usage line (Java's caught exceptions).
pub(super) fn admin_targetsay(world: &mut World, client_id: u32, object_id: i32, full: &str) {
    use data::model::components::space::RegionCell;

    let usage = "Usage: //targetsay <text>";
    let Some(target) = target::current(world, object_id) else {
        send_message(world, client_id, usage);
        return;
    };
    let (name, chat_type) = if let Some(p) = world.objects.get_component::<Player>(&target) {
        (p.name.clone(), data::enums::ChatType::General)
    } else if world.objects.has_component::<Npc>(&target)
        && world
            .objects
            .has_component::<data::model::components::stats::Vitals>(&target)
    {
        (
            npc::npc_name_or_empty(world, target),
            data::enums::ChatType::NpcGeneral,
        )
    } else {
        send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
        return;
    };
    let Some(text) = full.get(16..) else {
        send_message(world, client_id, usage);
        return;
    };
    let say = server_packets::creature_say(target, chat_type, &name, text, None);
    broadcast::broadcast_including_self(world, target, &say);
    // `runImpl` on each receiver: the speaker and the onlookers.
    if let Some(&RegionCell(region)) = world.objects.get_component::<RegionCell>(&target) {
        let inst = helpers::instance_of(world, target);
        let receivers: Vec<i32> = world
            .players_visible_from(region)
            .filter(|&o| o == target || helpers::instance_of(world, o) == inst)
            .collect();
        for receiver in receivers {
            crate::game_loop::social::chat::snoop::mirror_say(world, receiver, &say);
        }
    }
}

/// `AdminMessages`' `//msg <id>` (`substring(10).trim()`) — the raw
/// `SystemMessage(id)` to the GM.
pub(super) fn admin_msg(world: &mut World, client_id: u32, full: &str) {
    let Some(id) = full.get(10..).and_then(|s| s.trim().parse::<i16>().ok()) else {
        send_message(world, client_id, "Command format: //msg <SYSTEM_MSG_ID>");
        return;
    };
    send_sm_bare_to_client(world, client_id, id);
}

/// `AdminMessages`' `//msgx <id> [item:Id] [skill:Id] [npc:Id] [zone:x,y,z]
/// [castle:Id] [str:'text']` — a system message with typed parameters. At
/// least one parameter is required (Java: `tokens.length <= 2` is the usage
/// line). A malformed parameter reports "Exception: …" and is skipped.
pub(super) fn admin_msgx(world: &mut World, client_id: u32, full: &str) {
    use network::server_packets::SmParam;
    let tokens: Vec<&str> = full.split(' ').collect();
    let Some(id) = tokens
        .get(1)
        .filter(|t| tokens.len() > 2 && !t.is_empty() && t.chars().all(|c| c.is_ascii_digit()))
        .and_then(|t| t.parse::<i16>().ok())
    else {
        send_message(
            world,
            client_id,
            "Command format: //msgx <SYSTEM_MSG_ID> [item:Id] [skill:Id] [npc:Id] [zone:x,y,x] [castle:Id] [str:'text']",
        );
        return;
    };
    let mut params = Vec::new();
    let mut last_pos: Option<usize> = None;
    for val in &tokens[2..] {
        let int = |s: &str| s.parse::<i32>().map_err(|e| e.to_string());
        let param = if let Some(v) = val.strip_prefix("item:") {
            int(v).map(SmParam::ItemName)
        } else if let Some(v) = val.strip_prefix("skill:") {
            int(v).map(|id| SmParam::SkillName {
                id,
                level: 1,
                sub_level: 0,
            })
        } else if let Some(v) = val.strip_prefix("npc:") {
            int(v).map(SmParam::NpcName)
        } else if let Some(v) = val.strip_prefix("zone:") {
            let parts: Vec<&str> = v.split(',').collect();
            match parts.as_slice() {
                [x, .., z] if parts.len() >= 3 => {
                    let y = parts[1];
                    (|| {
                        Ok(SmParam::ZoneName {
                            x: int(x)?,
                            y: int(y)?,
                            z: int(z)?,
                        })
                    })()
                }
                _ => Err("bad zone".to_string()),
            }
        } else if let Some(v) = val.strip_prefix("castle:") {
            int(v).map(SmParam::CastleName)
        } else if val.starts_with("str:") {
            // Java's quote scan over the whole command line.
            let from = last_pos.map_or(1, |p| p + 1);
            match full[from.min(full.len())..].find('\'').map(|i| i + from) {
                Some(pos) => match full[pos + 1..].find('\'').map(|i| i + pos + 1) {
                    Some(end) => {
                        last_pos = Some(end);
                        Ok(SmParam::Text(full[pos + 1..end].to_string()))
                    }
                    None => Err("unterminated string".to_string()),
                },
                None => Err("missing quote".to_string()),
            }
        } else {
            continue;
        };
        match param {
            Ok(p) => params.push(p),
            Err(e) => send_message(world, client_id, &format!("Exception: {e}")),
        }
    }
    helpers::send_sm_to_client(world, client_id, id, &params);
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

/// `AdminHtml`'s `//html <path>` — an admin page by path under
/// `data/html/admin/`.
pub(super) fn admin_html(world: &mut World, client_id: u32, args: &[&str]) {
    let Some(path) = args.first() else {
        send_message(world, client_id, "Usage: //html path");
        return;
    };
    super::menu::show_admin_html(world, client_id, path);
}

/// `AdminHtml`'s `//loadhtml <path>` — a page by path under the datapack
/// root, read from disk past the cache (Java `HtmCache.loadFile`); a missing
/// file is Java's "My text is missing" page, and so is one that is no page.
pub(super) fn admin_loadhtml(world: &mut World, client_id: u32, args: &[&str]) {
    let Some(path) = args.first() else {
        send_message(world, client_id, "Usage: //loadhtml path");
        return;
    };
    let file = format!("{}{path}", world.data.root);
    let content = data::htm_cache::read_htm_from_disk(&file)
        .unwrap_or_else(|| format!("<html><body>My text is missing:<br>{path}</body></html>"));
    super::menu::send_admin_html_content(world, client_id, &content);
}

/// Port of `AdminDebug` — `//debug [packets|doors|geodata|movement] [on|off]
/// [menu]`. Bare `//debug` opens the four-toggle Debug panel (`debug.htm`,
/// its `%…_status%` tokens filled from live state — Java `showMenu`; the old
/// port routed this to a chat-text stat dump, so the panel was unreachable).
/// The packets toggle drives `World::debug_packets` (Java flips
/// `Config.DEBUG_*_PACKETS` for console packet logging); the
/// doors/geodata/movement visualizers (Java `setDoorDebugging`/
/// `setGeodataDebugging`/`setMovementDebugging` per-player draw tasks) run
/// through `admin::debug_draw` over `ExServerPrimitive`, landed since.
///
/// Java lower-cases the whole line, and a value token is "on" or anything else
/// (off): `st.nextToken().equals("on")`.
pub(super) fn admin_debug(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    let args: Vec<String> = args.iter().map(|a| a.to_lowercase()).collect();
    let Some(sub) = args.first().map(String::as_str) else {
        return show_debug_menu(world, client_id, object_id);
    };
    // The htm buttons send e.g. `admin_debug packets on menu` — the trailing
    // literal re-renders the panel (Java `command.contains("menu")`).
    let menu = args.iter().any(|a| a.contains("menu"));
    let value = args.get(1).map(|v| v == "on");
    match sub {
        "packet" | "packets" => {
            // Bare `//debug packets` toggles (Java's no-token branch).
            let on = value.unwrap_or(!world.debug_packets);
            world.debug_packets = on;
            send_message(
                world,
                client_id,
                &format!(
                    "Packet debugging on console is {}.",
                    if on { "enabled" } else { "disabled" }
                ),
            );
            if menu {
                show_debug_menu(world, client_id, object_id);
            }
        }
        "door" | "doors" | "geo" | "geodata" | "move" | "movement" | "path" | "pathfind" => {
            let kind = match sub {
                "door" | "doors" => "doors",
                "geo" | "geodata" => "geodata",
                _ => "movement",
            };
            let (doors, geo, movement) = super::debug_draw::flags(world, object_id);
            let current = match kind {
                "doors" => doors,
                "geodata" => geo,
                _ => movement,
            };
            let on = value.unwrap_or(!current);
            super::debug_draw::set_debug(world, client_id, object_id, kind, on);
            if menu {
                show_debug_menu(world, client_id, object_id);
            }
        }
        _ => send_message(world, client_id, "Usage: //debug <parameter> <value>"),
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
    super::menu::show_admin_html_replace(
        world,
        client_id,
        "debug.htm",
        &[
            ("packets_status", packets_status.to_string()),
            ("packets", packets_cmd),
            ("doors_status", doors_status.to_string()),
            ("doors", doors_cmd),
            ("geodata_status", geo_status.to_string()),
            ("geodata", geo_cmd),
            ("movement_status", move_status.to_string()),
            ("movement", move_cmd),
        ],
    );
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

// ---------------------------------------------------------------------------
// Tail polish: tradeoff, quest_info, clanhall, reload,
// switch_gm_buffs
// ---------------------------------------------------------------------------

/// `AdminAdmin`'s `//tradeoff [on|off]` (`substring(15)`): `on`/`off` set
/// trade refusal, no argument toggles it, any other word changes nothing;
/// `gm_menu.htm` follows.
pub(super) fn admin_tradeoff(world: &mut World, client_id: u32, object_id: i32, full: &str) {
    let current = world
        .objects
        .get_component::<Player>(&object_id)
        .is_some_and(|p| p.trade_refusal);
    let next = match full.get(15..) {
        None => Some(!current),
        Some(m) if m.eq_ignore_ascii_case("on") => Some(true),
        Some(m) if m.eq_ignore_ascii_case("off") => Some(false),
        Some(_) => None,
    };
    if let Some(on) = next {
        if let Some(p) = world.objects.get_component_mut::<Player>(&object_id) {
            p.trade_refusal = on;
        }
        send_message(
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
        send_message(world, client_id, "Get a target first.");
        return;
    };
    // Java's gate is `isCreature()` — an NPC or a player, not a door/item.
    let npc_id = npc::npc_id_of(world, target);
    if npc_id.is_none() && !world.objects.has_component::<Player>(&target) {
        send_message(world, client_id, "Invalid Target.");
        return;
    }
    // A player target has no quest *listeners* in this port (quest state lives
    // on the player, hooks live on NPCs), so the list is empty — as in Java,
    // where a player carries listeners only in exotic cases.
    let mut rows = String::new();
    if let Some(npc_id) = npc_id {
        for name in world.quests.clone().scripts_for_npc(npc_id) {
            let _ = write!(
                rows,
                "<tr><td colspan=\"4\"><font color=\"LEVEL\">\
                 <a action=\"bypass -h admin_quest_info {name}\">{name}</a></font></td></tr>"
            );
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

/// `AdminQuest`'s `//quest_info <name>` — one script's id, path, listener
/// types, NPCs and quest items on `npc-quests.htm`, under its Reload / name /
/// Unload links.
///
/// Round 21: a bare `//quest_info` listed every script (Java: nothing — its
/// test is `startsWith("admin_quest_info ")`), and a named one opened a
/// port-made page with a different not-found line. The listener types are
/// the `EventType`s of the hooks the script registers, in Java's
/// registration order (`quest.getListeners()` is a `PriorityBlockingQueue`
/// of equal-priority listeners, which iterates in insertion order): the
/// generated [`listener_order`](crate::game_loop::quests::java_listener_order)
/// table carries that order for every script where it differs from the
/// fixed one below. The Timers rows list the script's live
/// `startQuestTimer` timers (`quest.getQuestTimers()`).
pub(super) fn admin_quest_info(world: &mut World, client_id: u32, args: &[&str]) {
    if args.is_empty() {
        return;
    }
    let quest_name = args.join(" ");
    let Some(quest) = world.quests.by_name(&quest_name) else {
        send_message(
            world,
            client_id,
            &format!("Couldn't find quest or script with name {quest_name} !"),
        );
        return;
    };
    let npc_listeners = crate::game_loop::quests::npc_listeners(quest.as_ref());
    let other_listeners: [(&str, &[i32]); 5] = [
        ("ON_CREATURE_ZONE_ENTER", quest.enter_zone_ids()),
        ("ON_CREATURE_ZONE_EXIT", quest.exit_zone_ids()),
        ("ON_INSTANCE_ENTER", quest.instance_templates()),
        ("ON_INSTANCE_LEAVE", quest.instance_templates()),
        ("ON_ITEM_TALK", quest.item_talk_items()),
    ];
    let mut registered: Vec<(&str, &[i32])> = npc_listeners
        .iter()
        .chain(other_listeners.iter())
        .filter(|(_, ids)| !ids.is_empty())
        .copied()
        .collect();
    // Java's first-registration order; a type the table does not name keeps
    // its fixed place after the named ones (stable sort).
    if let Some(order) =
        crate::game_loop::quests::java_listener_order(quest.html_dir(), quest.name())
    {
        registered.sort_by_key(|(ty, _)| order.iter().position(|o| o == ty).unwrap_or(usize::MAX));
    }
    // Java's one `counter` runs through the three lists, reset only where a
    // list is cut short.
    let mut counter = 0;
    let mut types: Vec<&str> = Vec::new();
    for (ty, _) in &registered {
        types.push(ty);
        counter += 1;
        if counter > 10 {
            counter = 0;
            break;
        }
    }
    let npc_ids: std::collections::BTreeSet<i32> = npc_listeners
        .iter()
        .flat_map(|(_, ids)| ids.iter().copied())
        .collect();
    let mut npcs: Vec<String> = Vec::new();
    for id in &npc_ids {
        npcs.push(id.to_string());
        counter += 1;
        if counter > 50 {
            counter = 0;
            break;
        }
    }
    let events = if types.is_empty() {
        String::new()
    } else {
        format!("{}: {}", types.len(), types.join(", "))
    };
    let npcs = if npcs.is_empty() {
        String::new()
    } else {
        format!("{}: {}", npc_ids.len(), npcs.join(", "))
    };
    // `getRegisteredItemIds()` is null for a script that registers none.
    let quest_items = quest.quest_items();
    let items = if quest_items.is_empty() {
        String::new()
    } else {
        let mut listed: Vec<String> = Vec::new();
        for id in quest_items {
            listed.push(id.to_string());
            counter += 1;
            if counter > 20 {
                counter = 0;
                break;
            }
        }
        format!("{}:{}", quest_items.len(), listed.join(", "))
    };
    let row = |label: &str, value: &str| {
        format!(
            "<tr><td colspan=\"4\"><table width=270 border=0 bgcolor=131210><tr><td width=270>\
             <font color=\"LEVEL\">{label}:</font> <font color=00FF00>{value}</font></td></tr>\
             </table></td></tr>"
        )
    };
    let name = quest.name();
    let mut sb = row("ID", &quest.id().to_string());
    sb.push_str(&row("Name", name));
    sb.push_str(&row("Path", quest.html_dir()));
    sb.push_str(&row("Events", &events));
    if !npcs.is_empty() {
        sb.push_str(&row("NPCs", &npcs));
    }
    if !items.is_empty() {
        sb.push_str(&row("Items", &items));
    }
    // `quest.getQuestTimers()`: each name's timers, the 11th row and on cut
    // per name once the running counter passes 10 (Java breaks only the
    // inner loop).
    let mut timers = String::new();
    for list in quest_timer_rows(world, name) {
        for (timer, npc) in list {
            timers.push_str(&row(
                &timer.name,
                &format!(
                    "Active: true Repeatable: false Player: {} Npc: {npc}",
                    timer.player
                ),
            ));
            counter += 1;
            if counter > 10 {
                break;
            }
        }
    }
    if !timers.is_empty() {
        sb.push_str(&row("Timers", ""));
        sb.push_str(&timers);
    }
    let header = format!(
        "<table><tr><td width=\"50\" align=\"left\"><a action=\"bypass -h admin_quest_reload {name}\">Reload</a></td> \
         <td width=\"150\"  align=\"center\"><a action=\"bypass -h admin_quest_info {name}\">{name}</a></td> \
         <td width=\"50\" align=\"right\"><a action=\"bypass -h admin_script_unload {name}\">Unload</a></td></tr></table>"
    );
    super::menu::show_admin_html_replace(
        world,
        client_id,
        "npc-quests.htm",
        &[("quests", sb), ("questName", header)],
    );
}

/// One live `QuestTimer` as `//quest_info` prints it: `toString()` (the
/// name) and `getPlayer()` (`Player:<name>[<id>]`).
struct TimerRow {
    name: String,
    player: String,
    seq: u64,
}

/// The script's pending `startQuestTimer` timers, grouped by name in Java's
/// `FxHashMap<String, List<QuestTimer>>` iteration order (bucket order of
/// `String.hashCode` at the map's capacity; same-bucket names by name), each
/// name's timers in start order. Each row carries `getNpc()`'s
/// `toString()` — `<Class>:<name>(<id>)[<object id>]`, `null` for none.
/// Only one quest's timers are walked, on a GM command.
fn quest_timer_rows(world: &mut World, quest: &str) -> Vec<Vec<(TimerRow, String)>> {
    let found: Vec<(i32, String, u64, i32)> = world
        .quest_timers
        .of_quest(quest)
        .map(|(name, npc, player, seq)| (player, name.to_string(), seq, npc))
        .collect();
    let mut by_name: std::collections::BTreeMap<String, Vec<(TimerRow, String)>> =
        std::collections::BTreeMap::new();
    for (player, name, seq, npc) in found {
        // A timer bound to an NPC that has left the world was stopped with it.
        if npc != 0 && !world.objects.contains_id(&npc) {
            continue;
        }
        let npc_text = if npc == 0 {
            "null".to_string()
        } else {
            let class =
                npc::npc_template(world, npc).map_or(String::new(), |t| t.type_name.clone());
            let id = npc::npc_id_of(world, npc).unwrap_or(0);
            format!(
                "{class}:{}({id})[{npc}]",
                npc::npc_name_or_empty(world, npc)
            )
        };
        by_name.entry(name.clone()).or_default().push((
            TimerRow {
                name,
                // `getPlayer()`: `null` for a player-less timer.
                player: if player == 0 {
                    "null".to_string()
                } else {
                    format!(
                        "Player:{}[{player}]",
                        helpers::player_name_or_empty(world, player)
                    )
                },
                seq,
            },
            npc_text,
        ));
    }
    let mut lists: Vec<(String, Vec<(TimerRow, String)>)> = by_name.into_iter().collect();
    for (_, list) in &mut lists {
        list.sort_by_key(|(t, _)| t.seq);
    }
    // `FxHashMap`'s table: 16 buckets, doubled while the size passes 3/4 of it.
    let mut capacity = 16usize;
    while lists.len() * 4 > capacity * 3 {
        capacity *= 2;
    }
    lists.sort_by_key(|(name, _)| java_hash_bucket(name, capacity));
    lists.into_iter().map(|(_, list)| list).collect()
}

/// `FxHashMap`'s bucket for a `String` key: `hashCode()` (UTF-16 code units,
/// `31 * h + c`) spread by `h ^ (h >>> 16)`, masked to the table size.
fn java_hash_bucket(key: &str, capacity: usize) -> usize {
    let h = key
        .encode_utf16()
        .fold(0i32, |h, c| h.wrapping_mul(31).wrapping_add(i32::from(c)))
        .cast_unsigned();
    let spread = h ^ (h >> 16);
    (spread as usize) & (capacity - 1)
}

const RELOAD_USAGE: &str = "Usage: //reload <config|access|npc|quest [quest_id|quest_name]|walker|htm[l] [file|directory]|multisell|buylist|teleport|skill|item|door|effect|handler|enchant|options|fishing|clanshop>";

/// `AdminReload`'s `//reload <section>` — re-read a data section from disk.
/// No section is `reload.htm` + the usage line; an unknown one the usage
/// line. Each reload is announced to every GM ("Name: Reloaded X.") and ends
/// with Java's warning line. Sections whose Java loader re-reads something
/// the port compiles in (scripts, effect/handler classes) or does not hold
/// as reloadable data (doors, zones, crests, prime shop, attendance, fake
/// player chat, localisations) say so instead.
pub(super) fn admin_reload(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    let Some(&what) = args.first() else {
        super::menu::show_admin_html(world, client_id, "reload.htm");
        send_message(world, client_id, RELOAD_USAGE);
        return;
    };
    let root = world.data.root.clone();
    let what_lc = what.to_lowercase();
    let reloaded = match what_lc.as_str() {
        "config" => {
            // A number that does not fit its setting panics in the loader. That
            // stops a server that starts; a live one keeps the config it has.
            let load = || data::config::Config::load_from(&root).combat();
            let Ok(cfg) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(load)) else {
                send_message(
                    world,
                    client_id,
                    "The config was not reloaded, the old one stays: a setting is out of range. See the server log.",
                );
                return;
            };
            world.cfg = cfg;
            "Configs."
        }
        "access" => {
            world.data.admin = data::AdminData::load_from(&root).into();
            "Access."
        }
        "npc" => {
            world.data.npc_data = data::NpcData::load_with_skills(
                &root,
                world.cfg.general.custom_npc_data,
                &world.data.skill_data,
                world.data.npc_data.fake_players_enabled(),
            )
            .into();
            "Npcs."
        }
        "walker" => {
            world.data.routes = data::RouteData::load_from(&root).into();
            send_message(world, client_id, "All walkers have been reloaded");
            "Walkers."
        }
        "htm" | "html" => {
            admin_reload_html(world, client_id, object_id, &root, args.get(1).copied());
            ""
        }
        "multisell" => {
            world.data.multisells = data::MultisellData::load_from(
                &root,
                &world.data.item_data,
                world.cfg.general.custom_multisell_load,
                world.cfg.general.correct_prices,
            )
            .into();
            "Multisells."
        }
        "buylist" => {
            world.data.buy_lists = data::BuyListData::load_from(
                &root,
                &world.data.item_data,
                world.cfg.general.custom_buylist_load,
                world.cfg.general.correct_prices,
            )
            .into();
            "Buylists."
        }
        "teleport" => {
            world.data.teleporters = data::TeleporterData::load_from(&root).into();
            "Teleports."
        }
        "skill" => {
            world.data.skill_data =
                data::SkillData::load_from_with(&root, world.cfg.general.custom_skills_load).into();
            "Skills."
        }
        "item" => {
            let mut items =
                data::ItemData::load_from_with(&root, world.cfg.general.custom_items_load);
            // `ItemData.reload` leaves `EnchantItemOptionsData` (its own
            // singleton, keyed by item id) as it was: carry each table over.
            for old in world.data.item_data.all() {
                if !old.enchant_options.is_empty() {
                    items.set_enchant_options(old.item_id, old.enchant_options.clone());
                }
            }
            world.data.item_data = items.into();
            world
                .data
                .item_data
                .fix_item_skill_actions(&world.data.skill_data);
            "Items."
        }
        "cw" => {
            world.data.cursed_weapons = data::CursedWeaponData::load_from(&root).into();
            "Cursed Weapons."
        }
        "enchant" => {
            world.data.enchant = data::EnchantData::load_from(&root).into();
            "item enchanting data."
        }
        "transform" => {
            world.data.transforms = data::TransformData::load_from(&root).into();
            let learnable = world.data.skill_trees.all_learnable_skill_ids();
            world.data.transforms.forget_learnable(&learnable);
            "transform data."
        }
        "crystalizable" => {
            world.data.item_crystallization =
                data::item_crystallization::ItemCrystallizationData::load_from(
                    &root,
                    &world.data.item_data,
                )
                .into();
            "item crystalization data."
        }
        "appearance" => {
            world.data.appearance =
                data::appearance_data::AppearanceData::load_from(&root, &world.data.item_data)
                    .into();
            "appearance item data."
        }
        "sayune" => {
            world.data.sayune = data::sayune_data::SayuneData::load_from(&root).into();
            "Sayune data."
        }
        "sets" => {
            world.data.armor_sets = data::armor_set_data::ArmorSetData::load_from(&root).into();
            "Armor sets data."
        }
        "options" => {
            world.data.options = data::OptionData::load_from(&root).into();
            "Options data."
        }
        "fishing" => {
            world.data.fishing_data = data::FishingData::load_from(&root).into();
            "Fishing data."
        }
        "clanshop" => {
            world.data.clan_shop =
                data::clan_shop_data::ClanShopData::load_from(&root, &world.data.item_data).into();
            "Clan Shop data."
        }
        "instance" => {
            world.data.instance_templates =
                data::instance_data::InstanceData::load_from(&root).into();
            "Instances data."
        }
        "combination" => {
            world.data.combination_items =
                data::combination_items::CombinationItemsData::load_from(&root).into();
            "Combination data."
        }
        "variation" => {
            world.data.variations =
                data::VariationData::load_checked(&root, &world.data.options).into();
            "Variation data."
        }
        "quest" | "effect" | "handler" => {
            send_message(
                world,
                client_id,
                "Scripts and handlers are compiled in — rebuild and restart to change them.",
            );
            return;
        }
        "fakeplayerchat" => {
            world.data.npc_data.reload_fake_player_chat(&root);
            "Fake Player Chat data."
        }
        "door" | "zone" | "crest" | "primeshop" | "attendance" | "localisations" => {
            send_message(
                world,
                client_id,
                &format!("Reloading '{what_lc}' at runtime is not supported here."),
            );
            return;
        }
        _ => {
            send_message(world, client_id, RELOAD_USAGE);
            return;
        }
    };
    if !reloaded.is_empty() {
        let name = helpers::player_name_or_empty(world, object_id);
        crate::game_loop::moderation::punishment::broadcast_message_to_gms(
            world,
            &format!("{name}: Reloaded {reloaded}"),
        );
    }
    send_message(
        world,
        client_id,
        "WARNING: There are several known issues regarding this feature. Reloading server data during runtime is STRONGLY NOT RECOMMENDED for live servers, just for developing environments.",
    );
}

/// `//reload html [path]` — Java `AdminReload`'s `htm`/`html` branch. With a
/// path, re-read that file or directory under `data/html/` into the cache;
/// without, `HtmCache.reload()`: the eager cache reloads the whole tree, the
/// lazy one forgets what it read.
fn admin_reload_html(
    world: &World,
    client_id: u32,
    object_id: i32,
    root: &str,
    path: Option<&str>,
) {
    use data::htm_cache;
    let name = helpers::player_name_or_empty(world, object_id);
    let Some(path) = path else {
        let stats = htm_cache::reload_cache(root);
        send_message(
            world,
            client_id,
            &format!(
                "Cache[HTML]: {:.3} megabytes on {} files loaded",
                stats.megabytes(),
                stats.files
            ),
        );
        crate::game_loop::moderation::punishment::broadcast_message_to_gms(
            world,
            &format!("{name}: Reloaded Htms."),
        );
        return;
    };
    let file = std::path::PathBuf::from(format!("{root}data/html/{path}"));
    match htm_cache::reload_cache_path(&file) {
        Some(_) => {
            crate::game_loop::moderation::punishment::broadcast_message_to_gms(
                world,
                &format!(
                    "{name}: Reloaded Htm File:{}.",
                    file.file_name()
                        .map_or_default(|n| n.to_string_lossy().into_owned())
                ),
            );
        }
        None => send_message(world, client_id, "File or Directory does not exist."),
    }
}

/// `AdminBuffs`' `//switch_gm_buffs` — when `GMGiveSpecialSkills` and
/// `GMGiveSpecialAuraSkills` differ, swap the GM's special-skill kit for the
/// other one: holding 7041 (a single-target kit skill) means going to the aura
/// kit. Both are False on this dist, so the answer there is "There is nothing
/// to switch.". Like the login grant, the kit is session-only.
pub(super) fn admin_switch_gm_buffs(world: &mut World, client_id: u32, object_id: i32) {
    let gm = &world.data.gm;
    if gm.give_special_skills == gm.give_special_aura_skills {
        send_message(world, client_id, "There is nothing to switch.");
        return;
    }
    let to_aura = world
        .objects
        .get_component::<data::model::components::skills::SkillBook>(&object_id)
        .is_some_and(|b| b.0.contains_key(&7041));
    // Java removes `toAura ? getGMSkillTree() : getGMAuraSkillTree()` — the
    // kit being left — then `addSkills(gm, toAura)`.
    let leaving: Vec<(i32, i32)> = world.data.skill_trees.gm_skills(!to_aura).to_vec();
    let joining: Vec<(i32, i32)> = world.data.skill_trees.gm_skills(to_aura).to_vec();
    for (id, _) in leaving {
        crate::game_loop::skills::remove_player_skill(world, object_id, id);
    }
    if let Some(book) = world
        .objects
        .get_component_mut::<data::model::components::skills::SkillBook>(&object_id)
    {
        book.0.extend(joining);
    }
    crate::game_loop::stats::passive_skills::refresh_conditioned_passives(world, object_id);
    super::refresh_skill_list(world, object_id);
    send_message(
        world,
        client_id,
        &format!(
            "You have succefully changed to target {} special skills.",
            if to_aura { "aura" } else { "one" }
        ),
    );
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
    super::menu::send_admin_html_content(world, client_id, &html);
}

/// `AdminAdmin`'s `//setconfig <parameter> <value>` — the setter behind the
/// panel above, and **only** these three parameters: Java's `switch` has three
/// cases and no default, so any other name is accepted, announced as set, and
/// silently does nothing. Reproduced, because the panel is the only thing that
/// posts here and it can only post these three.
///
/// Java validates with `Float.valueOf(pValue) == null`, which never fires (the
/// method throws instead of returning null) — the `NumberFormatException`
/// lands in the surrounding `catch` and prints the usage line. The port checks
/// the parse directly, which is the same outcome by the shorter road.
pub(super) fn admin_setconfig(world: &mut World, client_id: u32, args: &[&str]) {
    let (Some(name), Some(raw)) = (args.first(), args.get(1)) else {
        send_message(world, client_id, "Usage: //setconfig <parameter> <value>");
        return;
    };
    let Ok(value) = raw.parse::<f64>() else {
        send_message(world, client_id, "Usage: //setconfig <parameter> <value>");
        return;
    };
    match *name {
        "RateXp" => world.cfg.rates.rate_xp = value,
        "RateSp" => world.cfg.rates.rate_sp = value,
        "RateDropSpoil" => world.cfg.rates.spoil_drop_chance_multiplier = value,
        // No default arm in Java either — the message goes out regardless.
        _ => {}
    }
    send_message(
        world,
        client_id,
        &format!("Config parameter {name} set to {raw}"),
    );
    // Java's `finally`: the panel is re-shown whatever happened.
    admin_config_server(world, client_id);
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
/// * with **no target** it answers with the usage line: `activeChar.getTarget()`
///   is null, `target.isCreature()` throws, and the surrounding `catch` prints
///   `Command format is //skill_test <ID>`.
pub(super) fn admin_skill_test(world: &mut World, client_id: u32, object_id: i32, args: &[&str]) {
    let usage = "Command format is //skill_test <ID>";
    let target = target::current(world, object_id);
    let (Some(skill_id), Some(target_oid)) = (helpers::nth_arg::<i32>(args, 0), target) else {
        send_message(world, client_id, usage);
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
    // Java: an unknown skill does nothing.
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
            data::model::components::combat::TargetRef(Some(object_id)),
        );
    }
    let pkt = server_packets::magic_skill_use_raw(
        (caster_oid, caster_pos.x, caster_pos.y, caster_pos.z),
        (object_id, gm_pos.x, gm_pos.y, gm_pos.z),
        skill_id,
        1,
        skill.hit_time,
        skill.reuse_delay,
        crate::game_loop::skills::cast::skill_world_position(world, caster_oid),
    );
    broadcast::broadcast_including_self(world, caster_oid, &pkt);
}

/// Java `TimeUtil.formatDuration`, then `AdminAdmin`'s two `replaceAll`s
/// (`",? \\d+ seconds?"`, `",? \\d+ milliseconds?"`). The patterns need a
/// space before the number, so a seconds or milliseconds part that *leads*
/// the string survives them.
fn olympiad_time_left(millis: i64) -> String {
    if millis < 1 {
        return "0 milliseconds".to_string();
    }
    let unit = |n: i64, name: &str| format!("{n} {name}{}", if n > 1 { "s" } else { "" });
    let (days, rest) = (millis / 86_400_000, millis % 86_400_000);
    let (hours, rest) = (rest / 3_600_000, rest % 3_600_000);
    let (minutes, rest) = (rest / 60_000, rest % 60_000);
    let (seconds, ms) = (rest / 1000, rest % 1000);
    let mut parts = Vec::new();
    for (n, name) in [(days, "day"), (hours, "hour"), (minutes, "minute")] {
        if n > 0 {
            parts.push(unit(n, name));
        }
    }
    if parts.is_empty() {
        // Only a leading part escapes the patterns.
        if seconds > 0 {
            parts.push(unit(seconds, "second"));
        } else if ms > 0 {
            parts.push(unit(ms, "millisecond"));
        }
    }
    parts.join(", ")
}

/// `TimeUtil.getDateTimeString` — `dd/MM/yyyy HH:mm:ss`.
fn date_time_string(millis: i64) -> String {
    let (year, month, day, hour, minute, second) = commons::util::civil_from_millis(millis);
    format!("{day:02}/{month:02}/{year:04} {hour:02}:{minute:02}:{second:02}")
}

/// `AdminAdmin`'s `//checkolympiad` — the period-end and weekly-change
/// clocks on Java's built-in page.
pub(super) fn admin_checkolympiad(world: &World, client_id: u32) {
    let now = commons::util::now_millis();
    let to_end = world.olympiad.olympiad_end - now;
    let to_week = world.olympiad.next_weekly_change - now;
    let row = |label: &str, value: &str| {
        format!(
            "<tr><td width=120>{label}</td><td width=120><font color=\"LEVEL\">{value}</font></td></tr>"
        )
    };
    let html = format!(
        "<html><title>Olympiad Period</title><body>\
         <center><table width=280>\
         <tr><td width=60><button value=\"Main\" action=\"bypass admin_admin\" width=60 height=15 back=\"sek.cbui94\" fore=\"sek.cbui92\"></td>\
         <td width=150><center>Olympiad Info</center></td>\
         <td width=60><button value=\"Back\" action=\"bypass admin_admin2\" width=60 height=15 back=\"sek.cbui94\" fore=\"sek.cbui92\"></td></tr>\
         </table></center><br>\
         <center><table width=280 bgcolor=\"000000\">\
         <tr><td width=120>Current Time:</td><td width=140><font color=\"LEVEL\">{}</font></td></tr></table></center><br><br>\
         <center><table width=280 bgcolor=\"000000\">{}{}</table></center><br>\
         <center><table width=280 bgcolor=\"000000\">{}{}</table></center><br>\
         </body></html>",
        date_time_string(now),
        row("Olympiad Period Ends:", &date_time_string(now + to_end)),
        row("Time Left:", &olympiad_time_left(to_end)),
        row("Next Weekly Change:", &date_time_string(now + to_week)),
        row("Time Left:", &olympiad_time_left(to_week)),
    );
    super::menu::send_admin_html_content(world, client_id, &html);
}

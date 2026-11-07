//! `AdminEditChar`: every command of the Java handler, which resolves the
//! command by its first word and then tells the commands apart by
//! `startsWith`, reading arguments at fixed `substring` offsets. Each handler
//! here takes the raw command (`full`) and reads it at Java's offset, so a
//! doubled space or a missing argument fails the way it does in Java.
//!
//! Kept from Java, on purpose:
//!
//! * `//setreputation`, `//setpk` with nothing targeted print their usage
//!   line: Java dereferences the null target inside the `try`.
//! * `//partyinfo` with no player named and nothing targeted does nothing at
//!   all: the null target is dereferenced outside any `try`.
//! * `//show_characters` with a page that is no number does nothing: only the
//!   missing-argument exception is caught.
//! * `//setnoble` is matched with `equals`, so `//setnoble x` does nothing.
//! * `//current_player` is matched with `equals` too.
//! * `//rec` and `//setfame` tell both sides the number typed, not the value
//!   the setter clamped it to.
//! * `//setfame` tells the player their "Reputation points" changed.
//! * `//remove_clan_penalty` for a character not in the world runs Java's
//!   malformed `UPDATE` (no `= 0`), which fails and is only logged: the
//!   offline character keeps the penalty and the GM is told nothing.
//! * `//summon_setlvl` goes through `PlayableStat.addExp(long)` and
//!   `removeExp`, not the pet's own `addExp`: no rate, no bonus, no starving
//!   check. A level the species has no row for, or no number, does nothing.
//! * `//set_pvp_flag` on a summon does nothing (`Creature.updatePvPFlag` is
//!   empty; only `Player` overrides it).
//! * `//find_character` with an empty name lists everyone, up to 21.
//!
//! Where the port has no counterpart:
//!
//! * `//setparam` reaches the stats the port models (208 of Java's 242
//!   `Stat` names); a name Java has and the port does not answers "Couldn't
//!   find such stat!". A fixed value on a non-player creature is stored but
//!   not read, since NPC stats are finalized from their buffs alone.
//! * `%ai%` on the panels is derived (`REST`, `CAST`, `FOLLOW`, `MOVE_TO`,
//!   `IDLE`): the port keeps no AI intention.

use regex::Regex;

use super::moderation::{world_player, world_player_oids};
use crate::enums::Race;
use crate::game_loop::combat::target;
use crate::game_loop::helpers::{
    self, client_for_player, java_double, send_message, send_message_to_player,
    send_sm_bare_to_client, send_sys_message, send_to_client, send_to_player,
};
use crate::game_loop::servitor;
use crate::model::Player;
use crate::model::components;
use crate::network::server_packets::{SmParam, sm_ids};
use crate::world::World;

/// Java `World.getPlayers()` sorted by `Player::getUptime`: the most recent
/// login first.
fn players_by_uptime(world: &World) -> Vec<i32> {
    let mut ids = world_player_oids(world);
    ids.sort_by_key(|oid| {
        std::cmp::Reverse(
            world
                .objects
                .get_component::<Player>(oid)
                .map_or(0, |p| p.uptime),
        )
    });
    ids
}

/// `player.getClient()`: none, detached (an unattended shop, or an offline
/// player whose session reaches no one), or a live connection.
enum Conn {
    Null,
    Detached,
    Live(u32),
}

fn conn(world: &World, oid: i32) -> Conn {
    let offline_play = crate::game_loop::automation::offline_play::offline_play(world, oid);
    if crate::game_loop::commerce::offline_trade::is_offline_trader(world, oid)
        || offline_play == Some(crate::model::OfflinePlay::Detached)
    {
        return Conn::Detached;
    }
    match client_for_player(world, oid).filter(|_| offline_play.is_none()) {
        Some(cid) => Conn::Live(cid),
        None => Conn::Null,
    }
}

fn client_ip(world: &World, cid: u32) -> String {
    world
        .clients
        .get(&cid)
        .map(|cs| cs.addr().ip().to_string())
        .unwrap_or_default()
}

/// `ClassListData.getClass(id).getClassName()`.
fn class_name(world: &World, class_id: i32) -> String {
    world
        .data
        .class_list
        .name(class_id)
        .unwrap_or_default()
        .to_string()
}

fn name_of(world: &World, oid: i32) -> String {
    helpers::player_name_or_empty(world, oid)
}

/// `activeChar.getTarget()` when it is a player.
fn target_player(world: &World, gm: i32) -> Option<i32> {
    target::current_player(world, gm)
}

pub(super) fn is_creature(world: &World, oid: i32) -> bool {
    world
        .objects
        .has_component::<components::stats::Vitals>(&oid)
}

/// `command.substring(n)`: `None` is Java's `StringIndexOutOfBoundsException`.
fn rest(full: &str, n: usize) -> Option<&str> {
    full.get(n..)
}

/// `Integer.parseInt(command.substring(n))`.
fn int_at(full: &str, n: usize) -> Option<i32> {
    rest(full, n).and_then(|v| v.parse().ok())
}

/// `CreatureAI.getIntention().name()`, derived — the port keeps no intention.
fn ai_name(world: &World, oid: i32) -> &'static str {
    if crate::game_loop::character::sit_stand::is_sitting(world, oid) {
        "REST"
    } else if world
        .objects
        .has_component::<components::combat::Casting>(&oid)
    {
        "CAST"
    } else if world
        .objects
        .has_component::<components::space::Following>(&oid)
    {
        "FOLLOW"
    } else if world
        .objects
        .has_component::<components::space::Movement>(&oid)
    {
        "MOVE_TO"
    } else {
        "IDLE"
    }
}

/// `String.format("%.2f", float)`, `NaN` and `Infinity` spelled Java's way.
fn java_percent(v: f32) -> String {
    if v.is_nan() {
        "NaN".into()
    } else if v.is_infinite() {
        if v > 0.0 { "Infinity" } else { "-Infinity" }.into()
    } else {
        format!("{v:.2}")
    }
}

/// `//current_player` — the GM's own panel.
pub(super) fn admin_current_player(world: &mut World, client_id: u32, object_id: i32, full: &str) {
    if full == "admin_current_player" {
        show_character_info(world, client_id, object_id, Some(object_id));
    }
}

/// `//character_info [name]`.
pub(super) fn admin_character_info(world: &mut World, client_id: u32, object_id: i32, full: &str) {
    let data = commons::util::java_split(full, " ");
    if data.len() > 1 {
        let player = world_player(world, data[1]);
        show_character_info(world, client_id, object_id, player);
    } else if let Some(t) = target_player(world, object_id) {
        show_character_info(world, client_id, object_id, Some(t));
    } else {
        send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
    }
}

/// `showCharacterInfo`: a named player becomes the GM's target; with none,
/// the targeted player, else nothing.
fn show_character_info(world: &mut World, client_id: u32, gm: i32, player: Option<i32>) {
    let player = match player {
        Some(p) => {
            target::set_target(world, client_id, gm, Some(p));
            p
        }
        None => match target_player(world, gm) {
            Some(p) => p,
            None => return,
        },
    };
    gather_character_info(world, client_id, player, "charinfo.htm");
}

/// `gatherCharacterInfo`: `charinfo.htm` / `charedit.htm`, filled in Java's
/// order.
fn gather_character_info(world: &mut World, client_id: u32, oid: i32, file: &str) {
    let Some(p) = world.objects.get_component::<Player>(&oid).cloned() else {
        send_sys_message(world, client_id, "Player is null.");
        return;
    };
    let live = match conn(world, oid) {
        Conn::Null => {
            send_sys_message(world, client_id, "Client is null.");
            None
        }
        Conn::Detached => {
            send_sys_message(world, client_id, "Client is detached.");
            None
        }
        Conn::Live(cid) => Some(cid),
    };
    let ip = live.map_or_else(|| "N/A".to_string(), |cid| client_ip(world, cid));
    // `player.getClient()` answers for a detached client too; only a missing
    // one prints `NULL`/`Unknown`.
    let client = client_for_player(world, oid);
    let protocol = client.map_or_else(
        || "NULL".to_string(),
        |cid| {
            world
                .protocol_versions
                .get(&cid)
                .copied()
                .unwrap_or(0)
                .to_string()
        },
    );
    let hwid = client
        .and_then(|cid| world.hwids.get(&cid))
        .map_or_else(|| "Unknown".to_string(), |h| h.mac_address.clone());
    let pos = crate::game_loop::space::position::maybe_position(world, oid).unwrap_or(
        components::space::Position {
            x: 0,
            y: 0,
            z: 0,
            heading: 0,
        },
    );
    let vit = world
        .objects
        .get_component::<components::stats::Vitals>(&oid)
        .copied();
    let cp = world
        .objects
        .get_component::<components::stats::PlayerVitals>(&oid)
        .copied();
    let cs = world
        .objects
        .get_component::<components::stats::CombatStats>(&oid)
        .copied()
        .unwrap_or_default();
    let run = world
        .objects
        .get_component::<components::stats::Speeds>(&oid)
        .map_or(0.0, |s| s.run_spd);
    let pvp_flag = world
        .objects
        .get_component::<components::combat::PvpState>(&oid)
        .map_or(0, |s| s.flag);
    let load = world
        .objects
        .get_component::<crate::model::inventory::Inventory>(&oid)
        .map_or(0, |inv| {
            crate::game_loop::stats::weight::total_load(inv, &world.data)
        }) as i32;
    let max_load = crate::game_loop::stats::weight::max_load(world, oid);
    let (hp_regen, mp_regen, cp_regen) =
        crate::game_loop::stats::regen::player_regen(world, oid).unwrap_or_default();
    let clan = world.clans.get(&p.clan_id).map_or_else(
        || "null".to_string(),
        |c| {
            format!(
                "<a action=\"bypass -h admin_clan_info {}\">{}</a>",
                p.object_id, c.name
            )
        },
    );
    let access = world.data.admin.access_level(p.access_level);
    let auto_play = if world.cfg.auto_play.enabled {
        let on = world
            .objects
            .get_component::<components::player::AutoPlaySettings>(&oid)
            .is_some_and(|s| s.active);
        format!("<br1>AutoPlay: {}", if on { "Enabled" } else { "Disabled" })
    } else {
        String::new()
    };
    let instance = world
        .objects
        .get_component::<components::space::InstanceId>(&oid)
        .map(|i| i.0)
        .filter(|&id| id > 0);
    let inst = match instance {
        Some(id) => {
            let name = world
                .instances
                .get(id)
                .and_then(|i| world.data.instance_templates.get(i.template_id))
                .and_then(|t| t.name.clone())
                .unwrap_or_else(|| "UnknownInstance".to_string());
            format!(
                " {name}</td><td><button value=\"Go\" action=\"bypass -h admin_instanceteleport {id}\"width=60 height=20 back=\"L2UI_CT1.Button_DF_Down\" fore=\"L2UI_CT1.Button_DF\">"
            )
        }
        None => "NONE".to_string(),
    };
    let (cur_hp, max_hp, cur_mp, max_mp) = vit.map_or((0, 0, 0, 0), |v| {
        (v.cur_hp as i32, v.max_hp, v.cur_mp as i32, v.max_mp)
    });
    let (cur_cp, max_cp) = cp.map_or((0, 0), |c| (c.cur_cp as i32, c.max_cp));
    let r: Vec<(&str, String)> = vec![
        ("name", p.name.clone()),
        ("level", p.level.to_string()),
        ("clan", clan),
        ("xp", p.exp.to_string()),
        ("sp", p.sp.to_string()),
        ("class", class_name(world, p.class_id)),
        ("ordinal", p.class_id.to_string()),
        (
            "classid",
            crate::model::class_names::class_name(p.class_id)
                .unwrap_or_default()
                .to_string(),
        ),
        ("baseclass", class_name(world, p.base_class_id)),
        ("x", pos.x.to_string()),
        ("y", pos.y.to_string()),
        ("z", pos.z.to_string()),
        ("heading", pos.heading.to_string()),
        ("currenthp", cur_hp.to_string()),
        ("maxhp", max_hp.to_string()),
        ("reputation", p.reputation.to_string()),
        ("currentmp", cur_mp.to_string()),
        ("maxmp", max_mp.to_string()),
        ("pvpflag", pvp_flag.to_string()),
        ("currentcp", cur_cp.to_string()),
        ("maxcp", max_cp.to_string()),
        ("pvpkills", p.pvp_kills.to_string()),
        ("pkkills", p.pk_kills.to_string()),
        ("currentload", load.to_string()),
        ("maxload", max_load.to_string()),
        (
            "percent",
            java_percent((load as f32 / max_load as f32) * 100.0),
        ),
        ("patk", (cs.p_atk as i32).to_string()),
        ("matk", (cs.m_atk as i32).to_string()),
        ("pdef", (cs.p_def as i32).to_string()),
        ("mdef", (cs.m_def as i32).to_string()),
        ("accuracy", cs.accuracy.to_string()),
        ("evasion", cs.evasion.to_string()),
        ("critical", (cs.crit_hit as i32).to_string()),
        ("runspeed", java_double(run)),
        ("patkspd", cs.p_atk_spd.to_string()),
        ("matkspd", cs.m_atk_spd.to_string()),
        ("hpregen", (hp_regen as i32).to_string()),
        ("mpregen", (mp_regen as i32).to_string()),
        ("cpregen", (cp_regen as i32).to_string()),
        ("access", format!("{} ({})", access.level, access.name)),
        ("account", p.account.clone()),
        ("ip", ip),
        ("protocol", protocol),
        ("hwid", hwid),
        ("ai", ai_name(world, oid).to_string()),
        ("autoplay", auto_play),
        ("inst", inst),
        (
            "noblesse",
            if p.is_noble { "Yes" } else { "No" }.to_string(),
        ),
    ];
    super::menu::show_admin_html_replace(world, client_id, file, &r);
}

/// One `charlist`/`charfind`/`ipfind` row.
fn char_row(world: &World, p: &Player, grey_offline: bool) -> String {
    let shown = if grey_offline
        && crate::game_loop::commerce::offline_trade::is_offline_trader(world, p.object_id)
    {
        format!("<font color=\"808080\">{}</font>", p.name)
    } else {
        p.name.clone()
    };
    format!(
        "<tr><td width=80><a action=\"bypass -h admin_character_info {}\">{shown}</a></td><td width=110>{}</td><td width=40>{}</td></tr>",
        p.name,
        class_name(world, p.class_id),
        p.level
    )
}

/// `//character_list`.
pub(super) fn admin_character_list(world: &mut World, client_id: u32) {
    list_characters(world, client_id, 0);
}

/// `//show_characters <page>` — Java strips a `page=` from the argument, the
/// form its own pager buttons send.
pub(super) fn admin_show_characters(world: &mut World, client_id: u32, full: &str) {
    let Some(val) = rest(full, 22) else {
        send_sys_message(world, client_id, "Usage: //show_characters <page_number>");
        return;
    };
    if let Ok(page) = val.replace("page=", "").parse::<i32>() {
        list_characters(world, client_id, page);
    }
}

/// `listCharacters`: `PageBuilder` (20 a page, `NextPrevPageHandler`,
/// `BypassParserFormatter`, `ButtonsStyle`).
fn list_characters(world: &mut World, client_id: u32, page: i32) {
    const PER_PAGE: i32 = 20;
    let ids = players_by_uptime(world);
    let count = ids.len() as i32;
    let pages = count / PER_PAGE + i32::from(count % PER_PAGE > 0);
    let mut current = page.max(0);
    let pager = if pages > 1 {
        next_prev_pager("bypass -h admin_show_characters", current, pages - 1)
    } else {
        String::new()
    };
    // Java clamps only past `pages`, and only after the pager is drawn.
    if current > pages {
        current = pages - 1;
    }
    let start = (PER_PAGE * current).max(0) as usize;
    let players: String = ids
        .iter()
        .skip(start)
        .take(PER_PAGE as usize)
        .filter_map(|oid| world.objects.get_component::<Player>(oid))
        .map(|p| char_row(world, p, true))
        .collect();
    let pages_html = if pages > 1 {
        format!("<table width=280 cellspacing=0><tr>{pager}</tr></table>")
    } else {
        String::new()
    };
    super::menu::show_admin_html_replace(
        world,
        client_id,
        "charlist.htm",
        &[("pages", pages_html), ("players", players)],
    );
}

/// `NextPrevPageHandler.apply` with `BypassParserFormatter` and
/// `ButtonsStyle`. `pages` is the last page's index; an `is_enabled` of
/// `true` draws the label as plain text.
fn next_prev_pager(bypass: &str, current: i32, pages: i32) -> String {
    let button = |page: i32, name: &str, text: bool| {
        if text {
            format!("<td>{name}</td>")
        } else {
            format!(
                "<td><button action=\"{bypass} page={page}\" value=\"{name}\" width=\"40\" height=\"15\" back=\"L2UI_CT1.Button_DF_Down\" fore=\"L2UI_CT1.Button_DF\"></td>"
            )
        }
    };
    const SEP: &str = "<td align=center> | </td>";
    let mut sb = String::new();
    sb.push_str(&button(0, "<<", current - 1 < 0));
    sb.push_str(SEP);
    sb.push_str(&button(current - 1, "<", current <= 0));
    sb.push_str(SEP);
    sb.push_str(&format!(
        "<td align=\"center\">Page: {}/{}</td>",
        current + 1,
        pages + 1
    ));
    sb.push_str(SEP);
    sb.push_str(&button(current + 1, ">", current >= pages));
    sb.push_str(SEP);
    sb.push_str(&button(pages, ">>", current + 1 > pages));
    sb
}

/// `//find_character <name>`: a case-blind substring match, stopping after
/// the 21st hit.
pub(super) fn admin_find_character(world: &mut World, client_id: u32, full: &str) {
    let Some(needle) = rest(full, 21) else {
        send_sys_message(world, client_id, "Usage: //find_character <character_name>");
        list_characters(world, client_id, 0);
        return;
    };
    let needle = needle.to_lowercase();
    let mut found = 0;
    let mut rows = String::new();
    for oid in players_by_uptime(world) {
        let Some(p) = world.objects.get_component::<Player>(&oid) else {
            continue;
        };
        if p.name.to_lowercase().contains(&needle) {
            found += 1;
            rows.push_str(&char_row(world, p, false));
        }
        if found > 20 {
            break;
        }
    }
    let mut r: Vec<(&str, String)> = vec![("results", rows)];
    let end = match found {
        0 => "s. Please try again.",
        n if n > 20 => {
            r.push(("number", " more than 20".to_string()));
            "s.<br>Please refine your search to see all of the results."
        }
        1 => ".",
        _ => "s.",
    };
    r.push(("number", found.to_string()));
    r.push(("end", end.to_string()));
    super::menu::show_admin_html_replace(world, client_id, "charfind.htm", &r);
}

/// Java's `IPV4_PATTERN`: four dotted octets, no leading zeros.
fn is_ipv4(s: &str) -> bool {
    let parts: Vec<&str> = s.split('.').collect();
    parts.len() == 4
        && parts.iter().all(|p| {
            !p.is_empty()
                && p.len() <= 3
                && p.bytes().all(|b| b.is_ascii_digit())
                && (p.len() == 1 || !p.starts_with('0'))
                && p.parse::<u16>().is_ok_and(|v| v <= 255)
        })
}

/// `//find_ip <a.b.c.d|disconnected>`.
pub(super) fn admin_find_ip(world: &mut World, client_id: u32, full: &str) {
    let Some(ip) = rest(full, 14).filter(|v| *v == "disconnected" || is_ipv4(v)) else {
        send_sys_message(world, client_id, "Usage: //find_ip <www.xxx.yyy.zzz>");
        list_characters(world, client_id, 0);
        return;
    };
    let ip = ip.to_string();
    let find_disconnected = ip == "disconnected";
    let mut found = 0;
    let mut rows = String::new();
    for oid in players_by_uptime(world) {
        match conn(world, oid) {
            Conn::Null => continue,
            Conn::Detached if !find_disconnected => continue,
            Conn::Detached => {}
            Conn::Live(_) if find_disconnected => continue,
            Conn::Live(cid) => {
                if client_ip(world, cid) != ip {
                    continue;
                }
            }
        }
        let Some(p) = world.objects.get_component::<Player>(&oid) else {
            continue;
        };
        found += 1;
        rows.push_str(&char_row(world, p, false));
        if found > 20 {
            break;
        }
    }
    let mut r: Vec<(&str, String)> = vec![("results", rows)];
    let end = match found {
        0 => "s. Maybe they got d/c? :)",
        n if n > 20 => {
            r.push(("number", format!(" more than {n}")));
            "s.<br>In order to avoid you a client crash I won't <br1>display results beyond the 20th character."
        }
        1 => ".",
        _ => "s.",
    };
    r.push(("ip", ip));
    r.push(("number", found.to_string()));
    r.push(("end", end.to_string()));
    super::menu::show_admin_html_replace(world, client_id, "ipfind.htm", &r);
}

/// `//find_account <player>`: the account's other characters, as the
/// session read them at login.
pub(super) fn admin_find_account(world: &mut World, client_id: u32, full: &str) {
    let found = rest(full, 19).and_then(|name| world_player(world, name).map(|oid| (name, oid)));
    let Some((name, oid)) = found else {
        send_sys_message(world, client_id, "Usage: //find_account <player_name>");
        list_characters(world, client_id, 0);
        return;
    };
    let name = name.to_string();
    let account = world
        .objects
        .get_component::<Player>(&oid)
        .map(|p| p.account.clone())
        .unwrap_or_default();
    let characters = client_for_player(world, oid)
        .and_then(|cid| match world.clients.get(&cid) {
            Some(crate::session::ClientSession::InGame(s)) => {
                let mut chars = s.account_chars().to_vec();
                chars.sort_by_key(|c| c.0);
                Some(
                    chars
                        .into_iter()
                        .map(|c| c.1)
                        .collect::<Vec<_>>()
                        .join("<br1>"),
                )
            }
            _ => None,
        })
        .unwrap_or_default();
    super::menu::show_admin_html_replace(
        world,
        client_id,
        "accountinfo.htm",
        &[
            ("account", account),
            ("player", name),
            ("characters", characters),
        ],
    );
}

/// `//edit_character [name]` — `charedit.htm`. A named player is not made
/// the target, and an unknown name shows nothing.
pub(super) fn admin_edit_character(world: &mut World, client_id: u32, object_id: i32, full: &str) {
    let data = commons::util::java_split(full, " ");
    let player = if data.len() > 1 {
        world_player(world, data[1])
    } else if let Some(t) = target_player(world, object_id) {
        Some(t)
    } else {
        send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
        return;
    };
    if let Some(p) = player {
        gather_character_info(world, client_id, p, "charedit.htm");
    }
}

/// `setTargetReputation`: capped at `MaxReputation`, never floored.
fn set_target_reputation(world: &mut World, client_id: u32, player: i32, value: i32) {
    let new = value.min(world.cfg.pvp.max_reputation);
    let old = world
        .objects
        .get_component::<Player>(&player)
        .map_or(0, |p| p.reputation);
    crate::game_loop::character::prison::set_reputation(world, player, new);
    helpers::send_sm_to_player(
        world,
        player,
        sm_ids::YOUR_REPUTATION_HAS_BEEN_CHANGED_TO_S1,
        &[SmParam::Int(new)],
    );
    let name = name_of(world, player);
    send_sys_message(
        world,
        client_id,
        &format!("Successfully Changed karma for {name} from ({old}) to ({new})."),
    );
}

/// `//setreputation <n>`.
pub(super) fn admin_setreputation(world: &mut World, client_id: u32, object_id: i32, full: &str) {
    let target = target::current(world, object_id);
    let (Some(value), Some(target)) = (int_at(full, 20), target) else {
        send_sys_message(
            world,
            client_id,
            "Usage: //setreputation <new_reputation_value>",
        );
        return;
    };
    if world.objects.has_component::<Player>(&target) {
        set_target_reputation(world, client_id, target, value);
    }
}

/// `//nokarma` — reputation back to 0 when it is negative.
pub(super) fn admin_nokarma(world: &mut World, client_id: u32, object_id: i32) {
    let Some(target) = target_player(world, object_id) else {
        send_sys_message(world, client_id, "You must target a player.");
        return;
    };
    if world
        .objects
        .get_component::<Player>(&target)
        .is_some_and(|p| p.reputation < 0)
    {
        set_target_reputation(world, client_id, target, 0);
    }
}

/// `//setpk <n>` — the total kills follow.
pub(super) fn admin_setpk(world: &mut World, client_id: u32, object_id: i32, full: &str) {
    let target = target::current(world, object_id);
    let (Some(pk), Some(target)) = (int_at(full, 12), target) else {
        send_sys_message(world, client_id, "Usage: //setpk <pk_count>");
        return;
    };
    let Some(p) = world.objects.get_component_mut::<Player>(&target) else {
        send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
        return;
    };
    p.pk_kills = pk;
    p.total_kills = pk;
    let name = p.name.clone();
    crate::game_loop::character::player_info::broadcast_user_info(world, target);
    send_message_to_player(
        world,
        target,
        &format!("A GM changed your PK count to {pk}"),
    );
    send_message(
        world,
        client_id,
        &format!("{name}'s PK count changed to {pk}"),
    );
}

/// `//setpvp <n>` — the total kills follow, and the PvP title colour.
pub(super) fn admin_setpvp(world: &mut World, client_id: u32, object_id: i32, full: &str) {
    let Some(pvp) = int_at(full, 13) else {
        send_sys_message(world, client_id, "Usage: //setpvp <pvp_count>");
        return;
    };
    let Some(target) = target_player(world, object_id) else {
        send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
        return;
    };
    let name = world
        .objects
        .get_component_mut::<Player>(&target)
        .map(|p| {
            p.pvp_kills = pvp;
            p.total_kills = pvp;
            p.name.clone()
        })
        .unwrap_or_default();
    crate::game_loop::combat::pvp::update_pvp_title_and_color(world, target, false);
    crate::game_loop::character::player_info::broadcast_user_info(world, target);
    send_message_to_player(
        world,
        target,
        &format!("A GM changed your PVP count to {pvp}"),
    );
    send_message(
        world,
        client_id,
        &format!("{name}'s PVP count changed to {pvp}"),
    );
}

/// `//setfame <n>` — `setFame` clamps to `[0, MaxPersonalFamePoints]`.
pub(super) fn admin_setfame(world: &mut World, client_id: u32, object_id: i32, full: &str) {
    if !world.cfg.character.fame_system_enabled {
        send_message(
            world,
            client_id,
            "Fame system is not enabled on the server!",
        );
        return;
    }
    let Some(fame) = int_at(full, 14) else {
        send_sys_message(world, client_id, "Usage: //setfame <new_fame_value>");
        return;
    };
    let Some(target) = target_player(world, object_id) else {
        send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
        return;
    };
    crate::game_loop::siege::set_fame_clamped(world, target, |_| fame);
    crate::game_loop::character::player_info::broadcast_user_info(world, target);
    send_message_to_player(
        world,
        target,
        &format!("A GM changed your Reputation points to {fame}"),
    );
    let name = name_of(world, target);
    send_message(
        world,
        client_id,
        &format!("{name}'s Fame changed to {fame}"),
    );
}

/// `//rec <n>` — `setRecomHave` clamps to `[0, 255]`.
pub(super) fn admin_rec(world: &mut World, client_id: u32, object_id: i32, full: &str) {
    let Some(rec) = int_at(full, 10) else {
        send_sys_message(world, client_id, "Usage: //rec number");
        return;
    };
    let Some(target) = target_player(world, object_id) else {
        send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
        return;
    };
    let stored = crate::game_loop::character::reco::clamp_reco(rec);
    if let Some(p) = world.objects.get_component_mut::<Player>(&target) {
        p.rec_have = stored;
    }
    crate::game_loop::character::player_info::broadcast_user_info(world, target);
    send_message_to_player(
        world,
        target,
        &format!("A GM changed your Recommend points to {rec}"),
    );
    let name = name_of(world, target);
    send_message(
        world,
        client_id,
        &format!("{name}'s Recommend changed to {rec}"),
    );
}

/// Kamael classes that force a male (`true`) or female body.
fn kamael_sex(class_id: i32) -> Option<bool> {
    match class_id {
        123 | 125 | 127 | 128 | 131 | 132 | 157 => Some(true),
        124 | 126 | 129 | 130 | 133 | 134 | 165 => Some(false),
        _ => None,
    }
}

/// `//setclass <id>`: Java's whole sequence — `setPlayerClass`, the body the
/// class line demands, the unusable gear off, every effect and skill gone,
/// the new class's skills granted, and a save.
///
/// The class-line flags Java sets here (`setDeathKnight` and the rest) are
/// read off the base class in this port, which `//setclass` on the base slot
/// moves with it.
pub(super) fn admin_setclass(world: &mut World, client_id: u32, object_id: i32, full: &str) {
    let Some(val) = rest(full, 15) else {
        super::menu::show_admin_html(world, client_id, "setclass/human_fighter.htm");
        return;
    };
    let Ok(class_id) = val.trim().parse::<i32>() else {
        send_sys_message(world, client_id, "Usage: //setclass <valid_new_classid>");
        return;
    };
    let Some(player) = target_player(world, object_id) else {
        return;
    };
    let current = world
        .objects
        .get_component::<Player>(&player)
        .map_or(-1, |p| p.class_id);
    if crate::model::class_names::class_name(class_id).is_none() || current == class_id {
        send_sys_message(world, client_id, "Usage: //setclass <valid_new_classid>");
        return;
    }
    crate::game_loop::character::subclass::set_class_id(world, player, class_id);

    let in_cat = |world: &World, cat: &str| world.data.categories.contains(cat, class_id);
    let race = helpers::player_race(world, player);
    let mut female = world
        .objects
        .get_component::<Player>(&player)
        .is_some_and(|p| p.is_female);
    let mut hair_reset = false;
    if race == Some(Race::Kamael)
        && let Some(male) = kamael_sex(class_id)
    {
        female = !male;
    }
    for cat in [
        "DEATH_KNIGHT_ALL_CLASS",
        "VANGUARD_ALL_CLASS",
        "WARG_ALL_CLASS",
        "SAMURAI_ALL_CLASS",
    ] {
        if in_cat(world, cat) {
            female = false;
        }
    }
    if in_cat(world, "ASSASSIN_ALL_CLASS") {
        female = race != Some(Race::Human);
        if in_cat(world, "FOURTH_CLASS_GROUP") {
            crate::game_loop::character::class_points::set_assassination_points(world, player, 0);
        }
    }
    if in_cat(world, "HIGH_ELF_WEAVER") {
        female = true;
    }
    if in_cat(world, "HIGH_ELF_TEMPLAR") && female {
        female = false;
        hair_reset = true;
    }
    if in_cat(world, "BLOOD_ROSE_ALL_CLASS") {
        female = true;
    }
    if let Some(p) = world.objects.get_component_mut::<Player>(&player) {
        p.is_female = female;
        if hair_reset {
            p.hair_color = 0;
            p.hair_style = 0;
        }
    }

    crate::game_loop::character::class_change::disarm_unusable_equipment(world, player);
    let new_class = world
        .objects
        .get_component::<Player>(&player)
        .map(|p| class_name(world, p.class_id))
        .unwrap_or_default();
    // `stopAllEffectsWithoutExclusions(true, true)`.
    crate::game_loop::skills::effects::expire_buffs_where(world, player, |_, _| true);
    // `getAllSkills()` → `removeAutoSkill`/`removeAutoBuff` and
    // `removeSkill(skill, true, true)`, which takes the shortcuts with it.
    let skills: Vec<(i32, i32)> = world
        .objects
        .get_component::<components::skills::SkillBook>(&player)
        .map(|b| b.0.iter().map(|(&id, &lvl)| (id, lvl)).collect())
        .unwrap_or_default();
    for (skill_id, level) in skills {
        let bad = world
            .data
            .skill_data
            .get(skill_id, level)
            .is_some_and(|s| s.is_bad());
        if bad {
            crate::game_loop::automation::use_items::remove_auto_skill(world, player, skill_id);
        } else {
            crate::game_loop::automation::use_items::remove_auto_buff(world, player, skill_id);
        }
        crate::game_loop::skills::remove_player_skill(world, player, skill_id);
        crate::game_loop::client::shortcuts::remove_skill_shortcuts(world, player, skill_id);
    }
    crate::game_loop::clans::clan_skills::remove_clan_skills_from_member(world, player);
    crate::game_loop::character::player_info::broadcast_user_info(world, player);
    if let Some(list) = helpers::skill_list_packet(world, player) {
        send_to_player(world, player, list);
    }
    crate::game_loop::death::reward_skills(world, player);
    crate::game_loop::net::store_player_now(world, player);
    if let Some(p) = world.objects.get_component::<Player>(&player) {
        let pkt = crate::network::enter_world::ex_subjob_info(
            p,
            crate::network::enter_world::SUBJOB_CLASS_CHANGED,
        );
        send_to_player(world, player, pkt);
    }
    let max_load = crate::game_loop::stats::weight::max_load(world, player);
    if let Some(inv) = world
        .objects
        .get_component::<crate::model::inventory::Inventory>(&player)
    {
        let pkt = crate::network::enter_world::ex_user_info_inven_weight(
            player,
            inv,
            &world.data,
            max_load,
        );
        send_to_player(world, player, pkt);
    }
    send_message_to_player(
        world,
        player,
        &format!("A GM changed your class to {new_class}."),
    );
    let name = name_of(world, player);
    send_message(world, client_id, &format!("{name} is a {new_class}."));
}

/// `Creature.setTitle` for a player: `{i-N}` openings and the icons past 34
/// (by Java's pattern, which also catches `{i4}`–`{i9}`) are cut, and a title
/// longer than 21 is cut to 20.
fn sanitized_title(value: &str) -> String {
    static ICONS: std::sync::LazyLock<Regex> = std::sync::LazyLock::new(|| {
        Regex::new(r"\{i-(\d+)|\{i(3[5-9]|[4-9]\d*)\}").expect("title icon pattern")
    });
    let title = ICONS.replace_all(value, "").into_owned();
    let units: Vec<u16> = title.encode_utf16().collect();
    if units.len() > 21 {
        String::from_utf16_lossy(&units[..20])
    } else {
        title
    }
}

/// `//settitle <text>` — `broadcastTitleInfo`: UserInfo and `NicknameChanged`.
pub(super) fn admin_settitle(world: &mut World, client_id: u32, object_id: i32, full: &str) {
    let Some(val) = rest(full, 15) else {
        send_sys_message(world, client_id, "You need to specify the new title.");
        return;
    };
    let Some(player) = target_player(world, object_id) else {
        return;
    };
    let title = sanitized_title(val);
    if let Some(p) = world.objects.get_component_mut::<Player>(&player) {
        p.title = title.clone();
    }
    send_message_to_player(world, player, "Your title has been changed by a GM");
    crate::game_loop::character::player_info::broadcast_user_info(world, player);
    crate::game_loop::net::broadcast::broadcast_including_self(
        world,
        player,
        &crate::network::server_packets::nickname_changed(player, &title),
    );
}

/// `//changename <name>` — refused when any character, online or not, has
/// the name. The rename is saved at once, and the party and clan windows
/// redrawn.
pub(super) fn admin_changename(world: &mut World, client_id: u32, object_id: i32, full: &str) {
    let Some(val) = rest(full, 17) else {
        send_sys_message(world, client_id, "Usage: //setname new_name_for_target");
        return;
    };
    let val = val.to_string();
    let Some(player) = target_player(world, object_id) else {
        return;
    };
    if world.char_ids_by_name.contains_key(&val.to_lowercase())
        || world_player(world, &val).is_some()
    {
        send_sys_message(
            world,
            client_id,
            &format!("Warning, player {val} already exists"),
        );
        return;
    }
    let old = name_of(world, player);
    if let Some(p) = world.objects.get_component_mut::<Player>(&player) {
        p.name = val.clone();
    }
    crate::game_loop::mail::on_character_deleted(world, &old);
    crate::game_loop::mail::on_character_created(world, &val, player);
    crate::game_loop::net::store_player_now(world, player);
    send_sys_message(world, client_id, &format!("Changed name to {val}"));
    send_message_to_player(world, player, "Your name has been changed by a GM.");
    crate::game_loop::character::player_info::broadcast_user_info(world, player);
    if let Some(components::social::PartyRef(pid)) = world
        .objects
        .get_component::<components::social::PartyRef>(&player)
        .copied()
        && let Some(party) = world.parties.get(&pid)
    {
        let (leader, rule, members) = (party.leader(), party.distribution, party.members.clone());
        for &m in &members {
            if m != player {
                send_to_player(
                    world,
                    m,
                    crate::network::server_packets::party_small_window_delete_all(),
                );
            }
        }
        for &m in &members {
            if m == player {
                continue;
            }
            let others: Vec<_> = members
                .iter()
                .filter(|&&o| o != m)
                .filter_map(|&o| crate::game_loop::party::member_view(world, o))
                .collect();
            send_to_player(
                world,
                m,
                crate::network::server_packets::party_small_window_all(leader, rule.id(), &others),
            );
        }
    }
    let clan_id = world
        .objects
        .get_component::<Player>(&player)
        .map_or(0, |p| p.clan_id);
    if world.clans.contains_key(&clan_id) {
        crate::game_loop::clans::broadcast_clan_status(world, clan_id);
    }
}

/// `//setsex` — flip the body; nothing to the GM.
pub(super) fn admin_setsex(world: &mut World, object_id: i32) {
    let Some(player) = target_player(world, object_id) else {
        return;
    };
    if let Some(p) = world.objects.get_component_mut::<Player>(&player) {
        p.is_female = !p.is_female;
    }
    send_message_to_player(world, player, "Your gender has been changed by a GM");
    crate::game_loop::character::player_info::broadcast_user_info(world, player);
}

/// `Integer.decode("0x" + val)`: hex digits only after the prefix (a sign
/// there is refused), within `int`.
fn decode_hex(val: &str) -> Option<i32> {
    if val.is_empty() || val.starts_with(['+', '-']) {
        return None;
    }
    i32::from_str_radix(val, 16).ok()
}

/// `//setcolor <hex>` / `//settcolor <hex>`. The target is checked before the
/// colour, so a bad colour with nothing targeted says nothing.
pub(super) fn admin_setcolor(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    full: &str,
    title: bool,
) {
    let Some(val) = rest(full, if title { 16 } else { 15 }) else {
        send_sys_message(world, client_id, "You need to specify a valid new color.");
        return;
    };
    let Some(player) = target_player(world, object_id) else {
        return;
    };
    let Some(color) = decode_hex(val) else {
        send_sys_message(world, client_id, "You need to specify a valid new color.");
        return;
    };
    if let Some(p) = world.objects.get_component_mut::<Player>(&player) {
        if title {
            p.title_color = color;
        } else {
            p.name_color = color;
        }
    }
    send_message_to_player(
        world,
        player,
        if title {
            "Your title color has been changed by a GM"
        } else {
            "Your name color has been changed by a GM"
        },
    );
    crate::game_loop::character::player_info::broadcast_user_info(world, player);
}

/// `//fullfood` — fill the targeted pet's food bar.
///
/// Java's gate is `target.isPet()`: a servitor has no food bar, so it is
/// `INVALID_TARGET` like a player. Java's `broadcastStatusUpdate` carries no
/// food; the bar lives in the owner's `PetInfo`, which is what is sent.
pub(super) fn admin_fullfood(world: &mut World, client_id: u32, object_id: i32) {
    let pet = target::current(world, object_id).filter(|oid| {
        world
            .objects
            .has_component::<components::summons::PetOf>(oid)
    });
    let Some(pet_oid) = pet else {
        send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
        return;
    };
    if let Some(p) = world
        .objects
        .get_component_mut::<components::summons::PetOf>(&pet_oid)
    {
        p.fed = p.max_fed;
    }
    if let Some(owner) = servitor::owner_of(world, pet_oid) {
        servitor::send_pet_info(world, owner, pet_oid, servitor::PetInfoKind::Default);
    }
}

/// `//remove_clan_penalty join|create <name>` — anything but `create` is the
/// join penalty.
pub(super) fn admin_remove_clan_penalty(world: &mut World, client_id: u32, full: &str) {
    let tokens: Vec<&str> = full.split_whitespace().collect();
    if tokens.len() != 3 {
        send_sys_message(
            world,
            client_id,
            "Usage: //remove_clan_penalty join|create charname",
        );
        return;
    }
    let create = tokens[1].eq_ignore_ascii_case("create");
    let name = tokens[2];
    let Some(player) = world_player(world, name) else {
        tracing::warn!(
            "java.sql.SQLException: malformed UPDATE characters SET {} WHERE char_name=? LIMIT 1",
            if create {
                "clan_create_expiry_time"
            } else {
                "clan_join_expiry_time"
            }
        );
        return;
    };
    if let Some(p) = world.objects.get_component_mut::<Player>(&player) {
        if create {
            p.clan_create_expiry_time = 0;
        } else {
            p.clan_join_expiry_time = 0;
        }
    }
    send_sys_message(
        world,
        client_id,
        &format!("Clan penalty successfully removed to character: {name}"),
    );
}

/// `findDualbox` / `findDualboxStrict`: group the connected players by IP
/// (strict: IP and route trace) and keep the groups of `multibox` or more,
/// largest first.
fn dualbox_groups(world: &World, multibox: usize, strict: bool) -> Vec<(String, usize)> {
    let mut groups: Vec<((String, [[u8; 4]; 5]), usize)> = Vec::new();
    for oid in players_by_uptime(world) {
        let Conn::Live(cid) = conn(world, oid) else {
            continue;
        };
        let ip = client_ip(world, cid);
        let trace = if strict {
            world.client_traces.get(&cid).copied().unwrap_or_default()
        } else {
            [[0; 4]; 5]
        };
        let key = (ip, trace);
        match groups.iter_mut().find(|(k, _)| *k == key) {
            Some((_, n)) => *n += 1,
            None => groups.push((key, 1)),
        }
    }
    let mut hits: Vec<(String, usize)> = groups
        .into_iter()
        .filter(|(_, n)| *n >= multibox)
        .map(|((ip, _), n)| (ip, n))
        .collect();
    hits.sort_by_key(|h| std::cmp::Reverse(h.1));
    hits
}

/// `//find_dualbox [n]` / `//strict_find_dualbox [n]` — default 2; a number
/// under 1 is refused, anything unreadable is the default.
pub(super) fn admin_find_dualbox(world: &mut World, client_id: u32, full: &str, strict: bool) {
    let multibox = match int_at(full, if strict { 26 } else { 19 }) {
        Some(n) if n < 1 => {
            send_sys_message(
                world,
                client_id,
                if strict {
                    "Usage: //strict_find_dualbox [number > 0]"
                } else {
                    "Usage: //find_dualbox [number > 0]"
                },
            );
            return;
        }
        Some(n) => n,
        None => 2,
    };
    let results: String = dualbox_groups(world, multibox as usize, strict)
        .iter()
        .map(|(ip, n)| format!("<a action=\"bypass -h admin_find_ip {ip}\">{ip} ({n})</a><br1>"))
        .collect();
    super::menu::show_admin_html_replace(
        world,
        client_id,
        "dualbox.htm",
        &[
            ("multibox", multibox.to_string()),
            ("results", results),
            ("strict", if strict { "strict_" } else { "" }.to_string()),
        ],
    );
}

/// `//tracert [name]` — the five hops the client reported with `EnterWorld`.
pub(super) fn admin_tracert(world: &mut World, client_id: u32, object_id: i32, full: &str) {
    let data = commons::util::java_split(full, " ");
    let player = if data.len() > 1 {
        world_player(world, data[1])
    } else {
        target_player(world, object_id)
    };
    let Some(player) = player else {
        send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
        return;
    };
    let cid = match conn(world, player) {
        Conn::Null => {
            send_sys_message(world, client_id, "Client is null.");
            return;
        }
        Conn::Detached => {
            send_sys_message(world, client_id, "Client is detached.");
            return;
        }
        Conn::Live(cid) => cid,
    };
    let trace = world.client_traces.get(&cid).copied().unwrap_or_default();
    for (i, hop) in trace.iter().enumerate() {
        send_sys_message(
            world,
            client_id,
            &format!("Hop{i}: {}.{}.{}.{}", hop[0], hop[1], hop[2], hop[3]),
        );
    }
}

/// The targeted summon and its owner.
fn targeted_summon(world: &World, object_id: i32) -> Option<(i32, i32)> {
    let target = target::current(world, object_id)?;
    let owner = servitor::owner_of(world, target)?;
    Some((target, owner))
}

fn is_pet(world: &World, oid: i32) -> bool {
    world
        .objects
        .has_component::<components::summons::PetOf>(&oid)
}

/// `//summon_info` — `petinfo.htm`.
pub(super) fn admin_summon_info(world: &mut World, client_id: u32, object_id: i32) {
    let Some((summon, owner)) = targeted_summon(world, object_id) else {
        send_sys_message(world, client_id, "Invalid target.");
        return;
    };
    let template = world
        .objects
        .get_component::<crate::model::npc::Npc>(&summon)
        .and_then(|n| n.template(world));
    let (template_name, template_level, race) = template.map_or_else(
        || (String::new(), 0, String::new()),
        |t| {
            (
                t.name.clone(),
                t.level,
                format!("{:?}", t.race).to_uppercase(),
            )
        },
    );
    let pet = world
        .objects
        .get_component::<components::summons::PetOf>(&summon)
        .copied();
    let pet_name = world
        .objects
        .get_component::<crate::model::npc::Npc>(&summon)
        .and_then(|_| crate::game_loop::npc::npc_name_or_empty(world, summon).into())
        .filter(|n: &String| !n.is_empty());
    let name = if pet.is_some() {
        pet_name.unwrap_or_else(|| "N/A".to_string())
    } else {
        template_name
    };
    let (cur_hp, max_hp, cur_mp, max_mp) = world
        .objects
        .get_component::<components::stats::Vitals>(&summon)
        .map_or((0, 0, 0, 0), |v| {
            (v.cur_hp as i32, v.max_hp, v.cur_mp as i32, v.max_mp)
        });
    let owner_name = name_of(world, owner);
    let (level, exp) = pet.map_or((template_level, 0), |p| (p.level, p.exp));
    let (class, inv, food, load) = match pet {
        Some(p) => {
            let weight = world
                .objects
                .get_component::<crate::model::inventory::Inventory>(&summon)
                .map_or(0, |inv| {
                    crate::game_loop::stats::weight::total_load(inv, &world.data)
                });
            (
                "Pet",
                format!(" <a action=\"bypass admin_show_pet_inv {owner}\">view</a>"),
                format!("{}/{}", p.fed, p.max_fed),
                format!(
                    "{weight}/{}",
                    crate::game_loop::stats::weight::max_load(world, summon)
                ),
            )
        }
        None => (
            "Servitor",
            "none".to_string(),
            "N/A".to_string(),
            "N/A".to_string(),
        ),
    };
    let ai = ai_name(world, summon).to_string();
    super::menu::show_admin_html_replace(
        world,
        client_id,
        "petinfo.htm",
        &[
            ("name", name),
            ("level", level.to_string()),
            ("exp", exp.to_string()),
            (
                "owner",
                format!(
                    " <a action=\"bypass -h admin_character_info {owner_name}\">{owner_name}</a>"
                ),
            ),
            ("class", class.to_string()),
            ("ai", ai),
            ("hp", format!("{cur_hp}/{max_hp}")),
            ("mp", format!("{cur_mp}/{max_mp}")),
            ("karma", "0".to_string()),
            ("race", race),
            ("inv", inv),
            ("food", food),
            ("load", load),
        ],
    );
}

/// `//unsummon` — `Summon.unSummon(owner)`.
pub(super) fn admin_unsummon(world: &mut World, client_id: u32, object_id: i32) {
    let Some((_, owner)) = targeted_summon(world, object_id) else {
        send_sys_message(world, client_id, "Usable only with Pets/Summons");
        return;
    };
    // `unSummon` stores a pet first; a servitor has nothing to store.
    servitor::sync_pet_row(world, owner);
    servitor::unsummon_servitor(world, owner);
}

/// `//summon_setlvl <level>` — the pet's exp moved to the level's floor.
pub(super) fn admin_summon_setlvl(world: &mut World, client_id: u32, object_id: i32, full: &str) {
    let Some((pet, owner)) =
        targeted_summon(world, object_id).filter(|(oid, _)| is_pet(world, *oid))
    else {
        send_sys_message(world, client_id, "Usable only with Pets");
        return;
    };
    let Some(level) = int_at(full, 20) else {
        return;
    };
    let npc_id = crate::game_loop::npc::npc_id_of(world, pet).unwrap_or(0);
    let Some(new_exp) = world
        .data
        .pet_data
        .get(npc_id)
        .and_then(|t| t.levels.get(&level))
        .map(|l| l.exp)
    else {
        return;
    };
    let old_exp = world
        .objects
        .get_component::<components::summons::PetOf>(&pet)
        .map_or(0, |p| p.exp);
    if old_exp > new_exp {
        servitor::exp::remove_pet_exp(world, owner, pet, old_exp - new_exp);
    } else if old_exp < new_exp {
        servitor::exp::add_pet_exp_raw(world, owner, pet, new_exp - old_exp);
    }
}

/// `//show_pet_inv [ownerObjectId]` — a number names the owner
/// (`World.getPet`) and nothing else is tried; no number, the target.
pub(super) fn admin_show_pet_inv(world: &mut World, client_id: u32, object_id: i32, full: &str) {
    let target = match int_at(full, 19) {
        Some(owner) => servitor::servitor_of(world, owner).filter(|oid| is_pet(world, *oid)),
        None => target::current(world, object_id),
    };
    let Some(pet) = target.filter(|oid| is_pet(world, *oid)) else {
        send_sys_message(world, client_id, "Usable only with Pets");
        return;
    };
    let name = crate::game_loop::npc::npc_name_or_empty(world, pet);
    // `GMViewItemList(1, pet)`: the limit is `Config.INVENTORY_MAXIMUM_PET`.
    let limit = world.cfg.npc.inventory_maximum_pet as i32;
    let Some(inv) = world
        .objects
        .get_component::<crate::model::inventory::Inventory>(&pet)
    else {
        return;
    };
    let pkt = crate::network::enter_world::gm_view_item_list(1, &name, inv, &world.data, limit);
    send_to_client(world, client_id, pkt);
}

/// `PartyDistributionType.name().replace('_', ' ')`.
fn loot_name(rule: crate::model::party::LootRule) -> &'static str {
    use crate::model::party::LootRule;
    match rule {
        LootRule::FindersKeepers => "FINDERS KEEPERS",
        LootRule::Random => "RANDOM",
        LootRule::RandomIncludingSpoil => "RANDOM INCLUDING SPOIL",
        LootRule::ByTurn => "BY TURN",
        LootRule::ByTurnIncludingSpoil => "BY TURN INCLUDING SPOIL",
    }
}

/// `//partyinfo [name]` — an unknown name falls back to the target.
pub(super) fn admin_partyinfo(world: &mut World, client_id: u32, object_id: i32, full: &str) {
    let target = rest(full, 16)
        .and_then(|name| world_player(world, name))
        .or_else(|| target::current(world, object_id));
    let Some(target) = target else {
        return;
    };
    if !world.objects.has_component::<Player>(&target) {
        send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
        return;
    }
    let name = name_of(world, target);
    let party = world
        .objects
        .get_component::<components::social::PartyRef>(&target)
        .and_then(|r| world.parties.get(&r.0));
    let Some(party) = party else {
        send_sys_message(world, client_id, &format!("{name} is not in a party."));
        return;
    };
    let (leader, rule, members) = (party.leader(), party.distribution, party.members.clone());
    let loot = format!(
        "<tr><td><table width=290 border=0 cellpadding=0 bgcolor=000000><tr><td align=center><font color=\"LEVEL\">Loot:</font> {}</td></tr></table></td></tr>",
        loot_name(rule)
    );
    let recall = format!(
        "<button value=\"Recall Party\" action=\"bypass -h admin_recall_party_menu {name}\" width=\"80\" height=\"27\" back=\"L2UI_CT1.Button_DF_Down\" fore=\"L2UI_CT1.Button_DF\">"
    );
    let mut text = String::from(
        "<tr><td><table width=290 border=0 cellpadding=2 bgcolor=333333><tr><td width=30 align=center><font color=\"LEVEL\">Lvl</font></td><td width=20></td><td width=110><font color=\"LEVEL\">Name</font></td><td width=110 align=center><font color=\"LEVEL\">Class</font></td></tr></table></td></tr>",
    );
    let mut color = true;
    for m in members {
        let Some(p) = world.objects.get_component::<Player>(&m) else {
            continue;
        };
        text.push_str(&format!(
            "<tr><td><table width=290 border=0 {}cellpadding=2><tr><td width=30 align=center>{}</td>",
            if color { "bgcolor=000000 " } else { "" },
            p.level
        ));
        if m == leader {
            text.push_str("<td width=20 align=center><img src=\"L2UI_CH3.party_leadericon\" width=12 height=12></td>");
        } else {
            text.push_str("<td width=20></td>");
        }
        text.push_str(&format!(
            "<td width=110><a action=\"bypass -h admin_character_info {0}\">{0}</a></td><td width=110 align=center>{1}</td></tr></table></td></tr>",
            p.name,
            class_name(world, p.class_id)
        ));
        color = !color;
    }
    super::menu::show_admin_html_replace(
        world,
        client_id,
        "partyinfo.htm",
        &[
            ("party_loot", loot),
            ("player", name),
            ("party", text),
            ("recall_party", recall),
        ],
    );
}

/// `//setnoble` — toggle the targeted player's, or the GM's own, nobless.
pub(super) fn admin_setnoble(world: &mut World, client_id: u32, object_id: i32, full: &str) {
    if full != "admin_setnoble" {
        return;
    }
    let player = target_player(world, object_id).unwrap_or(object_id);
    let noble = world
        .objects
        .get_component::<Player>(&player)
        .is_some_and(|p| p.is_noble);
    super::hero::set_noble(world, player, !noble);
    if player != object_id {
        let name = name_of(world, player);
        send_sys_message(
            world,
            client_id,
            &format!("You've changed nobless status of: {name}"),
        );
    }
    crate::game_loop::character::player_info::broadcast_user_info(world, player);
    send_message_to_player(world, player, "GM changed your nobless status!");
}

/// The three pools `//set_hp`, `//set_mp` and `//set_cp` write.
#[derive(Clone, Copy)]
pub(super) enum Vital {
    Hp,
    Mp,
    Cp,
}

/// `Double.parseDouble`: Java trims, and takes a trailing `d`/`f`.
pub(super) fn java_parse_double(s: &str) -> Option<f64> {
    let s = s.trim();
    let s = s.strip_suffix(['d', 'D', 'f', 'F']).unwrap_or(s);
    match s {
        "NaN" => Some(f64::NAN),
        "Infinity" | "+Infinity" => Some(f64::INFINITY),
        "-Infinity" => Some(f64::NEG_INFINITY),
        _ if s
            .chars()
            .any(|c| c.is_ascii_alphabetic() && !matches!(c, 'e' | 'E')) =>
        {
            None
        }
        _ => s.parse().ok(),
    }
}

/// `//set_hp|//set_mp|//set_cp <value>` on any targeted creature —
/// `setCurrentHp` and its siblings clamp to the max and broadcast the
/// gauge; a player also gets a UserInfo.
pub(super) fn admin_set_vital(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    full: &str,
    vital: Vital,
) {
    let Some(target) = target::current(world, object_id).filter(|t| is_creature(world, *t)) else {
        send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
        return;
    };
    let Some(value) = commons::util::java_split(full, " ")
        .get(1)
        .and_then(|v| java_parse_double(v))
    else {
        send_sys_message(
            world,
            client_id,
            match vital {
                Vital::Hp => "Usage: //set_hp 1000",
                Vital::Mp => "Usage: //set_mp 1000",
                Vital::Cp => "Usage: //set_cp 1000",
            },
        );
        return;
    };
    super::vitals::set_current_vital(world, target, vital, value);
    if world.objects.has_component::<Player>(&target) {
        crate::game_loop::character::player_info::send_user_info(world, target);
    }
}

/// `//set_pvp_flag` — flip a player's flag between 0 and 1 (a blinking 2
/// becomes 1).
pub(super) fn admin_set_pvp_flag(world: &mut World, client_id: u32, object_id: i32) {
    let Some(target) = target::current(world, object_id).filter(|t| {
        world.objects.has_component::<Player>(t) || servitor::owner_of(world, *t).is_some()
    }) else {
        send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
        return;
    };
    if !world.objects.has_component::<Player>(&target) {
        return;
    }
    let flag = world
        .objects
        .get_component::<components::combat::PvpState>(&target)
        .map_or(0, |s| i32::from(s.flag));
    crate::game_loop::combat::pvp::update_pvp_flag(world, target, (flag - 1).unsigned_abs() as u8);
}

/// Java's `Stat` names: `(name(), getValue(), the port's stat)`, for every
/// constant the port models.
const STATS: &[(&str, &str, crate::model::stats::Stat)] = {
    use crate::model::stats::Stat;
    &[
        ("MAX_HP", "maxHp", Stat::MaxHp),
        ("MAX_MP", "maxMp", Stat::MaxMp),
        ("MAX_CP", "maxCp", Stat::MaxCp),
        (
            "MAX_RECOVERABLE_HP",
            "maxRecoverableHp",
            Stat::MaxRecoverableHp,
        ),
        (
            "MAX_RECOVERABLE_MP",
            "maxRecoverableMp",
            Stat::MaxRecoverableMp,
        ),
        (
            "MAX_RECOVERABLE_CP",
            "maxRecoverableCp",
            Stat::MaxRecoverableCp,
        ),
        ("REGENERATE_HP_RATE", "regHp", Stat::RegenerateHpRate),
        ("REGENERATE_CP_RATE", "regCp", Stat::RegenerateCpRate),
        ("REGENERATE_MP_RATE", "regMp", Stat::RegenerateMpRate),
        (
            "ADDITIONAL_POTION_HP",
            "addPotionHp",
            Stat::AdditionalPotionHp,
        ),
        (
            "ADDITIONAL_POTION_MP",
            "addPotionMp",
            Stat::AdditionalPotionMp,
        ),
        (
            "ADDITIONAL_POTION_CP",
            "addPotionCp",
            Stat::AdditionalPotionCp,
        ),
        (
            "ADDITIONAL_POTION_HP_PER",
            "addPotionHpPer",
            Stat::AdditionalPotionHpPer,
        ),
        (
            "ADDITIONAL_POTION_MP_PER",
            "addPotionMpPer",
            Stat::AdditionalPotionMpPer,
        ),
        (
            "ADDITIONAL_POTION_CP_PER",
            "addPotionCpPer",
            Stat::AdditionalPotionCpPer,
        ),
        ("MANA_CHARGE", "manaCharge", Stat::ManaCharge),
        ("HEAL_EFFECT", "healEffect", Stat::HealEffect),
        ("HEAL_EFFECT_ADD", "healEffectAdd", Stat::HealEffectAdd),
        ("FEED_MODIFY", "feedModify", Stat::FeedModify),
        ("PHYSICAL_DEFENCE", "pDef", Stat::PhysicalDefence),
        ("MAGICAL_DEFENCE", "mDef", Stat::MagicalDefence),
        ("PHYSICAL_ATTACK", "pAtk", Stat::PhysicalAttack),
        ("MAGIC_ATTACK", "mAtk", Stat::MagicalAttack),
        (
            "WEAPON_BONUS_PHYSICAL_ATTACK",
            "weaponBonusPAtk",
            Stat::WeaponBonusPhysicalAttack,
        ),
        (
            "WEAPON_BONUS_PHYSICAL_ATTACK_MULTIPIER",
            "weaponBonusPAtkMultiplier",
            Stat::WeaponBonusPhysicalAttackMultiplier,
        ),
        (
            "WEAPON_BONUS_MAGIC_ATTACK",
            "weaponBonusMAtk",
            Stat::WeaponBonusMagicAttack,
        ),
        (
            "WEAPON_BONUS_MAGIC_ATTACK_MULTIPIER",
            "weaponBonusMAtkMultiplier",
            Stat::WeaponBonusMagicAttackMultiplier,
        ),
        (
            "MAGIC_ATTACK_BY_PHYSICAL_ATTACK",
            "mAtkByPAtk",
            Stat::MagicAttackByPhysicalAttack,
        ),
        (
            "PHYSICAL_ATTACK_SPEED",
            "pAtkSpd",
            Stat::PhysicalAttackSpeed,
        ),
        ("MAGIC_ATTACK_SPEED", "mAtkSpd", Stat::MagicAttackSpeed),
        ("SHIELD_DEFENCE", "sDef", Stat::ShieldDefence),
        (
            "SHIELD_DEFENCE_IGNORE_REMOVAL",
            "shieldDefIgnoreRemoval",
            Stat::ShieldDefenceIgnoreRemoval,
        ),
        (
            "SHIELD_DEFENCE_IGNORE_REMOVAL_ADD",
            "shieldDefIgnoreRemovalAdd",
            Stat::ShieldDefenceIgnoreRemovalAdd,
        ),
        ("CRITICAL_DAMAGE", "cAtk", Stat::CriticalDamage),
        ("CRITICAL_DAMAGE_ADD", "cAtkAdd", Stat::CriticalDamageAdd),
        ("HATE_ATTACK", "attackHate", Stat::HateAttack),
        ("REAR_DAMAGE_RATE", "rearDamage", Stat::RearDamageRate),
        (
            "IGNORE_REDUCE_DAMAGE",
            "ignoreReduceDamage",
            Stat::IgnoreReduceDamage,
        ),
        (
            "STATIC_PHYSICAL_ATTACK_SPEED",
            "staticPAtkSpeed",
            Stat::StaticPhysicalAttackSpeed,
        ),
        (
            "STATIC_MAGICAL_ATTACK_SPEED",
            "staticMAtkSpeed",
            Stat::StaticMagicalAttackSpeed,
        ),
        (
            "ELEMENTAL_SPIRIT_FIRE_ATTACK",
            "elementalSpiritFireAttack",
            Stat::ElementalSpiritFireAttack,
        ),
        (
            "ELEMENTAL_SPIRIT_WATER_ATTACK",
            "elementalSpiritWaterAttack",
            Stat::ElementalSpiritWaterAttack,
        ),
        (
            "ELEMENTAL_SPIRIT_WIND_ATTACK",
            "elementalSpiritWindAttack",
            Stat::ElementalSpiritWindAttack,
        ),
        (
            "ELEMENTAL_SPIRIT_EARTH_ATTACK",
            "elementalSpiritEarthAttack",
            Stat::ElementalSpiritEarthAttack,
        ),
        (
            "ELEMENTAL_SPIRIT_FIRE_DEFENSE",
            "elementalSpiritFireDefense",
            Stat::ElementalSpiritFireDefense,
        ),
        (
            "ELEMENTAL_SPIRIT_WATER_DEFENSE",
            "elementalSpiritWaterDefense",
            Stat::ElementalSpiritWaterDefense,
        ),
        (
            "ELEMENTAL_SPIRIT_WIND_DEFENSE",
            "elementalSpiritWindDefense",
            Stat::ElementalSpiritWindDefense,
        ),
        (
            "ELEMENTAL_SPIRIT_EARTH_DEFENSE",
            "elementalSpiritEarthDefense",
            Stat::ElementalSpiritEarthDefense,
        ),
        (
            "ELEMENTAL_SPIRIT_CRITICAL_RATE",
            "elementalSpiritCriticalRate",
            Stat::ElementalSpiritCriticalRate,
        ),
        (
            "ELEMENTAL_SPIRIT_CRITICAL_DAMAGE",
            "elementalSpiritCriticalDamage",
            Stat::ElementalSpiritCriticalDamage,
        ),
        (
            "ELEMENTAL_SPIRIT_BONUS_EXP",
            "elementalSpiritExp",
            Stat::ElementalSpiritBonusExp,
        ),
        (
            "PVP_PHYSICAL_ATTACK_DAMAGE",
            "pvpPhysDmg",
            Stat::PvpPhysicalAttackDamage,
        ),
        (
            "PVP_MAGICAL_SKILL_DAMAGE",
            "pvpMagicalDmg",
            Stat::PvpMagicalSkillDamage,
        ),
        (
            "PVP_PHYSICAL_SKILL_DAMAGE",
            "pvpPhysSkillsDmg",
            Stat::PvpPhysicalSkillDamage,
        ),
        (
            "PVP_PHYSICAL_ATTACK_DEFENCE",
            "pvpPhysDef",
            Stat::PvpPhysicalAttackDefence,
        ),
        (
            "PVP_MAGICAL_SKILL_DEFENCE",
            "pvpMagicalDef",
            Stat::PvpMagicalSkillDefence,
        ),
        (
            "PVP_PHYSICAL_SKILL_DEFENCE",
            "pvpPhysSkillsDef",
            Stat::PvpPhysicalSkillDefence,
        ),
        (
            "PVE_PHYSICAL_ATTACK_DAMAGE",
            "pvePhysDmg",
            Stat::PvePhysicalAttackDamage,
        ),
        (
            "PVE_PHYSICAL_SKILL_DAMAGE",
            "pvePhysSkillDmg",
            Stat::PvePhysicalSkillDamage,
        ),
        (
            "PVE_MAGICAL_SKILL_DAMAGE",
            "pveMagicalDmg",
            Stat::PveMagicalSkillDamage,
        ),
        (
            "PVE_PHYSICAL_ATTACK_DEFENCE",
            "pvePhysDef",
            Stat::PvePhysicalAttackDefence,
        ),
        (
            "PVE_PHYSICAL_SKILL_DEFENCE",
            "pvePhysSkillDef",
            Stat::PvePhysicalSkillDefence,
        ),
        (
            "PVE_MAGICAL_SKILL_DEFENCE",
            "pveMagicalDef",
            Stat::PveMagicalSkillDefence,
        ),
        (
            "PVE_RAID_PHYSICAL_ATTACK_DAMAGE",
            "pveRaidPhysDmg",
            Stat::PveRaidPhysicalAttackDamage,
        ),
        (
            "PVE_RAID_PHYSICAL_SKILL_DAMAGE",
            "pveRaidPhysSkillDmg",
            Stat::PveRaidPhysicalSkillDamage,
        ),
        (
            "PVE_RAID_MAGICAL_SKILL_DAMAGE",
            "pveRaidMagicalDmg",
            Stat::PveRaidMagicalSkillDamage,
        ),
        (
            "PVE_RAID_PHYSICAL_ATTACK_DEFENCE",
            "pveRaidPhysDef",
            Stat::PveRaidPhysicalAttackDefence,
        ),
        (
            "PVE_RAID_PHYSICAL_SKILL_DEFENCE",
            "pveRaidPhysSkillDef",
            Stat::PveRaidPhysicalSkillDefence,
        ),
        (
            "PVE_RAID_MAGICAL_SKILL_DEFENCE",
            "pveRaidMagicalDef",
            Stat::PveRaidMagicalSkillDefence,
        ),
        ("PVP_DAMAGE_TAKEN", "pvpDamageTaken", Stat::PvpDamageTaken),
        ("PVE_DAMAGE_TAKEN", "pveDamageTaken", Stat::PveDamageTaken),
        (
            "PVE_DAMAGE_TAKEN_MONSTER",
            "pveDamageTakenMonster",
            Stat::PveDamageTakenMonster,
        ),
        (
            "PVE_DAMAGE_TAKEN_RAID",
            "pveDamageTakenRaid",
            Stat::PveDamageTakenRaid,
        ),
        (
            "MAGIC_CRITICAL_DAMAGE",
            "mCritPower",
            Stat::MagicCriticalDamage,
        ),
        ("SKILL_POWER_ADD", "skillPowerAdd", Stat::SkillPowerAdd),
        (
            "PHYSICAL_SKILL_POWER",
            "physicalSkillPower",
            Stat::PhysicalSkillPower,
        ),
        (
            "MAGICAL_SKILL_POWER",
            "magicalSkillPower",
            Stat::MagicalSkillPower,
        ),
        (
            "PHYSICAL_SKILL_CRITICAL_DAMAGE",
            "cAtkSkill",
            Stat::PhysicalSkillCriticalDamage,
        ),
        (
            "PHYSICAL_SKILL_CRITICAL_DAMAGE_ADD",
            "cAtkSkillAdd",
            Stat::PhysicalSkillCriticalDamageAdd,
        ),
        (
            "MAGIC_CRITICAL_DAMAGE_ADD",
            "mCritPowerAdd",
            Stat::MagicCriticalDamageAdd,
        ),
        ("SHIELD_DEFENCE_RATE", "rShld", Stat::ShieldDefenceRate),
        ("CRITICAL_RATE", "critRate", Stat::CriticalRate),
        (
            "CRITICAL_RATE_SKILL",
            "physicalSkillCriticalRate",
            Stat::CriticalRateSkill,
        ),
        (
            "ADD_MAX_MAGIC_CRITICAL_RATE",
            "addMaxMagicCritRate",
            Stat::AddMaxMagicCriticalRate,
        ),
        (
            "ADD_MAX_PHYSICAL_CRITICAL_RATE",
            "addMaxPhysicalCritRate",
            Stat::AddMaxPhysicalCriticalRate,
        ),
        (
            "ADD_MAX_PHYSICAL_SKILL_CRITICAL_RATE",
            "addMaxPhysicalSkillCritRate",
            Stat::AddMaxPhysicalSkillCriticalRate,
        ),
        ("MAGIC_CRITICAL_RATE", "mCritRate", Stat::MagicCriticalRate),
        (
            "MAGIC_CRITICAL_RATE_BY_CRITICAL_RATE",
            "mCritRateByRCrit",
            Stat::MagicCriticalRateByCriticalRate,
        ),
        (
            "DEFENCE_CRITICAL_RATE",
            "defCritRate",
            Stat::DefenceCriticalRate,
        ),
        (
            "DEFENCE_CRITICAL_RATE_ADD",
            "defCritRateAdd",
            Stat::DefenceCriticalRateAdd,
        ),
        (
            "DEFENCE_MAGIC_CRITICAL_RATE",
            "defMCritRate",
            Stat::DefenceMagicCriticalRate,
        ),
        (
            "DEFENCE_MAGIC_CRITICAL_RATE_ADD",
            "defMCritRateAdd",
            Stat::DefenceMagicCriticalRateAdd,
        ),
        (
            "DEFENCE_CRITICAL_DAMAGE",
            "defCritDamage",
            Stat::DefenceCriticalDamage,
        ),
        (
            "DEFENCE_MAGIC_CRITICAL_DAMAGE",
            "defMCritDamage",
            Stat::DefenceMagicCriticalDamage,
        ),
        (
            "DEFENCE_MAGIC_CRITICAL_DAMAGE_ADD",
            "defMCritDamageAdd",
            Stat::DefenceMagicCriticalDamageAdd,
        ),
        (
            "DEFENCE_CRITICAL_DAMAGE_ADD",
            "defCritDamageAdd",
            Stat::DefenceCriticalDamageAdd,
        ),
        (
            "DEFENCE_PHYSICAL_SKILL_CRITICAL_DAMAGE",
            "defCAtkSkill",
            Stat::DefencePhysicalSkillCriticalDamage,
        ),
        (
            "DEFENCE_PHYSICAL_SKILL_CRITICAL_DAMAGE_ADD",
            "defCAtkSkillAdd",
            Stat::DefencePhysicalSkillCriticalDamageAdd,
        ),
        (
            "DEFENCE_PHYSICAL_SKILL_CRITICAL_RATE",
            "defPhysSkillCritRate",
            Stat::DefencePhysicalSkillCriticalRate,
        ),
        (
            "DEFENCE_PHYSICAL_SKILL_CRITICAL_RATE_ADD",
            "defPhysSkillCritRateAdd",
            Stat::DefencePhysicalSkillCriticalRateAdd,
        ),
        (
            "DEFENCE_IGNORE_REMOVAL",
            "defIgnoreRemoval",
            Stat::DefenceIgnoreRemoval,
        ),
        (
            "DEFENCE_IGNORE_REMOVAL_ADD",
            "defIgnoreRemovalAdd",
            Stat::DefenceIgnoreRemovalAdd,
        ),
        (
            "AREA_OF_EFFECT_DAMAGE_DEFENCE",
            "aoeDamageDefence",
            Stat::AreaOfEffectDamageDefence,
        ),
        (
            "AREA_OF_EFFECT_DAMAGE_DEFENCE_ADD",
            "aoeDamageDefenceAdd",
            Stat::AreaOfEffectDamageDefenceAdd,
        ),
        (
            "AREA_OF_EFFECT_DAMAGE_MODIFY",
            "aoeDamageModify",
            Stat::AreaOfEffectDamageModify,
        ),
        ("BLOW_RATE", "blowRate", Stat::BlowRate),
        (
            "BLOW_RATE_DEFENCE",
            "blowRateDefence",
            Stat::BlowRateDefence,
        ),
        ("BONUS_EXP_PET", "bonusExpPet", Stat::BonusExpPet),
        ("BONUS_EXP", "bonusExp", Stat::BonusExp),
        ("BONUS_SP", "bonusSp", Stat::BonusSp),
        ("BONUS_DROP_ADENA", "bonusDropAdena", Stat::BonusDropAdena),
        ("BONUS_DROP_RATE", "bonusDropRate", Stat::BonusDropRate),
        (
            "BONUS_DROP_RATE_LCOIN",
            "bonusDropRateLCoin",
            Stat::BonusDropRateLcoin,
        ),
        ("ATTACK_CANCEL", "cancel", Stat::AttackCancel),
        (
            "ARMOR_BONUS_MAGICAL_DEFENCE",
            "armorBonusMagicalDefence",
            Stat::ArmorBonusMagicalDefence,
        ),
        (
            "ARMOR_BONUS_PHYSICAL_DEFENCE",
            "armorBonusPhysicalDefence",
            Stat::ArmorBonusPhysicalDefence,
        ),
        ("ACCURACY_COMBAT", "accCombat", Stat::AccuracyCombat),
        ("ACCURACY_MAGIC", "accMagic", Stat::AccuracyMagic),
        ("EVASION_RATE", "rEvas", Stat::EvasionRate),
        ("MAGIC_EVASION_RATE", "mEvas", Stat::MagicEvasionRate),
        (
            "PHYSICAL_ATTACK_RANGE",
            "pAtkRange",
            Stat::PhysicalAttackRange,
        ),
        ("MAGIC_ATTACK_RANGE", "mAtkRange", Stat::MagicAttackRange),
        ("ATTACK_COUNT_MAX", "atkCountMax", Stat::AttackCountMax),
        (
            "PHYSICAL_POLEARM_TARGET_SINGLE",
            "polearmSingleTarget",
            Stat::PhysicalPolearmTargetSingle,
        ),
        ("SPEED_LIMIT", "speedLimit", Stat::SpeedLimit),
        ("RUN_SPEED", "runSpd", Stat::RunSpeed),
        ("WALK_SPEED", "walkSpd", Stat::WalkSpeed),
        ("SWIM_RUN_SPEED", "fastSwimSpd", Stat::SwimRunSpeed),
        ("SWIM_WALK_SPEED", "slowSimSpd", Stat::SwimWalkSpeed),
        ("STATIC_SPEED", "staticSpeed", Stat::StaticSpeed),
        ("STAT_STR", "STR", Stat::StatStr),
        ("STAT_CON", "CON", Stat::StatCon),
        ("STAT_DEX", "DEX", Stat::StatDex),
        ("STAT_INT", "INT", Stat::StatInt),
        ("STAT_WIT", "WIT", Stat::StatWit),
        ("STAT_MEN", "MEN", Stat::StatMen),
        ("BREATH", "breath", Stat::Breath),
        ("FALL", "fall", Stat::Fall),
        (
            "FISHING_EXP_SP_BONUS",
            "fishingExpSpBonus",
            Stat::FishingExpSpBonus,
        ),
        ("ENCHANT_RATE", "enchantRate", Stat::EnchantRate),
        ("DAMAGE_ZONE_VULN", "damageZoneVuln", Stat::DamageZoneVuln),
        ("RESIST_DISPEL_BUFF", "cancelVuln", Stat::ResistDispelBuff),
        (
            "RESIST_ABNORMAL_DEBUFF",
            "debuffVuln",
            Stat::ResistAbnormalDebuff,
        ),
        ("FIRE_RES", "fireRes", Stat::FireRes),
        ("WIND_RES", "windRes", Stat::WindRes),
        ("WATER_RES", "waterRes", Stat::WaterRes),
        ("EARTH_RES", "earthRes", Stat::EarthRes),
        ("HOLY_RES", "holyRes", Stat::HolyRes),
        ("DARK_RES", "darkRes", Stat::DarkRes),
        ("MAGIC_SUCCESS_RES", "magicSuccRes", Stat::MagicSuccessRes),
        (
            "ABNORMAL_RESIST_PHYSICAL",
            "abnormalResPhysical",
            Stat::AbnormalResistPhysical,
        ),
        (
            "ABNORMAL_RESIST_MAGICAL",
            "abnormalResMagical",
            Stat::AbnormalResistMagical,
        ),
        (
            "REAL_DAMAGE_RESIST",
            "realDamageResist",
            Stat::RealDamageResist,
        ),
        ("FIRE_POWER", "firePower", Stat::FirePower),
        ("WATER_POWER", "waterPower", Stat::WaterPower),
        ("WIND_POWER", "windPower", Stat::WindPower),
        ("EARTH_POWER", "earthPower", Stat::EarthPower),
        ("HOLY_POWER", "holyPower", Stat::HolyPower),
        ("DARK_POWER", "darkPower", Stat::DarkPower),
        (
            "REFLECT_DAMAGE_PERCENT",
            "reflectDam",
            Stat::ReflectDamagePercent,
        ),
        (
            "REFLECT_DAMAGE_PERCENT_DEFENSE",
            "reflectDamDef",
            Stat::ReflectDamagePercentDefense,
        ),
        (
            "REFLECT_SKILL_MAGIC",
            "reflectSkillMagic",
            Stat::ReflectSkillMagic,
        ),
        (
            "REFLECT_SKILL_PHYSIC",
            "reflectSkillPhysic",
            Stat::ReflectSkillPhysic,
        ),
        (
            "VENGEANCE_SKILL_MAGIC_DAMAGE",
            "vengeanceMdam",
            Stat::VengeanceSkillMagicDamage,
        ),
        (
            "VENGEANCE_SKILL_PHYSICAL_DAMAGE",
            "vengeancePdam",
            Stat::VengeanceSkillPhysicalDamage,
        ),
        (
            "ABSORB_DAMAGE_PERCENT",
            "absorbDam",
            Stat::AbsorbDamagePercent,
        ),
        (
            "ABSORB_DAMAGE_DEFENCE",
            "absorbDamDefence",
            Stat::AbsorbDamageDefence,
        ),
        (
            "TRANSFER_DAMAGE_SUMMON_PERCENT",
            "transDam",
            Stat::TransferDamageSummonPercent,
        ),
        ("MANA_SHIELD_PERCENT", "manaShield", Stat::ManaShieldPercent),
        (
            "TRANSFER_DAMAGE_TO_PLAYER",
            "transDamToPlayer",
            Stat::TransferDamageToPlayer,
        ),
        (
            "ABSORB_MANA_DAMAGE_PERCENT",
            "absorbDamMana",
            Stat::AbsorbManaDamagePercent,
        ),
        ("WEIGHT_LIMIT", "weightLimit", Stat::WeightLimit),
        ("WEIGHT_PENALTY", "weightPenalty", Stat::WeightPenalty),
        ("INVENTORY_NORMAL", "inventoryLimit", Stat::InventoryNormal),
        ("STORAGE_PRIVATE", "whLimit", Stat::StoragePrivate),
        ("TRADE_SELL", "PrivateSellLimit", Stat::TradeSell),
        ("TRADE_BUY", "PrivateBuyLimit", Stat::TradeBuy),
        ("RECIPE_DWARVEN", "DwarfRecipeLimit", Stat::RecipeDwarven),
        ("RECIPE_COMMON", "CommonRecipeLimit", Stat::RecipeCommon),
        ("SKILL_MASTERY", "skillMastery", Stat::SkillMastery),
        (
            "SKILL_MASTERY_RATE",
            "skillMasteryRate",
            Stat::SkillMasteryRate,
        ),
        (
            "VITALITY_CONSUME_RATE",
            "vitalityConsumeRate",
            Stat::VitalityConsumeRate,
        ),
        (
            "VITALITY_EXP_RATE",
            "vitalityExpRate",
            Stat::VitalityExpRate,
        ),
        (
            "MAGIC_LAMP_EXP_RATE",
            "magicLampExpRate",
            Stat::MagicLampExpRate,
        ),
        ("LAMP_BONUS_EXP", "LampBonusExp", Stat::LampBonusExp),
        (
            "LAMP_BONUS_BUFFS_COUNT",
            "LampBonusBuffCount",
            Stat::LampBonusBuffsCount,
        ),
        (
            "HENNA_SLOTS_AVAILABLE",
            "hennaSlots",
            Stat::HennaSlotsAvailable,
        ),
        ("MAX_SOULS", "maxSouls", Stat::MaxSouls),
        (
            "REDUCE_EXP_LOST_BY_PVP",
            "reduceExpLostByPvp",
            Stat::ReduceExpLostByPvp,
        ),
        (
            "REDUCE_EXP_LOST_BY_MOB",
            "reduceExpLostByMob",
            Stat::ReduceExpLostByMob,
        ),
        (
            "REDUCE_EXP_LOST_BY_RAID",
            "reduceExpLostByRaid",
            Stat::ReduceExpLostByRaid,
        ),
        ("BROOCH_JEWELS", "broochJewels", Stat::BroochJewels),
        ("AGATHION_SLOTS", "agathionSlots", Stat::AgathionSlots),
        ("MAX_CUBIC", "cubicCount", Stat::MaxCubic),
        ("BEAST_POINTS_ADD", "beastPointsAdd", Stat::BeastPointsAdd),
        ("DAMAGE_LIMIT", "damageCap", Stat::DamageLimit),
        ("MAX_MOMENTUM", "maxMomentum", Stat::MaxMomentum),
        (
            "STAT_BONUS_SKILL_CRITICAL",
            "statSkillCritical",
            Stat::StatBonusSkillCritical,
        ),
        (
            "CRAFTING_CRITICAL",
            "craftingCritical",
            Stat::CraftingCritical,
        ),
        ("SHOTS_BONUS", "shotBonus", Stat::ShotsBonus),
        (
            "SOULSHOT_RESISTANCE",
            "soulshotResistance",
            Stat::SoulshotResistance,
        ),
        (
            "SPIRITSHOT_RESISTANCE",
            "spiritshotResistance",
            Stat::SpiritshotResistance,
        ),
        (
            "WORLD_CHAT_POINTS",
            "worldChatPoints",
            Stat::WorldChatPoints,
        ),
        (
            "IMMOBILE_DAMAGE_BONUS",
            "immobileBonus",
            Stat::ImmobileDamageBonus,
        ),
        (
            "IMMOBILE_DAMAGE_RESIST",
            "immobileResist",
            Stat::ImmobileDamageResist,
        ),
        ("CRAFT_RATE", "CraftRate", Stat::CraftRate),
        (
            "ELIXIR_USAGE_LIMIT",
            "elixirUsageLimit",
            Stat::ElixirUsageLimit,
        ),
        (
            "RESURRECTION_FEE_MODIFIER",
            "resurrectionFeeModifier",
            Stat::ResurrectionFeeModifier,
        ),
    ]
};

/// `Stat.values()` matched against `name()` or `getValue()`, case-blind.
fn find_stat(name: &str) -> Option<(&'static str, crate::model::stats::Stat)> {
    STATS
        .iter()
        .find(|(n, v, _)| name.eq_ignore_ascii_case(n) || name.eq_ignore_ascii_case(v))
        .map(|&(n, _, s)| (n, s))
}

/// Recompute after a fixed-value change: Java `recalculateStats(true)`.
fn refresh_stats(world: &mut World, target: i32) {
    if world.objects.has_component::<Player>(&target) {
        helpers::recalculate_player_stats_and_vitals(world, target);
        crate::game_loop::character::player_info::broadcast_user_info(world, target);
    }
}

/// `//setparam <stat> <value>` — a fixed value for the stat on any targeted
/// creature.
pub(super) fn admin_setparam(world: &mut World, client_id: u32, object_id: i32, full: &str) {
    let Some(target) = target::current(world, object_id).filter(|t| is_creature(world, *t)) else {
        send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
        return;
    };
    let tokens: Vec<&str> = full.split_whitespace().collect();
    let (Some(stat_name), Some(value)) = (tokens.get(1), tokens.get(2)) else {
        send_sys_message(world, client_id, "Syntax: //setparam <stat> <value>");
        return;
    };
    let Some((name, stat)) = find_stat(stat_name) else {
        send_sys_message(world, client_id, "Couldn't find such stat!");
        return;
    };
    let Some(value) = java_parse_double(value) else {
        send_sys_message(world, client_id, "Syntax: //setparam <stat> <value>");
        return;
    };
    if value >= 0.0 {
        if !world
            .objects
            .has_component::<components::stats::StatModifiers>(&target)
        {
            world
                .objects
                .add_components(&target, components::stats::StatModifiers::default());
        }
        if let Some(m) = world
            .objects
            .get_component_mut::<components::stats::StatModifiers>(&target)
        {
            m.fixed.insert(stat, value);
        }
        refresh_stats(world, target);
        send_sys_message(
            world,
            client_id,
            &format!("Fixed stat: {name} has been set to {}", java_double(value)),
        );
    } else {
        send_sys_message(world, client_id, "Non negative values are only allowed!");
    }
}

/// `//unsetparam <stat>`.
pub(super) fn admin_unsetparam(world: &mut World, client_id: u32, object_id: i32, full: &str) {
    let Some(target) = target::current(world, object_id).filter(|t| is_creature(world, *t)) else {
        send_sm_bare_to_client(world, client_id, sm_ids::INVALID_TARGET);
        return;
    };
    let Some(stat_name) = full.split_whitespace().nth(1) else {
        send_sys_message(world, client_id, "Syntax: //unsetparam <stat>");
        return;
    };
    let Some((name, stat)) = find_stat(stat_name) else {
        send_sys_message(world, client_id, "Couldn't find such stat!");
        return;
    };
    if let Some(m) = world
        .objects
        .get_component_mut::<components::stats::StatModifiers>(&target)
    {
        m.fixed.remove(&stat);
    }
    refresh_stats(world, target);
    send_sys_message(
        world,
        client_id,
        &format!("Fixed stat: {name} has been removed."),
    );
}

//! The `SchemeBuffer` NPC (`entity/actor/instance/SchemeBuffer`, Thiago,
//! 50008) and `SchemeBufferTable`'s player schemes.
//!
//! The NPC's pages are `data/html/mods/SchemeBuffer/`:
//! - The main page has the manual buff lists by category, Heal, Auto Buff
//!   and Remove Buffs.
//! - The scheme list ("Macro Support") creates, edits, deletes and uses
//!   named schemes.
//! - A scheme pays `BufferStaticCostPerBuff` for each skill, or the skills'
//!   prices when that is not set, in `BufferItemId`.
//!
//! The schemes are keyed by the player's object id. Their names are matched
//! without regard to case and listed in that order. At most
//! `BufferMaxSchemesPerChar` are kept, the same at load. Java saves the whole
//! table at shutdown. The port writes each change through, the same rows.
//!
//! Java quirks kept:
//! - A manual buff, Heal, Auto Buff and Remove Buffs are free.
//! - Selecting a skill into a scheme checks only that the skill exists, not
//!   that the buffer offers it. Using the scheme then skips it, and the
//!   next load drops it.
//! - The edit page lists the skills at level 1, and counts buffs and dances
//!   by level 1. The manual page and the casts use the buffer's level.
//! - A scheme named "none" cannot have skills selected.
//! - Any page can be edited by name, even a scheme that does not exist, which
//!   then shows as empty.
//! - The fee wraps in `int`.

use std::collections::BTreeMap;

use crate::game_loop::helpers::{self, send_message};
use crate::world::World;

const PAGE_LIMIT: usize = 6;
const SCHEME_NAME_MAX_LENGTH: usize = 14;
const TYPES_PER_ROW: usize = 4;
const UI_WIDTH: i32 = 280;
const ICON_COL_WIDTH: i32 = 40;
const BTN_COL_WIDTH: i32 = 40;
const NAME_COL_WIDTH: i32 = UI_WIDTH - ICON_COL_WIDTH - BTN_COL_WIDTH;
const FOOT_LEFT_W: i32 = 70;
const FOOT_RIGHT_W: i32 = 70;
const FOOT_CENTER_W: i32 = UI_WIDTH - FOOT_LEFT_W - FOOT_RIGHT_W;

/// One player's schemes: `String.CASE_INSENSITIVE_ORDER` key → (the name as
/// first written, its skill ids).
pub type PlayerSchemes = BTreeMap<String, (String, Vec<i32>)>;

/// The `CASE_INSENSITIVE_ORDER` key.
fn ci(name: &str) -> String {
    name.to_uppercase().to_lowercase()
}

/// `getPlayerSchemes`.
pub(crate) fn player_schemes(world: &World, oid: i32) -> Option<&PlayerSchemes> {
    world.buffer_schemes.get(&oid)
}

/// `getScheme`: empty when there is no such scheme.
pub(crate) fn scheme(world: &World, oid: i32, name: &str) -> Vec<i32> {
    player_schemes(world, oid)
        .and_then(|s| s.get(&ci(name)))
        .map(|(_, skills)| skills.clone())
        .unwrap_or_default()
}

fn store(world: &World, oid: i32, name: &str, skills: &[i32]) {
    let _ = world.db.send(crate::db::DbCommand::StoreBufferScheme {
        object_id: oid,
        scheme_name: name.to_string(),
        skills: skills
            .iter()
            .map(|id| id.to_string())
            .collect::<Vec<_>>()
            .join(","),
    });
}

/// `setScheme`, without the write (the load uses it too). Refused past
/// `BufferMaxSchemesPerChar` for a new name.
pub(crate) fn set_scheme_in_memory(world: &mut World, oid: i32, name: &str, skills: Vec<i32>) {
    let max = world.cfg.custom_misc.buffer_max_schemes;
    let schemes = world.buffer_schemes.entry(oid).or_default();
    let key = ci(name);
    if schemes.len() >= max && !schemes.contains_key(&key) {
        return;
    }
    match schemes.get_mut(&key) {
        Some(entry) => entry.1 = skills,
        None => {
            schemes.insert(key, (name.to_string(), skills));
        }
    }
}

/// `deleteScheme`.
fn delete_scheme(world: &mut World, oid: i32, name: &str) {
    let Some(schemes) = world.buffer_schemes.get_mut(&oid) else {
        return;
    };
    let removed = schemes.remove(&ci(name));
    if schemes.is_empty() {
        world.buffer_schemes.remove(&oid);
    }
    if let Some((stored, _)) = removed {
        let _ = world.db.send(crate::db::DbCommand::DeleteBufferScheme {
            object_id: oid,
            scheme_name: stored,
        });
    }
}

/// `addSkillToScheme` and `removeSkillFromScheme`.
fn edit_scheme(world: &mut World, oid: i32, name: &str, skill_id: i32, add: bool) {
    let Some((stored, skills)) = world
        .buffer_schemes
        .get_mut(&oid)
        .and_then(|s| s.get_mut(&ci(name)))
    else {
        return;
    };
    if add == skills.contains(&skill_id) {
        return;
    }
    if add {
        skills.push(skill_id);
    } else if let Some(i) = skills.iter().position(|&s| s == skill_id) {
        skills.remove(i);
    }
    let (stored, skills) = (stored.clone(), skills.clone());
    store(world, oid, &stored, &skills);
}

/// `parseUnsignedInt`: digits only, within `int`.
fn parse_unsigned(value: &str) -> Option<i32> {
    if value.is_empty() || !value.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    value.parse::<i32>().ok()
}

/// `NumberFormat.getInstance(Locale.ENGLISH)`.
fn group_thousands(n: i32) -> String {
    let digits = n.unsigned_abs().to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    if n < 0 { format!("-{out}") } else { out }
}

/// `getFee`.
fn fee(world: &World, skills: &[i32]) -> i32 {
    let static_cost = world.cfg.custom_misc.buffer_static_cost_per_buff;
    if static_cost > 0 {
        return (skills.len() as i32).wrapping_mul(static_cost);
    }
    skills
        .iter()
        .filter_map(|&id| world.data.scheme_buffer.available_buff(id))
        .fold(0i32, |acc, h| acc.wrapping_add(h.price))
}

/// `getCountOf`, by the level-1 skill.
fn count_of(world: &World, skills: &[i32], dances: bool) -> usize {
    skills
        .iter()
        .filter(|&&id| {
            crate::game_loop::skills::skill_by_id(world, id, 1)
                .is_some_and(|s| s.is_dance() == dances)
        })
        .count()
}

/// `getStat().getMaxBuffCount()`: `MaxBuffAmount` plus the slots a buff
/// adds.
fn max_buff_count(world: &World, oid: i32) -> i32 {
    let bonus = world
        .objects
        .get_component::<crate::model::components::stats::StatModifiers>(&oid)
        .and_then(|m| m.add.get(&crate::model::stats::Stat::MaxBuffSlots).copied())
        .unwrap_or(0.0) as i32;
    world.data.combat_caps.max_buff_count + bonus
}

fn summons(world: &World, oid: i32) -> Vec<i32> {
    [
        crate::game_loop::servitor::pet_of(world, oid),
        crate::game_loop::servitor::servitor_of(world, oid),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// `getHtmlPath`: `<id>.htm` for 0, `<id>-<value>.htm` otherwise.
pub(crate) fn html_path(world: &World, npc_id: i32, value: i32) -> String {
    let file = if value == 0 {
        npc_id.to_string()
    } else {
        format!("{npc_id}-{value}")
    };
    format!("{}data/html/mods/SchemeBuffer/{file}.htm", world.data.root)
}

/// `NpcHtmlMessage.setFile` and the replacements, `%objectId%` last.
fn send_page(world: &World, client_id: u32, npc: i32, value: i32, replace: &[(&str, String)]) {
    let npc_id = crate::game_loop::npc::npc_id_of(world, npc).unwrap_or(0);
    let path = html_path(world, npc_id, value);
    let mut html = crate::data::htm_cache::read_htm_for_client(world, client_id, &path)
        .unwrap_or_else(|| format!("<html><body>My text is missing:<br>{path}</body></html>"));
    for (token, value) in replace {
        html = html.replace(token, value);
    }
    html = html.replace("%objectId%", &npc.to_string());
    helpers::send_to_client(
        world,
        client_id,
        crate::network::server_packets::npc_html_message(npc, &html),
    );
}

fn apply(world: &mut World, npc: i32, target: i32, skill_id: i32, level: i32) {
    if let Some(skill) = crate::game_loop::skills::skill_by_id(world, skill_id, level) {
        crate::game_loop::skills::effects::apply_skill_effects(world, npc, target, &skill);
    }
}

/// `skill.applyEffects(this, ...)` on the player, or on the pet and every
/// servitor.
fn apply_to(world: &mut World, npc: i32, player: i32, to_summons: bool, skill_id: i32, level: i32) {
    if to_summons {
        for summon in summons(world, player) {
            apply(world, npc, summon, skill_id, level);
        }
    } else {
        apply(world, npc, player, skill_id, level);
    }
}

/// `SchemeBuffer.onBypassFeedback`. `false` hands the command to
/// `Npc.onBypassFeedback`.
pub(crate) fn bypass(world: &mut World, client_id: u32, oid: i32, npc: i32, command: &str) -> bool {
    if command.is_empty() {
        return true;
    }
    let replaced = command.replace("createscheme ", "createscheme;");
    // `StringTokenizer(..., ";")` skips empty tokens.
    let mut st = replaced.split(';').filter(|t| !t.is_empty());
    let Some(current) = st.next() else {
        return true;
    };
    let rest: Vec<&str> = st.collect();
    let mut st = rest.iter().copied();
    if current.starts_with("menu") {
        main_menu(world, client_id, npc);
    } else if current.starts_with("cleanup") {
        crate::game_loop::skills::effects::expire_active_buffs(world, oid);
        for summon in summons(world, oid) {
            crate::game_loop::skills::effects::expire_active_buffs(world, summon);
        }
        main_menu(world, client_id, npc);
    } else if current.starts_with("heal") {
        crate::game_loop::admin::vitals::heal_creature(world, oid);
        for summon in summons(world, oid) {
            crate::game_loop::admin::vitals::heal_creature(world, summon);
        }
        main_menu(world, client_id, npc);
    } else if current.starts_with("support") {
        give_buffs_window(world, client_id, oid, npc);
    } else if current.starts_with("givebuffs") {
        let Some(name) = st.next() else {
            return true;
        };
        // The cost in the bypass is ignored.
        st.next();
        if !player_schemes(world, oid).is_some_and(|s| s.contains_key(&ci(name))) {
            send_message(world, client_id, "This scheme name is invalid.");
            give_buffs_window(world, client_id, oid, npc);
            return true;
        }
        let to_summons = st.next().is_some_and(|t| t.eq_ignore_ascii_case("pet"));
        if to_summons && summons(world, oid).is_empty() {
            send_message(world, client_id, "You don't have a pet.");
            return true;
        }
        let skills = scheme(world, oid, name);
        let cost = fee(world, &skills);
        let item = world.cfg.custom_misc.buffer_item_id;
        if cost == 0
            || crate::game_loop::character::inventory::destroy_item_by_item_id(
                world,
                client_id,
                oid,
                item,
                i64::from(cost),
                true,
            )
        {
            for id in skills {
                if let Some(level) = world.data.scheme_buffer.available_buff(id).map(|h| h.level) {
                    apply_to(world, npc, oid, to_summons, id, level);
                }
            }
        }
    } else if current.starts_with("editschemes") {
        if rest.len() < 3 {
            return true;
        }
        let (group, name) = (rest[0], rest[1]);
        let Some(page) = parse_unsigned(rest[2]) else {
            return true;
        };
        edit_scheme_window(world, client_id, oid, npc, group, name, page);
    } else if current.starts_with("skill") {
        if rest.len() < 4 {
            return true;
        }
        let (group, name) = (rest[0], rest[1]);
        let (Some(skill_id), Some(page)) = (parse_unsigned(rest[2]), parse_unsigned(rest[3]))
        else {
            return true;
        };
        if !player_schemes(world, oid).is_some_and(|s| s.contains_key(&ci(name))) {
            send_message(world, client_id, "This scheme name is invalid.");
            give_buffs_window(world, client_id, oid, npc);
            return true;
        }
        let skills = scheme(world, oid, name);
        if current.starts_with("skillselect") && !name.eq_ignore_ascii_case("none") {
            let max_level = world.data.skill_data.max_level(skill_id);
            let skill = (max_level > 0)
                .then(|| crate::game_loop::skills::skill_by_id(world, skill_id, max_level))
                .flatten();
            let Some(skill) = skill else {
                edit_scheme_window(world, client_id, oid, npc, group, name, page);
                return true;
            };
            if !skills.contains(&skill_id) {
                if skill.is_dance() {
                    if (count_of(world, &skills, true) as i32) < world.cfg.character.max_dance_count
                    {
                        edit_scheme(world, oid, name, skill_id, true);
                    } else {
                        send_message(
                            world,
                            client_id,
                            "This scheme has reached the maximum amount of dances/songs.",
                        );
                    }
                } else if (count_of(world, &skills, false) as i32) < max_buff_count(world, oid) {
                    edit_scheme(world, oid, name, skill_id, true);
                } else {
                    send_message(
                        world,
                        client_id,
                        "This scheme has reached the maximum amount of buffs.",
                    );
                }
            }
        } else if current.starts_with("skillunselect") {
            edit_scheme(world, oid, name, skill_id, false);
        }
        edit_scheme_window(world, client_id, oid, npc, group, name, page);
    } else if current.starts_with("createscheme") {
        let too_long = format!("Scheme's name must contain up to {SCHEME_NAME_MAX_LENGTH} chars.");
        let Some(raw) = st.next() else {
            send_message(world, client_id, &too_long);
            return true;
        };
        let name = raw.trim();
        if name.is_empty() || name.encode_utf16().count() > SCHEME_NAME_MAX_LENGTH {
            send_message(world, client_id, &too_long);
            return true;
        }
        let normalized: String = name
            .chars()
            .filter(|c| !matches!(c, ' ' | '.' | ',' | ';' | ':' | '-' | '+' | '!' | '?'))
            .collect();
        if normalized.is_empty() || !normalized.chars().all(char::is_alphanumeric) {
            send_message(
                world,
                client_id,
                "Please use plain alphanumeric characters.",
            );
            return true;
        }
        if let Some(schemes) = player_schemes(world, oid) {
            if schemes.len() >= world.cfg.custom_misc.buffer_max_schemes {
                send_message(
                    world,
                    client_id,
                    "Maximum schemes amount is already reached.",
                );
                return true;
            }
            if schemes.contains_key(&ci(name)) {
                send_message(world, client_id, "The scheme name already exists.");
                return true;
            }
        }
        set_scheme_in_memory(world, oid, name, Vec::new());
        store(world, oid, name, &[]);
        give_buffs_window(world, client_id, oid, npc);
    } else if current.starts_with("deletescheme") {
        let Some(name) = st.next() else {
            send_message(world, client_id, "This scheme name is invalid.");
            give_buffs_window(world, client_id, oid, npc);
            return true;
        };
        delete_scheme(world, oid, name);
        give_buffs_window(world, client_id, oid, npc);
    } else if current.starts_with("manual") {
        let category = st.next().unwrap_or("Buffs");
        let mut page = 1;
        if let Some(token) = st.next() {
            let Some(parsed) = parse_unsigned(token) else {
                main_menu(world, client_id, npc);
                return true;
            };
            page = parsed;
        }
        let target = st.next().unwrap_or("me");
        manual_window(world, client_id, npc, category, page, target);
    } else if current.starts_with("castbuff") {
        if rest.len() < 4 {
            return true;
        }
        let (skill_id, category, page, target) = (
            parse_unsigned(rest[0]),
            rest[1],
            parse_unsigned(rest[2]),
            rest[3],
        );
        let (Some(skill_id), Some(page)) = (skill_id, page) else {
            return true;
        };
        let to_summons = target.eq_ignore_ascii_case("pet");
        if to_summons && summons(world, oid).is_empty() {
            send_message(world, client_id, "You don't have a pet.");
            manual_window(world, client_id, npc, category, page, target);
            return true;
        }
        if let Some(level) = world
            .data
            .scheme_buffer
            .available_buff_in(category, skill_id)
            .map(|h| h.level)
        {
            apply_to(world, npc, oid, to_summons, skill_id, level);
        }
        manual_window(world, client_id, npc, category, page, target);
    } else if current.starts_with("autobuff") {
        auto_buff(world, client_id, oid, npc, st.next().unwrap_or("me"));
    } else {
        return false;
    }
    true
}

fn main_menu(world: &World, client_id: u32, npc: i32) {
    send_page(world, client_id, npc, 0, &[]);
}

/// `showGiveBuffsWindow`.
fn give_buffs_window(world: &World, client_id: u32, oid: i32, npc: i32) {
    let mut sb = String::new();
    match player_schemes(world, oid).filter(|s| !s.is_empty()) {
        None => sb.push_str("<font color=\"LEVEL\">You haven't defined any scheme.</font>"),
        Some(schemes) => {
            for (name, skills) in schemes.values() {
                let cost = fee(world, skills);
                sb.push_str(&format!(
                    "<font color=\"LEVEL\">{name} [{} skill(s)]{}</font><br1>",
                    skills.len(),
                    if cost > 0 {
                        format!(" - cost: {}", group_thousands(cost))
                    } else {
                        String::new()
                    }
                ));
                sb.push_str(&format!("<a action=\"bypass npc_%objectId%_givebuffs;{name};{cost}\">Use on Me</a>&nbsp;|&nbsp;"));
                sb.push_str(&format!("<a action=\"bypass npc_%objectId%_givebuffs;{name};{cost};pet\">Use on Pet</a>&nbsp;|&nbsp;"));
                sb.push_str(&format!("<a action=\"bypass npc_%objectId%_editschemes;Buffs;{name};1\">Edit</a>&nbsp;|&nbsp;"));
                sb.push_str(&format!(
                    "<a action=\"bypass npc_%objectId%_deletescheme;{name}\">Delete</a><br>"
                ));
            }
        }
    }
    send_page(
        world,
        client_id,
        npc,
        1,
        &[
            ("%schemes%", sb),
            (
                "%max_schemes%",
                world.cfg.custom_misc.buffer_max_schemes.to_string(),
            ),
        ],
    );
}

/// `showEditSchemeWindow`.
fn edit_scheme_window(
    world: &World,
    client_id: u32,
    oid: i32,
    npc: i32,
    group: &str,
    name: &str,
    page: i32,
) {
    let skills = scheme(world, oid, name);
    let count = format!(
        "{} / {} buffs, {} / {} dances/songs",
        count_of(world, &skills, false),
        max_buff_count(world, oid),
        count_of(world, &skills, true),
        world.cfg.character.max_dance_count
    );
    send_page(
        world,
        client_id,
        npc,
        2,
        &[
            ("%schemename%", name.to_string()),
            ("%count%", count),
            ("%typesframe%", types_frame(world, group, name)),
            (
                "%skilllistframe%",
                group_skill_list(world, oid, npc, group, name, page),
            ),
        ],
    );
}

/// `HtmlUtil.countPageNumber`, then the clamp to `[1, max]`.
fn page_slice(len: usize, page: i32) -> (usize, usize, usize) {
    let max = len.div_ceil(PAGE_LIMIT);
    let page = (page.max(0) as usize).min(max).max(1);
    let start = (page - 1) * PAGE_LIMIT;
    (page, max, start)
}

fn row_open(row: usize) -> String {
    if row.is_multiple_of(2) {
        format!("<table width=\"{UI_WIDTH}\" bgcolor=\"000000\"><tr>")
    } else {
        format!("<table width=\"{UI_WIDTH}\"><tr>")
    }
}

fn skill_cells(icon: &str, name: &str, desc: &str) -> String {
    format!(
        "<td height=40 width={ICON_COL_WIDTH} align=center><img src=\"{icon}\" width=32 height=32></td><td width={NAME_COL_WIDTH}>{name}<br1><font color=\"B09878\">{desc}</font></td>"
    )
}

fn button(value: &str, action: &str) -> String {
    format!(
        "<td width={BTN_COL_WIDTH} align=center><button value=\"{value}\" action=\"bypass {action}\" width=32 height=25 back=\"L2UI_CT1.Button_DF_Down\" fore=\"L2UI_CT1.Button_DF\"></td>"
    )
}

const ROW_END: &str = "</tr></table><img src=\"L2UI.SquareGray\" width=280 height=1>";

/// The Previous / Page / Next footer; `link(page)` is the bypass for a page.
fn footer(page: usize, max: usize, link: impl Fn(usize) -> String) -> String {
    let mut sb = format!(
        "<br1><img src=\"L2UI.SquareGray\" width={UI_WIDTH} height=1><table width=\"{UI_WIDTH}\" bgcolor=000000><tr>"
    );
    if page > 1 {
        sb.push_str(&format!(
            "<td align=left width={FOOT_LEFT_W}><a action=\"bypass {}\">Previous</a></td>",
            link(page - 1)
        ));
    } else {
        sb.push_str(&format!("<td align=left width={FOOT_LEFT_W}>Previous</td>"));
    }
    sb.push_str(&format!(
        "<td align=center width={FOOT_CENTER_W}>Page {page}</td>"
    ));
    if page < max {
        sb.push_str(&format!(
            "<td align=right width={FOOT_RIGHT_W}><a action=\"bypass {}\">Next</a></td>",
            link(page + 1)
        ));
    } else {
        sb.push_str(&format!("<td align=right width={FOOT_RIGHT_W}>Next</td>"));
    }
    sb.push_str(ROW_END);
    sb
}

/// `getGroupSkillList`.
fn group_skill_list(
    world: &World,
    oid: i32,
    npc: i32,
    group: &str,
    name: &str,
    page: i32,
) -> String {
    let all = world.data.scheme_buffer.skill_ids_of(group);
    if all.is_empty() {
        return "That group doesn't contain any skills.".to_string();
    }
    let (page, max, start) = page_slice(all.len(), page);
    let shown = &all[start..(start + PAGE_LIMIT).min(all.len())];
    let chosen = scheme(world, oid, name);
    let mut sb = String::new();
    let mut row = 0;
    for &id in shown {
        let Some(holder) = world.data.scheme_buffer.available_buff(id) else {
            continue;
        };
        let Some(skill) = crate::game_loop::skills::skill_by_id(world, id, 1) else {
            continue;
        };
        sb.push_str(&row_open(row));
        sb.push_str(&skill_cells(&skill.icon, &skill.name, &holder.description));
        let (value, verb) = if chosen.contains(&id) {
            ("-", "skillunselect")
        } else {
            ("+", "skillselect")
        };
        sb.push_str(&button(
            value,
            &format!("npc_%objectId%_{verb};{group};{name};{id};{page}"),
        ));
        sb.push_str(ROW_END);
        row += 1;
    }
    sb.push_str(&footer(page, max, |p| {
        format!("npc_{npc}_editschemes;{group};{name};{p}")
    }));
    sb
}

/// `getTypesFrame`.
fn types_frame(world: &World, group: &str, name: &str) -> String {
    let mut sb = String::from("<table>");
    let mut count = 0;
    for kind in world.data.scheme_buffer.skill_types() {
        if count == 0 {
            sb.push_str("<tr>");
        }
        if group.eq_ignore_ascii_case(kind) {
            sb.push_str(&format!("<td width=65>{kind}</td>"));
        } else {
            sb.push_str(&format!(
                "<td width=65><a action=\"bypass npc_%objectId%_editschemes;{kind};{name};1\">{kind}</a></td>"
            ));
        }
        count += 1;
        if count == TYPES_PER_ROW {
            sb.push_str("</tr>");
            count = 0;
        }
    }
    if count != 0 {
        sb.push_str("</tr>");
    }
    sb.push_str("</table>");
    sb
}

/// `showManualWindow`.
fn manual_window(world: &World, client_id: u32, npc: i32, category: &str, page: i32, target: &str) {
    let all = world.data.scheme_buffer.skill_ids_of(category);
    if all.is_empty() {
        send_message(
            world,
            client_id,
            "That category doesn't contain any skills.",
        );
        return;
    }
    let (page, max, start) = page_slice(all.len(), page);
    let shown = &all[start..(start + PAGE_LIMIT).min(all.len())];
    let half = UI_WIDTH / 2;
    let tab = |label: &str, kind: &str| {
        if target.eq_ignore_ascii_case(kind) {
            format!("<font color=\"LEVEL\">{label}</font>")
        } else {
            format!("<a action=\"bypass npc_{npc}_manual;{category};{page};{kind}\">{label}</a>")
        }
    };
    let mut sb = format!(
        "<table width=\"{UI_WIDTH}\"><tr><td width=\"{half}\" align=\"center\">{}</td><td width=\"{half}\" align=\"center\">{}</td></tr></table><br1>",
        tab("Me", "me"),
        tab("Pet", "pet")
    );
    let mut row = 0;
    for &id in shown {
        let Some(holder) = world.data.scheme_buffer.available_buff(id) else {
            continue;
        };
        let Some(skill) = crate::game_loop::skills::skill_by_id(world, id, holder.level) else {
            continue;
        };
        sb.push_str(&row_open(row));
        sb.push_str(&skill_cells(&skill.icon, &skill.name, &holder.description));
        sb.push_str(&button(
            "+",
            &format!("npc_{npc}_castbuff;{id};{category};{page};{target}"),
        ));
        sb.push_str(ROW_END);
        row += 1;
    }
    sb.push_str(&footer(page, max, |p| {
        format!("npc_{npc}_manual;{category};{p};{target}")
    }));
    sb.push_str(&format!(
        "<br1><center><a action=\"bypass npc_{npc}_menu\">Back</a></center>"
    ));
    send_page(
        world,
        client_id,
        npc,
        3,
        &[("%category%", category.to_string()), ("%skills%", sb)],
    );
}

/// `applyAutoBuff`.
fn auto_buff(world: &mut World, client_id: u32, oid: i32, npc: i32, target: &str) {
    let to_summons = target.eq_ignore_ascii_case("pet");
    if to_summons && summons(world, oid).is_empty() {
        send_message(world, client_id, "You don't have a pet.");
        main_menu(world, client_id, npc);
        return;
    }
    let class_id = world
        .objects
        .get_component::<crate::model::Player>(&oid)
        .map_or(-1, |p| p.class_id);
    let category = if crate::model::class_names::is_mage(class_id) {
        "MAGE_GROUP"
    } else {
        "FIGHTER_GROUP"
    };
    let skills = world.data.scheme_buffer.skill_ids_of(category).to_vec();
    if skills.is_empty() {
        send_message(
            world,
            client_id,
            "Auto buff configuration is not available.",
        );
        main_menu(world, client_id, npc);
        return;
    }
    for id in skills {
        if let Some(level) = world.data.scheme_buffer.available_buff(id).map(|h| h.level) {
            apply_to(world, npc, oid, to_summons, id, level);
        }
    }
    send_message(world, client_id, "Auto buff applied successfully!");
    main_menu(world, client_id, npc);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_and_pages_as_java() {
        assert_eq!(group_thousands(1_234_567), "1,234,567");
        assert_eq!(group_thousands(999), "999");
        assert_eq!(parse_unsigned("12"), Some(12));
        assert_eq!(parse_unsigned("-1"), None);
        assert_eq!(parse_unsigned("+1"), None);
        assert_eq!(parse_unsigned("99999999999"), None);
        assert_eq!(page_slice(13, 9), (3, 3, 12));
        assert_eq!(page_slice(13, 0), (1, 3, 0));
    }
}

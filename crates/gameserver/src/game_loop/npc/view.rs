//! Port of `handlers/bypasshandlers/NpcViewMod` — the shift-click NPC info
//! window (`AltGameViewNpc`). Java routes a non-GM shift-click on an NPC
//! through `Action` case 1 → `Npc.onActionShift` → `NpcActionShift`, whose
//! `ALT_GAME_VIEWNPC` branch calls `NpcViewMod.sendNpcView`; the info window's
//! "Show Drop" button then bypasses back here (`bypass NpcViewMod dropList
//! DROP <objId> [page]`). Entry points: [`send_npc_view`] (the window) and
//! [`handle_npc_view_bypass`] (the button router).
//!
//! The **GM** branch of `NpcActionShift` (the admin `npcinfo.htm` window) is
//! the sibling [`admin::npc_info`](npc_info); `handle_action`
//! picks between the two exactly like Java's `isGM()` test.
//!
//! All four verbs are handled: `view` (Info.htm), `skills` (Skills.htm),
//! `aggrolist` (AggroList.htm) and `droplist` (DropList.htm) — the last three
//! reached from the admin `npcinfo.htm` buttons and the info window's own
//! "Show Drop"/"Show Spoil" pair. `dropList` covers both the `DROP` and
//! `SPOIL` scopes.
//!
//! Two channel details that are easy to get wrong and were, until 2026-08-01:
//! - Info/Skills/AggroList go out as `new NpcHtmlMessage()` — the **no-arg**
//!   ctor, i.e. npcObjId `0`, not the NPC's object id.
//! - The drop list is **not** an NPC dialog at all: Java sends it through
//!   `Util.sendCBHtml`, the chunked community-board channel that `DropList.htm`
//!   is laid out for and whose ceiling the 16000-char row budget assumes.

use crate::data::npc_data::{DropHolder, NpcTemplate};
use crate::game_loop::combat::target;
use crate::game_loop::community_board;
use crate::game_loop::helpers::{format_amount, send_to_client};
use crate::network::server_packets;
use crate::world::World;

const DROP_LIST_ITEMS_PER_PAGE: usize = 10;

/// `NpcViewMod.sendNpcView`: the `data/html/mods/NpcView/Info.htm` window —
/// name, HP/MP gauges, respawn, the combat-stat block and the attribute block. The caller has
/// already set the player's target, matching `NpcActionShift`.
pub(crate) fn send_npc_view(world: &World, client_id: u32, npc_object_id: i32) {
    use crate::model::components::stats::{Speeds, Vitals};
    let Some(npc) = world
        .objects
        .get_component::<crate::model::npc::Npc>(&npc_object_id)
    else {
        return;
    };
    let Some(t) = npc.template(world) else { return };
    let (Some(vitals), Some(speeds), Some(stats)) = (
        world.objects.get_component::<Vitals>(&npc_object_id),
        world.objects.get_component::<Speeds>(&npc_object_id),
        world
            .objects
            .get_component::<crate::model::components::stats::CombatStats>(&npc_object_id),
    ) else {
        return;
    };

    let mut html = read_view_htm(world, client_id, "Info.htm");

    let mut set = |needle: &str, value: &str| html = html.replace(needle, value);
    set("%name%", &t.name);
    set(
        "%hpGauge%",
        &gauge(
            250,
            vitals.cur_hp as i64,
            vitals.max_hp as i64,
            GaugeKind::Hp,
        ),
    );
    set(
        "%mpGauge%",
        &gauge(
            250,
            vitals.cur_mp as i64,
            vitals.max_mp as i64,
            GaugeKind::Mp,
        ),
    );
    set("%respawn%", &respawn_text(npc));
    set("%atktype%", &attack_type_name(world, t));
    set("%atkrange%", &stats.atk_range.to_string());
    set("%patk%", &(stats.p_atk as i64).to_string());
    set("%pdef%", &(stats.p_def as i64).to_string());
    set("%matk%", &(stats.m_atk as i64).to_string());
    set("%mdef%", &(stats.m_def as i64).to_string());
    set("%atkspd%", &stats.p_atk_spd.to_string());
    set("%castspd%", &stats.m_atk_spd.to_string());
    set("%critrate%", &(stats.crit_hit as i64).to_string());
    set("%evasion%", &stats.evasion.to_string());
    set("%accuracy%", &stats.accuracy.to_string());
    set("%speed%", &(speeds.move_speed() as i64).to_string());
    let (ele_atk, ele_atk_value, ele_def) =
        crate::game_loop::skills::effects::damage::element_readout(world, npc_object_id);
    set("%attributeatktype%", ele_atk);
    set("%attributeatkvalue%", &ele_atk_value.to_string());
    set("%attributefire%", &ele_def[0].to_string());
    set("%attributewater%", &ele_def[1].to_string());
    set("%attributewind%", &ele_def[2].to_string());
    set("%attributeearth%", &ele_def[3].to_string());
    set("%attributeholy%", &ele_def[4].to_string());
    set("%attributedark%", &ele_def[5].to_string());
    set("%dropListButtons%", &drop_list_buttons(t, npc_object_id));

    // Java `new NpcHtmlMessage()` — the **no-arg** ctor, so the window carries
    // npcObjId 0 and its bypasses are not bound to the NPC (Java's
    // `HtmlActionCache` origin). All three NpcViewMod pages do this.
    send_to_client(world, client_id, server_packets::npc_html_message(0, &html));
}

/// `bypass NpcViewMod <verb> …` router — the `Info.htm` buttons *and* the
/// admin `npcinfo.htm` ones (`view`/`skills`/`aggrolist`). Java's `view`,
/// `skills` and `aggrolist` all take an optional object id and fall back to
/// the player's current target; `dropList` requires its two arguments.
pub(crate) fn handle_npc_view_bypass(world: &World, client_id: u32, object_id: i32, command: &str) {
    let mut it = command.split_whitespace();
    it.next(); // "NpcViewMod"
    let Some(verb) = it.next() else { return };
    let verb = verb.to_ascii_lowercase();
    if verb == "droplist" {
        // `dropList <DROP|SPOIL|LUCKY> <objId> [page]` — Java bails when fewer
        // than two tokens follow. The scope is `Enum.valueOf(DropType)`:
        // case-sensitive, and LUCKY (no list of its own) reads the death
        // drops. A page that does not parse is a `NumberFormatException`.
        let Some(scope) = it.next() else { return };
        if !matches!(scope, "DROP" | "SPOIL" | "LUCKY") {
            return;
        }
        let Some(npc_object_id) = it.next().and_then(|s| s.parse::<i32>().ok()) else {
            return;
        };
        let page = match it.next() {
            Some(p) => match p.parse::<i32>() {
                Ok(page) => page,
                Err(_) => return,
            },
            None => 0,
        };
        if world
            .objects
            .has_component::<crate::model::npc::Npc>(&npc_object_id)
        {
            send_npc_drop_list(world, client_id, npc_object_id, scope, page);
        }
        return;
    }
    // The shared `target = <objId argument> else player.getTarget()` prologue.
    // An argument that does not parse returns at once; a non-NPC target (or a
    // stale id) is Java's `npc == null` → drop.
    let target = match it.next() {
        Some(arg) => match arg.parse::<i32>() {
            Ok(id) => Some(id),
            Err(_) => return,
        },
        None => target::current(world, object_id),
    };
    let Some(npc_object_id) =
        target.filter(|id| world.objects.has_component::<crate::model::npc::Npc>(id))
    else {
        return;
    };
    match verb.as_str() {
        "view" => send_npc_view(world, client_id, npc_object_id),
        "skills" => send_npc_skill_view(world, client_id, npc_object_id),
        "aggrolist" => send_aggro_list_view(world, client_id, npc_object_id),
        _ => {}
    }
}

/// `NpcViewMod.sendNpcSkillView` — `data/html/mods/NpcView/Skills.htm`, one
/// icon/name/id/level row per skill the NPC carries. Java reads
/// `npc.getSkills()`, which the `Creature` ctor filled from the template's
/// `<skillList>`, so the template list is the same set.
fn send_npc_skill_view(world: &World, client_id: u32, npc_object_id: i32) {
    let Some(npc) = world
        .objects
        .get_component::<crate::model::npc::Npc>(&npc_object_id)
    else {
        return;
    };
    let Some(t) = npc.template(world) else { return };

    let mut rows = String::new();
    for &(skill_id, level) in &t.skill_list {
        // An id/level the skill parser didn't produce is simply absent from
        // Java's map too (`addSkill` of a null skill is a no-op).
        let Some(skill) = world.data.skill_data.get(skill_id, level) else {
            continue;
        };
        rows.push_str(&format!(
            "<table width=277 height=32 cellspacing=0 background=\"L2UI_CT1.Windows.Windows_DF_TooltipBG\">\
             <tr><td width=32><img src=\"{}\" width=32 height=32></td>\
             <td width=110>{}</td>\
             <td width=45 align=center>{}</td>\
             <td width=35 align=center>{}</td></tr></table>",
            skill.icon, skill.name, skill.id, skill.level
        ));
    }

    let html = read_view_htm(world, client_id, "Skills.htm")
        .replace("%skills%", &rows)
        .replace("%npc_name%", &t.name)
        .replace("%npcId%", &t.id.to_string());
    send_to_client(world, client_id, server_packets::npc_html_message(0, &html));
}

/// `NpcViewMod.sendAggroListView` — `data/html/mods/NpcView/AggroList.htm`,
/// one name/hate/damage row per aggro entry. Java guards on `isAttackable()`,
/// so a non-Attackable NPC shows an empty list rather than no page.
fn send_aggro_list_view(world: &World, client_id: u32, npc_object_id: i32) {
    let Some(npc) = world
        .objects
        .get_component::<crate::model::npc::Npc>(&npc_object_id)
    else {
        return;
    };
    let Some(t) = npc.template(world) else { return };

    let mut rows = String::new();
    if t.is_attackable_class()
        && let Some(aggro) = world
            .objects
            .get_component::<crate::model::npc::AggroList>(&npc_object_id)
    {
        for (attacker_oid, info) in &aggro.0 {
            // Java prints "NULL" for an attacker reference that has gone away
            // (`a.getAttacker() != null ? … : "NULL"`); ours is an object id,
            // so a despawned/logged-out attacker is the same case.
            let name = attacker_name(world, *attacker_oid).unwrap_or_else(|| "NULL".to_string());
            rows.push_str(&format!(
                "<table width=277 height=32 cellspacing=0 background=\"L2UI_CT1.Windows.Windows_DF_TooltipBG\">\
                 <tr><td width=110>{name}</td>\
                 <td width=60 align=center>{}</td>\
                 <td width=60 align=center>{}</td></tr></table>",
                info.hate as i64, info.damage as i64
            ));
        }
    }

    let html = read_view_htm(world, client_id, "AggroList.htm")
        .replace("%aggrolist%", &rows)
        .replace("%npc_name%", &t.name)
        .replace("%npcId%", &t.id.to_string())
        // The Refresh button re-issues the bypass, so this one *is* the
        // object id, not the template id.
        .replace("%objid%", &npc_object_id.to_string());
    send_to_client(world, client_id, server_packets::npc_html_message(0, &html));
}

/// A player's name, else an NPC's template name — whatever holds the aggro.
fn attacker_name(world: &World, object_id: i32) -> Option<String> {
    if let Some(p) = world
        .objects
        .get_component::<crate::model::Player>(&object_id)
    {
        return Some(p.name.clone());
    }
    let npc = world
        .objects
        .get_component::<crate::model::npc::Npc>(&object_id)?;
    Some(npc.template(world)?.name.clone())
}

/// One of the `data/html/mods/NpcView/*` windows. Java's `setFile` sends the
/// packet even when the file is missing, with its "My Text is missing" page.
fn read_view_htm(world: &World, client_id: u32, file: &str) -> String {
    let path = format!("data/html/mods/NpcView/{file}");
    let full = format!("{}{path}", world.data.root);
    crate::data::htm_cache::read_htm_for_client(world, client_id, full)
        .unwrap_or_else(|| format!("<html><body>My Text is missing:<br>{path}</body></html>"))
}

/// `NpcViewMod.getDropListButtons`: a "Show Drop" button when the NPC has any
/// death drops (grouped or ungrouped) and a "Show Spoil" button when it carries
/// a `<spoil>` list — side by side, each present only if its list is non-empty
/// (Java builds the same two-cell row).
fn drop_list_buttons(t: &NpcTemplate, npc_object_id: i32) -> String {
    let has_drops = !t.drop_list_death.is_empty() || !t.drop_groups.is_empty();
    let has_spoil = !t.drop_list_spoil.is_empty();
    if !has_drops && !has_spoil {
        return String::new();
    }
    let mut cells = String::new();
    if has_drops {
        cells.push_str(&format!(
            "<td align=center><button value=\"Show Drop\" width=100 height=25 \
             action=\"bypass NpcViewMod dropList DROP {npc_object_id}\" \
             back=\"L2UI_CT1.Button_DF_Calculator_Down\" fore=\"L2UI_CT1.Button_DF_Calculator\"></td>"
        ));
    }
    if has_spoil {
        cells.push_str(&format!(
            "<td align=center><button value=\"Show Spoil\" width=100 height=25 \
             action=\"bypass NpcViewMod dropList SPOIL {npc_object_id}\" \
             back=\"L2UI_CT1.Button_DF_Calculator_Down\" fore=\"L2UI_CT1.Button_DF_Calculator\"></td>"
        ));
    }
    format!("<table width=275 cellpadding=0 cellspacing=0><tr>{cells}</tr></table>")
}

/// `NpcViewMod.sendNpcDropList` for the `DROP` and `SPOIL` scopes: the death
/// drop list (ungrouped drops plus every group's drops scaled by the group
/// chance) or the spoil list, sorted by item id, paginated 10-per-page, each
/// row showing the server-rate amount and chance.
///
/// The rates are the viewing player's, through [`drop_view_rates`]; a line
/// whose chance comes to 0 is left out. An NPC with no list of the asked kind
/// gets no page: Java's template keeps `null` for a missing list, and the
/// handler returns (or throws, for SPOIL) before drawing.
fn send_npc_drop_list(
    world: &World,
    client_id: u32,
    npc_object_id: i32,
    scope_token: &str,
    page_value: i32,
) {
    let is_spoil = scope_token == "SPOIL";
    let Some(npc) = world
        .objects
        .get_component::<crate::model::npc::Npc>(&npc_object_id)
    else {
        return;
    };
    let Some(t) = npc.template(world) else { return };
    let Some(player) = crate::game_loop::helpers::player_of(world, client_id) else {
        return;
    };

    // The list to show: the spoil list, or the combined death list (ungrouped
    // drops, then each group's drops with the group chance folded into the item
    // chance — Java `chance / 100`).
    let no_list = if is_spoil {
        t.drop_list_spoil.is_empty()
    } else {
        t.drop_list_death.is_empty() && t.drop_groups.is_empty()
    };
    if no_list {
        return;
    }
    let mut drop_list: Vec<DropHolder> = if is_spoil {
        t.drop_list_spoil.clone()
    } else {
        t.drop_list_death.clone()
    };
    if !is_spoil {
        for group in &t.drop_groups {
            let group_chance = group.chance / 100.0;
            for d in &group.items {
                drop_list.push(DropHolder {
                    item_id: d.item_id,
                    min: d.min,
                    max: d.max,
                    chance: d.chance * group_chance,
                    lucky: false,
                });
            }
        }
    }
    drop_list.sort_by_key(|d| d.item_id);

    let mut pages = drop_list.len() / DROP_LIST_ITEMS_PER_PAGE;
    if DROP_LIST_ITEMS_PER_PAGE * pages < drop_list.len() {
        pages += 1;
    }

    let mut pages_sb = String::new();
    if pages > 1 {
        pages_sb.push_str("<table><tr>");
        for i in 0..pages {
            pages_sb.push_str(&format!(
                "<td align=center><button value=\"{}\" width=20 height=20 \
                 action=\"bypass NpcViewMod dropList {} {} {}\" \
                 back=\"L2UI_CT1.Button_DF_Calculator_Down\" fore=\"L2UI_CT1.Button_DF_Calculator\"></td>",
                i + 1,
                scope_token,
                npc_object_id,
                i
            ));
        }
        pages_sb.push_str("</tr></table>");
    }

    // Java's arithmetic, a negative page included: `start` is 0 unless the
    // page is positive, and `end` runs from the page itself, so page -1 shows
    // nothing.
    let page = page_value.min(pages as i32 - 1);
    let per_page = DROP_LIST_ITEMS_PER_PAGE as i32;
    let start = if page > 0 { page * per_page } else { 0 } as usize;
    let end = (page * per_page + per_page).clamp(0, drop_list.len() as i32) as usize;

    // Two balanced columns, like Java (`leftHeight`/`rightHeight`).
    let mut left_sb = String::new();
    let mut right_sb = String::new();
    let (mut left_h, mut right_h) = (0i32, 0i32);
    let mut limit_reached = "";
    for d in drop_list.get(start..end).unwrap_or_default() {
        let (rate_chance, rate_amount) =
            drop_view_rates(world, player, t.is_raid(), is_spoil, d.item_id);
        // "Do not display zero chance drops."
        if rate_chance == 0.0 {
            continue;
        }
        let name = world
            .data
            .item_data
            .get(d.item_id)
            .map(|i| i.name.as_str())
            .unwrap_or("Unknown item");

        let min = (d.min as f64 * rate_amount) as i64;
        let max = (d.max as f64 * rate_amount) as i64;
        let amount = if min == max {
            format_amount(min)
        } else {
            format!("{} - {}", format_amount(min), format_amount(max))
        };
        let chance = format_chance((d.chance * rate_chance).min(100.0));
        // Java `item.getIcon()`, with `icon.etc_question_mark_i00` only when the
        // template declares none (`ItemData::icon` applies that same fallback).
        let icon = world.data.item_data.icon(d.item_id);

        let row = format!(
            "<table width=332 cellpadding=2 cellspacing=0 background=\"L2UI_CT1.Windows.Windows_DF_TooltipBG\">\
             <tr><td width=32 valign=top>\
             <button width=\"32\" height=\"32\" back=\"{icon}\" fore=\"{icon}\" itemtooltip=\"{}\"></td>\
             <td fixwidth=300 align=center><font name=\"hs9\" color=\"CD9000\">{}</font></td></tr>\
             <tr><td width=32></td><td width=300><table width=295 cellpadding=0 cellspacing=0>\
             <tr><td width=48 align=right valign=top><font color=\"LEVEL\">Amount:</font></td>\
             <td width=247 align=center>{}</td></tr>\
             <tr><td width=48 align=right valign=top><font color=\"LEVEL\">Chance:</font></td>\
             <td width=247 align=center>{}%</td></tr></table></td></tr>\
             <tr><td width=32></td><td width=300>&nbsp;</td></tr></table>",
            d.item_id, name, amount, chance
        );

        if row.len() + left_sb.len() + right_sb.len() < 16000 {
            if left_h >= right_h + 64 {
                right_sb.push_str(&row);
                right_h += 64;
            } else {
                left_sb.push_str(&row);
                left_h += 64;
            }
        } else {
            limit_reached = "<br><center>Too many drops! Could not display them all!</center>";
        }
    }

    let Some(template_html) = crate::data::htm_cache::read_htm_for_client(
        world,
        client_id,
        format!("{}data/html/mods/NpcView/DropList.htm", world.data.root),
    ) else {
        return;
    };
    let body =
        format!("<table><tr><td>{left_sb}</td><td>{right_sb}</td></tr></table>{limit_reached}");
    let html = template_html
        .replace("%name%", &t.name)
        .replace("%dropListButtons%", &drop_list_buttons(t, npc_object_id))
        .replace("%pages%", &pages_sb)
        .replace("%items%", &body);
    // Java `Util.sendCBHtml` — the drop list is a **community-board** page, not
    // an NPC dialog: DropList.htm is laid out for the wide board window, and
    // the 16000-char budget above is sized for the chunked `ShowBoard` channel
    // rather than `NpcHtmlMessage`'s much smaller ceiling.
    community_board::send_cb_html(world, client_id, &html);
}

/// Java `DecimalFormat("0.00##")` — at least 2 decimals, at most 4, with the
/// 3rd/4th dropped when they are zero (`1.5` → `1.50`, `0.012345` → `0.0123`).
fn format_chance(value: f64) -> String {
    let mut s = format!("{value:.4}");
    let dot = s.find('.').expect("{:.4} always writes a decimal point");
    // Trim trailing zeros, but never below two decimals ("1.5000" → "1.50").
    while s.ends_with('0') && (s.len() - dot - 1) > 2 {
        s.pop();
    }
    s
}

/// `Creature.getAttackType`, formatted like Java
/// `CommonUtil.capitalizeFirst(name.toLowerCase())`.
pub(in crate::game_loop) fn attack_type_name(world: &World, t: &NpcTemplate) -> String {
    let wt = crate::game_loop::combat::ranged::npc_attack_type(world, t);
    capitalize_first(&format!("{wt:?}").to_ascii_lowercase())
}

fn capitalize_first(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_ascii_uppercase().to_string() + c.as_str(),
        None => String::new(),
    }
}

/// `NpcViewMod.sendNpcView`'s respawn line: "None" when the spawn never
/// respawns, else the delay in the coarsest whole time unit (Java's
/// `TimeUnit` sweep), with a `min-max` range when randomised.
fn respawn_text(npc: &crate::model::npc::Npc) -> String {
    if npc.respawn_secs == 0 {
        return "None".to_string();
    }
    // Match `death.rs`'s in-repo convention for the randomised window.
    let min_s = (npc.respawn_secs - npc.respawn_random_secs).max(0) as i64;
    let max_s = (npc.respawn_secs + npc.respawn_random_secs) as i64;
    const UNITS: [(i64, &str); 4] = [
        (86400, "Days"),
        (3600, "Hours"),
        (60, "Minutes"),
        (1, "Seconds"),
    ];
    let (div, unit) = UNITS
        .into_iter()
        .find(|(u, _)| min_s % u == 0 && max_s % u == 0)
        .unwrap_or((1, "Seconds"));
    if npc.respawn_random_secs > 0 {
        format!("{}-{} {unit}", min_s / div, max_s / div)
    } else {
        format!("{} {unit}", min_s / div)
    }
}

pub(crate) enum GaugeKind {
    Hp,
    Mp,
}

/// `HtmlUtil.getGauge` with `displayAsPercentage = false` — a filled bar over a
/// `current / max` label, as `getHpGauge`/`getMpGauge` call it in `sendNpcView`
/// and `DoorShiftClick`.
pub(crate) fn gauge(width: i64, current_value: i64, max: i64, kind: GaugeKind) -> String {
    let (bg, fg) = match kind {
        GaugeKind::Hp => (
            "L2UI_CT1.Gauges.Gauge_DF_Large_HP_bg_Center",
            "L2UI_CT1.Gauges.Gauge_DF_Large_HP_Center",
        ),
        GaugeKind::Mp => (
            "L2UI_CT1.Gauges.Gauge_DF_Large_MP_bg_Center",
            "L2UI_CT1.Gauges.Gauge_DF_Large_MP_Center",
        ),
    };
    let image_height = if matches!(kind, GaugeKind::Hp) {
        21
    } else {
        17
    };
    let current = current_value.min(max);
    // A door has no MP: Java's `(long) (0.0 / 0 * width)` is NaN cast to 0,
    // and the label still reads `0 / 0`.
    let fill = if max > 0 {
        ((current as f64 / max as f64) * width as f64) as i64
    } else {
        0
    };
    let td_width = (width - 10) / 2;
    format!(
        "<table width={width} cellpadding=0 cellspacing=0><tr>\
         <td background=\"{bg}\"><img src=\"{fg}\" width={fill} height={image_height}></td></tr>\
         <tr><td align=center><table cellpadding=0 cellspacing=-13><tr><td>\
         <table cellpadding=0 cellspacing=0><tr>\
         <td width={td_width} align=right>{current}</td>\
         <td width=10 align=center>/</td>\
         <td width={td_width}>{max}</td>\
         </tr></table></td></tr></table></td></tr></table>"
    )
}

/// The real-time rate chain `NpcViewMod.sendNpcDropList` and
/// `DropSearchBoard` both run for a drop line, at `player`'s rates:
/// `(rateChance, rateAmount)`.
///
/// `SPOIL`: the spoil multipliers, the premium spoil rates, then
/// `BONUS_SPOIL_RATE`. Otherwise: the per-item rate (a per-item adena chance
/// capped at 100), else the herb, raid or death multiplier, for the chance
/// and the amount alike; the premium rates ([`premium_drop_mult`]); then
/// `BONUS_DROP_AMOUNT` (and `BONUS_DROP_ADENA` on adena) and
/// `BONUS_DROP_RATE`.
///
/// [`premium_drop_mult`]: crate::game_loop::combat::death::premium_drop_mult
pub(crate) fn drop_view_rates(
    world: &World,
    player: i32,
    is_raid: bool,
    is_spoil: bool,
    item_id: i32,
) -> (f64, f64) {
    use crate::data::item_data::ADENA_ID;
    use crate::game_loop::combat::death::{PremiumDropRate, premium_drop_mult};
    use crate::model::stats::Stat;
    let rates = &world.cfg.rates;
    let premium = world.cfg.premium.enabled
        && crate::game_loop::admin::premium::has_premium_status(world, player);
    let mul = |stat| crate::game_loop::helpers::stat_mul(world, player, stat);
    if is_spoil {
        let (mut chance, mut amount) = (
            rates.spoil_drop_chance_multiplier,
            rates.spoil_drop_amount_multiplier,
        );
        if premium {
            chance *= world.cfg.premium.rate_spoil_chance;
            amount *= world.cfg.premium.rate_spoil_amount;
        }
        return (chance * mul(Stat::BonusSpoilRate), amount);
    }
    let herb = world
        .data
        .item_data
        .get(item_id)
        .is_some_and(|t| t.ex_immediate_effect);
    let mut chance = 1.0;
    if let Some(&by_id) = rates.drop_chance_by_id.get(&item_id) {
        chance *= by_id;
        if item_id == ADENA_ID && chance > 100.0 {
            chance = 100.0;
        }
    } else if herb {
        chance *= rates.herb_drop_chance_multiplier;
    } else if is_raid {
        chance *= rates.raid_drop_chance_multiplier;
    } else {
        chance *= rates.death_drop_chance_multiplier;
    }
    let mut amount = 1.0;
    if let Some(&by_id) = rates.drop_amount_by_id.get(&item_id) {
        amount *= by_id;
    } else if herb {
        amount *= rates.herb_drop_amount_multiplier;
    } else if is_raid {
        amount *= rates.raid_drop_amount_multiplier;
    } else {
        amount *= rates.death_drop_amount_multiplier;
    }
    if premium {
        chance *= premium_drop_mult(world, item_id, is_raid, PremiumDropRate::Chance);
        amount *= premium_drop_mult(world, item_id, is_raid, PremiumDropRate::Amount);
    }
    amount *= mul(Stat::BonusDropAmount);
    if item_id == ADENA_ID {
        amount *= mul(Stat::BonusDropAdena);
    }
    (chance * mul(Stat::BonusDropRate), amount)
}

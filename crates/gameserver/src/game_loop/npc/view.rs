//! The drop list goes through the community-board channel, not an NPC dialog;
//! the other pages are sent with npc object id 0.

use crate::game_loop::combat::target;
use crate::game_loop::community_board;
use crate::game_loop::helpers::{format_amount, send_to_client};
use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::npc_data::{DropHolder, NpcTemplate};
use network::server_packets;
use std::fmt::Write as _;

const DROP_LIST_ITEMS_PER_PAGE: usize = 10;

fn npc_and_template(
    world: &World,
    npc_object_id: i32,
) -> Option<(&data::model::npc::Npc, &NpcTemplate)> {
    let npc = world.comp_opt::<data::model::npc::Npc>(npc_object_id)?;
    Some((npc, npc.template(&world.data)?))
}

pub(crate) fn send_npc_view(world: &World, client_id: u32, npc_object_id: i32) {
    use data::model::components::stats::{Speeds, Vitals};
    let Some((npc, t)) = npc_and_template(world, npc_object_id) else {
        return;
    };
    let (Some(vitals), Some(speeds), Some(stats)) = (
        world.objects.get_component::<Vitals>(&npc_object_id),
        world.objects.get_component::<Speeds>(&npc_object_id),
        world
            .objects
            .get_component::<data::model::components::stats::CombatStats>(&npc_object_id),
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
            vitals.cur_hp.to_i64(),
            i64::from(vitals.max_hp),
            GaugeKind::Hp,
        ),
    );
    set(
        "%mpGauge%",
        &gauge(
            250,
            vitals.cur_mp.to_i64(),
            i64::from(vitals.max_mp),
            GaugeKind::Mp,
        ),
    );
    set("%respawn%", &respawn_text(npc));
    set("%atktype%", &attack_type_name(t));
    set("%atkrange%", &stats.atk_range.to_string());
    set("%patk%", &stats.p_atk.to_i64().to_string());
    set("%pdef%", &stats.p_def.to_i64().to_string());
    set("%matk%", &stats.m_atk.to_i64().to_string());
    set("%mdef%", &stats.m_def.to_i64().to_string());
    set("%atkspd%", &stats.p_atk_spd.to_string());
    set("%castspd%", &stats.m_atk_spd.to_string());
    set("%critrate%", &stats.crit_hit.to_i64().to_string());
    set("%evasion%", &stats.evasion.to_string());
    set("%accuracy%", &stats.accuracy.to_string());
    set("%speed%", &speeds.move_speed().to_i64().to_string());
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

    // Sent with npc object id 0 so the window's bypasses are not bound to the
    // NPC.
    send_to_client(world, client_id, server_packets::npc_html_message(0, &html));
}

pub(crate) fn handle_npc_view_bypass(world: &World, client_id: u32, object_id: i32, command: &str) {
    let mut it = command.split_whitespace();
    it.next();
    let Some(verb) = it.next() else { return };
    let verb = verb.to_ascii_lowercase();
    if verb == "droplist" {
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
            .has_component::<data::model::npc::Npc>(&npc_object_id)
        {
            send_npc_drop_list(world, client_id, npc_object_id, scope, page);
        }
        return;
    }
    let target = match it.next() {
        Some(arg) => match arg.parse::<i32>() {
            Ok(id) => Some(id),
            Err(_) => return,
        },
        None => target::current(world, object_id),
    };
    let Some(npc_object_id) =
        target.filter(|id| world.objects.has_component::<data::model::npc::Npc>(id))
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

fn send_npc_skill_view(world: &World, client_id: u32, npc_object_id: i32) {
    let Some((_, t)) = npc_and_template(world, npc_object_id) else {
        return;
    };

    let mut rows = String::new();
    for &(skill_id, level) in &t.skill_list {
        let Some(skill) = world.data.skill_data.get(skill_id, level) else {
            continue;
        };
        let _ = write!(
            rows,
            "<table width=277 height=32 cellspacing=0 background=\"L2UI_CT1.Windows.Windows_DF_TooltipBG\">\
             <tr><td width=32><img src=\"{}\" width=32 height=32></td>\
             <td width=110>{}</td>\
             <td width=45 align=center>{}</td>\
             <td width=35 align=center>{}</td></tr></table>",
            skill.icon, skill.name, skill.id, skill.level
        );
    }

    let html = read_view_htm(world, client_id, "Skills.htm")
        .replace("%skills%", &rows)
        .replace("%npc_name%", &t.name)
        .replace("%npcId%", &t.id.to_string());
    send_to_client(world, client_id, server_packets::npc_html_message(0, &html));
}

fn send_aggro_list_view(world: &World, client_id: u32, npc_object_id: i32) {
    let Some((_, t)) = npc_and_template(world, npc_object_id) else {
        return;
    };

    let mut rows = String::new();
    if t.is_attackable_class()
        && let Some(aggro) = world
            .objects
            .get_component::<data::model::npc::AggroList>(&npc_object_id)
    {
        for (attacker_oid, info) in &aggro.0 {
            let name = crate::game_loop::helpers::player_or_npc_name(world, *attacker_oid)
                .unwrap_or_else(|| "NULL".to_string());
            let _ = write!(
                rows,
                "<table width=277 height=32 cellspacing=0 background=\"L2UI_CT1.Windows.Windows_DF_TooltipBG\">\
                 <tr><td width=110>{name}</td>\
                 <td width=60 align=center>{}</td>\
                 <td width=60 align=center>{}</td></tr></table>",
                info.hate.to_i64(),
                info.damage.to_i64()
            );
        }
    }

    let html = read_view_htm(world, client_id, "AggroList.htm")
        .replace("%aggrolist%", &rows)
        .replace("%npc_name%", &t.name)
        .replace("%npcId%", &t.id.to_string())
        // Here it is the object id, not the template id.
        .replace("%objid%", &npc_object_id.to_string());
    send_to_client(world, client_id, server_packets::npc_html_message(0, &html));
}

fn read_view_htm(world: &World, client_id: u32, file: &str) -> String {
    let path = format!("data/html/mods/NpcView/{file}");
    let full = format!("{}{path}", world.data.root);
    crate::game_loop::helpers::read_htm_for_client(world, client_id, full)
        .unwrap_or_else(|| format!("<html><body>My Text is missing:<br>{path}</body></html>"))
}

fn drop_list_buttons(t: &NpcTemplate, npc_object_id: i32) -> String {
    let has_drops = !t.drop_list_death.is_empty() || !t.drop_groups.is_empty();
    let has_spoil = !t.drop_list_spoil.is_empty();
    if !has_drops && !has_spoil {
        return String::new();
    }
    let mut cells = String::new();
    if has_drops {
        let _ = write!(
            cells,
            "<td align=center><button value=\"Show Drop\" width=100 height=25 \
             action=\"bypass NpcViewMod dropList DROP {npc_object_id}\" \
             back=\"L2UI_CT1.Button_DF_Calculator_Down\" fore=\"L2UI_CT1.Button_DF_Calculator\"></td>"
        );
    }
    if has_spoil {
        let _ = write!(
            cells,
            "<td align=center><button value=\"Show Spoil\" width=100 height=25 \
             action=\"bypass NpcViewMod dropList SPOIL {npc_object_id}\" \
             back=\"L2UI_CT1.Button_DF_Calculator_Down\" fore=\"L2UI_CT1.Button_DF_Calculator\"></td>"
        );
    }
    format!("<table width=275 cellpadding=0 cellspacing=0><tr>{cells}</tr></table>")
}

fn send_npc_drop_list(
    world: &World,
    client_id: u32,
    npc_object_id: i32,
    scope_token: &str,
    page_value: i32,
) {
    let is_spoil = scope_token == "SPOIL";
    let Some((_, t)) = npc_and_template(world, npc_object_id) else {
        return;
    };
    let Some(player) = crate::game_loop::helpers::player_of(world, client_id) else {
        return;
    };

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
            let _ = write!(
                pages_sb,
                "<td align=center><button value=\"{}\" width=20 height=20 \
                 action=\"bypass NpcViewMod dropList {} {} {}\" \
                 back=\"L2UI_CT1.Button_DF_Calculator_Down\" fore=\"L2UI_CT1.Button_DF_Calculator\"></td>",
                i + 1,
                scope_token,
                npc_object_id,
                i
            );
        }
        pages_sb.push_str("</tr></table>");
    }

    // A negative page shows nothing.
    let page = page_value.min(pages.to_i32() - 1);
    let per_page = DROP_LIST_ITEMS_PER_PAGE.to_i32();
    let first = page.saturating_mul(per_page);
    let start = first.to_usize();
    let end = first
        .saturating_add(per_page)
        .clamp(0, drop_list.len().to_i32())
        .to_usize();

    let mut left_sb = String::new();
    let mut right_sb = String::new();
    let (mut left_h, mut right_h) = (0i32, 0i32);
    let mut limit_reached = "";
    for d in drop_list.get(start..end).unwrap_or_default() {
        let (rate_chance, rate_amount) =
            drop_view_rates(world, player, t.is_raid(), is_spoil, d.item_id);
        if rate_chance == 0.0 {
            continue;
        }
        let name = world
            .data
            .item_data
            .get(d.item_id)
            .map_or("Unknown item", |i| i.name.as_str());

        let min = (d.min.to_f64() * rate_amount).to_i64();
        let max = (d.max.to_f64() * rate_amount).to_i64();
        let amount = if min == max {
            format_amount(min)
        } else {
            format!("{} - {}", format_amount(min), format_amount(max))
        };
        let chance = format_chance((d.chance * rate_chance).min(100.0));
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

    let Some(template_html) = crate::game_loop::helpers::read_htm_for_client(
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
    community_board::send_cb_html(world, client_id, &html);
}

fn format_chance(value: f64) -> String {
    let mut s = format!("{value:.4}");
    let dot = s.find('.').expect("{:.4} always writes a decimal point");
    while s.ends_with('0') && (s.len() - dot - 1) > 2 {
        s.pop();
    }
    s
}

pub(in crate::game_loop) fn attack_type_name(t: &NpcTemplate) -> String {
    let wt = t.attack_type();
    capitalize_first(&format!("{wt:?}").to_ascii_lowercase())
}

fn capitalize_first(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_ascii_uppercase().to_string() + c.as_str(),
        None => String::new(),
    }
}

/// "None" when the spawn never respawns.
fn respawn_text(npc: &data::model::npc::Npc) -> String {
    const UNITS: [(i64, &str); 4] = [
        (86400, "Days"),
        (3600, "Hours"),
        (60, "Minutes"),
        (1, "Seconds"),
    ];

    if npc.respawn_secs == 0 {
        return "None".to_string();
    }
    let min_s = i64::from((npc.respawn_secs - npc.respawn_random_secs).max(0));
    let max_s = i64::from(npc.respawn_secs + npc.respawn_random_secs);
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

#[derive(Clone, Copy)]
pub(crate) enum GaugeKind {
    Hp,
    Mp,
}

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
    let fill = if max > 0 {
        ((current.to_f64() / max.to_f64()) * width.to_f64()).to_i64()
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

/// Returns `(chance, amount)` at the player's rates.
pub(crate) fn drop_view_rates(
    world: &World,
    player: i32,
    is_raid: bool,
    is_spoil: bool,
    item_id: i32,
) -> (f64, f64) {
    use crate::game_loop::combat::death::{PremiumDropRate, premium_drop_mult};
    use data::item_data::ADENA_ID;
    use data::model::stats::Stat;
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

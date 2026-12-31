use super::read_html;
use super::send_cb_html;
use crate::game_loop::helpers::send_message;
use crate::game_loop::helpers::send_to_client;
use crate::game_loop::world::World;
use commons::number::ToNumber;
use network::server_packets as sp;
use std::fmt::Write as _;
use tracing::warn;
pub(super) fn do_drop_search(world: &mut World, client_id: u32, command: &str) {
    let params: Vec<&str> = command.split(' ').collect();
    match params[0] {
        "_bbs_search_item" => {
            let item_name = params[1..].join(" ");
            let result = build_item_search_result(world, &item_name);
            render_drop_search(world, client_id, |html| {
                html.replace("%searchResult%", &result)
            });
        }
        "_bbs_search_drop" => do_search_drop(world, client_id, &params),
        "_bbs_npc_trace" => {
            do_npc_trace(world, client_id, &params);
            render_drop_search(world, client_id, |html| html);
        }
        _ => render_drop_search(world, client_id, |html| html),
    }
}

pub(super) fn render_drop_search(world: &World, client_id: u32, f: impl FnOnce(String) -> String) {
    let Some(html) = read_html(
        world,
        client_id,
        "data/html/CommunityBoard/Custom/dropsearch/main.html",
    ) else {
        warn!("CommunityBoard: missing dropsearch/main.html.");
        return;
    };
    let navigation = read_html(
        world,
        client_id,
        "data/html/CommunityBoard/Custom/navigation.html",
    )
    .unwrap_or_default();
    let html = f(html).replace("%navigation%", &navigation);
    send_cb_html(world, client_id, &html);
}

pub(super) fn build_item_search_result(world: &World, item_name: &str) -> String {
    let index = world.data.npc_data.drop_index();
    let needle = item_name.to_lowercase();
    let mut items: Vec<&data::item_data::template::ItemTemplate> = world
        .data
        .item_data
        .all()
        .filter(|it| index.contains_key(&it.item_id))
        .filter(|it| it.name.to_lowercase().contains(&needle))
        .collect();
    items.sort_by_key(|it| it.item_id);
    items.truncate(14);

    if items.is_empty() {
        return "<tr><td width=100 align=CENTER>No Match</td></tr>".to_string();
    }

    let mut sb = String::new();
    let mut col = 0;
    let mut rows = 0;
    for it in &items {
        col += 1;
        if col == 1 {
            rows += 1;
            sb.push_str("<tr>");
        }
        let icon = world.data.item_data.icon(it.item_id);
        let _ = write!(
            sb,
            "<td><button value=\".\" action=\"bypass _bbs_search_drop {id} 1 $order $level\" \
             width=32 height=32 back=\"{icon}\" fore=\"{icon}\"></td><td width=200>&#{id};</td>",
            id = it.item_id
        );
        if col == 2 {
            sb.push_str("</tr>");
            col = 0;
        }
    }
    if col % 2 == 1 {
        sb.push_str("</tr>");
    }
    for _ in rows..7 {
        sb.push_str("<tr><td height=36></td></tr>");
    }
    sb
}

pub(super) fn do_search_drop(world: &World, client_id: u32, params: &[&str]) {
    let (Some(item_id), Some(page)) = (
        params.get(1).and_then(|s| s.parse::<i32>().ok()),
        params.get(2).and_then(|s| s.parse::<i32>().ok()),
    ) else {
        return;
    };
    let list = world
        .data
        .npc_data
        .drop_index()
        .get(&item_id)
        .cloned()
        .unwrap_or_default();
    let Some(player) = crate::game_loop::helpers::player_of(world, client_id) else {
        return;
    };

    let pages = list.len().div_ceil(14).max(1);
    let start = (page.max(1).to_usize() - 1) * 14;
    let mut result = String::new();
    if !list.is_empty() {
        for d in list.iter().skip(start).take(14) {
            let (rate_chance, rate_amount) = crate::game_loop::npc::view::drop_view_rates(
                world, player, d.is_raid, d.is_spoil, d.item_id,
            );
            let min = fmt_amount(d.min.to_f64() * rate_amount);
            let max = fmt_amount(d.max.to_f64() * rate_amount);
            let _ = write!(
                result,
                "<tr><td width=30>{lvl}</td>\
                 <td width=170><a action=\"bypass _bbs_npc_trace {npc}\">&@{npc};</a></td>\
                 <td width=80 align=CENTER>{min}-{max}</td>\
                 <td width=50 align=CENTER>{chance}%</td>\
                 <td width=50 align=CENTER>{kind}</td></tr>",
                lvl = d.npc_level,
                npc = d.npc_id,
                chance = fmt_chance(d.chance * rate_chance),
                kind = if d.is_spoil { "Spoil" } else { "Drop" }
            );
        }
    }

    let mut pages_html = String::from("<tr>");
    for p in 1..=pages {
        let _ = write!(
            pages_html,
            "<td><a action=\"bypass -h _bbs_search_drop {item_id} {p} $order $level\">{p}</a></td>"
        );
    }
    pages_html.push_str("</tr>");

    render_drop_search(world, client_id, |html| {
        html.replace("%searchResult%", &result)
            .replace("%pages%", &pages_html)
    });
}

/// The amount is shown as a raw double: `1.0`, `2.5`, and `1.0E7` from ten
/// million up or below 0.001.
pub(crate) fn fmt_amount(v: f64) -> String {
    let a = v.abs();
    if a == 0.0 || (1e-3..1e7).contains(&a) {
        let s = format!("{v}");
        return if s.contains('.') { s } else { s + ".0" };
    }
    let s = format!("{v:e}");
    let (mantissa, exp) = s.split_once('e').unwrap_or((&s, "0"));
    if mantissa.contains('.') {
        format!("{mantissa}E{exp}")
    } else {
        format!("{mantissa}.0E{exp}")
    }
}

/// At least two decimals, at most four.
pub(super) fn fmt_chance(v: f64) -> String {
    let mut text = format!("{v:.4}");
    for _ in 0..2 {
        if text.ends_with('0') {
            text.pop();
        }
    }
    text
}

fn territory_point(world: &World, territory: &data::spawn_data::Territory) -> (i32, i32, i32) {
    let (min_x, max_x, min_y, max_y) = territory.bounds();
    let z = territory.mid_z();
    for _ in 0..100 {
        let x = min_x + world.roll(max_x - min_x + 1);
        let y = min_y + world.roll(max_y - min_y + 1);
        if territory.contains_2d(x, y) {
            return (x, y, z);
        }
    }
    (min_x + (max_x - min_x) / 2, min_y + (max_y - min_y) / 2, z)
}

pub(super) fn do_npc_trace(world: &mut World, client_id: u32, params: &[&str]) {
    let Some(npc_id) = params.get(1).and_then(|s| s.parse::<i32>().ok()) else {
        return;
    };
    // (template, group, line) of every spawn line for the NPC.
    let mut lines: Vec<(usize, usize, usize)> = Vec::new();
    for (t, template) in world.data.spawn_data.spawns.iter().enumerate() {
        for (g, group) in template.groups.iter().enumerate() {
            for (n, npc) in group.npcs.iter().enumerate() {
                if npc.npc_id == npc_id {
                    lines.push((t, g, n));
                }
            }
        }
    }
    if lines.is_empty() {
        send_message(
            world,
            client_id,
            "Cannot find any spawn. Maybe dropped by a boss or instance monster.",
        );
        return;
    }
    let (template_at, group_at, line_at) = *world.pick(&lines);
    let template = &world.data.spawn_data.spawns[template_at];
    let group = &template.groups[group_at];
    let line = &group.npcs[line_at];
    let loc = if !line.locations.is_empty() {
        let roll = 100.0 * world.roll_f64();
        let mut cumulative = 0.0;
        let picked = line
            .locations
            .iter()
            .find(|l| {
                cumulative += l.chance;
                roll <= cumulative
            })
            .unwrap_or(&line.locations[0]);
        Some((picked.loc.x, picked.loc.y, picked.loc.z))
    } else if let Some(fixed) = &line.loc {
        Some((fixed.x, fixed.y, fixed.z))
    } else {
        let territories = if group.territories.is_empty() {
            &template.territories
        } else {
            &group.territories
        };
        if territories.is_empty() {
            None
        } else {
            let territory = world.pick(territories);
            Some(territory_point(world, territory))
        }
    };
    let Some((x, y, z)) = loc else {
        return;
    };
    send_to_client(world, client_id, sp::show_mini_map(-1));
    let Some(object_id) = world.player_oid(client_id) else {
        return;
    };
    world.scheduler.schedule(
        world.tick + data::model::ticks::ms_to_ticks(500),
        crate::game_loop::scheduler::ScheduledTask::NpcTraceMarker { object_id, x, y, z },
    );
}

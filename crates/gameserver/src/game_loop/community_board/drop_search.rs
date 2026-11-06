//! The drop-search board: item search, drop tables and NPC trace.

use super::read_html;
use super::send_cb_html;
use crate::game_loop::helpers::send_message;
use crate::game_loop::helpers::send_to_client;
use crate::network::server_packets as sp;
use crate::world::World;
use tracing::warn;
/// Port of `DropSearchBoard.parseCommunityBoardCommand`. Java splits the raw
/// command on spaces and switches on `params[0]`, so the nav "Search" button
/// (`_bbs_search_item;`, trailing `;`, no space) matches no case and just
/// renders the empty search page.
pub(super) fn do_drop_search(world: &mut World, client_id: u32, command: &str) {
    let params: Vec<&str> = command.split(' ').collect();
    match params[0] {
        "_bbs_search_item" => {
            // `buildItemName` joins params[1..] with spaces (empty = match all).
            let item_name = params[1..].join(" ");
            let result = build_item_search_result(world, &item_name);
            render_drop_search(world, client_id, |html| {
                html.replace("%searchResult%", &result)
            });
        }
        "_bbs_search_drop" => do_search_drop(world, client_id, &params),
        "_bbs_npc_trace" => {
            do_npc_trace(world, client_id, &params);
            // Java re-renders the (bare) main.html afterwards — the search-result
            // tokens are left unreplaced, exactly as in the datapack.
            render_drop_search(world, client_id, |html| html);
        }
        // The nav `_bbs_search_item;` and any unknown tail: the empty page.
        _ => render_drop_search(world, client_id, |html| html),
    }
}

/// Read `dropsearch/main.html`, apply the caller's result-token substitution,
/// inject the navigation panel (Java replaces `%navigation%` last), and send.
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

/// Port of `DropSearchBoard.buildItemSearchResult`: the ≤14 lowest-id items
/// whose name contains `item_name` and that appear in the drop index, rendered
/// as a 2-per-row icon grid padded to 7 rows.
pub(super) fn build_item_search_result(world: &World, item_name: &str) -> String {
    let index = world.data.npc_data.drop_index();
    let needle = item_name.to_lowercase();
    let mut items: Vec<&crate::data::item_data::template::ItemTemplate> = world
        .data
        .item_data
        .all()
        .filter(|it| index.contains_key(&it.item_id))
        .filter(|it| it.name.to_lowercase().contains(&needle))
        .collect();
    // Java iterates the id-indexed template array (id-ascending) and stops at 14.
    items.sort_by_key(|it| it.item_id);
    items.truncate(14);

    if items.is_empty() {
        return "<tr><td width=100 align=CENTER>No Match</td></tr>".to_string();
    }

    let mut sb = String::new();
    let mut col = 0; // Java's `i`, cycling 1,2 across the two columns.
    let mut rows = 0;
    for it in &items {
        col += 1;
        if col == 1 {
            rows += 1;
            sb.push_str("<tr>");
        }
        let icon = world.data.item_data.icon(it.item_id);
        sb.push_str(&format!(
            "<td><button value=\".\" action=\"bypass _bbs_search_drop {id} 1 $order $level\" \
             width=32 height=32 back=\"{icon}\" fore=\"{icon}\"></td><td width=200>&#{id};</td>",
            id = it.item_id
        ));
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

/// Port of `DropSearchBoard`'s `_bbs_search_drop` branch: the paged drop/spoil
/// list for one item, each row at the server's real-time rate for the viewer —
/// the config rates, their premium rates and their drop-bonus stats.
pub(super) fn do_search_drop(world: &World, client_id: u32, params: &[&str]) {
    use crate::game_loop::combat::death::{PremiumDropRate, premium_drop_mult};
    use crate::model::stats::Stat;
    let (Some(item_id), Some(page)) = (
        params.get(1).and_then(|s| s.parse::<i32>().ok()),
        params.get(2).and_then(|s| s.parse::<i32>().ok()),
    ) else {
        return;
    };
    let Some(player) = crate::game_loop::helpers::player_of(world, client_id) else {
        return;
    };
    let list = world
        .data
        .npc_data
        .drop_index()
        .get(&item_id)
        .cloned()
        .unwrap_or_default();
    let rates = &world.cfg.rates;
    let premium = world.cfg.premium.enabled
        && crate::game_loop::admin::premium::has_premium_status(world, player);
    let mul = |stat| crate::game_loop::helpers::stat_mul(world, player, stat);
    // `BONUS_DROP_AMOUNT` and `BONUS_SPOIL_RATE` are read too, but no effect on
    // this dist writes either, so both are 1.
    let drop_amount_adena_effect_bonus = mul(Stat::BonusDropAdena);
    let drop_rate_effect_bonus = mul(Stat::BonusDropRate);

    let mut pages = list.len() / 14;
    if pages == 0 {
        pages += 1;
    }
    // Java: `start = (page-1)*14`, `end = min(size-1, start+14)`, loop `<= end`
    // (an off-by-one that shows 15 rows on a full page — ported verbatim).
    let start = (page.max(1) as usize - 1) * 14;
    let mut result = String::new();
    if !list.is_empty() {
        let end = (list.len() - 1).min(start + 14);
        for d in list.iter().take(end + 1).skip(start) {
            let mut rate_chance = 1.0;
            let mut rate_amount = 1.0;
            if d.is_spoil {
                rate_chance = rates.spoil_drop_chance_multiplier;
                rate_amount = rates.spoil_drop_amount_multiplier;
                if premium {
                    rate_chance *= world.cfg.premium.rate_spoil_chance;
                    rate_amount *= world.cfg.premium.rate_spoil_amount;
                }
            } else {
                let herb = world
                    .data
                    .item_data
                    .get(d.item_id)
                    .is_some_and(|t| t.ex_immediate_effect);
                if let Some(&by_id) = rates.drop_chance_by_id.get(&d.item_id) {
                    rate_chance *= by_id;
                    if d.item_id == crate::data::item_data::ADENA_ID && rate_chance > 100.0 {
                        rate_chance = 100.0;
                    }
                } else if herb {
                    rate_chance *= rates.herb_drop_chance_multiplier;
                } else if d.is_raid {
                    rate_chance *= rates.raid_drop_chance_multiplier;
                } else {
                    rate_chance *= rates.death_drop_chance_multiplier;
                }
                if let Some(&by_id) = rates.drop_amount_by_id.get(&d.item_id) {
                    rate_amount *= by_id;
                } else if herb {
                    rate_amount *= rates.herb_drop_amount_multiplier;
                } else if d.is_raid {
                    rate_amount *= rates.raid_drop_amount_multiplier;
                } else {
                    rate_amount *= rates.death_drop_amount_multiplier;
                }
                if premium {
                    rate_chance *=
                        premium_drop_mult(world, d.item_id, d.is_raid, PremiumDropRate::Chance);
                    rate_amount *=
                        premium_drop_mult(world, d.item_id, d.is_raid, PremiumDropRate::Amount);
                }
                if d.item_id == crate::data::item_data::ADENA_ID {
                    rate_amount *= drop_amount_adena_effect_bonus;
                }
                rate_chance *= drop_rate_effect_bonus;
                if d.item_id == crate::data::item_data::LCOIN_ID {
                    rate_chance *= mul(Stat::BonusDropRateLcoin);
                }
            }
            let min = java_double(d.min as f64 * rate_amount);
            let max = java_double(d.max as f64 * rate_amount);
            result.push_str(&format!(
                "<tr><td width=30>{lvl}</td>\
                 <td width=170><a action=\"bypass _bbs_npc_trace {npc}\">&@{npc};</a></td>\
                 <td width=80 align=CENTER>{min}-{max}</td>\
                 <td width=50 align=CENTER>{chance}%</td>\
                 <td width=50 align=CENTER>{kind}</td></tr>",
                lvl = d.npc_level,
                npc = d.npc_id,
                chance = chance_format(d.chance * rate_chance),
                kind = if d.is_spoil { "Spoil" } else { "Drop" },
            ));
        }
    }

    let mut pages_html = String::from("<tr>");
    for p in 1..=pages {
        pages_html.push_str(&format!(
            "<td><a action=\"bypass -h _bbs_search_drop {item_id} {p} $order $level\">{p}</a></td>"
        ));
    }
    pages_html.push_str("</tr>");

    render_drop_search(world, client_id, |html| {
        html.replace("%searchResult%", &result)
            .replace("%pages%", &pages_html)
    });
}

/// `StringBuilder.append(double)` — Java's `Double.toString`: a whole number
/// keeps its `.0`, and from 10⁷ up (or under 10⁻³) it switches to `1.0E7`
/// notation.
pub(super) fn java_double(v: f64) -> String {
    let a = v.abs();
    if v == 0.0 || (1e-3..1e7).contains(&a) {
        let s = format!("{v}");
        if s.contains('.') { s } else { format!("{s}.0") }
    } else {
        let s = format!("{v:E}");
        let (mantissa, exp) = s.split_once('E').unwrap_or((&s, "0"));
        if mantissa.contains('.') {
            format!("{mantissa}E{exp}")
        } else {
            format!("{mantissa}.0E{exp}")
        }
    }
}

/// `new DecimalFormat("0.00##")`: two to four decimals, half-even.
pub(super) fn chance_format(v: f64) -> String {
    let s = format!("{v:.4}");
    let (int, frac) = s.split_once('.').unwrap_or((&s, "0000"));
    let frac = frac.trim_end_matches('0');
    format!("{int}.{frac:0<2}")
}

/// Port of `DropSearchBoard`'s `_bbs_npc_trace` branch: pick a random live spawn
/// of the NPC and drop a world-map marker on it (Java `Radar.addMarker`), or
/// message the player when none is spawned (bosses / instance mobs).
pub(super) fn do_npc_trace(world: &mut World, client_id: u32, params: &[&str]) {
    let Some(npc_id) = params.get(1).and_then(|s| s.parse::<i32>().ok()) else {
        return;
    };
    let mut locs: Vec<(i32, i32, i32)> = Vec::new();
    world
        .objects
        .for_each_mut::<&crate::model::npc::Npc>(|npc| {
            if npc.npc_id == npc_id {
                locs.push(npc.spawn_loc);
            }
        });
    if locs.is_empty() {
        send_message(
            world,
            client_id,
            "Cannot find any spawn. Maybe dropped by a boss or instance monster.",
        );
        return;
    }
    let (x, y, z) = locs[world.roll(locs.len() as i32) as usize];
    // `Radar.addMarker` sends the pair (showRadar=2, type=2) then (0, 1).
    send_to_client(world, client_id, sp::radar_control(2, 2, x, y, z));
    send_to_client(world, client_id, sp::radar_control(0, 1, x, y, z));
}

#[cfg(test)]
mod tests {
    use super::{chance_format, java_double};

    /// `StringBuilder.append(double)`.
    #[test]
    fn java_double_keeps_the_trailing_zero_and_switches_to_e_notation() {
        assert_eq!(java_double(1.0), "1.0");
        assert_eq!(java_double(2.5), "2.5");
        assert_eq!(java_double(0.0), "0.0");
        assert_eq!(java_double(12_000_000.0), "1.2E7");
        assert_eq!(java_double(10_000_000.0), "1.0E7");
    }

    /// `DecimalFormat("0.00##")`.
    #[test]
    fn chance_format_shows_two_to_four_decimals() {
        assert_eq!(chance_format(70.0), "70.00");
        assert_eq!(chance_format(0.5), "0.50");
        assert_eq!(chance_format(0.123), "0.123");
        assert_eq!(chance_format(0.000_12), "0.0001");
    }
}

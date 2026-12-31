//! The Monday/Tuesday half-price window is evaluated in UTC.

use crate::game_loop::character::inventory;
use crate::game_loop::clans::clan_of_or_zero;
use crate::game_loop::helpers::{is_alike_dead, send_message, send_to_client};
use data::model::Player;
use std::fmt::Write as _;

use crate::game_loop::combat::death;
use crate::game_loop::npc::{npc_name_or_empty, npc_template};
use crate::game_loop::siege;
use crate::game_loop::world::World;
use data::item_data::ADENA_ID;
use data::teleporter_data::{TeleportHolder, TeleportLocation};
use network::server_packets::{self, sm_ids};

pub(crate) fn is_teleporter(world: &World, npc_object_id: i32) -> bool {
    npc_template(world, npc_object_id).is_some_and(|t| t.type_name == "Teleporter")
}

pub(crate) fn handle_bypass(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    npc_object_id: i32,
    command: &str,
) -> bool {
    if is_epic_transformed(world, object_id) {
        send_teleporter_html(world, client_id, npc_object_id, "epictransformed.htm");
        return true;
    }
    let mut tokens = command.split_whitespace();
    match tokens.next().unwrap_or("") {
        "showNoblesSelect" => {
            let file = if is_noble(world, object_id) {
                "nobles_select.htm"
            } else {
                "not_nobles.htm"
            };
            send_teleporter_html(world, client_id, npc_object_id, file);
            true
        }
        "showTeleports" => {
            let list_name = tokens.next().unwrap_or("NORMAL");
            let bypass = format!("npc_{npc_object_id}_teleport");
            show_teleport_list(
                world,
                client_id,
                object_id,
                npc_object_id,
                list_name,
                &bypass,
            );
            true
        }
        "showTeleportsHunting" => {
            let list_name = tokens.next().unwrap_or("HUNTING");
            let bypass = format!("npc_{npc_object_id}_teleport");
            show_teleport_list(
                world,
                client_id,
                object_id,
                npc_object_id,
                list_name,
                &bypass,
            );
            true
        }
        "teleport" => {
            let (Some(list_name), Some(loc_id), None) =
                (tokens.next(), tokens.next(), tokens.next())
            else {
                report_unserved(world, client_id, &format!("malformed [{command}]"));
                return true;
            };
            let loc_id = loc_id.parse::<usize>().ok();
            do_teleport(
                world,
                client_id,
                object_id,
                npc_object_id,
                list_name,
                loc_id,
            );
            true
        }
        _ => false,
    }
}

/// Runs before every verb, including those passed on to the generic NPC bypass.
pub(crate) fn refuse_epic_transformed(
    world: &World,
    client_id: u32,
    object_id: i32,
    npc_object_id: i32,
) -> bool {
    if !is_teleporter(world, npc_object_id) || !is_epic_transformed(world, object_id) {
        return false;
    }
    send_teleporter_html(world, client_id, npc_object_id, "epictransformed.htm");
    true
}

/// `(gatekeeper, quest, conds, page)`; a gatekeeper's rows are tried in order.
const QUEST_RECOMMENDATIONS: [(i32, &str, &[i32], &str); 5] = [
    (
        30006,
        "Q00561_BasicMissionHarnakUndergroundRuins",
        &[3],
        "30006-Q561",
    ),
    (30134, "Q00562_BasicMissionAltarOfEvil", &[4], "30134-Q562"),
    (30256, "Q00562_BasicMissionAltarOfEvil", &[3], "30256-Q562"),
    (
        30848,
        "Q00561_BasicMissionHarnakUndergroundRuins",
        &[2, 4],
        "30848-Q561-Q562",
    ),
    (
        30848,
        "Q00562_BasicMissionAltarOfEvil",
        &[2, 4],
        "30848-Q561-Q562",
    ),
];

/// The page name has no `.htm`; a cond of `-1` matches any.
pub(crate) fn quest_recommendation_page(
    world: &World,
    npc_id: i32,
    player_object_id: i32,
) -> Option<&'static str> {
    let quests = world
        .objects
        .get_component::<data::model::components::social::Quests>(&player_object_id)?;
    QUEST_RECOMMENDATIONS
        .iter()
        .filter(|(npc, ..)| *npc == npc_id)
        .find(|(_, quest, conds, _)| {
            quests.0.get(*quest).is_some_and(|qs| {
                qs.is_started() && conds.iter().any(|&cond| cond == -1 || qs.is_cond(cond))
            })
        })
        .map(|&(.., page)| page)
}

const FORBIDDEN_TRANSFORM: [i32; 3] = [6201, 6202, 6203];

fn is_epic_transformed(world: &World, object_id: i32) -> bool {
    world
        .objects
        .get_component::<data::model::components::skills::Buffs>(&object_id)
        .is_some_and(|b| {
            b.0.iter()
                .any(|b| FORBIDDEN_TRANSFORM.contains(&b.skill_id))
        })
}

/// Client-controlled input: log one line per connection, not one per click.
fn report_unserved(world: &mut World, client_id: u32, what: &str) {
    crate::game_loop::client::dispatch::report_refused(world, client_id, "teleport", what);
}

fn npc_template_id(world: &World, npc_object_id: i32) -> Option<i32> {
    npc_template(world, npc_object_id).map(|t| t.id)
}

fn holder<'a>(world: &'a World, npc_object_id: i32, list_name: &str) -> Option<&'a TeleportHolder> {
    let template_id = npc_template_id(world, npc_object_id)?;
    world.data.teleporters.holder(template_id, list_name)
}

fn should_pay_fee(
    world: &World,
    level: i32,
    object_id: i32,
    holder: &TeleportHolder,
    loc: &TeleportLocation,
) -> bool {
    !holder.is_normal_teleport()
        || ((level > world.cfg.character.max_free_teleport_level
            || is_subclass_active(world, object_id))
            && loc.fee_id != 0
            && loc.fee_count > 0)
}

fn calculate_fee(
    world: &World,
    level: i32,
    object_id: i32,
    holder: &TeleportHolder,
    loc: &TeleportLocation,
) -> i64 {
    let now = world.now_millis();
    calculate_fee_at(world, level, object_id, holder, loc, now)
}

pub(crate) fn calculate_fee_at(
    world: &World,
    level: i32,
    object_id: i32,
    holder: &TeleportHolder,
    loc: &TeleportLocation,
    now_millis: i64,
) -> i64 {
    if holder.is_normal_teleport() {
        if !is_subclass_active(world, object_id)
            && level <= world.cfg.character.max_free_teleport_level
        {
            return 0;
        }
        if is_half_price_window(now_millis) {
            return loc.fee_count / 2;
        }
    }
    loc.fee_count
}

/// Epoch day 0 was a Thursday, so `(days + 4) % 7` is 0 = Sunday.
pub(crate) fn is_half_price_window(now_millis: i64) -> bool {
    let days = now_millis.div_euclid(86_400_000);
    let weekday = (days + 4).rem_euclid(7);
    let hour = now_millis.div_euclid(3_600_000).rem_euclid(24);
    hour >= 20 && (weekday == 1 || weekday == 2)
}

fn is_subclass_active(world: &World, object_id: i32) -> bool {
    world.comp_is(object_id, data::model::Player::is_subclass_active)
}

pub(crate) fn has_combat_flag(world: &World, object_id: i32) -> bool {
    world
        .objects
        .get_component::<data::model::inventory::Inventory>(&object_id)
        .is_some_and(|inv| inv.count_of(data::model::fort::COMBAT_FLAG) > 0)
}

fn any_siege_in_progress(world: &World, castle_ids: &[i32]) -> bool {
    castle_ids
        .iter()
        .any(|id| world.sieges.get(id).is_some_and(|s| s.in_progress))
}

fn fee_item_name(world: &World, fee_id: i32) -> String {
    const ANCIENT_ADENA_ID: i32 = 5575;
    match fee_id {
        ADENA_ID => "<fstring>1000308</fstring>".to_string(),
        ANCIENT_ADENA_ID => "<fstring>1000309</fstring>".to_string(),
        _ => world
            .data
            .item_data
            .get(fee_id)
            .map_or_else(|| format!("Unknown item: {fee_id}"), |t| t.name.clone()),
    }
}

pub(crate) fn show_teleport_list(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    npc_object_id: i32,
    list_name: &str,
    bypass: &str,
) {
    let Some((level, selected_quest_zone)) = world
        .objects
        .get_component::<data::model::Player>(&object_id)
        .map(|p| (p.level, p.quest_zone_id))
    else {
        return;
    };
    let template_id = npc_template_id(world, npc_object_id).unwrap_or(0);
    let Some(holder) = holder(world, npc_object_id, list_name) else {
        report_unserved(
            world,
            client_id,
            &format!("unknown list [{list_name}] for npc {npc_object_id}"),
        );
        return;
    };
    if holder.is_noblesse() && !is_noble(world, object_id) {
        report_unserved(
            world,
            client_id,
            &format!("noblesse list [{list_name}] requested by a non-noble"),
        );
        return;
    }

    let quest_zone = if holder.is_normal_teleport() {
        selected_quest_zone
    } else {
        -1
    };
    let mut quest_buttons = String::new();
    let mut buttons = String::new();
    for (i, loc) in holder.locations.iter().enumerate() {
        let (mut final_name, confirm_desc) = if loc.npc_string_id >= 0 {
            (
                format!("<fstring>{}</fstring>", loc.npc_string_id),
                format!("F;{}", loc.npc_string_id),
            )
        } else {
            let name = loc.name.clone().unwrap_or_default();
            (name.clone(), name)
        };
        if should_pay_fee(world, level, object_id, holder, loc) {
            let fee = calculate_fee(world, level, object_id, holder, loc);
            if fee != 0 {
                let _ = write!(final_name, " - {fee} {}", fee_item_name(world, loc.fee_id));
            }
        }
        let is_quest_teleport = quest_zone >= 0
            && world
                .data
                .teleporters
                .quest_zone_id(template_id, &holder.name, i)
                == Some(quest_zone);
        let (icon, out) = if is_quest_teleport {
            ("quest", &mut quest_buttons)
        } else {
            ("teleport", &mut buttons)
        };
        let _ = write!(
            out,
            "<button align=left icon=\"{icon}\" action=\"bypass -h {bypass} {} {i}\" \
             msg=\"811;{confirm_desc}\">{final_name}</button>",
            holder.name
        );
    }
    quest_buttons.push_str(&buttons);
    let buttons = quest_buttons;

    let html = crate::game_loop::helpers::read_htm_for(
        world,
        object_id,
        format!("{}data/html/teleporter/teleports.htm", world.data.root),
    )
    .unwrap_or_else(|| "<html><body>%locations%</body></html>".to_string())
    .replace("%locations%", &buttons);
    send_to_client(
        world,
        client_id,
        server_packets::npc_html_message(npc_object_id, &html),
    );
}

pub(crate) fn do_teleport(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    npc_object_id: i32,
    list_name: &str,
    loc_id: Option<usize>,
) {
    if is_alike_dead(world, object_id) {
        return;
    }
    let (Some(level), Some(reputation)) = ({
        let p = world
            .objects
            .get_component::<data::model::Player>(&object_id);
        (p.map(|p| p.level), p.map(|p| p.reputation))
    }) else {
        return;
    };
    let Some(holder) = holder(world, npc_object_id, list_name) else {
        if npc_template_id(world, npc_object_id)
            == Some(crate::game_loop::npc::bosses::core_boss::TELEPORT_CUBE)
            && crate::game_loop::npc::bosses::core_boss::cube_teleport(world, object_id, loc_id)
        {
            return;
        }
        report_unserved(
            world,
            client_id,
            &format!("unknown list [{list_name}] for npc {npc_object_id}"),
        );
        return;
    };
    if holder.is_noblesse() && !is_noble(world, object_id) {
        report_unserved(
            world,
            client_id,
            "noblesse teleport requested by a non-noble",
        );
        return;
    }
    let Some(loc) = loc_id.and_then(|id| holder.locations.get(id)).cloned() else {
        report_unserved(
            world,
            client_id,
            &format!("unknown location {loc_id:?} within list [{list_name}]"),
        );
        return;
    };
    let is_normal = holder.is_normal_teleport();
    let pay = should_pay_fee(world, level, object_id, holder, &loc);
    let fee = calculate_fee(world, level, object_id, holder, &loc);

    if !world.cfg.character.teleport_while_siege_in_progress
        && any_siege_in_progress(world, &loc.castle_ids)
    {
        send_to_client(
            world,
            client_id,
            server_packets::system_message_with(
                sm_ids::YOU_CANNOT_TELEPORT_TO_A_VILLAGE_THAT_IS_IN_A_SIEGE,
                &[],
            ),
        );
        return;
    }

    if is_normal {
        // The busy page uses the nearest castle (at any distance), so a town
        // gatekeeper is busy while its castle is besieged.
        let npc_castle = world
            .objects
            .get_component::<data::model::components::space::Position>(&npc_object_id)
            .and_then(|p| world.data.zone_data.nearest_castle_at(p.x, p.y, p.z));
        if !world.cfg.character.teleport_while_siege_in_progress
            && npc_castle.is_some_and(|id| any_siege_in_progress(world, &[id]))
        {
            send_teleporter_html(world, client_id, npc_object_id, "castleteleporter-busy.htm");
            return;
        }
        if !world.cfg.character.alt_karma_player_can_use_gk && reputation < 0 {
            send_message(world, client_id, "Go away, you're not welcome here.");
            return;
        }
        if has_combat_flag(world, object_id) {
            send_to_client(
                world,
                client_id,
                server_packets::system_message_with(
                    sm_ids::YOU_CANNOT_TELEPORT_WHILE_IN_POSSESSION_OF_A_WARD,
                    &[],
                ),
            );
            return;
        }
    }

    if pay && fee > 0 {
        if loc.fee_id == ADENA_ID {
            if !inventory::reduce_adena(world, client_id, object_id, fee) {
                return;
            }
        } else {
            // `take_items` strips partial stacks, so the full amount is checked
            // first.
            let have = world
                .objects
                .get_component::<data::model::inventory::Inventory>(&object_id)
                .map_or(0, |inv| inv.count_of(loc.fee_id));
            if have < fee || !inventory::take_items(world, client_id, object_id, loc.fee_id, fee) {
                send_to_client(
                    world,
                    client_id,
                    server_packets::system_message_with(sm_ids::INCORRECT_ITEM_COUNT_2, &[]),
                );
                let item = fee_item_name(world, loc.fee_id);
                send_message(world, client_id, &format!("You do not have enough {item}."));
                return;
            }
            inventory::send_disappeared(world, client_id, loc.fee_id, fee);
        }
    }

    death::teleport_player(world, object_id, loc.x, loc.y, loc.z);
}

pub(crate) fn send_teleporter_html(world: &World, client_id: u32, npc_object_id: i32, file: &str) {
    let name = npc_name_or_empty(world, npc_object_id);
    let html = crate::game_loop::helpers::read_npc_page(
        world,
        client_id,
        npc_object_id,
        format!("{}data/html/teleporter/{file}", world.data.root),
    )
    .replace("%npcname%", &name);
    send_to_client(
        world,
        client_id,
        server_packets::npc_html_message(npc_object_id, &html),
    );
}

fn is_noble(world: &World, player_object_id: i32) -> bool {
    world.comp_is::<Player>(player_object_id, |p| p.is_noble)
}

/// Strict containment, not the nearest castle: otherwise every town gatekeeper
/// answers as if it stood on castle ground.
fn npc_castle_id(world: &World, npc_object_id: i32) -> Option<i32> {
    let pos = world
        .objects
        .get_component::<data::model::components::space::Position>(&npc_object_id)?;
    world
        .data
        .zone_data
        .siege_castle_at(pos.x, pos.y, pos.z)
        // A siege zone with no castle id belongs to no castle.
        .filter(|&id| id > 0)
}

/// `None` when not on castle ground, and for the owner, so the normal page
/// lookup runs.
pub(crate) fn castle_landing_page(
    world: &World,
    npc_object_id: i32,
    player_object_id: i32,
) -> Option<String> {
    let castle_id = npc_castle_id(world, npc_object_id)?;
    let clan_id = clan_of_or_zero(world, player_object_id);
    if clan_id != 0 && siege::owner_clan_id_opt(world, castle_id) == Some(clan_id) {
        return None;
    }
    Some(if any_siege_in_progress(world, &[castle_id]) {
        "castleteleporter-busy.htm".to_string()
    } else {
        "castleteleporter-no.htm".to_string()
    })
}

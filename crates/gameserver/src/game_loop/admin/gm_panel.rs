//! `RequestGMCommand`: the GM panel's character, henna, skill, quest and
//! warehouse views of a player.

use crate::game_loop::helpers::send_to_client;

use super::lookup::find_online_player;
use crate::game_loop::world::World;
use crate::game_loop::{clans, helpers};
use data::model::Player;
use network::server_packets::{self};

/// `RequestGMCommand` (0x7E) — the GM client's "view player" panes, reached
/// from the shift-click menu rather than a `//command`.
///
/// Java gates it on `isGM() && getAccessLevel().allowAltG()`. On this dist the
/// second half never decides anything: only levels 70 and 100 are `isGM`, and
/// **both** also carry `allowAltg="true"` — the seven other `allowAltg` levels
/// are not GMs and fail the first half. The conjunction is kept because it is
/// Java's and because a datapack edit could separate them.
///
/// Command 6 (warehouse) is the only one that accepts a *clan* name as well as
/// a player name — Java's null check reads
/// `(player == null) && ((clan == null) || (_command != 6))`.
pub(crate) fn handle_request_gm_command(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(gm_oid) = world.player_oid(client_id) else {
        return;
    };
    let Some(gm) = world.objects.get_component::<Player>(&gm_oid) else {
        return;
    };
    if !gm.is_gm(&world.data) || !world.data.admin.access_level(gm.access_level).allow_alt_g {
        return;
    }
    let mut r = commons::network::PacketReader::new(body);
    let Some(target_name) = r.read_string() else {
        return;
    };
    let Some(command) = r.read_i32() else { return };

    let target = find_online_player(world, &target_name);
    let clan_id = world
        .clans
        .values()
        .find(|c| c.name.eq_ignore_ascii_case(&target_name))
        .map(|c| c.id);
    if target.is_none() && (clan_id.is_none() || command != 6) {
        return;
    }
    // Every pane names the player as `player.getName()`, not as the GM typed
    // it (the lookup ignores case).
    let target_name = target.map_or(target_name, |t| helpers::player_name_or_empty(world, t));

    match command {
        // Player status — the character sheet, plus the dye panel beside it.
        1 => {
            let Some(t) = target else { return };
            send_character_info(world, client_id, t);
            send_henna_info(world, client_id, t);
        }
        // Player clan.
        2 => {
            let Some(t) = target else { return };
            let Some(cid) = clans::clan_of(world, t) else {
                return;
            };
            let Some(clan) = world.clans.get(&cid) else {
                return;
            };
            let pkt = server_packets::gm_view_pledge_info(
                clan,
                crate::game_loop::clans::pledge_standing(world, clan.id),
                &target_name,
                &world.objects,
            );
            send_to_client(world, client_id, pkt);
        }
        // Player skills.
        3 => {
            let Some(t) = target else { return };
            send_skill_info(world, client_id, t, &target_name);
        }
        // Player quests.
        4 => {
            let Some(t) = target else { return };
            send_quest_info(world, client_id, t, &target_name);
        }
        // Player inventory — reuses the `//show_pet_inv` packet, which is the
        // same `GMViewItemList` Java sends here.
        5 => {
            let Some(t) = target else { return };
            let limit = crate::game_loop::stats::weight::inventory_limit(world, t);
            let Some(inv) = world
                .objects
                .get_component::<data::model::inventory::Inventory>(&t)
            else {
                return;
            };
            // `ItemInfo(Item)`'s available byte: the item's conditions on
            // its owner.
            let unavailable =
                crate::game_loop::items::conditions::owner_rows(world, t, inv.items());
            for send_type in [1, 2] {
                let pkt = network::enter_world::gm_view_item_list(
                    send_type,
                    &target_name,
                    inv,
                    &world.data,
                    limit,
                    &unavailable,
                );
                send_to_client(world, client_id, pkt);
            }
            send_henna_info(world, client_id, t);
        }
        // Player (or clan) warehouse.
        6 => send_warehouse(world, client_id, target, clan_id, &target_name),
        _ => {}
    }
}

fn send_character_info(world: &mut World, client_id: u32, target: i32) {
    let Some(view) = crate::game_loop::character::player_info::player_view(world, target) else {
        return;
    };
    // Java's "High Five exp %": how far into the level the character is.
    let level = view.p.level;
    let (this_level, next_level) = (
        world.data.experience.exp_for_level(level),
        world.data.experience.exp_for_level(level + 1),
    );
    let span = next_level - this_level;
    // `(float) (exp - this) / (next - this)`: a float division, widened to
    // the double the packet writes.
    let exp_percent = if span > 0 {
        f64::from((view.p.exp - this_level) as f32 / span as f32)
    } else {
        0.0
    };
    let is_gm = view.p.is_gm(&world.data);
    let load = (
        data::model::inventory::total_load(view.inventory, &world.data),
        crate::game_loop::stats::weight::max_load(world, target),
    );
    let slots = (
        crate::game_loop::items::open_slots(world, target).talisman,
        crate::game_loop::skills::effects::triggers::listeners::can_equip_cloak(world, target),
    );
    let pkt = server_packets::gm_view_character_info(&view, exp_percent, load, is_gm, slots);
    send_to_client(world, client_id, pkt);
}

fn send_henna_info(world: &mut World, client_id: u32, target: i32) {
    let Some(slots) = world
        .objects
        .get_component::<data::model::components::skills::HennaSlots>(&target)
        .cloned()
    else {
        return;
    };
    let sums = world.data.hennas.stat_sums(&slots.0);
    let dyes: Vec<i32> = slots.dye_ids().collect();
    let class_id = world
        .objects
        .get_component::<data::model::Player>(&target)
        .map_or(0, |p| p.class_id);
    let premium = slots.premium().map(|id| {
        let h = world.data.hennas.get(id);
        (
            id,
            h.map_or(-1, |h| h.duration),
            h.is_some_and(|h| h.is_allowed_class(class_id)),
        )
    });
    let pkt = server_packets::gm_henna_info(
        server_packets::HENNA_STAT_ORDER.map(|s| sums.get(s) as i16),
        &dyes,
        premium,
    );
    send_to_client(world, client_id, pkt);
}

fn send_skill_info(world: &mut World, client_id: u32, target: i32, name: &str) {
    let Some(rows) = helpers::skill_list_rows(world, target) else {
        return;
    };
    let pkt = server_packets::gm_view_skill_info(name, &rows);
    send_to_client(world, client_id, pkt);
}

fn send_quest_info(world: &mut World, client_id: u32, target: i32, name: &str) {
    let Some(quests) = world
        .objects
        .get_component::<data::model::components::social::Quests>(&target)
        .cloned()
    else {
        return;
    };
    // `getAllActiveQuests`: the started quests whose id is above 1.
    let registry = world.quests.clone();
    let mut rows: Vec<(i32, i32)> = quests
        .0
        .iter()
        .filter(|(_, state)| state.is_started())
        .filter_map(|(qname, state)| {
            registry
                .by_name(qname)
                .map(|s| (s.id(), state.cond()))
                .filter(|&(id, _)| id > 1)
        })
        .collect();
    rows.sort_unstable();
    let pkt = server_packets::gm_view_quest_info(name, &rows);
    send_to_client(world, client_id, pkt);
}

fn send_warehouse(
    world: &mut World,
    client_id: u32,
    target: Option<i32>,
    clan_id: Option<i32>,
    name: &str,
) {
    // A player's warehouse is named after the player and its rows test the
    // owner's conditions; a clan's is named after the clan leader
    // (`clan.getLeaderName()`).
    let (name, adena, items, unavailable) = match target {
        Some(t) => {
            let Some(wh) = world
                .objects
                .get_component::<data::model::inventory::Warehouse>(&t)
            else {
                return;
            };
            let unavailable =
                crate::game_loop::items::conditions::owner_rows(world, t, wh.0.items());
            (
                name.to_string(),
                wh.0.adena(),
                wh.0.items().to_vec(),
                unavailable,
            )
        }
        None => {
            let Some(clan) = clan_id.and_then(|id| world.clans.get(&id)) else {
                return;
            };
            (
                clan.leader_name().to_string(),
                clan.warehouse.0.adena(),
                clan.warehouse.0.items().to_vec(),
                network::enter_world::OwnerRows::default(),
            )
        }
    };
    for send_type in [1, 2] {
        let pkt = server_packets::gm_view_warehouse_withdraw_list(
            send_type,
            &name,
            adena,
            &items,
            &world.data,
            &unavailable,
        );
        send_to_client(world, client_id, pkt);
    }
}

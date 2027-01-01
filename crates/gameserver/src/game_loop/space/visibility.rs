use crate::game_loop::combat::pvp;
use crate::game_loop::helpers::send_to_client;
use crate::game_loop::session::ClientSession;
use crate::game_loop::space::position::maybe_position;
use crate::game_loop::world::World;
use data::model::components::space::{Movement, Position, RegionCell};
use data::model::region::{region_of, regions_adjacent};
use network::server_packets;

use crate::game_loop::helpers::client_for_player;
use crate::game_loop::items::ground_items;
use crate::game_loop::net::broadcast;
use crate::game_loop::npc::doors;
use crate::game_loop::quests::dispatch::{Arrival, notify_arrival};
use crate::game_loop::space::position::region_cell_of;

fn describe_state(
    observer: &ClientSession,
    object_id: i32,
    pos: &Position,
    movement: Option<&Movement>,
) {
    if let Some(Movement(m)) = movement {
        observer.send(server_packets::move_to_location(
            object_id,
            (m.dest_x, m.dest_y, m.dest_z),
            (pos.x, pos.y, pos.z),
        ));
    }
}

pub(crate) fn refresh_char_info(world: &World, player_id: i32) {
    use data::model::components::space::RegionCell;
    let Some(from) = world
        .objects
        .get_component::<RegionCell>(&player_id)
        .copied()
    else {
        return;
    };
    let Some(packet) = char_info_bytes(world, player_id, false) else {
        return;
    };
    for other_id in world.in_game_players_visible_from(from.0) {
        if other_id == player_id {
            continue;
        }
        let Some(cs) = world.clients.session_of_player(other_id) else {
            continue;
        };
        send_char_info_with(world, cs, player_id, &packet, false);
    }
}

fn send_char_info(world: &World, observer: &ClientSession, player_id: i32) {
    let Some(packet) = char_info_bytes(world, player_id, false) else {
        return;
    };
    send_char_info_with(world, observer, player_id, &packet, true);
}

/// The same bytes for every observer, so build once per loop: this is the
/// biggest packet the server sends. `gm_see_invis` builds the GM see-invisible
/// variant.
pub(crate) fn char_info_bytes(
    world: &World,
    player_id: i32,
    gm_see_invis: bool,
) -> Option<bytes::Bytes> {
    char_info_bytes_for(world, player_id, gm_see_invis, None)
}

pub(crate) fn char_info_bytes_shown_as(
    world: &World,
    player_id: i32,
    shown_oid: i32,
    shown_pos: data::model::components::space::Position,
) -> Option<bytes::Bytes> {
    char_info_bytes_for(world, player_id, false, Some((shown_oid, shown_pos)))
}

fn char_info_bytes_for(
    world: &World,
    player_id: i32,
    gm_see_invis: bool,
    shown_as: Option<(i32, data::model::components::space::Position)>,
) -> Option<bytes::Bytes> {
    let shown_player;
    let shown_pos;
    let mut v = crate::game_loop::character::player_info::player_view(world, player_id)?;
    if let Some((oid, pos)) = shown_as {
        shown_player = data::model::Player {
            object_id: oid,
            ..v.p.clone()
        };
        shown_pos = pos;
        v.p = &shown_player;
        v.pos = &shown_pos;
        v.vehicle = None;
    }
    let cubics = world
        .objects
        .get_component::<crate::game_loop::skills::cubic::Cubics>(&player_id)
        .map_or_default(super::super::skills::cubic::Cubics::ids);
    Some(bytes::Bytes::from(server_packets::char_info(
        &v,
        &crate::game_loop::skills::abnormal::visual_effects(world, player_id),
        &cubics,
        &server_packets::CharInfoState {
            gm_see_invis,
            ..crate::game_loop::character::player_info::char_info_state(world, player_id)
        },
    )))
}

/// `None` when `viewer` may not see `subject`, else whether it gets the GM
/// see-invisible variant. GMs and the subject's party still see an invisible
/// player.
pub(crate) fn char_info_sight(world: &World, subject: i32, viewer: i32) -> Option<bool> {
    let hidden = world
        .objects
        .get_component::<data::model::components::player::AdminFlags>(&subject)
        .is_some_and(|f| f.hidden);
    if !hidden {
        return Some(false);
    }
    let viewer_gm = world
        .objects
        .get_component::<data::model::Player>(&viewer)
        .is_some_and(|p| p.is_gm(&world.data));
    if viewer_gm {
        Some(true)
    } else if crate::game_loop::party::same_party(world, subject, viewer) {
        Some(false)
    } else {
        None
    }
}

fn send_char_info_with(
    world: &World,
    observer: &ClientSession,
    player_id: i32,
    packet: &bytes::Bytes,
    appearing: bool,
) {
    let viewer = match observer {
        ClientSession::InGame(s) => Some(s.player_object_id()),
        _ => None,
    };
    let sent = match char_info_sight(world, player_id, viewer.unwrap_or(0)) {
        None => return,
        Some(false) => Some(packet.clone()),
        Some(true) => char_info_bytes(world, player_id, true),
    };
    if let Some(char_info) = &sent {
        observer.send(char_info.clone());
    }
    if let Some(aboard) = crate::game_loop::space::airships::rider_packet(world, player_id) {
        observer.send(aboard);
    }
    // `RelationChanged` carries what `CharInfo` cannot; without it a clan
    // leader shows no crown outside a siege.
    if let Some(viewer) = viewer {
        observer.send(pvp::sendinfo_relation_changed(world, player_id, viewer));
    }
    if appearing
        && let Some(msg) =
            crate::game_loop::commerce::private_store::store_msg_for_viewer(world, player_id)
    {
        observer.send(msg);
    }
    if appearing
        && world
            .objects
            .get_component::<data::model::Player>(&player_id)
            .is_some_and(|p| p.transform_id != 0)
        && let Some(char_info) = sent
    {
        observer.send(char_info);
    }
    let Some(pos) = world.objects.get_component::<Position>(&player_id) else {
        return;
    };
    describe_state(
        observer,
        player_id,
        pos,
        world.objects.get_component::<Movement>(&player_id),
    );
}

fn send_summon_info(
    world: &World,
    session: &ClientSession,
    servitor_oid: i32,
    viewer_oid: i32,
) -> bool {
    let Some(link) = world
        .objects
        .get_component::<data::model::components::summons::ServitorOf>(&servitor_oid)
        .copied()
    else {
        return false;
    };
    if link.owner_object_id == viewer_oid {
        crate::game_loop::servitor::send_info_to_owner(world, viewer_oid, servitor_oid);
        return true;
    }
    if hidden_from(world, servitor_oid, viewer_oid) {
        return true;
    }
    if let Some(pkt) =
        crate::game_loop::servitor::summon_info_packet(world, servitor_oid, viewer_oid, 0, false)
    {
        session.send(pkt);
    }
    true
}

fn send_npc_info(world: &World, session: &ClientSession, npc_id: i32, viewer: i32) {
    use crate::game_loop::npc::object_info;
    if let Some(pkt) = crate::game_loop::npc::fake_player::info_bytes(world, npc_id) {
        session.send(pkt);
        if let Some(msg) = crate::game_loop::npc::fake_player::store_message(world, npc_id) {
            session.send(msg);
        }
    } else if object_info::shown_as_server_object(world, npc_id) {
        if let Some(pkt) = object_info::server_object_info_for(world, npc_id, viewer) {
            session.send(pkt);
        }
    } else if let Some(pkt) = npc_info_bytes(world, npc_id) {
        session.send(pkt);
    }
}

pub(crate) fn npc_info_bytes(world: &World, npc_id: i32) -> Option<bytes::Bytes> {
    if crate::game_loop::npc::decoy::owner_of(world, npc_id).is_some() {
        return crate::game_loop::npc::decoy::char_info_bytes(world, npc_id);
    }
    if let Some(pkt) = crate::game_loop::npc::fake_player::info_bytes(world, npc_id) {
        return Some(pkt);
    }
    let mut v = data::model::npc::NpcView::of(&world.objects, npc_id)?;
    v.in_water = in_water_zone(world, npc_id);
    let t = v.npc.template(&world.data)?;
    let visuals = crate::game_loop::skills::abnormal::visual_effects(world, npc_id);
    let clan = npc_clan_block(world, npc_id);
    Some(bytes::Bytes::from(server_packets::npc_info(
        &v,
        t,
        &world.cfg.npc,
        &world.cfg.champion,
        &visuals,
        clan,
    )))
}

pub(crate) fn in_water_zone(world: &World, npc_oid: i32) -> bool {
    world
        .objects
        .get_component::<Position>(&npc_oid)
        .is_some_and(|pos| {
            world
                .data
                .zone_data
                .zones_at(pos.x, pos.y, pos.z)
                .any(|z| z.kind == data::zone_data::ZoneKind::Water)
        })
}

/// The clan shows only on a non-monster standing in a peace zone.
pub(crate) fn npc_clan_block(world: &World, npc_oid: i32) -> Option<[i32; 5]> {
    let npc = world
        .objects
        .get_component::<data::model::npc::Npc>(&npc_oid)?;
    if npc.crest_clan_id == 0 {
        return None;
    }
    let t = npc.template(&world.data)?;
    if t.type_name == "Doppelganger" {
        if !(t.targetable && t.show_name) {
            return None;
        }
    } else {
        if t.is_monster() {
            return None;
        }
        // Positional check: NPCs never carry `ZoneFlags`.
        let pos = world.objects.get_component::<Position>(&npc_oid)?;
        let in_peace = world
            .data
            .zone_data
            .zones_at(pos.x, pos.y, pos.z)
            .any(|z| z.kind == data::zone_data::ZoneKind::Peace);
        if !in_peace {
            return None;
        }
    }
    let clan = world.clans.get(&npc.crest_clan_id)?;
    Some([
        npc.crest_clan_id,
        clan.crest_id,
        clan.crest_large_id,
        clan.ally_id,
        clan.ally_crest_id,
    ])
}

fn player_region(world: &World, object_id: i32) -> Option<data::model::region::RegionKey> {
    region_cell_of(world, object_id)
}

pub(crate) fn set_invisible(world: &mut World, object_id: i32, invisible: bool) {
    use data::model::components::player::AdminFlags;
    let mut flags = world
        .objects
        .get_component::<AdminFlags>(&object_id)
        .copied()
        .unwrap_or_default();
    flags.hidden = invisible;
    world.objects.add_components(&object_id, flags);
    if invisible {
        crate::game_loop::combat::target::release_target_holders(world, object_id);
        if let Some(region) = region_cell_of(world, object_id) {
            let delete = bytes::Bytes::from(server_packets::delete_object(object_id));
            for viewer in world.in_game_players_visible_from(region) {
                if viewer != object_id
                    && char_info_sight(world, object_id, viewer).is_none()
                    && let Some(cs) = world.clients.session_of_player(viewer)
                {
                    cs.send(delete.clone());
                }
            }
        }
        refresh_char_info(world, object_id);
    } else if let Some(client_id) = client_for_player(world, object_id) {
        on_enter_world(world, client_id, object_id);
    }
}

fn delete_for_all_but_gms(world: &World, hidden: i32, viewers: impl Iterator<Item = i32>) {
    let delete = bytes::Bytes::from(server_packets::delete_object(hidden));
    for viewer in viewers {
        if !crate::game_loop::helpers::is_gm(world, viewer)
            && let Some(cs) = world.clients.session_of_player(viewer)
        {
            cs.send(delete.clone());
        }
    }
}

pub(crate) fn set_summon_invisible(world: &mut World, servitor_oid: i32, invisible: bool) {
    use data::model::components::space::HiddenNpc;
    if invisible {
        world.objects.add_components(&servitor_oid, HiddenNpc);
        crate::game_loop::combat::target::release_target_holders(world, servitor_oid);
        if let Some(region) = region_cell_of(world, servitor_oid) {
            let viewers = world.in_game_players_visible_from(region);
            delete_for_all_but_gms(world, servitor_oid, viewers);
        }
    } else {
        world.objects.remove_component::<HiddenNpc>(&servitor_oid);
        crate::game_loop::servitor::broadcast_summon_info(world, servitor_oid, false);
    }
}

pub(crate) fn set_npc_invisible(world: &mut World, npc: i32, invisible: bool) {
    use data::model::components::space::HiddenNpc;
    if invisible {
        world.objects.add_components(&npc, HiddenNpc);
        for holder in crate::game_loop::combat::target::players_targeting(world, npc) {
            if !crate::game_loop::helpers::is_gm(world, holder) {
                crate::game_loop::combat::target::drop_target_notify(world, holder);
            }
        }
        let Some(region) = region_cell_of(world, npc) else {
            return;
        };
        let instance = crate::game_loop::helpers::instance_of(world, npc);
        let viewers = world
            .players_visible_from(region)
            .filter(|&p| p != npc && crate::game_loop::helpers::instance_of(world, p) == instance);
        delete_for_all_but_gms(world, npc, viewers);
    } else {
        world.objects.remove_component::<HiddenNpc>(&npc);
        if world.objects.has_component::<data::model::door::Door>(&npc) {
            let Some(region) = region_cell_of(world, npc) else {
                return;
            };
            let instance = crate::game_loop::helpers::instance_of(world, npc);
            for player in world.players_visible_from(region) {
                if crate::game_loop::helpers::instance_of(world, player) == instance
                    && let Some(client) =
                        crate::game_loop::helpers::client_for_player(world, player)
                    && let Some(cs) = world.clients.get(&client)
                {
                    doors::send_door_info(world, cs, npc);
                }
            }
        } else {
            crate::game_loop::npc::introduce_npc(world, npc);
        }
    }
}

pub(crate) fn hidden_from(world: &World, object_id: i32, viewer: i32) -> bool {
    world
        .objects
        .has_component::<data::model::components::space::HiddenNpc>(&object_id)
        && !crate::game_loop::helpers::is_gm(world, viewer)
}

pub(crate) fn on_enter_world(world: &World, client_id: u32, object_id: i32) {
    let Some(my_region) = player_region(world, object_id) else {
        return;
    };
    let Some(my_session) = world.clients.get(&client_id) else {
        return;
    };
    let my_instance = crate::game_loop::helpers::instance_of(world, object_id);
    for cs in world.clients.values() {
        if let ClientSession::InGame(s) = cs {
            let other_id = s.player_object_id();
            if other_id == object_id {
                continue;
            }
            let Some(other_region) = player_region(world, other_id) else {
                continue;
            };
            if regions_adjacent(my_region, other_region)
                && crate::game_loop::helpers::instance_of(world, object_id)
                    == crate::game_loop::helpers::instance_of(world, other_id)
            {
                send_char_info(world, cs, object_id);
                send_char_info(world, my_session, other_id);
            }
        }
    }
    for &trader_id in world.offline_traders.keys() {
        if trader_id == object_id {
            continue;
        }
        let Some(trader_region) = player_region(world, trader_id) else {
            continue;
        };
        if regions_adjacent(my_region, trader_region)
            && crate::game_loop::helpers::instance_of(world, trader_id) == my_instance
        {
            send_char_info(world, my_session, trader_id);
        }
    }
    for npc_id in world.npcs_visible_from(my_region) {
        if crate::game_loop::helpers::instance_of(world, npc_id) != my_instance {
            continue;
        }
        if send_summon_info(world, my_session, npc_id, object_id)
            || !crate::game_loop::skills::trap::shown_to(world, npc_id, object_id)
        {
            continue;
        }
        send_npc_info(world, my_session, npc_id, object_id);
    }
    for door_id in world.doors_visible_from(my_region) {
        if crate::game_loop::helpers::instance_of(world, door_id) != my_instance {
            continue;
        }
        doors::send_door_info(world, my_session, door_id);
    }
    for so_id in world.statics_visible_from(my_region) {
        if crate::game_loop::helpers::instance_of(world, so_id) != my_instance {
            continue;
        }
        send_static_object_info(world, my_session, so_id);
    }
    for (ship, packets) in vehicles_visible_from(world, my_region) {
        send_vehicle_info(world, my_session, ship, packets);
    }
    for item_id in world.ground_items_visible_from(my_region) {
        if crate::game_loop::helpers::instance_of(world, item_id) != my_instance {
            continue;
        }
        if let Some(view) = ground_items::ground_item_view(world, item_id) {
            my_session.send(server_packets::spawn_item(&view));
        }
    }
}

fn send_static_object_info(world: &World, session: &ClientSession, object_id: i32) {
    if let Some(so) = world
        .objects
        .get_component::<data::model::static_object::StaticObj>(&object_id)
    {
        session.send(server_packets::static_object_info(so));
    }
    for packet in crate::game_loop::space::fences::description(world, object_id) {
        session.send(packet);
    }
}

pub(crate) fn update_region(world: &mut World, object_id: i32) {
    let Some(pos) = maybe_position(world, object_id) else {
        return;
    };
    if !data::model::region::on_region_grid(pos.x, pos.y) {
        dispose_out_of_bounds(world, object_id);
        return;
    }
    let new = region_of(pos.x, pos.y, pos.z);
    let Some(old) = world.set_player_region(object_id, new) else {
        return;
    };

    let mut deltas: Vec<(i32, u32, bool)> = Vec::new();
    let mut seen: rustc_hash::FxHashSet<i32> = rustc_hash::FxHashSet::default();
    for other_id in world
        .in_game_players_visible_from(old)
        .chain(world.in_game_players_visible_from(new))
        .collect::<Vec<_>>()
    {
        if other_id == object_id || !seen.insert(other_id) {
            continue;
        }
        let Some(cid) = world.clients.client_of_player(other_id) else {
            continue;
        };
        let Some(other_region) = player_region(world, other_id) else {
            continue;
        };
        let same_instance = crate::game_loop::helpers::instance_of(world, object_id)
            == crate::game_loop::helpers::instance_of(world, other_id);
        let was = regions_adjacent(old, other_region) && same_instance;
        let now = regions_adjacent(new, other_region) && same_instance;
        if was != now {
            deltas.push((other_id, cid, now));
        }
    }
    for aim in aims_of(world, object_id).into_iter().flatten() {
        if aim != object_id && out_of_view(world, aim, new) {
            crate::game_loop::combat::player_forget_object(world, object_id, aim);
        }
    }
    // Send `TargetUnselected` before `DeleteObject`, or the client keeps the id
    // selected and the target ring returns when the id re-enters view.
    if let Some(target) = crate::game_loop::combat::target::current(world, object_id)
        && out_of_view(world, target, new)
    {
        crate::game_loop::combat::target::drop_target_notify(world, object_id);
    }

    crate::game_loop::npc::ai::hate::npcs_forget_object(world, object_id, old, Some(new));

    let my_client = client_for_player(world, object_id);
    let my_instance = crate::game_loop::helpers::instance_of(world, object_id);
    if let Some(cs) = my_client.and_then(|cid| world.clients.get(&cid)) {
        for npc_id in world.npcs_visible_from(new) {
            if out_of_view(world, npc_id, old)
                && crate::game_loop::helpers::instance_of(world, npc_id) == my_instance
                && crate::game_loop::skills::trap::shown_to(world, npc_id, object_id)
                && !send_summon_info(world, cs, npc_id, object_id)
            {
                send_npc_info(world, cs, npc_id, object_id);
            }
        }
        for npc_id in world.npcs_visible_from(old) {
            if out_of_view(world, npc_id, new) {
                cs.send(server_packets::delete_object(npc_id));
            }
        }
        for door_id in world.doors_visible_from(new) {
            if out_of_view(world, door_id, old)
                && crate::game_loop::helpers::instance_of(world, door_id) == my_instance
            {
                doors::send_door_info(world, cs, door_id);
            }
        }
        for door_id in world.doors_visible_from(old) {
            if out_of_view(world, door_id, new) {
                cs.send(server_packets::delete_object(door_id));
            }
        }
        for (ship, packets) in vehicles_visible_from(world, new) {
            if out_of_view(world, ship, old) {
                send_vehicle_info(world, cs, ship, packets);
            }
        }
        for (ship, _) in vehicles_visible_from(world, old) {
            if out_of_view(world, ship, new) {
                cs.send(server_packets::delete_object(ship));
            }
        }
        for so_id in world.statics_visible_from(new) {
            if out_of_view(world, so_id, old)
                && crate::game_loop::helpers::instance_of(world, so_id) == my_instance
            {
                send_static_object_info(world, cs, so_id);
            }
        }
        for so_id in world.statics_visible_from(old) {
            if out_of_view(world, so_id, new) {
                for id in crate::game_loop::space::fences::ids(world, so_id) {
                    cs.send(server_packets::delete_object(id));
                }
            }
        }
        for item_id in world.ground_items_visible_from(new) {
            if out_of_view(world, item_id, old)
                && crate::game_loop::helpers::instance_of(world, item_id) == my_instance
                && let Some(view) = ground_items::ground_item_view(world, item_id)
            {
                cs.send(server_packets::spawn_item(&view));
            }
        }
        for item_id in world.ground_items_visible_from(old) {
            if out_of_view(world, item_id, new) {
                cs.send(server_packets::delete_object(item_id));
            }
        }
        for trader_id in world.players_visible_from(old) {
            if trader_id == object_id || !world.offline_traders.contains_key(&trader_id) {
                continue;
            }
            if out_of_view(world, trader_id, new) {
                cs.send(server_packets::delete_object(trader_id));
            }
        }
        for trader_id in world.players_visible_from(new) {
            if trader_id == object_id || !world.offline_traders.contains_key(&trader_id) {
                continue;
            }
            if out_of_view(world, trader_id, old)
                && crate::game_loop::helpers::instance_of(world, trader_id) == my_instance
            {
                send_char_info(world, cs, trader_id);
            }
        }
    }
    let mut mover_info: Option<bytes::Bytes> = None;
    for (other_id, other_client, appeared) in deltas {
        if appeared {
            if let Some(cs) = world.clients.get(&other_client) {
                let packet = if let Some(p) = &mover_info {
                    Some(p)
                } else {
                    mover_info = char_info_bytes(world, object_id, false);
                    mover_info.as_ref()
                };
                if let Some(packet) = packet {
                    send_char_info_with(world, cs, object_id, packet, true);
                }
            }
            if let Some(cs) = my_client.and_then(|cid| world.clients.get(&cid)) {
                send_char_info(world, cs, other_id);
            }
        } else {
            crate::game_loop::combat::player_forget_object(world, other_id, object_id);
            drop_target_if_pointing_at(world, other_id, object_id);
            drop_target_if_pointing_at(world, object_id, other_id);
            send_to_client(
                world,
                other_client,
                server_packets::delete_object(object_id),
            );
            if let Some(cid) = my_client {
                send_to_client(world, cid, server_packets::delete_object(other_id));
            }
        }
    }
}

fn out_of_view(world: &World, oid: i32, region: data::model::region::RegionKey) -> bool {
    region_cell_of(world, oid).is_some_and(|r| !regions_adjacent(region, r))
}

fn aims_of(world: &World, object_id: i32) -> [Option<i32>; 2] {
    let cast_aim = world
        .objects
        .get_component::<data::model::components::combat::Casting>(&object_id)
        .map(|c| c.0.target_object_id);
    let ai_aim = crate::game_loop::combat::ai_target(world, object_id);
    [cast_aim, ai_aim.filter(|&a| Some(a) != cast_aim)]
}

pub(crate) fn on_leave_world(world: &mut World, object_id: i32) {
    let Some(region) = player_region(world, object_id) else {
        return;
    };
    crate::game_loop::combat::keep_leaving_target_spot(world, object_id);
    let mut observers: Vec<(u32, i32)> = Vec::new();
    for (&cid, cs) in &world.clients {
        if let ClientSession::InGame(s) = cs {
            let other_id = s.player_object_id();
            if other_id == object_id {
                continue;
            }
            let Some(other_region) = player_region(world, other_id) else {
                continue;
            };
            if regions_adjacent(region, other_region) {
                observers.push((cid, other_id));
            }
        }
    }
    for (cid, other_id) in observers {
        crate::game_loop::combat::player_forget_object(world, other_id, object_id);
        drop_target_if_pointing_at(world, other_id, object_id);
        send_to_client(world, cid, server_packets::delete_object(object_id));
    }

    for aim in aims_of(world, object_id).into_iter().flatten() {
        if aim != object_id
            && region_cell_of(world, aim).is_some_and(|r| regions_adjacent(region, r))
        {
            crate::game_loop::combat::player_forget_object(world, object_id, aim);
        }
    }

    for npc_oid in world.npcs_visible_from(region) {
        crate::game_loop::npc::ai::on_forget_object(world, npc_oid, object_id);
    }
}

/// For an object off the region grid: a player is stopped at its last server
/// position (or where it is, if that is off the grid too), a summon unsummoned,
/// any other NPC deleted.
pub(crate) fn dispose_out_of_bounds(world: &mut World, object_id: i32) {
    if let Some(last) = world
        .objects
        .get_component::<data::model::Player>(&object_id)
        .map(|p| p.last_server_position)
    {
        let back = data::model::region::on_region_grid(last.0, last.1).then_some(last);
        crate::game_loop::space::position::stop_move_at(world, object_id, back);
        return;
    }
    if world
        .objects
        .has_component::<data::model::components::summons::ServitorOf>(&object_id)
    {
        crate::game_loop::servitor::unsummon(world, object_id);
        return;
    }
    let Some(pos) = maybe_position(world, object_id) else {
        return;
    };
    if let Some(npc) = world
        .objects
        .get_component::<data::model::npc::Npc>(&object_id)
    {
        let name = world
            .data
            .npc_data
            .get(npc.npc_id)
            .map_or("", |t| t.name.as_str());
        tracing::warn!(
            "Deleting npc {name} NPCID[{}] from invalid location X:{} Y:{} Z:{}",
            npc.npc_id,
            pos.x,
            pos.y,
            pos.z
        );
        let (sx, sy, sz) = npc.spawn_loc;
        tracing::warn!("Spawn location X:{sx} Y:{sy} Z:{sz}");
    }
    crate::game_loop::npc::death::delete_me(world, object_id);
}

pub(crate) fn update_npc_region(world: &mut World, npc_object_id: i32) {
    if let Some(pos) = maybe_position(world, npc_object_id)
        && !data::model::region::on_region_grid(pos.x, pos.y)
    {
        dispose_out_of_bounds(world, npc_object_id);
        return;
    }
    let Some((new, old)) = world
        .objects
        .get_many_mut::<(&Position, &mut RegionCell)>(&npc_object_id)
        .map(|(pos, mut region)| {
            let new = region_of(pos.x, pos.y, pos.z);
            let old = region.0;
            if new != old {
                region.0 = new;
            }
            (new, old)
        })
    else {
        return;
    };
    if new == old {
        return;
    }
    world.move_npc_region(old, new, npc_object_id);

    if let Some(cast_at) = world
        .objects
        .get_component::<data::model::components::combat::Casting>(&npc_object_id)
        .map(|c| c.0.target_object_id)
        .filter(|&t| t != 0 && t != npc_object_id)
        && region_cell_of(world, cast_at)
            .is_some_and(|r| regions_adjacent(old, r) && !regions_adjacent(new, r))
    {
        crate::game_loop::npc::ai::hate::abort_npc_cast_aimed_at(world, npc_object_id, cast_at);
    }
    if let Some(aim) = world
        .objects
        .get_component::<data::model::npc::NpcAi>(&npc_object_id)
        .map(|ai| ai.target)
        .filter(|&t| t != 0 && t != npc_object_id)
        && region_cell_of(world, aim)
            .is_some_and(|r| regions_adjacent(old, r) && !regions_adjacent(new, r))
    {
        crate::game_loop::npc::ai::on_forget_object(world, npc_object_id, aim);
    }
    crate::game_loop::npc::ai::hate::npcs_forget_object(world, npc_object_id, old, Some(new));

    // Collect deltas first: the target drop must go out before `DeleteObject`.
    let npc_instance = crate::game_loop::helpers::instance_of(world, npc_object_id);
    let mut deltas: Vec<(u32, i32, bool)> = Vec::new();
    let mut seen: rustc_hash::FxHashSet<i32> = rustc_hash::FxHashSet::default();
    for player_id in world
        .in_game_players_visible_from(old)
        .chain(world.in_game_players_visible_from(new))
    {
        if !seen.insert(player_id) {
            continue;
        }
        let Some(cid) = world.clients.client_of_player(player_id) else {
            continue;
        };
        let Some(player_region) = player_region(world, player_id) else {
            continue;
        };
        let same_instance =
            crate::game_loop::helpers::instance_of(world, player_id) == npc_instance;
        let was = regions_adjacent(old, player_region) && same_instance;
        let now = regions_adjacent(new, player_region) && same_instance;
        if was != now
            && (!now || crate::game_loop::skills::trap::shown_to(world, npc_object_id, player_id))
        {
            deltas.push((cid, player_id, now));
        }
    }
    let info: Option<bytes::Bytes> = deltas
        .iter()
        .any(|&(_, _, appeared)| appeared)
        .then(|| npc_info_bytes(world, npc_object_id))
        .flatten();
    for (cid, player_id, appeared) in deltas {
        if appeared {
            if let (Some(cs), Some(pkt)) = (world.clients.get(&cid), info.as_ref()) {
                cs.send(pkt.clone());
            }
        } else {
            crate::game_loop::combat::player_forget_object(world, player_id, npc_object_id);
            drop_target_if_pointing_at(world, player_id, npc_object_id);
            send_to_client(world, cid, server_packets::delete_object(npc_object_id));
        }
    }
}

pub(crate) fn movement_tick(world: &mut World) {
    // Debug check that no site moved a player without
    // `World::set_player_region`, which backs every broadcast.
    #[cfg(debug_assertions)]
    {
        world.debug_check_player_regions();
        world.debug_check_summon_regions();
    }

    crate::game_loop::space::position::stop_at_obstacles(world);
    let outcome = crate::game_loop::space::movement::tick(world);
    for id in &outcome.moved_players {
        update_region(world, *id);
        crate::game_loop::space::zones::revalidate_zone(world, *id, false);
    }
    for &id in &outcome.moved_npcs {
        update_npc_region(world, id);
        crate::game_loop::space::zones::revalidate_npc_zone(world, id, false);
    }
    for &id in &outcome.moved_npcs {
        let Some(Movement(m)) = world.objects.get_component::<Movement>(&id) else {
            continue;
        };
        let due = match m.last_broadcast_tick {
            Some(last) => world.tick.saturating_sub(last) >= 10,
            None => world.tick != m.start_tick,
        };
        if !due {
            continue;
        }
        let has_target = world
            .objects
            .get_component::<data::model::npc::NpcAi>(&id)
            .is_some_and(|ai| ai.target != 0);
        if has_target
            && crate::game_loop::npc::npc_template(world, id)
                .is_some_and(data::npc_data::NpcTemplate::is_attackable_class)
        {
            broadcast_move_to_location(world, id);
            if let Some(Movement(m)) = world.objects.get_component_mut::<Movement>(&id) {
                m.last_broadcast_tick = Some(world.tick);
            }
        }
    }
    for id in &outcome.arrived {
        if !outcome.route_stopped.contains(id) {
            broadcast_move_to_location(world, *id);
        }
        if world.objects.has_component::<data::model::npc::Npc>(id) {
            if crate::game_loop::npc::ai::on_npc_action_arrived(world, *id)
                && let Some(npc_id) = crate::game_loop::npc::npc_id_of(world, *id)
            {
                notify_arrival(world, *id, npc_id, Arrival::Move);
            }
            continue;
        }
        crate::game_loop::space::zones::revalidate_zone(world, *id, true);
        if !world
            .objects
            .has_component::<data::model::components::combat::Casting>(id)
        {
            crate::game_loop::space::position::client_stopped_moving(world, *id);
            if crate::game_loop::space::position::move_to::is_move_to_intention(world, *id) {
                crate::game_loop::combat::set_player_idle_intention(world, *id);
            }
        }
        crate::game_loop::social::couple_action::on_next_action(world, *id, false);
        crate::game_loop::character::sit_stand::on_arrived(world, *id);
        if let Some(p) = world.objects.get_component_mut::<data::model::Player>(id) {
            p.cursor_key_movement = false;
        }
    }
    for id in outcome.route_advanced {
        crate::game_loop::space::zones::revalidate_zone(world, id, true);
        announce_route_point(world, id);
    }
}

pub(crate) fn announce_route_point(world: &mut World, id: i32) {
    let Some(Movement(m)) = world.objects.get_component::<Movement>(&id) else {
        return;
    };
    let pkt = server_packets::move_to_location(
        id,
        (m.dest_x, m.dest_y, m.dest_z),
        (m.start_x, m.start_y, m.start_z),
    );
    let ticks = m.total_ticks;
    broadcast::broadcast_including_self(world, id, &pkt);
    crate::game_loop::combat::arm_arrived_revalidate(world, id, ticks);
}

pub(crate) fn broadcast_move_to_location(world: &World, id: i32) {
    let Some(pos) = crate::game_loop::space::position::maybe_position(world, id) else {
        return;
    };
    let (dest, on_route) = world.objects.get_component::<Movement>(&id).map_or(
        ((pos.x, pos.y, pos.z), false),
        |Movement(m)| {
            (
                (m.dest_x, m.dest_y, m.dest_z),
                m.geo_path
                    .as_ref()
                    .is_some_and(data::model::movement::GeoPath::has_next),
            )
        },
    );
    let is_player = world.objects.has_component::<data::model::Player>(&id);
    let to_location = || server_packets::move_to_location(id, dest, (pos.x, pos.y, pos.z));
    if is_player {
        broadcast::broadcast_including_self(world, id, &to_location());
        return;
    }
    let pawn = if crate::game_loop::servitor::owner_of(world, id).is_some() {
        None
    } else {
        world
            .objects
            .get_component::<data::model::npc::NpcAi>(&id)
            .filter(|ai| {
                ai.target != 0
                    && (ai.intention == data::model::npc::NpcIntention::Attack
                        || world
                            .objects
                            .get_component::<data::model::components::space::NpcFollow>(&id)
                            .is_some_and(|f| f.follow_intention))
            })
            .map(|ai| (ai.target, ai.pawn_offset))
    };
    let pkt = match pawn {
        Some((target, offset)) if target != id && !on_route => {
            match crate::game_loop::space::position::maybe_position(world, target) {
                Some(t) => server_packets::move_to_pawn(
                    id, target, offset, pos.x, pos.y, pos.z, t.x, t.y, t.z,
                ),
                None => to_location(),
            }
        }
        _ => to_location(),
    };
    broadcast::broadcast_from(world, id, &pkt);
}

/// Clears `viewer`'s selection only if it points at `object_id`, so it is safe
/// to call both ways on a mutual despawn.
fn drop_target_if_pointing_at(world: &mut World, viewer: i32, object_id: i32) {
    if crate::game_loop::combat::target::current(world, viewer) == Some(object_id) {
        crate::game_loop::combat::target::drop_target_notify(world, viewer);
    }
}

/// Every living player or NPC in `origin`'s region cell or an adjacent one,
/// excluding `origin`; no radius or line-of-sight test.
pub(crate) fn visible_creatures(world: &mut World, origin_object_id: i32) -> Vec<i32> {
    use data::model::components::stats::Vitals;
    let Some(origin) = region_cell_of(world, origin_object_id) else {
        return Vec::new();
    };
    let mut out: Vec<i32> = world
        .players_visible_from(origin)
        .chain(world.npcs_visible_from(origin))
        .filter(|&oid| {
            oid != origin_object_id
                && world
                    .objects
                    .get_component::<Vitals>(&oid)
                    .is_some_and(|v| !v.dead)
        })
        .collect();
    // Sorted so a forced random index in tests picks a known creature.
    out.sort_unstable();
    out
}

pub(crate) fn vehicle_changed_region(
    world: &World,
    vehicle: i32,
    (old, new): (
        data::model::region::RegionKey,
        data::model::region::RegionKey,
    ),
    aboard: &[i32],
    packets: &[Vec<u8>],
) {
    let seen_now: Vec<i32> = world
        .in_game_players_visible_from(new)
        .filter(|p| !aboard.contains(p))
        .collect();
    let seen_before: Vec<i32> = world.in_game_players_visible_from(old).collect();
    for &p in seen_now.iter().filter(|p| !seen_before.contains(p)) {
        if let Some(cs) = crate::game_loop::helpers::client_for_player(world, p)
            .and_then(|cid| world.clients.get(&cid))
        {
            send_vehicle_info(world, cs, vehicle, packets.to_vec());
        }
    }
    for p in seen_before
        .into_iter()
        .filter(|p| !seen_now.contains(p) && !aboard.contains(p))
    {
        crate::game_loop::helpers::send_to_player(world, p, server_packets::delete_object(vehicle));
    }
}

/// A clan airship's captain info goes after the ship's info and before the
/// flight, so the client knows the ship first.
fn send_vehicle_info(world: &World, session: &ClientSession, ship: i32, packets: Vec<Vec<u8>>) {
    let mut packets = packets.into_iter();
    if let Some(info) = packets.next() {
        session.send(info);
    }
    let viewer = match session {
        ClientSession::InGame(s) => s.player_object_id(),
        _ => 0,
    };
    if let Some(captain) = crate::game_loop::space::airships::captain_of(world, ship)
        && captain != viewer
    {
        send_char_info(world, session, captain);
    }
    for pkt in packets {
        session.send(pkt);
    }
}

fn vehicles_visible_from(
    world: &World,
    region: data::model::region::RegionKey,
) -> Vec<(i32, Vec<Vec<u8>>)> {
    use crate::game_loop::space::{airships, boats, shuttles};
    boats::seen_from(world, &world.air_ships, region)
        .into_iter()
        .map(|s| (s, airships::description(world, s)))
        .chain(
            boats::seen_from(world, &world.boats, region)
                .into_iter()
                .map(|b| (b, boats::description(world, b))),
        )
        .chain(
            boats::seen_from(world, &world.shuttles, region)
                .into_iter()
                .map(|s| (s, shuttles::description(world, s))),
        )
        .collect()
}

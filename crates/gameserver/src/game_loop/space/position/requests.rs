use crate::game_loop::helpers;
use data::model::components;

use data::model::Player;

use crate::game_loop::world::World;
use network::client_packets as cp;
use network::server_packets;

use super::move_to::intention_move_to;
use super::{maybe_position, pos_of, reported, stop_move_at, take_admin_tele_mode};
use crate::game_loop::net::broadcast;

pub(crate) fn update_not_move_until(world: &mut World, object_id: i32) {
    let until =
        commons::util::now_millis() + i64::from(world.cfg.character.player_movement_block_time_ms);
    world
        .objects
        .add_components(&object_id, components::player::NotMoveUntil(until));
}

pub(crate) fn refuse_move_after_talk(world: &World, client_id: u32, object_id: i32) -> bool {
    if world.cfg.character.player_movement_block_time_ms <= 0 {
        return false;
    }
    let until = world
        .objects
        .get_component::<components::player::NotMoveUntil>(&object_id)
        .map_or(0, |u| u.0);
    let gm = world
        .objects
        .get_component::<Player>(&object_id)
        .is_some_and(|p| p.is_gm(&world.data));
    if gm || until <= commons::util::now_millis() {
        return false;
    }
    helpers::send_sm_and_action_failed(
        world,
        client_id,
        server_packets::sm_ids::YOU_CANNOT_MOVE_WHILE_SPEAKING_TO_AN_NPC_ONE_MOMENT_PLEASE,
        &[],
    );
    true
}

pub(crate) fn handle_move_to_location(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(pkt) = cp::movement::MoveToLocation::read(body) else {
        return;
    };
    let Some(object_id) = world.player_oid(client_id) else {
        return;
    };
    if world.objects.get_component::<Player>(&object_id).is_none() {
        return;
    }
    let Some(cur) = maybe_position(world, object_id) else {
        return;
    };

    if crate::game_loop::stats::weight::is_overloaded(world, object_id) {
        helpers::send_sm_and_action_failed(
            world,
            client_id,
            server_packets::sm_ids::YOU_CANNOT_MOVE_DUE_TO_THE_WEIGHT_OF_YOUR_INVENTORY,
            &[],
        );
        return;
    }
    if refuse_move_after_talk(world, client_id, object_id) {
        return;
    }

    if pkt.target_x == pkt.origin_x && pkt.target_y == pkt.origin_y && pkt.target_z == pkt.origin_z
    {
        world
            .objects
            .remove_component::<components::space::PathWait>(&object_id);
        stop_move_at(world, object_id, Some((cur.x, cur.y, cur.z)));
        helpers::send_action_failed(world, client_id);
        return;
    }

    // A keyboard step or a click past 3000 units takes the z as sent, so a
    // forged one is refused here.
    if !reported::in_world((pkt.target_x, pkt.target_y, pkt.target_z)) {
        helpers::send_action_failed(world, client_id);
        return;
    }

    if world.path_finding > 0 && {
        let geo = world.geo_of(object_id);
        geo.is_completely_blocked(
            geo.get_geo_x(pkt.target_x),
            geo.get_geo_y(pkt.target_y),
            pkt.target_z,
        )
    } {
        helpers::send_action_failed(world, client_id);
        return;
    }

    let last = world
        .objects
        .get_component::<Player>(&object_id)
        .map_or((cur.x, cur.y, cur.z), |p| p.last_server_position);
    let instance = helpers::instance_of(world, object_id);
    if world
        .geo
        .doors
        .check_doors_between(instance, last, (cur.x, cur.y, cur.z), false)
    {
        stop_move_at(world, object_id, Some(last));
        helpers::send_action_failed(world, client_id);
        return;
    }

    // `movement_mode` is 1 for the mouse, 0 for the keyboard.
    if pkt.movement_mode == 1 {
        if let Some(p) = world.objects.get_component_mut::<Player>(&object_id) {
            p.cursor_key_movement = false;
        }
    } else {
        if !world.cfg.character.keyboard_movement {
            return;
        }
        if let Some(p) = world.objects.get_component_mut::<Player>(&object_id) {
            p.cursor_key_movement = true;
            p.last_server_position = (cur.x, cur.y, cur.z);
        }
    }

    let target_z = pkt.target_z;

    // GM tele modes come before the stun, sit and death gates, so an armed GM
    // warps even while stunned or seated.
    let zone_point = world
        .objects
        .get_component::<Player>(&object_id)
        .is_some_and(|p| p.tele_mode == data::enums::AdminTeleportType::ZonePoint);
    if take_admin_tele_mode(
        world,
        object_id,
        (pkt.target_x, pkt.target_y, target_z),
        client_id,
    ) {
        if !zone_point {
            crate::game_loop::combat::spawn_protection::on_action_request(
                world, client_id, object_id,
            );
        }
        return;
    }

    if crate::game_loop::skills::abnormal::is_control_blocked(world, object_id) {
        helpers::send_action_failed(world, client_id);
        return;
    }
    let (dx, dy) = (
        f64::from(pkt.target_x - cur.x),
        f64::from(pkt.target_y - cur.y),
    );
    if dx * dx + dy * dy > 98_010_000.0 {
        helpers::send_action_failed(world, client_id);
        return;
    }
    crate::game_loop::combat::spawn_protection::on_action_request(world, client_id, object_id);

    on_intention_move_to(
        world,
        client_id,
        object_id,
        (pkt.target_x, pkt.target_y, target_z),
    );
}

/// A player's move order. While sitting it is refused; while disabled, casting
/// or swinging it is saved for later without aborting the action, and a stun's
/// end forgets it.
pub(crate) fn on_intention_move_to(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    target: (i32, i32, i32),
) {
    crate::game_loop::combat::stop_follow(world, object_id);
    if crate::game_loop::character::sit_stand::is_resting(world, object_id)
        || helpers::is_dead(world, object_id)
    {
        helpers::send_action_failed(world, client_id);
        return;
    }
    let mid_swing = crate::game_loop::combat::is_mid_swing(world, object_id);
    let casting = world.has::<components::combat::Casting>(object_id);
    if crate::game_loop::skills::abnormal::all_skills_disabled(world, object_id)
        || mid_swing
        || casting
    {
        if casting {
            world
                .objects
                .remove_component::<components::combat::Intent>(&object_id);
        }
        world.objects.add_components(
            &object_id,
            components::combat::QueuedAction::Move {
                x: target.0,
                y: target.1,
                z: target.2,
            },
        );
        helpers::send_action_failed(world, client_id);
        return;
    }
    world
        .objects
        .remove_component::<components::combat::Intent>(&object_id);
    world
        .objects
        .remove_component::<components::combat::QueuedAction>(&object_id);
    let Some(cur) = maybe_position(world, object_id) else {
        return;
    };
    intention_move_to(world, client_id, object_id, cur, target);
}

pub(crate) fn handle_request_stop_move(world: &mut World, client_id: u32) {
    let Some(object_id) = world.player_oid(client_id) else {
        return;
    };
    if maybe_position(world, object_id).is_none() {
        return;
    }
    world
        .objects
        .remove_component::<components::space::PathWait>(&object_id);
    stop_move_at(world, object_id, None);
}

pub(crate) fn handle_ex_send_selected_quest_zone_id(
    world: &mut World,
    client_id: u32,
    ex_body: &[u8],
) {
    let Some(quest_zone_id) = cp::session::read_selected_quest_zone_id(ex_body) else {
        return;
    };
    let Some(object_id) = world.player_oid(client_id) else {
        return;
    };
    if let Some(player) = world.objects.get_component_mut::<Player>(&object_id) {
        player.quest_zone_id = quest_zone_id;
    }
}

pub(crate) fn handle_validate_position(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(pkt) = cp::movement::ValidatePosition::read(body) else {
        return;
    };
    let Some(object_id) = world.player_oid(client_id) else {
        return;
    };
    // Without the teleporting bail, the old position the client reports while
    // loading snaps the player back and hangs it on a black screen.
    if world
        .objects
        .has_component::<components::combat::Casting>(&object_id)
        || world
            .objects
            .has_component::<components::player::Observing>(&object_id)
        || world
            .objects
            .has_component::<components::player::OlympiadObserver>(&object_id)
        || world
            .objects
            .get_component::<Player>(&object_id)
            .is_none_or(|p| p.teleporting)
    {
        return;
    }

    if pkt.x == 0
        && pkt.y == 0
        && world
            .objects
            .get_component::<components::space::Position>(&object_id)
            .is_some_and(|p| p.x != 0)
    {
        return;
    }

    if world
        .objects
        .has_component::<data::model::boat::InVehicle>(&object_id)
    {
        return;
    }

    // Also arms fall damage on the report that opens the fall.
    if crate::game_loop::space::falling::is_falling(world, object_id, pkt.z) {
        return;
    }

    if !reported::Z_RANGE.contains(&pkt.z) {
        if let Some(&Player {
            last_server_position: (x, y, z),
            ..
        }) = world.objects.get_component::<Player>(&object_id)
        {
            crate::game_loop::death::teleport_player(world, object_id, x, y, z);
        }
        return;
    }

    if pkt.x > crate::game_loop::space::clan_airships::GRACIA_MAX_X
        && world
            .objects
            .get_component::<Player>(&object_id)
            .is_some_and(|p| p.transform_flying)
    {
        crate::game_loop::admin::transforms::remove_transform(world, object_id);
    }

    let mut real = pos_of(world, object_id).unwrap_or_default();

    // A report the blink guard is about to swallow is neither judged nor paid
    // for.
    let report = (pkt.x, pkt.y, pkt.z);
    let blink = world
        .objects
        .get_component::<Player>(&object_id)
        .is_some_and(|p| p.blink_active);
    let refused = if blink {
        None
    } else {
        reported::accept(world, object_id, report).err()
    };

    let World {
        clients,
        objects,
        geo,
        ..
    } = world;
    let Some((player, mut pos, speeds, mut client)) = objects.get_many_mut::<(
        &mut Player,
        &mut components::space::Position,
        &components::stats::Speeds,
        &mut components::space::ClientPos,
    )>(&object_id) else {
        return;
    };

    let dx = f64::from(pkt.x) - f64::from(pos.x);
    let dy = f64::from(pkt.y) - f64::from(pos.y);
    let dz = f64::from(pkt.z) - f64::from(pos.z);
    let diff_sq = dx * dx + dy * dy;

    let mut correction: Option<Vec<u8>> = None;
    if player.is_flying() || speeds.swimming {
        if refused.is_none() {
            pos.z = pkt.z;
        }
        if diff_sq > 90_000.0 {
            correction = Some(server_packets::validate_location(
                object_id,
                pos.x,
                pos.y,
                pos.z,
                pos.heading,
            ));
        }
    } else if diff_sq < 360_000.0 && (diff_sq > 250_000.0 || dz.abs() > 200.0) {
        if refused.is_none()
            && dz.abs() > 200.0
            && dz.abs() < 1500.0
            && (i64::from(pkt.z) - i64::from(client.z)).abs() < 800
        {
            pos.z = pkt.z;
            real.2 = pkt.z;
        } else {
            correction = Some(server_packets::validate_location(
                object_id,
                pos.x,
                pos.y,
                pos.z,
                pos.heading,
            ));
        }
    }

    // Right after a server slide the client still reports its old position;
    // adopting it would undo the slide, so such reports are swallowed.
    let sdx = f64::from(pkt.x) - f64::from(pos.x);
    let sdy = f64::from(pkt.y) - f64::from(pos.y);
    let sdz = f64::from(pkt.z) - f64::from(pos.z);
    let move_speed = speeds.move_speed();
    let mut clear_blink = false;
    let mut kept = None;
    let zone_cell_before = (
        pos.x >> data::zone_data::ZONE_SHIFT,
        pos.y >> data::zone_data::ZONE_SHIFT,
    );
    if (sdx * sdx + sdy * sdy + sdz * sdz).sqrt() > move_speed {
        if player.blink_active {
            clear_blink = true;
        } else if refused.is_some() {
            kept = refused;
        } else {
            let z = if pos.z > pkt.z {
                geo.get_height(pkt.x, pkt.y, pos.z)
            } else {
                pkt.z
            };
            pos.x = pkt.x;
            pos.y = pkt.y;
            pos.z = z;
        }
    }

    client.x = pkt.x;
    client.y = pkt.y;
    client.z = pkt.z;
    client.heading = pkt.heading;

    let corrected = correction.is_some();
    if let (Some(pkt_bytes), Some(cs)) = (correction, clients.get(&client_id)) {
        cs.send(pkt_bytes);
    }
    if let Some(reason) = kept {
        keep_server_position(world, client_id, object_id, report, reason, corrected);
    }

    let instance = crate::game_loop::helpers::instance_of(world, object_id);
    if refused.is_none()
        && !world
            .geo
            .doors
            .check_doors_between(instance, real, report, false)
        && let Some(p) = world.objects.get_component_mut::<Player>(&object_id)
    {
        p.last_server_position = real;
    }

    if clear_blink {
        world.scheduler.schedule(
            world.tick + data::model::ticks::ms_to_ticks(100),
            crate::game_loop::scheduler::ScheduledTask::ClearBlink { object_id },
        );
    }

    // Zones are revalidated only when the snap changed the zone-grid cell.
    crate::game_loop::space::visibility::update_region(world, object_id);
    let zone_cell_after = pos_of(world, object_id).map(|(x, y, _)| {
        (
            x >> data::zone_data::ZONE_SHIFT,
            y >> data::zone_data::ZONE_SHIFT,
        )
    });
    if zone_cell_after.is_some_and(|c| c != zone_cell_before) {
        crate::game_loop::space::zones::revalidate_zone(world, object_id, true);
    }
}

fn keep_server_position(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    report: (i32, i32, i32),
    reason: &str,
    corrected: bool,
) {
    let Some(pos) = maybe_position(world, object_id) else {
        return;
    };
    if corrected || !reported::correction_due(world, object_id, report) {
        return;
    }
    helpers::send_to_client(
        world,
        client_id,
        server_packets::validate_location(object_id, pos.x, pos.y, pos.z, pos.heading),
    );
    crate::game_loop::client::dispatch::report_refused(
        world,
        client_id,
        "position",
        &format!(
            "Character {object_id} at ({}, {}, {}) reported {report:?}: {reason}",
            pos.x, pos.y, pos.z
        ),
    );
}

fn read_rotation(world: &World, client_id: u32, body: &[u8]) -> Option<(i32, i32, (i32, i32))> {
    if !world.cfg.character.keyboard_movement {
        return None;
    }
    let (player, fields) = helpers::player_and_fields(world, client_id, body)?;
    let subject = crate::game_loop::space::clan_airships::rotation_subject(world, player);
    Some((player, subject, fields))
}

/// An airship captain turns the ship instead; either way the turner's own
/// client gets the packet too.
pub(crate) fn handle_start_rotating(world: &mut World, client_id: u32, body: &[u8]) {
    let Some((object_id, subject, (degree, side))) = read_rotation(world, client_id, body) else {
        return;
    };
    let pkt = server_packets::start_rotation(subject, degree, side, 0);
    broadcast::broadcast_including_self(world, object_id, &pkt);
}

/// Unlike the start of the turn, this one commits the heading server-side.
pub(crate) fn handle_finish_rotating(world: &mut World, client_id: u32, body: &[u8]) {
    let Some((object_id, subject, (degree, _unknown))) = read_rotation(world, client_id, body)
    else {
        return;
    };
    if let Some(pos) = world
        .objects
        .get_component_mut::<components::space::Position>(&subject)
    {
        pos.heading = degree;
    }
    let pkt = server_packets::stop_rotation(subject, degree, 0);
    broadcast::broadcast_including_self(world, object_id, &pkt);
}

//! The client's movement packets: move, stop, validate position and rotate.

use crate::game_loop::helpers;
use data::model::components;

use data::model::Player;

use crate::game_loop::world::World;
use network::client_packets as cp;
use network::server_packets;

use super::move_to::intention_move_to;
use super::{maybe_position, pos_of, reported, stop_move_at, take_admin_tele_mode};
use crate::game_loop::net::broadcast;

/// Port of `clientpackets/MoveToLocation.runImpl` +
/// `Creature.moveToLocation`'s geodata movement checks: the requested
/// destination is clamped to the last walkable cell via
/// `GeoEngine.getValidLocation`, and when the clamp shortens the move by
/// more than 30 units the destination goes to the path worker instead —
/// the move then starts from `handle_path_result` when the route lands
/// (Java runs `CellPathFinding.findPath` synchronously at this point).
/// Door-crossing is skipped as out of scope; the GM teleport-mode switch is
/// ported (see [`take_admin_tele_mode`]). Java's "remove queued skill upon move request" is
/// covered by the one `QueuedAction` slot: a held-back click overwrites it,
/// any other clears it ([`on_intention_move_to`]).
/// `Player.updateNotMoveUntil`: `now + NpcTalkBlockingTime`.
pub(crate) fn update_not_move_until(world: &mut World, object_id: i32) {
    let until =
        commons::util::now_millis() + i64::from(world.cfg.character.player_movement_block_time_ms);
    world
        .objects
        .add_components(&object_id, components::player::NotMoveUntil(until));
}

/// The `NpcTalkBlockingTime` gate of `MoveToLocation` and
/// `RequestMoveToLocationInVehicle`: a non-GM who talked to an NPC moments
/// ago is told to wait (with an `ActionFailed`). `true` when refused.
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

    // `player.stopMove(player.getLocation())`: the walk in flight ends where
    // the player is, and `StopMove` is broadcast (self included), not only
    // sent back. A path request still out is dropped with the walk.
    if pkt.target_x == pkt.origin_x && pkt.target_y == pkt.origin_y && pkt.target_z == pkt.origin_z
    {
        world
            .objects
            .remove_component::<components::space::PathWait>(&object_id);
        stop_move_at(world, object_id, Some((cur.x, cur.y, cur.z)));
        helpers::send_action_failed(world, client_id);
        return;
    }

    // "Check if target location is obstructed."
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

    // "Check for possible door logout and move over exploit. Also checked at
    // ValidatePosition."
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

    // `_movementMode`: 1 for the mouse, 0 for the keyboard.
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

    // Salvation's `MoveToLocation` takes the client's target z as sent. (The
    // floor-to-head-level correction by collision height came from an older
    // chronicle's packet and is not in any Salvation revision.)
    let target_z = pkt.target_z;

    // Java `MoveToLocation`'s `switch (player.getTeleMode())`, armed
    // from the GM "Additional Movement Options" window (`//instant_move`,
    // `//teleto sayune|charge`). It sits here — *before* the movement-disabled
    // / rest / dead gates, which live inside `PlayerAI.onIntentionMoveTo`, i.e.
    // inside the `default:` arm — so an armed GM warps even while stunned or
    // seated. `NORMAL` falls through to the ordinary walk below.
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
        // DEMONIC, SAYUNE and CHARGE `break` out of the switch to the
        // `onActionRequest()` at the end; ZONE_POINT returns before it.
        if !zone_point {
            crate::game_loop::combat::spawn_protection::on_action_request(
                world, client_id, object_id,
            );
        }
        return;
    }

    // The `default:` arm's own two refusals, ahead of `setIntention`:
    // "Can't move if character is confused" (`isControlBlocked`), and "Can't
    // move if character is trying to move a huge distance" (9900²). Neither
    // reaches `onActionRequest()`.
    if crate::game_loop::skills::abnormal::is_control_blocked(world, object_id) {
        helpers::send_action_failed(world, client_id);
        return;
    }
    let (dx, dy) = ((pkt.target_x - cur.x) as f64, (pkt.target_y - cur.y) as f64);
    if dx * dx + dy * dy > 98_010_000.0 {
        helpers::send_action_failed(world, client_id);
        return;
    }
    // Java runs `onActionRequest()` after `setIntention(MOVE_TO)`, whatever
    // the AI made of the order (a stunned, seated or busy player included);
    // nothing below depends on the order of the two.
    crate::game_loop::combat::spawn_protection::on_action_request(world, client_id, object_id);

    on_intention_move_to(
        world,
        client_id,
        object_id,
        (pkt.target_x, pkt.target_y, target_z),
    );
}

/// `setIntention(MOVE_TO, loc)` for a player: `AbstractAI.setIntention`'s
/// `stopFollow()`, then `PlayerAI.onIntentionMoveTo` — the move click, and
/// the held-back move's replay (`onActionReadyToAct` / the cast's finish).
///
/// - REST: `ActionFailed`, nothing else (a seated player stays seated, through
///   the sit and stand-up animations).
/// - `isAllSkillsDisabled() || isCastingNow() || isAttackingNow()` (stunned,
///   asleep, paralysed or skill-blocked; mid-cast; mid-swing):
///   `ActionFailed` and `saveNextIntention(MOVE_TO)`, the standing intention
///   left as it is. Mid-swing the `Intent` stays (an attack's loop waits for
///   the replay); mid-cast the intention is CAST and the `Intent` the port
///   keeps is the one the cast would resume, Java's `_nextIntention`, which
///   the saved move overwrites. The cast or swing is not aborted. A stun's
///   end (`BlockActions.onExit` → ACTIVE) forgets the saved move.
/// - Otherwise `changeIntention(MOVE_TO)` replaces the intention and forgets
///   a saved move, `abortAttack()` finds no swing (the branch above took it),
///   and `moveTo` walks or, movement-disabled (rooted, overloaded,
///   fishing, in a movie), answers `ActionFailed` alone
///   ([`intention_move_to`]). No `StopMove` in any branch.
///
/// A dead player is answered `ActionFailed` (`moveTo`'s `isAlikeDead`).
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
    let mid_swing = world
        .objects
        .get_component::<components::combat::AttackState>(&object_id)
        .is_some_and(|st| st.attack_end_tick > world.tick);
    let casting = world
        .objects
        .has_component::<components::combat::Casting>(&object_id);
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
    // `changeIntention(MOVE_TO)` forgets `_nextIntention`; `MoveToLocation`
    // then drops `_queuedSkill` (one slot here; a replay found it empty).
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

/// Port of `clientpackets/RequestStopMove.runImpl`:
/// `player.stopMove(player.getLocation())`. Deletes the in-flight move (Java
/// `_move = null`) — and any pending path-worker request, so a still-in-flight
/// reply lands stale in `handle_path_result` rather than restarting the walk —
/// keeps the player at its current (tick-advanced) location, then broadcasts
/// `StopMove` (`Player.broadcastPacket` includes self). The `setXYZ`/
/// `revalidateZone` in Java are no-ops here: the location passed is the
/// player's own current position, so nothing moves and no zone boundary is
/// crossed.
pub(crate) fn handle_request_stop_move(world: &mut World, client_id: u32) {
    let Some(object_id) = world.player_oid(client_id) else {
        return;
    };
    let Some(cur) = maybe_position(world, object_id) else {
        return;
    };

    world
        .objects
        .remove_component::<components::space::Movement>(&object_id);
    world
        .objects
        .remove_component::<components::space::PathWait>(&object_id);
    if let Some(p) = world.objects.get_component_mut::<Player>(&object_id) {
        p.cursor_key_movement = false;
    }

    broadcast::broadcast_including_self(
        world,
        object_id,
        &server_packets::stop_move(object_id, cur.x, cur.y, cur.z, cur.heading),
    );
}

/// Port of `clientpackets/ExSendSelectedQuestZoneID.runImpl`: store the quest
/// zone the client selected on `Player` (read later by quest teleports).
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

/// Port of `clientpackets/ValidatePosition.runImpl` — reconcile the client's
/// periodic position report with the server's authoritative position.
/// Flying (wyvern, flying transforms) and swimming take Java's
/// trust-the-client-Z branch below.
pub(crate) fn handle_validate_position(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(pkt) = cp::movement::ValidatePosition::read(body) else {
        return;
    };
    let Some(object_id) = world.player_oid(client_id) else {
        return;
    };
    // Java bails while casting, teleporting, or in observer mode. The
    // teleporting bail is load-bearing: during a far teleport
    // the client keeps reporting its OLD position until it finishes loading
    // and sends Appearing — without the bail, the out-of-sync snap below
    // reverts the server position to the pre-teleport spot and the client
    // hangs on the black loading screen.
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

    // `if (player.isInVehicle()) return`: they are where the vehicle is.
    if world
        .objects
        .has_component::<data::model::boat::InVehicle>(&object_id)
    {
        return;
    }

    // "Disable validations during fall to avoid jumping" — and, on the report
    // that *opens* the fall, arm the damage. Java runs this here, after the
    // (0,0) guard and before any reconciliation, and it needs `&mut World`, so
    // it must precede the split borrow below.
    if crate::game_loop::space::falling::is_falling(world, object_id, pkt.z) {
        return;
    }

    // "Abnormal z read from client": back to the last server position.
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

    // "Don't allow flying transformations outside gracia area!"
    if pkt.x > crate::game_loop::space::clan_airships::GRACIA_MAX_X
        && world
            .objects
            .get_component::<Player>(&object_id)
            .is_some_and(|p| p.transform_flying)
    {
        crate::game_loop::admin::transforms::remove_transform(world, object_id);
    }

    let mut real = pos_of(world, object_id).unwrap_or_default();

    // Not Java: a report is believed only as far as the player can have got
    // (`reported`). One the blink guard below is about to swallow is neither
    // judged nor paid for.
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

    // Field-level split borrow: `player`+`pos` (mut) + `geo`/`clients` (shared).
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
        // Java: flying/swimming trusts the client's Z outright (`setXYZ(realX,
        // realY, _z)`) — there is no floor to re-ground against — and only a
        // large *horizontal* drift (> 300 units) gets pushed back. Without
        // this branch the geo snap below kept yanking a climbing wyvern down
        // to terrain height.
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
        // "If too large, messes observation" — moderate drift only.
        if refused.is_none()
            && dz.abs() > 200.0
            && dz.abs() < 1500.0
            && (pkt.z - client.z).abs() < 800
        {
            // Plausible stairs/slope climb: trust the client's z.
            pos.z = pkt.z;
            real.2 = pkt.z;
        } else {
            // Push the server position back to the client (built pre-snap,
            // exactly where Java builds the packet).
            correction = Some(server_packets::validate_location(
                object_id,
                pos.x,
                pos.y,
                pos.z,
                pos.heading,
            ));
        }
    }

    // Out-of-sync check: a jump larger than one second of movement snaps the
    // server to the client position, geodata-correcting z when the server
    // was above the client (falling through a floor edge). Java guards this
    // with `isBlinkActive()`: right after a `FlyToLocation` the client is still
    // reporting its pre-fly position, and adopting it would undo the slide the
    // server just performed — so such a report is swallowed and the flag is
    // cleared 100 ms later (any report in between is swallowed too).
    // A refused report leaves the server's position alone.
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
            // F278: Java compares its stale `realZ`, grounding a descending
            // flyer or swimmer; `pos.z` already holds the client's z there.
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

    // "Check for possible door logout and move over exploit. Also checked at
    // MoveToLocation."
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

    // The out-of-sync snap above may have moved the player across a region
    // boundary (Java `setXYZ` → `updateWorldRegion`). Zones are revalidated
    // only when the snap changed the zone-grid cell (`Creature.setXYZ`:
    // `oldZoneRegion.removeFromZones` + `newZoneRegion.revalidateZones`);
    // otherwise the next movement step does it.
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

/// An out-of-sync report was refused: tell the client where the player really
/// is (unless this report already got its `ValidateLocation`, or one is not
/// due), and note it, one line per connection (`report_refused`).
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

/// `StartRotating` (0x5B) — the client turning on the spot with the keyboard,
/// mirrored to everyone who can see it so the character faces the same way on
/// their screens mid-turn.
///
/// An airship's captain turns the ship instead, and everyone sees it
/// (`getAirShip().broadcastPacket`). Either way the turner's own client gets
/// the packet too: `Player.broadcastPacket(packet)` includes self.
pub(crate) fn handle_start_rotating(world: &mut World, client_id: u32, body: &[u8]) {
    if !world.cfg.character.keyboard_movement {
        return;
    }
    let mut r = commons::network::PacketReader::new(body);
    let Some([degree, side]) = r.read_i32_array::<2>() else {
        return;
    };
    let Some(object_id) = world.player_oid(client_id) else {
        return;
    };
    let subject = crate::game_loop::space::clan_airships::rotation_subject(world, object_id);
    let pkt = server_packets::start_rotation(subject, degree, side, 0);
    broadcast::broadcast_including_self(world, object_id, &pkt);
}

/// `FinishRotating` (0x5C) — the turn settled. Unlike its opening half this
/// one **commits the heading server-side**, which is what makes a keyboard
/// turn survive the next `ValidatePosition`.
pub(crate) fn handle_finish_rotating(world: &mut World, client_id: u32, body: &[u8]) {
    if !world.cfg.character.keyboard_movement {
        return;
    }
    let mut r = commons::network::PacketReader::new(body);
    // The second int is Java's `readInt(); // Unknown.`
    let Some([degree, _unknown]) = r.read_i32_array::<2>() else {
        return;
    };
    let Some(object_id) = world.player_oid(client_id) else {
        return;
    };
    // A captain sets the ship's heading.
    let subject = crate::game_loop::space::clan_airships::rotation_subject(world, object_id);
    if let Some(pos) = world
        .objects
        .get_component_mut::<components::space::Position>(&subject)
    {
        pos.heading = degree;
    }
    // `broadcastPacket(new StopRotation(...))`, self included, for the ship
    // and the player alike.
    let pkt = server_packets::stop_rotation(subject, degree, 0);
    broadcast::broadcast_including_self(world, object_id, &pkt);
}

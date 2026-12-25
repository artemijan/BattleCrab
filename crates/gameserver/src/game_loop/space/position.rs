//! Movement/position handlers (`MoveToLocation`, `RequestStopMove`,
//! `ValidatePosition`) and the path-worker reply handler (`handle_path_result`).

use crate::game_loop::helpers;
use crate::model::components;

use crate::geo::worker::{PathEvent, PathRequest};
use crate::model::Player;

use crate::model::movement::GeoPath;
use crate::network::client_packets as cp;
use crate::network::server_packets;
use crate::world::World;

use crate::game_loop::net::broadcast;
use crate::model;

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
        .is_some_and(|p| p.tele_mode == crate::enums::AdminTeleportType::ZonePoint);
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

/// The GM click-to-move latch (`Player.getTeleMode()`) armed from the
/// "Additional Movement Options" window — `MoveToLocation`'s
/// `switch (teleMode)`. Returns `true` when the click was consumed by a mode
/// and must not start an ordinary walk.
///
/// The three armed modes differ in how the GM travels and in whether the latch
/// survives the click:
///
/// | mode | travel | latch after |
/// |---|---|---|
/// | `DEMONIC` | `teleToLocation` — full teleport, loading screen | cleared |
/// | `SAYUNE` | `ExFlyMove` jump + `setXYZ`, no loading screen | cleared |
/// | `CHARGE` | `setXYZ` + charge animation (skill 30012) | **kept** |
///
/// `CHARGE` keeping the latch is Java's, not an oversight here: its arm is the
/// only one of the three that never calls `setTeleMode(NORMAL)`, so charge mode
/// stays on until "Normal mode" (`//teleto end`) turns it off.
fn take_admin_tele_mode(
    world: &mut World,
    object_id: i32,
    dest: (i32, i32, i32),
    client_id: u32,
) -> bool {
    let mode = world
        .objects
        .get_component::<Player>(&object_id)
        .map_or(crate::enums::AdminTeleportType::Normal, |p| p.tele_mode);
    let (x, y, z) = dest;
    match mode {
        crate::enums::AdminTeleportType::Normal => return false,
        crate::enums::AdminTeleportType::ZonePoint => {
            crate::game_loop::admin::zone_build::add_point(world, object_id, client_id, dest);
            helpers::send_action_failed(world, client_id);
            return true;
        }
        crate::enums::AdminTeleportType::Demonic => {
            helpers::send_action_failed(world, client_id);
            crate::game_loop::death::teleport_player(world, object_id, x, y, z);
            set_tele_mode(world, object_id, crate::enums::AdminTeleportType::Normal);
        }
        crate::enums::AdminTeleportType::Sayune => {
            // `ExFlyMove` to the GM, `setXYZ`, then `ExFlyMoveBroadcast` to
            // the known players. The broadcast is built after the move, so
            // its "current" location is already the destination, as in Java.
            helpers::send_to_client(
                world,
                client_id,
                server_packets::ex_fly_move(
                    object_id,
                    server_packets::SAYUNE_ONE_WAY_LOC,
                    -1,
                    &[(-1, x, y, z)],
                ),
            );
            set_xyz(world, object_id, dest);
            broadcast::broadcast_to_others(
                world,
                object_id,
                &server_packets::ex_fly_move_broadcast(
                    object_id,
                    server_packets::SAYUNE_ONE_WAY_LOC,
                    -1,
                    dest,
                    dest,
                ),
            );
            set_tele_mode(world, object_id, crate::enums::AdminTeleportType::Normal);
        }
        crate::enums::AdminTeleportType::Charge => {
            // Java: `setXYZ` first, then MagicSkillUse(30012, lvl 10, 500ms) →
            // FlyToLocation(CHARGE) → MagicSkillLaunched, all to self and known
            // players, then ActionFailed. Because `setXYZ` runs first, Java's
            // `FlyToLocation` constructor reads the *destination* as its origin
            // — the client flies to `dest` regardless, so the port keeps that
            // ordering rather than "fixing" the origin.
            let Some(pos) = maybe_position(world, object_id) else {
                return true;
            };
            let skill_use = world
                .objects
                .get_component::<Player>(&object_id)
                .map(|p| {
                    let mut at = pos;
                    at.x = x;
                    at.y = y;
                    at.z = z;
                    server_packets::magic_skill_use(
                        p,
                        &at,
                        (object_id, x, y, z),
                        world
                            .objects
                            .get_component::<crate::model::components::space::GroundSkillTarget>(
                                &object_id,
                            )
                            .map(|g| (g.x, g.y, g.z)),
                        CHARGE_SKILL_ID,
                        CHARGE_SKILL_LEVEL,
                        500,
                        -1,
                        0,
                    )
                })
                .unwrap_or_default();
            slide_to(world, object_id, dest, crate::enums::FlyType::Charge);
            // The two skill packets bracket the fly in Java; the fly itself is
            // sent by `slide_to`, which also moves the server position.
            broadcast::broadcast_including_self(world, object_id, &skill_use);
            let launched = server_packets::magic_skill_launched(
                object_id,
                CHARGE_SKILL_ID,
                CHARGE_SKILL_LEVEL,
                &[object_id],
            );
            broadcast::broadcast_including_self(world, object_id, &launched);
            helpers::send_action_failed(world, client_id);
        }
    }
    true
}

/// Java `AdminTeleport`'s charge animation — "Rush Impact"-style flourish the
/// CHARGE tele mode plays on arrival (`new MagicSkillUse(player, 30012, 10,
/// 500, 0)`).
const CHARGE_SKILL_ID: i32 = 30012;
const CHARGE_SKILL_LEVEL: i32 = 10;

fn set_tele_mode(world: &mut World, object_id: i32, mode: crate::enums::AdminTeleportType) {
    if let Some(p) = world.objects.get_component_mut::<Player>(&object_id) {
        p.tele_mode = mode;
    }
}

/// The point `reach` away from `origin` along `Math.PI + heading + course` —
/// the one expression `SkillCaster.handleSkillFly` and the `Blink` effect both
/// place a flier with, each axis truncated toward zero by Java's `(int)` cast.
/// A `course` of π is straight ahead of `heading`, 0 straight behind it.
pub(crate) fn heading_offset(
    origin: &components::space::Position,
    heading: i32,
    course: f64,
    reach: f64,
) -> (i32, i32, i32) {
    let radian = crate::game_loop::skills::affect::heading_to_degree(heading).to_radians();
    let angle = std::f64::consts::PI + radian + course;
    (
        origin.x + (angle.cos() * reach) as i32,
        origin.y + (angle.sin() * reach) as i32,
        origin.z,
    )
}

/// Java `Creature.setXYZ` + a `FlyToLocation` — move a creature without a
/// teleport (no fade, no decay/respawn round trip) and let the clients animate
/// the slide. `FlyToLocation`'s constructor arms `blinkActive` for a player,
/// which makes the next `ValidatePosition` skip its out-of-sync snap so the
/// slide survives the client's stale position report.
pub(crate) fn slide_to(
    world: &mut World,
    object_id: i32,
    dest: (i32, i32, i32),
    fly_type: crate::enums::FlyType,
) {
    slide_to_timed(world, object_id, dest, fly_type, Default::default());
}

/// [`slide_to`] with `FlyToLocation`'s speed, delay and animation speed.
pub(crate) fn slide_to_timed(
    world: &mut World,
    object_id: i32,
    dest: (i32, i32, i32),
    fly_type: crate::enums::FlyType,
    timing: crate::model::skill::effects::FlyTiming,
) {
    let Some(from) = maybe_position(world, object_id) else {
        return;
    };
    set_position(world, object_id, dest);
    if let Some(p) = world.objects.get_component_mut::<Player>(&object_id) {
        p.blink_active = true;
    }
    // A slide leaves any in-flight walk behind: without dropping it the mover
    // keeps interpolating from the new point toward the old destination.
    world
        .objects
        .remove_component::<components::space::Movement>(&object_id);
    world
        .objects
        .remove_component::<components::space::PathWait>(&object_id);
    broadcast::broadcast_including_self(
        world,
        object_id,
        &server_packets::fly_to_location_timed(
            object_id,
            (from.x, from.y, from.z),
            dest,
            fly_type,
            timing,
        ),
    );
    carry_region_and_zones(world, object_id);
}

/// Java `Creature.setXYZ` — move the creature in place, carrying its world
/// region and zones along, with nothing sent.
pub(crate) fn set_xyz(world: &mut World, object_id: i32, dest: (i32, i32, i32)) {
    set_position(world, object_id, dest);
    carry_region_and_zones(world, object_id);
}

fn carry_region_and_zones(world: &mut World, object_id: i32) {
    if world.objects.has_component::<Player>(&object_id) {
        super::visibility::update_region(world, object_id);
    } else {
        super::visibility::update_npc_region(world, object_id);
    }
    super::zones::revalidate_zone(world, object_id, false);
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

/// Java `Creature.moveToLocation`'s `isInWater` local:
/// `isInsideZone(ZoneId.WATER) && !isInsideZone(ZoneId.CASTLE)`. **Not** the
/// same predicate as [`Speeds::swimming`] — the speed branch has no castle
/// exception, so a player in a castle moat swims at swim speed but still moves
/// under geodata. Nor is it `Player.isInWater()`, which in Java means "the
/// drowning task is running" (see [`super::water`]).
pub(crate) fn is_in_water(world: &World, object_id: i32) -> bool {
    if !world
        .objects
        .get_component::<components::stats::Speeds>(&object_id)
        .is_some_and(|s| s.swimming)
    {
        return false;
    }
    let Some(pos) = world
        .objects
        .get_component::<components::space::Position>(&object_id)
    else {
        return false;
    };
    !world.data.zone_data.in_castle_zone(pos.x, pos.y, pos.z)
}

/// The movement pipeline behind the intention gates — geodata clamping,
/// path-worker handoff, or a straight move (`Creature.moveToLocation`'s
/// body). Entered from the move packet handler and from the queued-move
/// replay when a cast stops.
pub(crate) fn intention_move_to(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    cur: components::space::Position,
    target: (i32, i32, i32),
) {
    // `changeIntention(MOVE_TO, loc)`, ahead of the walk: a refused or
    // pathless walk still leaves the intention MOVE_TO.
    world
        .objects
        .add_components(&object_id, components::combat::MoveToIntent);
    crate::game_loop::social::couple_action::on_intention(world, object_id, false);
    crate::game_loop::character::sit_stand::on_move_intention(world, object_id);
    // `AbstractAI.moveTo`: `if (!_actor.isMovementDisabled())` walks, else
    // `clientActionFailed()` — a rooted player keeps the MOVE_TO intention and
    // gets no `StopMove`.
    if crate::game_loop::skills::abnormal::is_movement_disabled(world, object_id) {
        helpers::send_action_failed(world, client_id);
        return;
    }
    // `AbstractAI.moveTo`: `_clientMovingToPawnOffset = 0` (the pawn kept).
    if let Some(s) = world
        .objects
        .get_component_mut::<components::space::MoveToPawnState>(&object_id)
    {
        s.offset = 0;
    }
    let (mut target_x, mut target_y, mut target_z) = target;
    // The 9900-unit click limit is `MoveToLocation`'s, checked in the packet
    // handler: a queued move, a GM `//move_to` and an effect-driven walk go
    // through `setIntention(MOVE_TO)` without it.
    let mut dx = (target_x - cur.x) as f64;
    let mut dy = (target_y - cur.y) as f64;
    let mut distance = (dx * dx + dy * dy).sqrt();

    // Java `Creature.moveToLocation` gates the whole geodata section on
    // `!_isFlying && !isInWater` (`isInWater` = WATER zone, minus castle
    // moats): a wyvern rider or swimmer moves in a straight 3D line — no
    // destination clamp, no pathfinder, no "no path found" abort. Without
    // this exemption every flight click was snapped back to the terrain.
    let is_flying = world
        .objects
        .get_component::<Player>(&object_id)
        .is_some_and(Player::is_flying);
    let in_water = is_in_water(world, object_id);
    let floating = is_flying || in_water;
    // A keyboard walk takes no geodata either: `stop_at_obstacles` holds it
    // back by the way ahead instead.
    let cursor_key = world
        .objects
        .get_component::<Player>(&object_id)
        .is_some_and(|p| p.cursor_key_movement);

    // "Make water move short and use no geodata checks for swimming chars
    // distance in a click can easily be over 3000." A swim click is cut to the
    // first 700 units of the ray (all three axes scaled), so a long-range click
    // underwater becomes a series of short legs the client can keep up with
    // instead of one unverified 3000-unit glide.
    if in_water && distance > 700.0 {
        let divider = 700.0 / distance;
        let dz = (target_z - cur.z) as f64;
        target_x = cur.x + (divider * dx) as i32;
        target_y = cur.y + (divider * dy) as i32;
        target_z = cur.z + (divider * dz) as i32;
        dx = (target_x - cur.x) as f64;
        dy = (target_y - cur.y) as f64;
        distance = (dx * dx + dy * dy).sqrt();
    }

    // GEODATA MOVEMENT CHECKS AND PATHFINDING (`Creature.moveToLocation`).
    let (original_x, original_y, original_z) = (target_x, target_y, target_z);
    let original_distance = distance;
    if world.path_finding > 0 && !floating && !cursor_key {
        // A re-click onto the geo cell we're already pathing to is ignored;
        // a click elsewhere abandons route following on the in-flight move
        // (Java `isOnGeodataPath()` → same gtx/gty return / index = -1).
        // The ignored re-click answers `ActionFailed` (a player's only).
        let gtx = world.geo.get_geo_x(original_x);
        let gty = world.geo.get_geo_y(original_y);
        let mut same_cell = false;
        if let Some(mv) = world
            .objects
            .get_component_mut::<components::space::Movement>(&object_id)
            && let Some(gp) = &mv.0.geo_path
            && gp.has_next()
        {
            same_cell = gp.gtx == gtx && gp.gty == gty;
            if !same_cell {
                mv.0.geo_path = None;
            }
        }
        if same_cell {
            if let Some(cid) = helpers::client_for_player(world, object_id) {
                helpers::send_action_failed(world, cid);
            }
            return;
        }
    }

    // Java skips the destination correction for far clicks (> 3000: "should
    // be able to click far away and move") and for intentional falls
    // ((curZ - z) > 300 with distance < 300).
    if world.path_finding > 0
        && !floating
        && !cursor_key
        && distance <= 3000.0
        && !(cur.z - target_z > 300 && distance < 300.0)
    {
        let (vx, vy, _) = world
            .geo_of(object_id)
            .get_valid_location(cur.x, cur.y, cur.z, target_x, target_y, target_z);
        // Java's first `getValidLocation` keeps a player's z (`if
        // (!isPlayer()) z = destination.getZ()`); the direct move's second
        // one below takes the geodata's z.
        target_x = vx;
        target_y = vy;
        dx = (target_x - cur.x) as f64;
        dy = (target_y - cur.y) as f64;
        distance = (dx * dx + dy * dy).sqrt();
    }

    // The clamp shortened the move by > 30 units — hand the original
    // destination to the path worker; the move starts (or fails with
    // ActionFailed) in `handle_path_result` when the reply lands.
    if world.path_finding > 0 && !floating && !cursor_key && (original_distance - distance) > 30.0 {
        let seq = world.next_path_seq();
        world
            .objects
            .add_components(&object_id, components::space::PathWait { seq });
        let _ = world.path.send(PathRequest {
            seq,
            client_id,
            object_id,
            from: (cur.x, cur.y, cur.z),
            to: (original_x, original_y, original_z),
            playable: true,
            attackable: false,
            instance: crate::game_loop::helpers::instance_of(world, object_id),
        });
        return;
    }

    // "Verify destination when using mouse movement and no path is found":
    // a playable's direct walk under 3000 units (not from a vehicle, not an
    // intentional fall) takes `getValidLocation`'s x, y **and z** — the
    // geodata floor, where the clamp above kept the client's z. Java runs it
    // whatever `PATHFINDING` says.
    let in_vehicle = world
        .objects
        .has_component::<crate::model::boat::InVehicle>(&object_id);
    if !floating
        && !cursor_key
        && !in_vehicle
        && distance < 3000.0
        && !(cur.z - target_z > 300 && distance < 300.0)
    {
        let (vx, vy, vz) = world
            .geo_of(object_id)
            .get_valid_location(cur.x, cur.y, cur.z, target_x, target_y, target_z);
        target_x = vx;
        target_y = vy;
        target_z = vz;
        dx = (target_x - cur.x) as f64;
        dy = (target_y - cur.y) as f64;
        distance = (dx * dx + dy * dy).sqrt();
    }

    // Java: `(distance < 1) && (Config.PATHFINDING > 0 || isPlayable())` —
    // a fully clamped-away (or degenerate) move is canceled. Exception:
    // `verticalMovementOnly` (flying, dx=dy=0, dz≠0) sets `distance = |dz|`
    // first, so a straight up/down flight click goes through.
    if distance < 1.0 && !(is_flying && target_z != cur.z) {
        helpers::send_action_failed(world, client_id);
        return;
    }

    start_move(
        world,
        client_id,
        object_id,
        cur,
        (target_x, target_y, target_z),
        None,
    );
}

/// The path worker's reply (`geo::worker::PathEvent`): start the route move,
/// or tell the player the click leads nowhere. Java reaches the same two
/// outcomes inline in `Creature.moveToLocation` ("if found" / "No path
/// found" + ActionFailed); the extra liveness re-checks cover state changes
/// during the round-trip, which the synchronous Java flow can't see.
pub(crate) fn handle_path_result(world: &mut World, ev: PathEvent) {
    let PathEvent {
        seq,
        client_id,
        object_id,
        to,
        path,
    } = ev;
    // Stale reply: the player left, or clicked again (newer seq) — drop it.
    match world
        .objects
        .get_component::<components::space::PathWait>(&object_id)
    {
        Some(w) if w.seq == seq => {}
        _ => return,
    }
    world
        .objects
        .remove_component::<components::space::PathWait>(&object_id);

    // NPCs share this reply path as of G21 and have no client, so every
    // client-facing send is gated on the mover actually being a player rather
    // than on `client_id` (which would be a sentinel for an NPC).
    let is_player = world.objects.has_component::<Player>(&object_id);

    // Move gates re-checked after the round-trip (same set as the click).
    let is_dead = helpers::is_dead(world, object_id);
    if world
        .objects
        .has_component::<components::combat::Casting>(&object_id)
        || is_dead
    {
        if is_player {
            helpers::send_action_failed(world, client_id);
        }
        return;
    }
    let Some(cur) = maybe_position(world, object_id) else {
        return;
    };

    // Java `found = (geoPath != null) && (geoPath.size() > 1)`. With no path
    // Java no longer refuses the move ("Tested at retail on October 21st
    // 2024"): it goes back to the original destination, and the "Verify
    // destination" block clamps a playable's walk under 3000 units (not an
    // intentional fall) to the last reachable point — the player runs up to
    // the wall. Only a clamp that leaves nothing to walk answers
    // `ActionFailed`. An NPC (whose 500-unit grid search, for an
    // `Attackable`, ran on the worker) goes straight to the destination, off
    // the geodata.
    let points = match path {
        Some(p) if p.len() > 1 => p,
        _ => {
            if !is_player {
                crate::game_loop::npc::ai::movement::npc_no_path_move(world, object_id, to);
                return;
            }
            // A chase's search (`moveToPawn`) goes straight and announces
            // `MoveToPawn`.
            if crate::game_loop::combat::take_chase_path_reply(world, object_id, to, false) {
                return;
            }
            let (dx, dy) = ((to.0 - cur.x) as f64, (to.1 - cur.y) as f64);
            let distance = (dx * dx + dy * dy).sqrt();
            if distance >= 3000.0 || (cur.z - to.2 > 300 && distance < 300.0) {
                helpers::send_action_failed(world, client_id);
                return;
            }
            let (vx, vy, vz) = world
                .geo_of(object_id)
                .get_valid_location(cur.x, cur.y, cur.z, to.0, to.1, to.2);
            let (wx, wy) = ((vx - cur.x) as f64, (vy - cur.y) as f64);
            if (wx * wx + wy * wy).sqrt() < 1.0 {
                helpers::send_action_failed(world, client_id);
                return;
            }
            start_move(world, client_id, object_id, cur, (vx, vy, vz), None);
            return;
        }
    };

    // A routed chase: `_clientMovingToPawnOffset = 0`.
    if !is_player
        && let Some(ai) = world
            .objects
            .get_component_mut::<crate::model::npc::NpcAi>(&object_id)
    {
        ai.pawn_offset = 0;
    }
    if is_player {
        crate::game_loop::combat::take_chase_path_reply(world, object_id, to, true);
    }
    let first = points[0];
    let geo_path = GeoPath {
        points,
        index: 0,
        accurate_tx: to.0,
        accurate_ty: to.1,
        gtx: world.geo.get_geo_x(to.0),
        gty: world.geo.get_geo_y(to.1),
    };
    start_move(world, client_id, object_id, cur, first, Some(geo_path));
}

/// The tail of `Creature.moveToLocation`: store the `MoveData` (heading,
/// speed-derived tick count, optional geodata route) and broadcast
/// `MoveToLocation` — including the mover, who does not self-predict and
/// only starts walking on the server's confirmation (Java `broadcastPacket`,
/// which `Player` overrides with `includeSelf == true`).
pub(crate) fn start_move(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    cur: components::space::Position,
    dest: (i32, i32, i32),
    geo_path: Option<GeoPath>,
) {
    let (target_x, target_y, target_z) = dest;
    let dx = (target_x - cur.x) as f64;
    let dy = (target_y - cur.y) as f64;
    let mut distance = (dx * dx + dy * dy).sqrt();
    // Java: when floating (flying / swimming) the Z leg is real travel, so it
    // counts toward the move duration (`distance = Math.hypot(distance, dz)`).
    // Same `_isFlying || isInWater` pair as the geodata gate — castle moats
    // included, so a moat crossing is timed as flat ground like Java does.
    let floating = world
        .objects
        .get_component::<Player>(&object_id)
        .is_some_and(Player::is_flying)
        || is_in_water(world, object_id);
    if floating {
        let dz = (target_z - cur.z) as f64;
        distance = (distance * distance + dz * dz).sqrt();
    }
    let (start_x, start_y, start_z) = (cur.x, cur.y, cur.z);
    let heading = model::movement::calculate_heading(dx, dy);
    let Some(speed) = world
        .objects
        .get_component::<components::stats::Speeds>(&object_id)
        .map(components::stats::Speeds::move_speed)
    else {
        return;
    };
    // `ticksToMove = (int) (TICKS_PER_SECOND * distance / speed)`.
    let total_ticks = if speed > 0.0 {
        (10.0 * distance / speed) as u64
    } else {
        0
    };
    let start_tick = world.tick;

    if let Some(pos) = world
        .objects
        .get_component_mut::<components::space::Position>(&object_id)
    {
        pos.heading = heading;
    }
    world.objects.add_components(
        &object_id,
        components::space::Movement(model::movement::MoveData {
            start_x,
            start_y,
            start_z,
            dest_x: target_x,
            dest_y: target_y,
            dest_z: target_z,
            start_tick,
            total_ticks,
            speed,
            geo_path,
            progress: None,
            // `broadcastMoveToLocation()` below.
            last_broadcast_tick: Some(start_tick),
        }),
    );
    crate::game_loop::combat::arm_arrived_revalidate(world, object_id, total_ticks);

    let move_pkt = server_packets::move_to_location(
        object_id, target_x, target_y, target_z, start_x, start_y, start_z,
    );
    // The mover's own copy (Java's `includeSelf` override on `Player`); an NPC
    // has no client, and `broadcast_to_others` covers the onlookers either way.
    if world.objects.has_component::<Player>(&object_id) {
        helpers::send_to_client(world, client_id, move_pkt.clone());
    }
    broadcast::broadcast_to_others(world, object_id, &move_pkt);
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
        .has_component::<crate::model::boat::InVehicle>(&object_id)
    {
        return;
    }

    // "Disable validations during fall to avoid jumping" — and, on the report
    // that *opens* the fall, arm the damage. Java runs this here, after the
    // (0,0) guard and before any reconciliation, and it needs `&mut World`, so
    // it must precede the split borrow below.
    if super::falling::is_falling(world, object_id, pkt.z) {
        return;
    }

    // "Abnormal z read from client": back to the last server position.
    if !(-20_000..=20_000).contains(&pkt.z) {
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

    let dx = (pkt.x - pos.x) as f64;
    let dy = (pkt.y - pos.y) as f64;
    let dz = (pkt.z - pos.z) as f64;
    let diff_sq = dx * dx + dy * dy;

    let mut correction: Option<Vec<u8>> = None;
    if player.is_flying() || speeds.swimming {
        // Java: flying/swimming trusts the client's Z outright (`setXYZ(realX,
        // realY, _z)`) — there is no floor to re-ground against — and only a
        // large *horizontal* drift (> 300 units) gets pushed back. Without
        // this branch the geo snap below kept yanking a climbing wyvern down
        // to terrain height.
        pos.z = pkt.z;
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
        if dz.abs() > 200.0 && dz.abs() < 1500.0 && (pkt.z - client.z).abs() < 800 {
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
    let sdx = (pkt.x - pos.x) as f64;
    let sdy = (pkt.y - pos.y) as f64;
    let sdz = (pkt.z - pos.z) as f64;
    let move_speed = speeds.move_speed();
    let mut clear_blink = false;
    let zone_cell_before = (
        pos.x >> crate::data::zone_data::ZONE_SHIFT,
        pos.y >> crate::data::zone_data::ZONE_SHIFT,
    );
    if (sdx * sdx + sdy * sdy + sdz * sdz).sqrt() > move_speed {
        if player.blink_active {
            clear_blink = true;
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

    if let (Some(pkt_bytes), Some(cs)) = (correction, clients.get(&client_id)) {
        cs.send(pkt_bytes);
    }

    // "Check for possible door logout and move over exploit. Also checked at
    // MoveToLocation."
    let instance = crate::game_loop::helpers::instance_of(world, object_id);
    if !world
        .geo
        .doors
        .check_doors_between(instance, real, (pkt.x, pkt.y, pkt.z), false)
        && let Some(p) = world.objects.get_component_mut::<Player>(&object_id)
    {
        p.last_server_position = real;
    }

    if clear_blink {
        world.scheduler.schedule(
            world.tick + crate::model::ticks::ms_to_ticks(100),
            crate::scheduler::ScheduledTask::ClearBlink { object_id },
        );
    }

    // The out-of-sync snap above may have moved the player across a region
    // boundary (Java `setXYZ` → `updateWorldRegion`). Zones are revalidated
    // only when the snap changed the zone-grid cell (`Creature.setXYZ`:
    // `oldZoneRegion.removeFromZones` + `newZoneRegion.revalidateZones`);
    // otherwise the next movement step does it.
    super::visibility::update_region(world, object_id);
    let zone_cell_after = pos_of(world, object_id).map(|(x, y, _)| {
        (
            x >> crate::data::zone_data::ZONE_SHIFT,
            y >> crate::data::zone_data::ZONE_SHIFT,
        )
    });
    if zone_cell_after.is_some_and(|c| c != zone_cell_before) {
        super::zones::revalidate_zone(world, object_id, true);
    }
}

/// Port of `clientpackets/CannotMoveAnymore.runImpl` → the AI's
/// `EVT_ARRIVED_BLOCKED`: the client reports that the move it was walking is
/// blocked, at the location it actually reached.
///
/// Java's `CreatureAI.onActionArrivedBlocked` first drops a `MOVE_TO`/`CAST`
/// intention with `setIntention(ACTIVE)`, which for a player is
/// `setIntention(IDLE)`: its `clientStopMoving(null)` stops the walk at the
/// **server's** position (`stopMove(null)`, `StopMove` to everyone). The
/// following `clientStopMoving(location)` then finds nothing moving, so the
/// client's point is never applied. Only a walk under another intention (an
/// attack, interact or pick-up chase, a follow) reaches `stopMove(location)`:
/// the move (and any pending path request) is dropped, the player is placed
/// where the client says it stopped, and `StopMove` goes out to everyone
/// including the mover. A player standing still is neither moved nor
/// announced, so the packet cannot place a character anywhere it asks.
pub(crate) fn handle_cannot_move_anymore(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = commons::network::PacketReader::new(body);
    let Some([x, y, z, heading]) = r.read_i32_array::<4>() else {
        return;
    };
    let Some(object_id) = world.player_oid(client_id) else {
        return;
    };

    // `if (getIntention() == MOVE_TO || getIntention() == CAST) setIntention(ACTIVE)`
    // — an attack, interact, pick-up or follow intention survives, and its
    // own think re-issues the walk.
    let cast = matches!(
        world
            .objects
            .get_component::<components::combat::Intent>(&object_id)
            .map(|i| i.0),
        Some(crate::model::PlayerIntent::Cast { .. })
    );
    if cast || is_move_to_intention(world, object_id) {
        crate::game_loop::combat::set_player_idle_intention(world, object_id);
    }

    if !is_moving(world, object_id) {
        return;
    }
    // `stopMove(loc)`: `_move = null`, `_cursorKeyMovement = false`, and land
    // where the client says it stopped.
    world
        .objects
        .remove_component::<components::space::Movement>(&object_id);
    world
        .objects
        .remove_component::<components::space::PathWait>(&object_id);
    if let Some(p) = world.objects.get_component_mut::<Player>(&object_id) {
        p.cursor_key_movement = false;
    }
    set_position_heading(world, object_id, (x, y, z), heading);
    super::zones::revalidate_zone(world, object_id, true);
    broadcast::broadcast_including_self(
        world,
        object_id,
        &server_packets::stop_move(object_id, x, y, z, heading),
    );
}

/// A player's `Intention.MOVE_TO`: the [`components::combat::MoveToIntent`]
/// that `setIntention(MOVE_TO)` set, while no later intention stands (an
/// attack, cast, interact, pick-up or follow carries its `Intent`, a cast in
/// flight its `Casting`). It outlives the walk until the arrival or another
/// intention ends it, as Java's does; a move no intention ordered is not it.
pub(crate) fn is_move_to_intention(world: &World, object_id: i32) -> bool {
    world
        .objects
        .has_component::<components::combat::MoveToIntent>(&object_id)
        && !world
            .objects
            .has_component::<components::combat::Intent>(&object_id)
        && !world
            .objects
            .has_component::<components::combat::Casting>(&object_id)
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

/// `CannotMoveAnymoreInVehicle` (0x76) — the deck-walking counterpart of
/// [`handle_cannot_move_anymore`]: the player stopped while standing on a
/// boat, so the position that changes is the **seat offset**, not a world
/// coordinate.
///
/// Java checks the boat id off the wire against the one the player is actually
/// on, which is what stops a forged packet re-seating someone onto a boat they
/// are not aboard.
pub(crate) fn handle_cannot_move_anymore_in_vehicle(
    world: &mut World,
    client_id: u32,
    body: &[u8],
) {
    let mut r = commons::network::PacketReader::new(body);
    let Some([boat_id, x, y, z, heading]) = r.read_i32_array::<5>() else {
        return;
    };
    let Some(object_id) = world.player_oid(client_id) else {
        return;
    };
    // `player.isInBoat() && player.getBoat().getObjectId() == _boatId`.
    use crate::model::boat::InVehicle;
    let aboard = world
        .objects
        .get_component::<InVehicle>(&object_id)
        .is_some_and(|v| v.boat_object_id == boat_id)
        && world
            .objects
            .has_component::<crate::model::boat::Boat>(&boat_id);
    if !aboard {
        return;
    }
    // `setInVehiclePosition` — the seat on deck; the world position stays
    // the boat's.
    if let Some(v) = world.objects.get_component_mut::<InVehicle>(&object_id) {
        v.seat_x = x;
        v.seat_y = y;
        v.seat_z = z;
    }
    if let Some(pos) = world
        .objects
        .get_component_mut::<components::space::Position>(&object_id)
    {
        pos.heading = heading;
    }
    broadcast::broadcast_including_self(
        world,
        object_id,
        &server_packets::stop_move_in_vehicle(object_id, boat_id, x, y, z, heading),
    );
}

/// The world coordinates of any object carrying a [`Position`], or `None` if
/// it has despawned.
///
/// Delegates to the geo layer's own accessor so there is exactly one
/// implementation; `crate::geo` cannot depend on `game_loop`, so the
/// definition has to live down there.
pub(crate) fn pos_of(world: &World, object_id: i32) -> Option<(i32, i32, i32)> {
    crate::game_loop::space::distance::position_of(world, object_id)
}

/// Java `Creature.setXYZ` — put an object at `(x, y, z)` by writing its
/// [`Position`] outright.
///
/// **Teleport semantics, not movement.** This changes where the object *is* and
/// nothing else: no region re-index, no knownlist update, no packet. Every
/// caller pairs it with the rest — `set_player_region` /
/// `visibility::update_npc_region`, a `TeleportToLocation` or `FlyToLocation`
/// broadcast, sometimes an instance change — and dropping one of those is how
/// an object ends up visible to the wrong people or invisible to everyone.
/// [`crate::game_loop::space::position`] is where movement the world watches happen
/// lives.
///
/// A no-op for an object that has left the world.
pub(crate) fn set_position(world: &mut World, object_id: i32, (x, y, z): (i32, i32, i32)) {
    if let Some(p) = world
        .objects
        .get_component_mut::<components::space::Position>(&object_id)
    {
        p.x = x;
        p.y = y;
        p.z = z;
    }
}

/// [`set_position`] that also faces the object — Java's
/// `setXYZ` + `setHeading` pair, which the respawn and summon paths do
/// together because a creature placed without a heading faces due east.
pub(crate) fn set_position_heading(
    world: &mut World,
    object_id: i32,
    (x, y, z): (i32, i32, i32),
    heading: i32,
) {
    if let Some(p) = world
        .objects
        .get_component_mut::<components::space::Position>(&object_id)
    {
        p.x = x;
        p.y = y;
        p.z = z;
        p.heading = heading;
    }
}

/// Halt a creature mid-path and tell everyone where it stopped — Java
/// `AbstractAI.clientStopMoving(null)`: `Creature.stopMove` (with its
/// `StopMove` broadcast) if it is moving, then `_clientMovingToPawnOffset =
/// 0` either way. A path search still out (`PathWait`) stands for a move
/// Java would already have started (its search is synchronous), so it counts
/// as moving: the request is dropped, and its reply lands stale in
/// [`handle_path_result`] instead of starting the chase after the stop.
///
/// Every intent that interrupts a walk (attack, cast, sit, target change)
/// opens with this.
pub(crate) fn stop_movement(world: &mut World, object_id: i32) {
    take_pawn_offset(world, object_id);
    let moving = is_moving(world, object_id);
    world
        .objects
        .remove_component::<components::space::PathWait>(&object_id);
    if !moving {
        return;
    }
    stop_move_at(world, object_id, None);
}

/// Java `Creature.isMoving()` (`_move != null`). A path search still out
/// (`PathWait`) stands for a move Java would already have started, since its
/// search runs synchronously inside `moveToLocation`.
pub(crate) fn is_moving(world: &World, object_id: i32) -> bool {
    world
        .objects
        .has_component::<components::space::Movement>(&object_id)
        || world
            .objects
            .has_component::<components::space::PathWait>(&object_id)
}

/// Java `Creature.stopMove(loc)`: the walk ends, the keyboard flag with it,
/// the creature is put at `loc` if one is given, and everyone sees it stop.
/// Java also turns it to the heading of `loc`, which for a last server
/// position is always 0; here it keeps its own (F269).
pub(crate) fn stop_move_at(world: &mut World, object_id: i32, loc: Option<(i32, i32, i32)>) {
    world
        .objects
        .remove_component::<components::space::Movement>(&object_id);
    if let Some(p) = world.objects.get_component_mut::<Player>(&object_id) {
        p.cursor_key_movement = false;
    }
    if let Some(loc) = loc {
        set_position(world, object_id, loc);
        carry_region_and_zones(world, object_id);
        super::zones::revalidate_zone(world, object_id, true);
    }
    if let Some(pos) = maybe_position(world, object_id) {
        broadcast::broadcast_including_self(
            world,
            object_id,
            &server_packets::stop_move(object_id, pos.x, pos.y, pos.z, pos.heading),
        );
    }
}

/// `AbstractAI._clientMovingToPawnOffset = 0`, returning the offset it had:
/// an NPC's (or summon's) is `NpcAi.pawn_offset`, a player's
/// `MoveToPawnState.offset`.
fn take_pawn_offset(world: &mut World, object_id: i32) -> i32 {
    if let Some(ai) = world
        .objects
        .get_component_mut::<crate::model::npc::NpcAi>(&object_id)
    {
        return std::mem::take(&mut ai.pawn_offset);
    }
    world
        .objects
        .get_component_mut::<components::space::MoveToPawnState>(&object_id)
        .map_or(0, |s| std::mem::take(&mut s.offset))
}

/// `AbstractAI.clientStoppedMoving`, from `CreatureAI.onActionArrived` for
/// NPCs and players alike: a `moveToPawn` offset still set (the end of a
/// direct chase leg) is zeroed and `StopMove` broadcast — a player's
/// `broadcastPacket` includes itself.
pub(crate) fn client_stopped_moving(world: &mut World, object_id: i32) {
    if take_pawn_offset(world, object_id) <= 0 {
        return;
    }
    let Some(pos) = maybe_position(world, object_id) else {
        return;
    };
    let pkt = server_packets::stop_move(object_id, pos.x, pos.y, pos.z, pos.heading);
    if world.objects.has_component::<Player>(&object_id) {
        broadcast::broadcast_including_self(world, object_id, &pkt);
    } else {
        broadcast::broadcast_from(world, object_id, &pkt);
    }
}

/// The region cell an object is binned into, or `None` once it has left the
/// world.
///
/// The key for [`broadcast_near_region`] and the visibility grids — almost
/// every caller feeds the answer straight to one of those.
///
/// Distinct from [`crate::model::region::region_of`], which derives a region from raw
/// coordinates; this reads the cell the object is actually registered in.
pub(crate) fn region_cell_of(
    world: &World,
    object_id: i32,
) -> Option<crate::model::region::RegionKey> {
    world
        .objects
        .get_component::<components::space::RegionCell>(&object_id)
        .map(|r| r.0)
}

/// The full [`Position`] component of an object — coordinates *and* heading —
/// or `None` once it has left the world.
///
/// [`pos_of`] is the same read narrowed to `(x, y, z)`; take this one where the
/// heading matters or the whole struct gets passed on.
pub(crate) fn maybe_position(world: &World, object_id: i32) -> Option<components::space::Position> {
    world
        .objects
        .get_component::<components::space::Position>(&object_id)
        .copied()
}

/// Java `GeoEngine.canSeeTarget(WorldObject, WorldObject)`, the viewer
/// standing at `from`: a door or a Holy Artifact is always seen, anything else
/// only from the same instance and along the geodata line there.
pub(crate) fn can_see_object(
    world: &World,
    viewer_oid: i32,
    from: &components::space::Position,
    target_oid: i32,
    to: &components::space::Position,
) -> bool {
    world
        .objects
        .has_component::<crate::model::door::Door>(&target_oid)
        || crate::game_loop::skills::cast::is_artefact(world, target_oid)
        || (crate::game_loop::helpers::instance_of(world, viewer_oid)
            == crate::game_loop::helpers::instance_of(world, target_oid)
            && world
                .geo_of(viewer_oid)
                .can_see_target(from.x, from.y, from.z, to.x, to.y, to.z))
}

/// [`maybe_position`] for the call sites that hold something which cannot be
/// anywhere but in the world — panics rather than inventing an origin, because
/// a missing position there is a bug in the caller, not a despawn.
pub(crate) fn position(world: &World, object_id: i32) -> components::space::Position {
    maybe_position(world, object_id)
        .unwrap_or_else(|| panic!("object {} must have position", object_id))
}

/// How a walk ran into something, from [`stop_at_obstacles`].
enum Blocked {
    /// A wall ahead of a keyboard walk: back to the last server position.
    KeyboardWall((i32, i32, i32)),
    /// A wall ahead on a long walk: the intention ends, nothing else is said.
    FarWall,
    /// A wall ahead while walking up to attack: only the step stops.
    AttackWall,
    /// A closed door or fence ahead: the intention ends and the walk stops.
    DoorOrFence,
}

/// The player-only head of `Creature.updatePosition`: a walking player looks
/// `10 * speed / 100` units ahead along their heading every tick, and stops
/// short of what bars the way there. Clicks more than 3,000 units off check
/// the geodata, walks up to an attack target too, and every other walk
/// checks only doors and fences, which may have shut since the walk began.
/// A keyboard walk checks the geodata always, and one that runs into
/// anything is put back where the server last agreed it stood.
///
/// Java bug fixed here (docs/PLAN_SALVATION.md, **F268**): the wall stops
/// return "arrived" but keep `_move`, so the player counts as moving until
/// the next order, and the far stop tells no client. Here every stop ends the
/// move and sends `StopMove`.
pub(crate) fn stop_at_obstacles(world: &mut World) {
    use crate::model::components::combat::Intent;
    use crate::model::components::space::{InstanceId, Movement, Position};
    use crate::model::components::stats::Speeds;
    let geo = world.geo.clone();
    let mut stops: Vec<(i32, Blocked)> = Vec::new();
    world.objects.for_each_mut::<(
        &Movement,
        &Position,
        &Player,
        Option<&Speeds>,
        Option<&InstanceId>,
        Option<&Intent>,
    )>(|(m, pos, player, speeds, instance, intent)| {
        if player.is_flying() {
            return;
        }
        let speed = speeds.map_or(0.0, Speeds::move_speed);
        let radian = (f64::from(pos.heading) / 182.044444444).to_radians();
        let front = 10.0 * (speed / 100.0);
        let x = pos.x + (radian.cos() * front) as i32;
        let y = pos.y + (radian.sin() * front) as i32;
        let instance = instance.map_or(0, |i| i.0);
        let view = geo.within(instance);
        let distance = f64::from(m.0.dest_x - pos.x).hypot(f64::from(m.0.dest_y - pos.y));
        let wall_ahead = || !view.can_move_to_target(pos.x, pos.y, pos.z, x, y, pos.z);
        let blocked = if player.cursor_key_movement {
            wall_ahead().then_some(Blocked::KeyboardWall(player.last_server_position))
        } else if distance > 3000.0 {
            wall_ahead().then_some(Blocked::FarWall)
        } else if matches!(intent, Some(Intent(model::PlayerIntent::Attack { .. }))) {
            wall_ahead().then_some(Blocked::AttackWall)
        } else {
            let (from, to) = ((pos.x, pos.y, pos.z), (x, y, pos.z));
            (geo.doors.check_doors_between(instance, from, to, false)
                || geo.fences.check_between(instance, from, to))
            .then_some(Blocked::DoorOrFence)
        };
        if let Some(blocked) = blocked {
            stops.push((player.object_id, blocked));
        }
    });
    for (object_id, blocked) in stops {
        if let Blocked::KeyboardWall(last) = blocked {
            stop_move_at(world, object_id, Some(last));
            continue;
        }
        if !matches!(blocked, Blocked::AttackWall) {
            crate::game_loop::combat::stop_follow(world, object_id);
            world.objects.remove_component::<Intent>(&object_id);
        }
        stop_movement(world, object_id);
    }
}

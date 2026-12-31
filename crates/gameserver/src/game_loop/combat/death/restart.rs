use super::do_revive;
use crate::game_loop::clans::clan_of;
use crate::game_loop::helpers;
use crate::game_loop::net::broadcast;
use crate::game_loop::space::position;
use crate::game_loop::space::position::maybe_position;

use crate::game_loop::world::World;
use data::model::Player;
use data::model::components::space::Position;
use data::model::components::stats::Vitals;
use network::client_packets as cp;
use network::server_packets;

const JAIL_RESTART_LOC: (i32, i32, i32) = (-114_356, -249_645, -2984);

/// A restart type the player has no right to does nothing; only the default
/// case is the town. The teleport leaves any instance.
pub(crate) fn handle_request_restart_point(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(pkt) = cp::combat::RequestRestartPoint::read(body) else {
        return;
    };
    let Some(object_id) = world.player_oid(client_id) else {
        return;
    };
    let dead = world
        .objects
        .get_component::<Vitals>(&object_id)
        .is_some_and(|v| v.dead);
    if !dead
        || maybe_position(world, object_id).is_none()
        || crate::game_loop::events::holds_fallen(world, object_id)
    {
        return;
    }
    let delay = world.data.siege_settings.attacker_respawn;
    if delay > 0 && attacks_castle_here(world, object_id) {
        world.scheduler.schedule(
            world.tick + data::model::ticks::ms_to_ticks(delay).max(1),
            crate::game_loop::scheduler::ScheduledTask::AttackerRespawn {
                client_id,
                player_oid: object_id,
                point_type: pkt.point_type,
            },
        );
        helpers::send_text(
            world,
            object_id,
            &format!("You will be re-spawned in {} seconds", delay / 1000),
        );
        return;
    }
    port_player(world, client_id, object_id, pkt.point_type);
}

/// Does not check again that the player is still dead.
pub(crate) fn handle_attacker_respawn(
    world: &mut World,
    client_id: u32,
    player_oid: i32,
    point_type: i32,
) {
    if world.player_oid(client_id) != Some(player_oid) {
        return;
    }
    port_player(world, client_id, player_oid, point_type);
}

fn port_player(world: &mut World, client_id: u32, object_id: i32, point_type: i32) {
    let jailed = world
        .objects
        .get_component::<Player>(&object_id)
        .is_some_and(|p| p.jailed);
    let point_type = if jailed { 27 } else { point_type };
    if point_type == 5 {
        fixed_restart(world, client_id, object_id);
        return;
    }
    let pick = if world.cfg.character.random_respawn_in_town {
        world.roll_index(64)
    } else {
        0
    };
    let loc = match point_type {
        1 => {
            let Some(loc) = clanhall_restart_location(world, object_id, point_type) else {
                tracing::warn!(
                    "Player [{}] called RestartPointPacket - To Clanhall and he doesn't have Clanhall!",
                    helpers::player_name_or_empty(world, object_id)
                );
                return;
            };
            restore_clanhall_exp(world, object_id);
            let flying = world
                .objects
                .get_component::<Player>(&object_id)
                .is_some_and(data::model::Player::is_flying);
            if flying {
                town_location(world, object_id, pick)
            } else {
                Some(loc)
            }
        }
        2 => {
            let loc = if attacks_castle_here(world, object_id) {
                town_location(world, object_id, pick)
            } else {
                let Some(loc) = castle_restart(world, object_id) else {
                    return;
                };
                Some(loc)
            };
            restore_castle_exp(world, object_id);
            loc
        }
        3 => {
            let Some(loc) = fort_restart(world, object_id) else {
                tracing::warn!(
                    "Player [{}] called RestartPointPacket - To Fortress and he doesn't have Fortress!",
                    helpers::player_name_or_empty(world, object_id)
                );
                return;
            };
            restore_fort_exp(world, object_id);
            Some(loc)
        }
        4 => {
            let Some(loc) = camp_restart(world, object_id) else {
                tracing::warn!(
                    "Player [{}] called RestartPointPacket - To Siege HQ and he doesn't have Siege HQ!",
                    helpers::player_name_or_empty(world, object_id)
                );
                return;
            };
            Some(loc)
        }
        6 | 7 => None,
        27 => jailed.then_some(JAIL_RESTART_LOC),
        _ => town_location(world, object_id, pick),
    };
    let Some((x, y, z)) = loc else {
        return;
    };
    if let Some(p) = world.objects.get_component_mut::<Player>(&object_id) {
        p.pending_revive = true;
    }
    crate::game_loop::space::instances::leave(world, object_id);
    teleport_player_scattered(world, object_id, x, y, z);
}

/// In order: chaotic respawn for negative reputation, the siege zone's other
/// spawn, the instance exit, the faction base, the region's town respawn.
/// `pick` chooses among the points; `None` without a position or a point.
pub(crate) fn town_location(
    world: &World,
    player_oid: i32,
    pick: usize,
) -> Option<(i32, i32, i32)> {
    let pos = maybe_position(world, player_oid)?;
    let race = helpers::player_race_or_human(world, player_oid);
    if world
        .objects
        .get_component::<Player>(&player_oid)
        .is_some_and(|p| p.reputation < 0)
    {
        return world
            .data
            .map_region
            .chaotic_respawn(pos.x, pos.y, pos.z, race, pick);
    }
    let clan_id = clan_of(world, player_oid).unwrap_or(0);
    if let Some(castle_id) = world.data.zone_data.siege_castle_at(pos.x, pos.y, pos.z)
        && world
            .sieges
            .get(&castle_id)
            .is_some_and(|s| s.in_progress && (s.is_defender(clan_id) || s.is_attacker(clan_id)))
        && let Some(points) = world.data.residence_restart_points.get(&castle_id)
    {
        let list = if points.other.is_empty() {
            &points.spawn
        } else {
            &points.other
        };
        if !list.is_empty() {
            return Some(list[pick % list.len()]);
        }
    }
    if let Some(loc) = crate::game_loop::space::instances::exit_location(world, player_oid) {
        return Some(loc);
    }
    if let Some(loc) = crate::game_loop::character::good_evil::base_location(world, player_oid) {
        return Some(loc);
    }
    world
        .data
        .map_region
        .town_respawn(pos.x, pos.y, pos.z, race, pick)
}

const SELF_RESURRECTION_ITEMS: [i32; 3] = [10649, 13300, 13128];

fn has_self_resurrection_item(world: &World, player_oid: i32) -> bool {
    SELF_RESURRECTION_ITEMS
        .iter()
        .any(|&id| crate::game_loop::character::inventory::count_of(world, player_oid, id) > 0)
}

fn fixed_restart(world: &mut World, client_id: u32, object_id: i32) {
    let gm = helpers::is_gm(world, object_id);
    if !gm && !has_self_resurrection_item(world, object_id) {
        tracing::warn!(
            "Player [{}] called RestartPointPacket - Fixed and he isn't festival participant!",
            helpers::player_name_or_empty(world, object_id)
        );
        return;
    }
    let paid = gm
        || SELF_RESURRECTION_ITEMS.iter().any(|&id| {
            crate::game_loop::character::inventory::take_items(world, client_id, object_id, id, 1)
        });
    if !paid {
        return;
    }
    super::resurrect::do_revive_power(world, object_id, 100.0);
}

/// The client only sends a restart request for a button offered here. A corpse
/// with a resurrection dialog on screen still gets the to-village button;
/// `pending_revive` means it is waiting for its teleport to land.
pub(crate) fn die_options(world: &World, player_oid: i32) -> server_packets::DieOptions {
    use data::model::siege::SiegeClanType;
    let mut opts = server_packets::DieOptions {
        to_village: world
            .objects
            .get_component::<Player>(&player_oid)
            .is_some_and(|p| !p.pending_revive)
            && !crate::game_loop::events::holds_fallen(world, player_oid),
        use_feather: world
            .objects
            .get_component::<Player>(&player_oid)
            .is_some_and(|p| p.access_level_def(&world.data).allow_fixed_res)
            || has_self_resurrection_item(world, player_oid),
        ..Default::default()
    };
    let Some(clan_id) = clan_of(world, player_oid) else {
        return opts;
    };
    opts.to_clan_hall = world.clan_halls.values().any(|h| h.owner_id == clan_id);
    opts.to_castle = world.clans.get(&clan_id).is_some_and(|c| c.castle_id > 0);
    opts.to_fortress = crate::game_loop::fort::fort_of(world, clan_id) > 0;

    let Some(castle_id) = crate::game_loop::combat::pvp::active_siege_residence(world, player_oid)
    else {
        return opts;
    };
    let Some(siege) = world.sieges.get(&castle_id) else {
        return opts;
    };
    let role = siege
        .clans
        .iter()
        .find(|c| c.clan_id == clan_id)
        .map(|c| c.kind);
    let is_castle_defence = role != Some(SiegeClanType::Attacker)
        && (siege.is_defender(clan_id)
            || world
                .clans
                .get(&clan_id)
                .is_some_and(|c| c.castle_id == castle_id));
    if data::zone_data::is_fort(castle_id) {
        opts.to_fortress |= is_castle_defence;
    } else {
        opts.to_castle |= is_castle_defence;
    }
    opts.to_outpost = role == Some(SiegeClanType::Attacker)
        && !is_castle_defence
        && siege.flag_of(clan_id).is_some();
    opts
}

fn clanhall_restart_location(
    world: &World,
    player_oid: i32,
    point_type: i32,
) -> Option<(i32, i32, i32)> {
    if point_type != 1 {
        return None;
    }
    let clan_id = clan_of(world, player_oid)?;
    world
        .clan_halls
        .values()
        .find(|h| h.owner_id == clan_id)
        .map(|h| h.owner_restart)
}

fn restore_clanhall_exp(world: &mut World, player_oid: i32) {
    let Some(clan_id) = clan_of(world, player_oid) else {
        return;
    };
    let Some(hall_id) = world
        .clan_halls
        .values()
        .find(|h| h.owner_id == clan_id)
        .map(|h| h.id)
    else {
        return;
    };
    let Some(percent) = crate::game_loop::clans::hall_function::active_function_value(
        world,
        hall_id,
        "EXP_RESTORE",
    ) else {
        return;
    };
    restore_lost_exp(world, player_oid, percent);
}

fn restore_fort_exp(world: &mut World, player_oid: i32) {
    let percent = clan_of(world, player_oid)
        .map(|clan| crate::game_loop::fort::fort_of(world, clan))
        .and_then(|id| world.forts.get(&id))
        .and_then(|f| {
            f.functions
                .get(&crate::game_loop::fort::console::FUNC_RESTORE_EXP)
        })
        .map(|f| f64::from(f.level));
    if let Some(percent) = percent {
        restore_lost_exp(world, player_oid, percent);
    }
}

fn restore_lost_exp(world: &mut World, player_oid: i32, percent: f64) {
    let Some(restored) = world
        .objects
        .get_component_mut::<Player>(&player_oid)
        .and_then(|p| super::resurrect::take_lost_exp(p, percent))
    else {
        return;
    };
    super::progression::add_exp(world, player_oid, restored);
}

fn restore_castle_exp(world: &mut World, player_oid: i32) {
    let Some(clan_id) = clan_of(world, player_oid) else {
        return;
    };
    let Some(castle_id) = world
        .clans
        .get(&clan_id)
        .map(|c| c.castle_id)
        .filter(|&id| id > 0)
    else {
        return;
    };
    let Some(func) = crate::game_loop::siege::treasury::castle_function(
        world,
        castle_id,
        data::model::castle::FUNC_RESTORE_EXP,
    ) else {
        return;
    };
    let percent = f64::from(func.level);
    restore_lost_exp(world, player_oid, percent);
}

fn attacks_castle_here(world: &World, player_oid: i32) -> bool {
    let clan_id = clan_of(world, player_oid).unwrap_or(0);
    crate::game_loop::siege::doors::castle_grounds_at(world, player_oid)
        .is_some_and(|id| crate::game_loop::siege::is_attacking(world, id, clan_id))
}

/// Not gated on the control-tower count.
pub(crate) fn castle_restart(world: &mut World, player_oid: i32) -> Option<(i32, i32, i32)> {
    let clan_id = clan_of(world, player_oid)?;
    let owned = world.clans.get(&clan_id).map_or(0, |c| c.castle_id);
    let castle_id = if owned > 0 {
        owned
    } else {
        let id = crate::game_loop::siege::doors::castle_grounds_at(world, player_oid)?;
        let siege = world.sieges.get(&id)?;
        (siege.in_progress && siege.is_defender(clan_id)).then_some(id)?
    };
    residence_point(world, player_oid, castle_id)
}

pub(crate) fn fort_restart(world: &mut World, player_oid: i32) -> Option<(i32, i32, i32)> {
    let clan_id = clan_of(world, player_oid)?;
    let fort_id = crate::game_loop::fort::fort_of(world, clan_id);
    (fort_id != 0).then_some(())?;
    residence_point(world, player_oid, fort_id)
}

fn residence_point(
    world: &mut World,
    player_oid: i32,
    residence_id: i32,
) -> Option<(i32, i32, i32)> {
    let chaotic = world
        .objects
        .get_component::<Player>(&player_oid)
        .is_some_and(|p| p.reputation < 0);
    let pick = if world.cfg.character.random_respawn_in_town {
        world.roll_index(64)
    } else {
        0
    };
    world
        .data
        .residence_restart_points
        .get(&residence_id)?
        .pick(chaotic, pick)
}

pub(crate) fn camp_restart(world: &World, player_oid: i32) -> Option<(i32, i32, i32)> {
    let clan_id = clan_of(world, player_oid)?;
    let id = crate::game_loop::combat::pvp::active_siege_residence(world, player_oid)?;
    let siege = world.sieges.get(&id)?;
    let camp = siege
        .is_attacker(clan_id)
        .then(|| siege.flag_of(clan_id))??;
    position::pos_of(world, camp)
}

pub(crate) fn teleport_to_siege_flag(world: &mut World, player_oid: i32) {
    match camp_restart(world, player_oid) {
        Some((x, y, z)) => teleport_player_scattered(world, player_oid, x, y, z),
        None => teleport_to_town(world, player_oid, 0),
    }
}

pub(crate) fn teleport_to_object(world: &mut World, subject: i32, anchor: i32) -> bool {
    let Some(pos) = maybe_position(world, anchor) else {
        return false;
    };
    teleport_player(world, subject, pos.x, pos.y, pos.z);
    true
}

/// Sends the player to town and out of any instance, scattered; does nothing
/// without a position or a respawn point.
pub(crate) fn teleport_to_town(world: &mut World, player_oid: i32, pick: usize) {
    let Some((x, y, z)) = town_location(world, player_oid, pick) else {
        return;
    };
    crate::game_loop::space::instances::leave(world, player_oid);
    teleport_player_scattered(world, player_oid, x, y, z);
}

pub(crate) fn teleport_player_scattered(
    world: &mut World,
    player_oid: i32,
    x: i32,
    y: i32,
    z: i32,
) {
    let flying = world
        .objects
        .get_component::<Player>(&player_oid)
        .is_some_and(data::model::Player::is_flying);
    let (x, y, z) = scattered_spot(world, player_oid, (x, y, z), flying);
    teleport_player(world, player_oid, x, y, z);
}

pub(crate) fn teleport_player_offset(
    world: &mut World,
    player_oid: i32,
    (x, y, z): (i32, i32, i32),
    offset: i32,
) {
    let flying = world
        .objects
        .get_component::<Player>(&player_oid)
        .is_some_and(data::model::Player::is_flying);
    let (x, y, z) = scattered_spot_by(world, player_oid, (x, y, z), flying, offset);
    teleport_player(world, player_oid, x, y, z);
}

/// Scatters x and y by up to the offset, re-rolling spots that are too close or
/// cannot be walked to. With `OffsetOnTeleportEnabled` an offset of 0 still
/// spends two rolls.
pub(crate) fn scattered_spot(
    world: &World,
    oid: i32,
    (x0, y0, z): (i32, i32, i32),
    flying: bool,
) -> (i32, i32, i32) {
    scattered_spot_by(
        world,
        oid,
        (x0, y0, z),
        flying,
        world.cfg.character.teleport_offset(),
    )
}

pub(crate) fn scattered_spot_by(
    world: &World,
    oid: i32,
    (x0, y0, z): (i32, i32, i32),
    flying: bool,
    offset: i32,
) -> (i32, i32, i32) {
    if !world.cfg.character.offset_on_teleport_enabled && offset <= 0 {
        return (x0, y0, z);
    }
    let offset = offset.max(0);
    let span = offset * 2 + 1;
    let collision = crate::game_loop::combat::combatant(world, oid)
        .map_or(0.0, |c| c.collision_radius * 2.0)
        .min(f64::from(offset));
    let geo = world.geo_of(oid);
    let roll = || {
        (
            x0 - offset + world.roll(span),
            y0 - offset + world.roll(span),
        )
    };
    let unfit = |(x, y): (i32, i32)| {
        f64::from(x - x0).hypot(f64::from(y - y0)) < collision
            || !geo.can_see_target(x0, y0, z, x, y, z)
            || !geo.can_move_to_target(x0, y0, z, x, y, z)
    };
    let mut spot = roll();
    let mut count = 0;
    while count < 100 && unfit(spot) {
        spot = roll();
        count += 1;
    }
    if flying {
        (spot.0, spot.1, z)
    } else {
        geo.get_valid_location(x0, y0, z, spot.0, spot.1, z)
    }
}

pub(crate) fn teleport_player(world: &mut World, player_oid: i32, x: i32, y: i32, z: i32) {
    teleport_player_headed(world, player_oid, x, y, z, 0);
}

/// A heading of 0 keeps the current facing.
pub(crate) fn teleport_player_headed(
    world: &mut World,
    player_oid: i32,
    x: i32,
    y: i32,
    z: i32,
    heading: i32,
) {
    let Some(pending_revive) = world
        .objects
        .get_component::<Player>(&player_oid)
        .map(|p| p.pending_revive)
    else {
        return;
    };
    if pending_revive && helpers::is_dead(world, player_oid) {
        do_revive(world, player_oid);
    }
    if let Some(v) = world
        .objects
        .get_component::<data::model::boat::InVehicle>(&player_oid)
        .map(|v| v.boat_object_id)
        && !crate::game_loop::space::airships::is_teleporting(world, v)
    {
        world
            .objects
            .remove_component::<data::model::boat::InVehicle>(&player_oid);
    }
    let flying = world
        .objects
        .get_component::<Player>(&player_oid)
        .is_some_and(data::model::Player::is_flying);
    let z = if flying {
        z
    } else {
        world.geo.get_height(x, y, z)
    } + 5;
    // Held-back skills and equips survive a teleport. The cast is aborted so
    // its effects do not keep playing at the destination.
    helpers::send_to_player(world, player_oid, server_packets::action_failed());
    helpers::send_to_player(world, player_oid, server_packets::action_failed_bar(1));
    position::stop_movement(world, player_oid);
    crate::game_loop::skills::cast::abort_cast_when_untargeted(world, player_oid);
    crate::game_loop::npc::doppelganger::remove_all_of(world, player_oid);
    crate::game_loop::combat::target::drop_target_notify(world, player_oid);
    crate::game_loop::combat::set_player_idle_intention(world, player_oid);
    if !world.objects.has_component::<Position>(&player_oid) {
        return;
    }
    if let Some(p) = world.objects.get_component_mut::<Player>(&player_oid) {
        p.teleporting = true;
    }
    arm_teleport_watchdog(world, player_oid);
    // `DeleteObject` must go out before the teleport packet.
    crate::game_loop::space::visibility::on_leave_world(world, player_oid);
    crate::game_loop::quests::dispatch::forget_seen_creature(world, player_oid);
    broadcast::broadcast_including_self(
        world,
        player_oid,
        &server_packets::teleport_to_location(player_oid, x, y, z, heading),
    );
    position::set_position(world, player_oid, (x, y, z));
    if heading != 0
        && let Some(pos) = world.objects.get_component_mut::<Position>(&player_oid)
    {
        pos.heading = heading;
    }
    // Goes through `World` so `player_regions` moves with the cell, or the
    // player keeps receiving the old region's broadcasts.
    world.set_player_region(player_oid, data::model::region::region_of(x, y, z));
    helpers::send_to_player(
        world,
        player_oid,
        server_packets::ex_teleport_to_location_activate(player_oid),
    );
    // With no client to answer `Appearing` (offline traders), the teleport must
    // be completed here or it never ends.
    if helpers::client_for_player(world, player_oid).is_none() {
        on_teleported(world, None, player_oid);
    }
    crate::game_loop::space::zones::revalidate_zone(world, player_oid, true);
}

pub(crate) fn handle_appearing(world: &mut World, client_id: u32) {
    let Some(object_id) = world.player_oid(client_id) else {
        return;
    };
    if !world
        .objects
        .get_component::<Player>(&object_id)
        .is_some_and(|p| p.teleporting)
    {
        if let Some(pkt) =
            crate::game_loop::character::player_info::user_info_packet(world, object_id)
        {
            helpers::send_to_client(world, client_id, pkt);
        }
        return;
    }
    on_teleported(world, Some(client_id), object_id);
}

fn on_teleported(world: &mut World, client_id: Option<u32>, object_id: i32) {
    world.teleport_watchdog_due.remove(&object_id);
    if let Some(p) = world.objects.get_component_mut::<Player>(&object_id) {
        p.teleporting = false;
    }
    if world
        .objects
        .get_component::<Player>(&object_id)
        .is_some_and(|p| p.pending_revive)
    {
        do_revive(world, object_id);
    }
    if let Some((x, y, z)) = crate::game_loop::space::position::pos_of(world, object_id) {
        let (px, py) = data::model::region::pull_inside_world(x, y);
        if (px, py) != (x, y) {
            position::set_position(world, object_id, (px, py, z));
            world.set_player_region(object_id, data::model::region::region_of(px, py, z));
        }
    }
    if let Some(cid) = client_id {
        crate::game_loop::space::visibility::on_enter_world(world, cid, object_id);
    }
    crate::game_loop::servitor::tamed_beast::despawn_owned_beasts(world, object_id);
    if !crate::game_loop::space::airships::in_air_ship(world, object_id)
        && let Some(pos) = crate::game_loop::space::position::pos_of(world, object_id)
        && let Some(p) = world.objects.get_component_mut::<Player>(&object_id)
    {
        p.last_server_position = pos;
    }
    crate::game_loop::space::zones::revalidate_zone(world, object_id, true);
    crate::game_loop::olympiad::stadium::on_arrival(world, object_id);
    crate::game_loop::items::check_item_restriction(world, object_id);
    crate::game_loop::combat::spawn_protection::arm_teleport(world, object_id);
    crate::game_loop::servitor::on_owner_teleported(world, object_id);
    if let (Some(cid), Some(movie_id)) = (
        client_id,
        world
            .objects
            .get_component::<data::model::components::space::InMovie>(&object_id)
            .map(|m| m.movie_id),
    ) {
        helpers::send_to_client(
            world,
            cid,
            network::enter_world::ex_start_scene_player(movie_id),
        );
    }
    if world.cfg.auto_play.enabled {
        crate::game_loop::automation::play::stop(world, object_id);
    }
    if let (Some(pkt), Some(cid)) = (
        crate::game_loop::character::player_info::user_info_packet(world, object_id),
        client_id,
    ) {
        helpers::send_to_client(world, cid, pkt);
    }
}

pub(crate) const TELEPORT_WATCHDOG_PERIOD: u64 = 10;

/// `or_insert`: a second teleport before the first completes keeps the original
/// deadline. A timeout of 0 turns the watchdog off.
fn arm_teleport_watchdog(world: &mut World, player_oid: i32) {
    let timeout = world.cfg.character.teleport_watchdog_timeout_ticks;
    if timeout == 0 {
        return;
    }
    let due = world.tick + timeout;
    world.teleport_watchdog_due.entry(player_oid).or_insert(due);
}

/// Forces through a teleport whose `Appearing` never arrives, which would
/// otherwise leave the character out of the world until relog. An entry can
/// outlive its teleport, so `teleporting` is re-checked.
pub(crate) fn teleport_watchdog_tick(world: &mut World) {
    if world.teleport_watchdog_due.is_empty() {
        return;
    }
    let due: Vec<i32> = world
        .teleport_watchdog_due
        .iter()
        .filter(|&(_, &at)| world.tick >= at)
        .map(|(&oid, _)| oid)
        .collect();
    for oid in due {
        world.teleport_watchdog_due.remove(&oid);
        if !world
            .objects
            .get_component::<Player>(&oid)
            .is_some_and(|p| p.teleporting)
        {
            continue;
        }
        let Some(client_id) = helpers::client_for_player(world, oid) else {
            continue;
        };
        tracing::warn!(
            "TeleportWatchdog: forcing teleport completion for player {} (no Appearing within {} s).",
            oid,
            world.cfg.character.teleport_watchdog_timeout_ticks / 10
        );
        on_teleported(world, Some(client_id), oid);
    }
}

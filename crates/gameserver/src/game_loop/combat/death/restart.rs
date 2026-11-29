use super::do_revive;
use crate::game_loop::clans::clan_of;
use crate::game_loop::helpers;
use crate::game_loop::net::broadcast;
use crate::game_loop::space::position;
use crate::game_loop::space::position::maybe_position;

use crate::model::Player;
use crate::model::components::combat::Intent;
use crate::model::components::space::Movement;
use crate::model::components::space::Position;
use crate::model::components::stats::Vitals;
use crate::network::client_packets as cp;
use crate::network::server_packets;
use crate::world::World;

/// Port of `clientpackets/RequestRestartPoint`: `portPlayer` picks the point
/// for the requested restart type through `getTeleToLocation`, and the
/// teleport (with the random offset) starts; the revive lands on
/// `Appearing`.
///
/// Kept from Java: a jailed player always goes to jail (27). A type that
/// isn't the player's to use (no clan hall, no castle, no standing flag, a
/// castle restart in a siege the clan isn't in, any fortress) does nothing.
/// Types 6 and 7 do nothing. Not ported: type 5's GM and feather revive,
/// which falls to the default arm here.
///
/// An attacker of a siege running where the player lies waits Siege.ini's
/// `AttackerRespawn` (Java's `DeathTask`). Kept from Java: the delayed
/// `portPlayer` doesn't check again that the player is still dead.
pub(crate) fn handle_request_restart_point(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(pkt) = cp::combat::RequestRestartPoint::read(body) else {
        return;
    };
    let Some(object_id) = world.player_oid(client_id) else {
        return;
    };
    if !world
        .objects
        .get_component::<Vitals>(&object_id)
        .is_some_and(|v| v.dead)
    {
        return;
    }
    let attacker_here = world
        .objects
        .get_component::<Position>(&object_id)
        .and_then(|p| world.data.zone_data.siege_castle_at(p.x, p.y, p.z))
        .filter(|id| world.sieges.get(id).is_some_and(|s| s.in_progress))
        .zip(clan_of(world, object_id))
        .is_some_and(|(castle_id, clan_id)| {
            crate::game_loop::space::map_region::siege_role(world, castle_id, clan_id).1
        });
    let delay = world.cfg.siege.attacker_respawn_delay;
    if attacker_here && delay > 0 {
        crate::game_loop::time::schedule_in_ms(
            world,
            i64::from(delay),
            crate::scheduler::ScheduledTask::AttackerRespawn {
                object_id,
                point_type: pkt.point_type,
                res_item_id: pkt.res_item_id,
            },
        );
        helpers::send_message(
            world,
            client_id,
            &format!("You will be re-spawned in {} seconds", delay / 1000),
        );
        return;
    }
    port_player(world, client_id, object_id, pkt.point_type, pkt.res_item_id);
}

/// Java's `DeathTask` firing: the attacker's delayed `portPlayer`.
pub(crate) fn on_attacker_respawn(
    world: &mut World,
    object_id: i32,
    point_type: i32,
    res_item_id: i32,
) {
    if let Some(client_id) = world.clients.client_of_player(object_id) {
        port_player(world, client_id, object_id, point_type, res_item_id);
    }
}

/// Java `RequestRestartPoint.portPlayer`.
fn port_player(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    point_type: i32,
    res_item_id: i32,
) {
    use crate::game_loop::space::map_region::{TeleportWhereType as Where, tele_to_location};
    use crate::game_loop::space::timed_hunting::current_zone;
    let Some(player) = world.objects.get_component::<Player>(&object_id) else {
        return;
    };
    let jailed = player.jailed;
    let clan = clan_of(world, object_id);
    let mut point_type = if jailed { 27 } else { point_type };
    // The paid resurrection's location, carried into case 25.
    let mut preset = None;
    // Case 9 has no `break` of its own: with the resurrection by payment on,
    // the free one and a paid one go to town; an empty price list falls on
    // into case 25, as case 9 does with the payment off.
    if point_type == 9 {
        if world.cfg.resurrect_by_payment.enabled {
            let town = tele_to_location(world, object_id, Where::Town);
            match super::payment::restart_by_payment(world, client_id, object_id, res_item_id, town)
            {
                super::payment::PaidRestart::Stop => return,
                super::payment::PaidRestart::Town(town) => {
                    if let Some(p) = world.objects.get_component_mut::<Player>(&object_id) {
                        p.pending_revive = true;
                    }
                    teleport_player_scattered(world, object_id, town.0, town.1, town.2);
                    return;
                }
                super::payment::PaidRestart::FallThrough(loc) => preset = loc,
            }
        }
        point_type = 25;
    }
    let castle_here = world
        .objects
        .get_component::<Position>(&object_id)
        .and_then(|p| world.data.zone_data.siege_castle_at(p.x, p.y, p.z))
        .filter(|id| world.sieges.get(id).is_some_and(|s| s.in_progress));
    let loc = match point_type {
        1 => {
            let has_hall = clan.is_some_and(|c| world.clan_halls.values().any(|h| h.owner_id == c));
            if !has_hall {
                tracing::warn!("RestartPoint: object {object_id} to clanhall without one.");
                return;
            }
            let loc = tele_to_location(world, object_id, Where::ClanHall);
            restore_clanhall_exp(world, object_id);
            loc
        }
        2 => {
            let loc = match castle_here {
                Some(castle_id) => {
                    let (defender, attacker) = clan.map_or((false, false), |c| {
                        crate::game_loop::space::map_region::siege_role(world, castle_id, c)
                    });
                    if defender {
                        tele_to_location(world, object_id, Where::Castle)
                    } else if attacker {
                        tele_to_location(world, object_id, Where::Town)
                    } else {
                        tracing::warn!("RestartPoint: object {object_id} to castle without one.");
                        return;
                    }
                }
                None => {
                    let owns = clan
                        .and_then(|c| world.clans.get(&c))
                        .is_some_and(|c| c.castle_id > 0);
                    if !owns {
                        return;
                    }
                    tele_to_location(world, object_id, Where::Castle)
                }
            };
            restore_castle_exp(world, object_id);
            loc
        }
        3 => {
            // An owner's request reaches `getTeleToLocation(FORTRESS)`, which
            // throws on the Orc Fortress's missing residence zone: no move
            // either way.
            tracing::warn!("RestartPoint: object {object_id} to fortress without one.");
            return;
        }
        4 => {
            let flag = match castle_here {
                Some(castle_id) => clan.and_then(|c| {
                    let siege = world.sieges.get(&castle_id)?;
                    let attacker = siege.clans.iter().any(|sc| {
                        sc.clan_id == c && sc.kind == crate::model::siege::SiegeClanType::Attacker
                    });
                    attacker.then(|| siege.flag_of(c)).flatten()
                }),
                None => clan.and_then(|c| {
                    crate::game_loop::siege::orc_fortress::flag_here(world, object_id, c)
                }),
            };
            if flag.is_none() {
                tracing::warn!("RestartPoint: object {object_id} to siege HQ without one.");
                return;
            }
            tele_to_location(world, object_id, Where::SiegeFlag)
        }
        // The feather: a GM revives for free; anyone else spends a Feather of
        // Eternal Blessing (10649) and gets Feather of Blessing (7008); with
        // none, they stay where they fell.
        5 => {
            let gm = helpers::is_gm(world, object_id);
            if !gm && !has_self_resurrection_item(world, object_id) {
                return;
            }
            if gm {
                super::resurrect::do_revive(world, object_id);
                super::resurrect::restore_exp(world, object_id, 100.0);
                return;
            }
            if crate::game_loop::character::inventory::destroy_item_by_item_id(
                world, client_id, object_id, 10649, 1, false,
            ) {
                super::resurrect::do_revive(world, object_id);
                super::resurrect::restore_exp(world, object_id, 100.0);
                if let Some(skill) = crate::game_loop::skills::skill_by_id(world, 7008, 1) {
                    crate::game_loop::skills::effects::apply_skill_effects(
                        world, object_id, object_id, &skill,
                    );
                }
                return;
            }
            let pos = world.objects.get_component::<Position>(&object_id).copied();
            pos.map(|p| (p.x, p.y, p.z))
        }
        6 | 7 => None,
        // In a timed zone its exit replaces the carried location, even with
        // none to give.
        25 => match current_zone(world, object_id) {
            Some(zone) => zone.exit_location,
            None => preset,
        }
        .or_else(|| tele_to_location(world, object_id, Where::Town)),
        27 => {
            if !jailed {
                return;
            }
            Some((-114356, -249645, -2984))
        }
        _ => match current_zone(world, object_id) {
            Some(zone) => Some(zone.enter_location),
            None => tele_to_location(world, object_id, Where::Town),
        },
    };
    if let Some(loc) = loc {
        port_to(world, object_id, loc);
    }
}

/// `setIsPendingRevive(true)` and `teleToLocation(loc, true, instance)`.
fn port_to(world: &mut World, object_id: i32, loc: (i32, i32, i32)) {
    if let Some(p) = world.objects.get_component_mut::<Player>(&object_id) {
        p.pending_revive = true;
    }
    teleport_player_scattered(world, object_id, loc.0, loc.1, loc.2);
}

/// `getAccessLevel().allowFixedRes() || getInventory().haveItemForSelfResurrection()`.
fn has_self_resurrection(world: &World, player_oid: i32) -> bool {
    world
        .objects
        .get_component::<Player>(&player_oid)
        .is_some_and(|p| p.access_level_def(&world.data).allow_fixed_res)
        || has_self_resurrection_item(world, player_oid)
}

/// `ItemContainer.haveItemForSelfResurrection`.
fn has_self_resurrection_item(world: &World, player_oid: i32) -> bool {
    world
        .objects
        .get_component::<crate::model::inventory::Inventory>(&player_oid)
        .is_some_and(|inv| {
            inv.items().iter().any(|i| {
                world
                    .data
                    .item_data
                    .get(i.item_id)
                    .is_some_and(|t| t.allow_self_resurrection)
            })
        })
}

/// Java `Die`'s constructor: which restart buttons this corpse is offered.
///
/// **The client only sends a `RequestRestartPoint` for a button it was told
/// exists**, so these flags are what make the clan hall, castle and siege HQ
/// restarts reachable at all.
///
/// Essence always offers the village, so it is not an option here.
pub(crate) fn die_options(world: &World, player_oid: i32) -> server_packets::DieOptions {
    use crate::model::siege::SiegeClanType;
    let mut opts = server_packets::DieOptions {
        payment: super::payment::die_payment(world, player_oid),
        feather: has_self_resurrection(world, player_oid),
        ..Default::default()
    };
    // In a timed hunting zone the only button is "to restart place".
    if crate::game_loop::space::timed_hunting::in_timed_hunting_zone(world, player_oid) {
        opts.timed_hunting = true;
        return opts;
    }
    let Some(clan_id) = clan_of(world, player_oid) else {
        return opts;
    };
    opts.to_clan_hall = world.clan_halls.values().any(|h| h.owner_id == clan_id);
    opts.to_castle = world.clans.get(&clan_id).is_some_and(|c| c.castle_id > 0);
    opts.to_fortress = crate::game_loop::siege::orc_fortress::fort_id_of_clan(world, clan_id) > 0;

    // The siege half needs the corpse to be standing on a battlefield: a
    // castle's under way, else the fortress's.
    let castle = world
        .objects
        .get_component::<Position>(&player_oid)
        .and_then(|p| world.data.zone_data.siege_castle_at(p.x, p.y, p.z))
        .and_then(|id| {
            world
                .sieges
                .get(&id)
                .filter(|s| s.in_progress)
                .map(|s| (id, s))
        });
    let Some((castle_id, siege)) = castle else {
        if crate::game_loop::siege::orc_fortress::in_active_zone_of(world, player_oid)
            && let Some(fort) = world.orc_fortress.as_ref()
        {
            let attacker = fort.attackers.contains(&clan_id);
            // `isInFortDefense = (siegeClan == null) && checkIsDefender(clan)`.
            let in_fort_defence = !attacker && fort.owner_clan_id == clan_id;
            opts.to_fortress |= in_fort_defence;
            opts.to_outpost = attacker && fort.flags.iter().any(|&(c, _)| c == clan_id);
        }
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
    // `_toCastle = (clan.getCastleId() > 0) || isInCastleDefense` — a defender
    // gets the button even for a castle they do not own.
    opts.to_castle |= is_castle_defence;
    // `_toOutpost` needs an attacker **with a flag still standing**: Java reads
    // `!siegeClan.getFlag().isEmpty()`, so a razed base camp removes the button
    // rather than offering a respawn that would fail.
    opts.to_outpost = role == Some(SiegeClanType::Attacker)
        && !is_castle_defence
        && siege.flag_of(clan_id).is_some();
    opts
}

/// Java `Player.restoreExp`: when respawning at the clan hall, the hall's
/// EXP_RESTORE function (if bought) restores that percentage of the exp the
/// death penalty cost. The port pre-computes the lost amount into
/// `lost_exp_on_death` (as the resurrection path does), so this reads it
/// directly rather than `_expBeforeDeath - getExp()`.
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

/// Give back `percent` of the exp lost on the last death and push the new total
/// to the client — Java `Player.restoreExp(percent)`. A no-op when nothing was
/// lost.
///
/// Shared by the clan-hall `EXP_RESTORE` function and the castle
/// `FUNC_RESTORE_EXP` one, which differ only in where the percent comes from.
pub(super) fn restore_lost_exp(world: &mut World, player_oid: i32, percent: f64) {
    let restored = {
        let Some(p) = world.objects.get_component_mut::<Player>(&player_oid) else {
            return;
        };
        if p.lost_exp_on_death <= 0 {
            return;
        }
        let restored = ((p.lost_exp_on_death as f64 * percent) / 100.0).round() as i64;
        p.exp += restored;
        p.lost_exp_on_death = 0;
        restored
    };
    if restored > 0 {
        // Java's `addExp` pushes the new exp to the client immediately.
        crate::game_loop::character::player_info::broadcast_user_info(world, player_oid);
    }
}

/// Java `Player.restoreExp` off the castle's `FUNC_RESTORE_EXP` (the levels
/// are the restore *percent*, 45 or 50 on this dist) — the castle twin of
/// [`restore_clanhall_exp`].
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
        crate::model::castle::FUNC_RESTORE_EXP,
    ) else {
        return;
    };
    let percent = f64::from(func.level);
    restore_lost_exp(world, player_oid, percent);
}

/// Java's `Creature.teleToLocation(ILocational)` overload — send `subject` to
/// wherever `anchor` currently stands.
///
/// "Teleport to another object" was open-coded at six sites, each re-reading
/// `Position` and unpacking the same `x, y, z` triple by hand. The returned
/// `bool` is what the cursed-weapon `//gocw` branches need: they try the holder,
/// then the dropped item, and fall through to a "not in the World" message only
/// if neither had a position — a plain no-op helper could not express that.
///
/// Note this reads the anchor's position *per call*. Callers that recall a whole
/// group to one spot (party recall, `//recall_all`) deliberately read it once up
/// front instead, so every member lands on the same coordinates even if the
/// anchor were to move mid-loop.
pub(crate) fn teleport_to_object(world: &mut World, subject: i32, anchor: i32) -> bool {
    let Some(pos) = maybe_position(world, anchor) else {
        return false;
    };
    teleport_player(world, subject, pos.x, pos.y, pos.z);
    true
}

/// `Creature.teleToLocation(TeleportWhereType.TOWN)`: `getTeleToLocation`
/// and a teleport with the random offset. A no-op when there is nowhere to
/// go (no position, or a region without points), where Java would throw.
pub(crate) fn teleport_to_town(world: &mut World, player_oid: i32) {
    use crate::game_loop::space::map_region::{TeleportWhereType, tele_to_location};
    let Some((x, y, z)) = tele_to_location(world, player_oid, TeleportWhereType::Town) else {
        return;
    };
    teleport_player_scattered(world, player_oid, x, y, z);
}

/// `Creature.teleToLocation`: stop moving, vanish from the old neighborhood
/// (`decayMe` → `DeleteObject`), push the new position, and wait for the
/// client's `Appearing` before becoming visible again.
/// `teleToLocation(x, y, z, heading, randomOffset = true)` — the scattering
/// flavour, for the handful of callers that ask not to stack arrivals on one
/// tile. Java's offset is `Rnd.get(-o, o)` on x and y, inclusive at both ends.
/// Everything else must use [`teleport_player`], which lands exactly.
pub(crate) fn teleport_player_scattered(
    world: &mut World,
    player_oid: i32,
    x: i32,
    y: i32,
    z: i32,
) {
    let offset = world.cfg.character.teleport_offset();
    let (x, y) = if offset > 0 {
        let span = offset * 2 + 1;
        (x - offset + world.roll(span), y - offset + world.roll(span))
    } else {
        (x, y)
    };
    teleport_player(world, player_oid, x, y, z);
}

pub(crate) fn teleport_player(world: &mut World, player_oid: i32, x: i32, y: i32, z: i32) {
    if world.objects.get_component::<Player>(&player_oid).is_none() {
        return;
    }
    // `Player.teleToLocation`: off any vehicle first (`setVehicle(null)`).
    world
        .objects
        .remove_component::<crate::model::boat::InVehicle>(&player_oid);
    // Java grounds the z on the geodata (`GeoEngine.getHeight`, non-flying)
    // and then lifts it "a bit" (`z += 5`).
    let z = world.geo.get_height(x, y, z) + 5;
    world.objects.remove_component::<Movement>(&player_oid);
    world.objects.remove_component::<Intent>(&player_oid);
    world
        .objects
        .remove_component::<crate::model::components::combat::QueuedAction>(&player_oid);
    // The rest of `teleToLocation`'s prologue, in Java's order: cancel the
    // client's pending action, `abortCast()`, then `setTarget(null)` — all
    // before `decayMe`. The abort is what tells the client to stop drawing
    // the cast animation; a skill that teleports on landing (`/unstuck`'s
    // Escape, Recall) would otherwise leave the FX playing at the destination
    // for the client's own skill duration.
    helpers::send_to_player(world, player_oid, server_packets::action_failed());
    helpers::send_to_player(world, player_oid, server_packets::action_failed_for(1));
    crate::game_loop::skills::cast::abort_cast_when_untargeted(world, player_oid);
    crate::game_loop::combat::target::drop_target_notify(world, player_oid);
    let Some(heading) = world
        .objects
        .get_component::<Position>(&player_oid)
        .map(|p| p.heading)
    else {
        return;
    };
    broadcast::broadcast_including_self(
        world,
        player_oid,
        &server_packets::teleport_to_location(player_oid, x, y, z, heading),
    );
    // `decayMe`: DeleteObject to everyone who could see the old position
    // (also drops their dangling targets).
    crate::game_loop::space::visibility::on_leave_world(world, player_oid);
    if let Some(p) = world.objects.get_component_mut::<Player>(&player_oid) {
        p.teleporting = true;
    }
    // Java `Player.setTeleporting(true)` arms the watchdog here.
    arm_teleport_watchdog(world, player_oid);
    position::set_position(world, player_oid, (x, y, z));
    // Through `World`, not the component directly, so `player_regions` moves
    // with the cell (an untracked teleport would leave the player receiving
    // broadcasts for the region they left).
    world.set_player_region(player_oid, crate::world::region_of(x, y, z));
    // "Send teleport finished packet to player" (Java, right after `setXYZ`):
    // the client sits on the black loading screen until this arrives, then
    // loads the destination and answers with `Appearing`.
    helpers::send_to_player(
        world,
        player_oid,
        server_packets::ex_teleport_to_location_activate(player_oid, x, y, z, heading),
    );
    // Java: `if (!isPlayer() || client.isDetached()) onTeleported()` — with no
    // client to answer `Appearing`, the teleport is completed inline. Offline
    // traders are the case that reaches this, and without it they stay
    // `teleporting` for ever: the flag gates position validation and the
    // watchdog cannot clear it either, so a GM-teleported shop was left in a
    // state nothing could resolve short of a relog.
    if helpers::client_for_player(world, player_oid).is_none() {
        on_teleported(world, None, player_oid);
    }
}

/// Port of `clientpackets/Appearing`: the client finished loading after a
/// teleport — `onTeleported` (spawnMe → mutual CharInfo/NpcInfo, pending
/// revive resolves, fresh `UserInfo`).
pub(crate) fn handle_appearing(world: &mut World, client_id: u32) {
    let Some(object_id) = world.player_oid(client_id) else {
        return;
    };
    if !world
        .objects
        .get_component::<Player>(&object_id)
        .is_some_and(|p| p.teleporting)
    {
        return;
    }
    on_teleported(world, Some(client_id), object_id);
}

/// `Creature.onTeleported` + `Player.onTeleported`: leave the teleporting
/// state, become visible again at the destination, and refresh the client.
///
/// Split out of [`handle_appearing`] because the client's packet is not the
/// only way in — [`teleport_watchdog_tick`] calls this too when the client
/// never answers, exactly as Java's `TeleportWatchdogTask` calls the same
/// `onTeleported`. The caller has already checked `teleporting`.
/// `Player.onTeleported`. `client_id` is `None` for a **detached** character —
/// an unattended shop — which Java reaches through the `isDetached()` branch
/// above rather than through `Appearing`.
///
/// The client-facing halves (the visibility exchange and the fresh `UserInfo`)
/// are skipped in that case because there is no session to send to. Onlookers
/// still learn about the move: `set_player_region` has already re-indexed the
/// shop, and every other player's visibility scan reads that index — which is
/// why offline traders are indexed there in the first place.
fn on_teleported(world: &mut World, client_id: Option<u32>, object_id: i32) {
    // `Player.onTeleported`: "Stop auto peel."
    crate::game_loop::items::auto_peel::stop(world, object_id);
    // Java `setTeleporting(false)` — which also cancels the watchdog.
    world.teleport_watchdog_due.remove(&object_id);
    if let Some(p) = world.objects.get_component_mut::<Player>(&object_id) {
        p.teleporting = false;
    }
    // `Player.onTeleported`: "Update last player position upon teleport."
    if let Some(pos) = crate::game_loop::space::position::maybe_position(world, object_id) {
        crate::game_loop::space::position::set_last_server_position(
            world, object_id, pos.x, pos.y, pos.z,
        );
    }
    if world
        .objects
        .get_component::<Player>(&object_id)
        .is_some_and(|p| p.pending_revive)
    {
        do_revive(world, object_id);
    }
    // `spawnMe`-equivalent visibility exchange at the new position.
    if let Some(cid) = client_id {
        crate::game_loop::space::visibility::on_enter_world(world, cid, object_id);
    }
    // `Creature.onTeleported`'s `ON_CREATURE_TELEPORTED`, after `spawnMe`.
    crate::game_loop::quests::dispatch::notify_player_teleported(
        world,
        client_id.unwrap_or(0),
        object_id,
    );
    // Java `onTeleported` → `revalidateZone(true)`. Runs for a detached
    // character too: the destination's zone membership is what later decides
    // whether the shop is still allowed to be there.
    crate::game_loop::space::zones::revalidate_zone(world, object_id, true);
    // `checkItemRestriction()`, immediately after the revalidation Java pairs
    // it with: this is how the zone- and instance-gated items come off when a
    // teleport takes the wearer out of the place that allowed them.
    crate::game_loop::items::check_item_restriction(world, object_id);
    // `Player.onTeleported`: the guardians are brought along.
    crate::game_loop::skills::guardian::teleport_guardians(world, object_id);
    // "Close time limited zone window."
    crate::game_loop::space::timed_hunting::on_teleported(world, object_id);
    // `Player.onTeleported`'s tail: auto play and auto use stop, and the
    // client's auto-play window is switched off, before `broadcastInfo`.
    crate::game_loop::automation::play::stop_and_send(world, object_id);
    if let (Some(pkt), Some(cid)) = (
        crate::game_loop::character::player_info::user_info_packet(world, object_id),
        client_id,
    ) {
        helpers::send_to_client(world, cid, pkt);
    }
}

/// How often [`teleport_watchdog_tick`] sweeps for expired teleports — 1 s,
/// well under any sane `TeleportWatchdogTimeout` (the ini recommends ≥ 60 s),
/// so the sweep granularity is noise next to the timeout itself.
pub(crate) const TELEPORT_WATCHDOG_PERIOD: u64 = 10;

/// Java `Player.setTeleporting(true)`'s watchdog arm:
///
/// ```java
/// if ((_teleportWatchdog == null) && (Config.TELEPORT_WATCHDOG_TIMEOUT > 0))
///     _teleportWatchdog = ThreadPool.schedule(new TeleportWatchdogTask(this), TIMEOUT * 1000L);
/// ```
///
/// The `== null` guard is why this is `or_insert` and not a plain insert: a
/// second teleport that starts before the first completed keeps the *original*
/// deadline rather than pushing it out. `0` leaves the feature off, in which
/// case a stuck client stays stuck until it relogs — Java's default too.
fn arm_teleport_watchdog(world: &mut World, player_oid: i32) {
    let timeout = world.cfg.character.teleport_watchdog_timeout_ticks;
    if timeout == 0 {
        return;
    }
    let due = world.tick + timeout;
    world.teleport_watchdog_due.entry(player_oid).or_insert(due);
}

/// Java `TeleportWatchdogTask.run()`, swept for every armed player:
///
/// ```java
/// if ((_player == null) || !_player.isTeleporting()) return;
/// _player.onTeleported();
/// ```
///
/// A teleport only ends when the client answers `ExTeleportToLocationActivate`
/// with `Appearing`. If it never does — hung zone load, dropped packet, a
/// client that crashed on the loading screen — the character stays decayed out
/// of the world: invisible to everyone, its `ValidatePosition` reports ignored
/// (`position.rs`), recoverable only by relogging. This forces the teleport
/// through server-side instead.
///
/// The `isTeleporting()` re-check is Java's and it still matters here: an entry
/// can outlive the teleport it was armed for (removal races a same-tick
/// completion), and a fired watchdog must not disturb a player who has already
/// arrived.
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
            continue; // Java's `_player == null || !isTeleporting()` bail.
        }
        // `onTeleported` → `spawnMe` needs a session to send the visibility
        // exchange and `UserInfo` to. A player with no client left (logout
        // raced the sweep) has nothing to be made visible *to*; the logout
        // path despawns them regardless.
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

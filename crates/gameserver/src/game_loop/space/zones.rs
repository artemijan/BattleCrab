//! Zone revalidation — the port of `Creature.revalidateZone(force)` +
//! `ZoneRegion.revalidateZones` + the `Player.revalidateZone` override's
//! compass-code push, driven by the `ZoneData` point queries instead of
//! per-zone character lists (each zone type's enter/exit effect is a diff
//! branch here; with three zone kinds and one consumer each, materializing
//! Java's `ZoneType._characterList` buys nothing).
//!
//! Call sites mirror Java: every movement tick (self-filtered by the
//! 100-unit `last_validate` distance), enter world / teleport / position
//! snaps with `force = true`.

use crate::data::zone_data::ZoneKind;
use crate::game_loop::combat::pvp;
use crate::game_loop::space::position::maybe_position;
use crate::model::components::space::{ScriptZones, ZoneFlags};
use crate::model::components::stats::Speeds;
use crate::network::server_packets::{self, compass_zone};
use crate::world::World;

use crate::game_loop::helpers::{send_sm_bare_to_player, send_to_player};

/// Java `Creature.revalidateZone(force)` for a player. Recomputes the
/// membership mask at the current position and applies the enter/exit
/// effects of every bit that flipped.
pub(crate) fn revalidate_zone(world: &mut World, object_id: i32, force: bool) {
    let Some(pos) = maybe_position(world, object_id) else {
        return;
    };
    let Some(flags) = world
        .objects
        .get_component::<ZoneFlags>(&object_id)
        .copied()
    else {
        return;
    };

    // "This function is called too often from movement code."
    if !force {
        let (lx, ly, lz) = flags.last_validate;
        // f64: the fresh-player sentinel (`i32::MIN`) would overflow any
        // integer square.
        let (dx, dy, dz) = (
            pos.x as f64 - lx as f64,
            pos.y as f64 - ly as f64,
            pos.z as f64 - lz as f64,
        );
        if dx * dx + dy * dy + dz * dz < 100.0 * 100.0 {
            return;
        }
    }

    let affected = affected_zones(world, object_id, (pos.x, pos.y, pos.z));
    let geometry_mask = affected
        .iter()
        .fold(0, |m, &idx| m | world.data.zone_data.zones[idx].kind.bit());
    let new_mask = apply_zone_config(world, object_id, (pos.x, pos.y, pos.z), geometry_mask);

    // Compass indicator (`Player.revalidateZone`'s tail): peace icon vs
    // general, only pushed when the code changes. Siege/PvP/altered codes
    // wait for their zone types.
    let compass = if new_mask & crate::data::zone_data::ZoneKind::Peace.bit() != 0 {
        compass_zone::PEACE
    } else {
        compass_zone::GENERAL
    };
    let compass_changed = compass != flags.last_compass;

    let old_mask = flags.mask;
    if let Some(f) = world.objects.get_component_mut::<ZoneFlags>(&object_id) {
        f.mask = new_mask;
        f.last_validate = (pos.x, pos.y, pos.z);
        f.last_compass = compass;
    }

    // `Player.revalidateZone`: outside a peace zone, whatever is switched on
    // for auto use resumes (a teleport stopped it).
    if new_mask & crate::data::zone_data::ZoneKind::Peace.bit() == 0
        && world
            .objects
            .get_component::<crate::model::components::player::AutoUseSettings>(&object_id)
            .is_some_and(|s| !s.is_empty())
    {
        crate::game_loop::automation::use_items::start_auto_use_task(world, object_id);
    }

    if compass_changed {
        send_to_player(
            world,
            object_id,
            server_packets::ex_set_compass_zone_code(compass),
        );
    }

    // `SiegeZone.onEnter` → `startFameTask` for a registered participant. The
    // exit half is not here: the task checks `is_in_siege` when it fires and
    // stops re-arming itself, which also covers the cases that are not a zone
    // exit at all — the siege ending, or the clan unregistering under them.
    let siege_bit = crate::data::zone_data::ZoneKind::Siege.bit();
    if (old_mask ^ new_mask) & siege_bit != 0
        && new_mask & siege_bit != 0
        && crate::game_loop::combat::pvp::is_in_siege(world, object_id)
    {
        crate::game_loop::siege::arm_fame_task(world, object_id);
    }

    // WaterZone.onEnter/onExit: flip the swim-speed branch and let everyone
    // (self included) re-read the speeds (Java `broadcastUserInfo`).
    let water_bit = crate::data::zone_data::ZoneKind::Water.bit();
    if (old_mask ^ new_mask) & water_bit != 0 {
        let swimming = new_mask & water_bit != 0;
        if let Some(speeds) = world.objects.get_component_mut::<Speeds>(&object_id) {
            speeds.swimming = swimming;
        }
        if swimming {
            // `onEnter`: a transform that can't swim is cancelled instead of
            // being rebroadcast — `stopTransformation` sends its own UserInfo,
            // which is why Java's `else` skips the broadcast on that branch.
            let cant_swim = world
                .objects
                .get_component::<crate::model::Player>(&object_id)
                .map(|p| p.transform_id)
                .filter(|&id| id != 0)
                .is_some_and(|id| world.data.transforms.get(id).is_some_and(|tf| !tf.can_swim));
            if cant_swim {
                crate::game_loop::admin::transforms::remove_transform(world, object_id);
            } else {
                crate::game_loop::character::player_info::broadcast_user_info(world, object_id);
            }
        } else {
            // `onExit`: Java skips the broadcast mid-teleport (the arrival
            // sends a full UserInfo anyway).
            if !world
                .objects
                .get_component::<crate::model::Player>(&object_id)
                .is_some_and(|p| p.teleporting)
            {
                crate::game_loop::character::player_info::broadcast_user_info(world, object_id);
            }
        }
    }

    // `Player.revalidateZone`'s tail: `if (Config.ALLOW_WATER) checkWaterState()`.
    // Note this is *not* folded into the transition branch above — Java
    // re-checks on every revalidate, so a player who enters the world already
    // submerged (or is teleported in) starts drowning without ever crossing an
    // edge.
    if world.cfg.general.allow_water {
        crate::game_loop::space::water::check_water_state(world, object_id);
    }

    // SwampZone.onEnter/onExit: refresh the cached move-speed multiplier and,
    // when it actually changed, recompute the speeds and rebroadcast UserInfo
    // (Java's `broadcastUserInfo()` on both edges). The mask bit answers the
    // common "not in any swamp" case without the per-zone walk.
    let swamp = if new_mask & crate::data::zone_data::ZoneKind::Swamp.bit() != 0 {
        super::effect_zones::swamp_multiplier_at(world, object_id)
    } else {
        1.0
    };
    let swamp_changed = world
        .objects
        .get_component::<Speeds>(&object_id)
        .is_some_and(|s| s.swamp_multiplier != swamp);
    if swamp_changed {
        if let Some(speeds) = world.objects.get_component_mut::<Speeds>(&object_id) {
            speeds.swamp_multiplier = swamp;
        }
        // Speeds only — the swamp multiplier is applied inside
        // `recalculate_stats`, so a plain recompute picks it up.
        crate::game_loop::helpers::recalculate_player_stats(world, object_id);
        crate::game_loop::character::player_info::broadcast_user_info(world, object_id);
    }

    // The team events' `onEnterZone`/`onExitZone` for the two colosseum
    // headquarters (enemy kick + the inactivity clock). Edge-triggered: the
    // hook only runs when the named zone actually changes. Both scripts
    // listen on these zones; `CaptureTheFlag` loads before `TeamVsTeam`.
    let hq = world.data.zone_data.tvt_hq_zone_at(pos.x, pos.y, pos.z);
    if hq != flags.tvt_hq_zone {
        if let Some(f) = world.objects.get_component_mut::<ZoneFlags>(&object_id) {
            f.tvt_hq_zone = hq;
        }
        use crate::game_loop::events::{ctf, tvt};
        tvt::on_hq_zone_change(world, &ctf::CTF, object_id, flags.tvt_hq_zone, hq);
        tvt::on_hq_zone_change(world, &tvt::TVT, object_id, flags.tvt_hq_zone, hq);
    }

    // SayuneZone.onEnter/onExit, edge-triggered off the zone the player was
    // listed in.
    let sayune_zone = world.data.zone_data.sayune_zone_at(pos.x, pos.y, pos.z);
    super::sayune::on_zone_change(world, object_id, flags.sayune_zone, sayune_zone);

    // TimedHuntingZone.onEnter/onExit, edge-triggered off the geometry.
    let timed = world
        .data
        .zone_data
        .in_timed_hunting_zone(pos.x, pos.y, pos.z);
    super::timed_hunting::on_zone_change(world, object_id, flags.timed_hunting, timed);

    // PrisonZone.onEnter/onExit, edge-triggered off the geometry.
    let prison = world.data.zone_data.in_prison_zone(pos.x, pos.y, pos.z);
    crate::game_loop::character::prison::on_zone_change(world, object_id, flags.prison, prison);

    // SiegeZone.onEnter/onExit — see `refresh_siege_zone_flag`.
    refresh_siege_zone_flag(world, object_id);

    // FishingZone.onEnter/onExit. Entering starts the `ExAutoFishAvailable`
    // poll (only with fishing allowed, or for a GM); leaving dims the button.
    let in_fishing = in_zone(world, object_id, ZoneKind::Fishing);
    if in_fishing != flags.fishing_zone {
        if let Some(f) = world.objects.get_component_mut::<ZoneFlags>(&object_id) {
            f.fishing_zone = in_fishing;
        }
        if !in_fishing {
            send_to_player(
                world,
                object_id,
                server_packets::ex_auto_fish_available(false),
            );
        } else if world.cfg.general.allow_fishing
            || crate::game_loop::helpers::is_gm(world, object_id)
        {
            crate::game_loop::activities::fishing::fishing_zone_poll(world, object_id);
        }
    }

    // Peace/NoRestart have no enter/exit side effects — membership itself is
    // the state their consumers check (`is_inside_peace_zone`; NO_RESTART has
    // no reader in this Mobius version beyond the login-inside teleport).

    // JailZone.onExit (G31): a jailed player who has wandered out of the prison
    // is teleported straight back. Geometry-queried (jail claims no mask bit).
    crate::game_loop::moderation::punishment::enforce_jail_keep_in(world, object_id);

    revalidate_script_zones(world, object_id, &affected);

    // `TeleportZone.onEnter`: the player is sent to the oust point. Java
    // fires it once, when the player joins the zone's list; the teleport
    // takes them out of the zone, so acting on every revalidate inside one is
    // the same thing.
    let oust = affected
        .iter()
        .find_map(|&idx| world.data.zone_data.zones[idx].teleport);
    if let Some((x, y, z)) = oust {
        crate::game_loop::combat::death::teleport_player(world, object_id, x, y, z);
    }
}

/// Java `ZoneType.setEnabled` / `isEnabled` for the zone at `idx` in
/// `zone_data.zones`: the runtime override if a script set one, else the
/// zone's `default_enabled`.
pub(crate) fn zone_enabled(world: &World, idx: usize) -> bool {
    world
        .zone_enabled
        .get(&idx)
        .copied()
        .unwrap_or(world.data.zone_data.zones[idx].gate.default_enabled)
}

/// `ZoneType.isEnabled(instanceId)`: the instance's own switch if a script
/// set one, else the zone's.
pub(crate) fn zone_enabled_in(world: &World, idx: usize, instance_id: i32) -> bool {
    world
        .zone_enabled_in_instance
        .get(&(idx, instance_id))
        .copied()
        .unwrap_or_else(|| zone_enabled(world, idx))
}

/// `ZoneManager.getZoneByName(name).setEnabled(enabled, instanceId)`; a
/// name that isn't loaded does nothing.
pub(crate) fn set_zone_enabled_in_instance_by_name(
    world: &mut World,
    name: &str,
    enabled: bool,
    instance_id: i32,
) {
    if let Some(idx) = world
        .data
        .zone_data
        .zones
        .iter()
        .position(|z| z.name == name)
    {
        world
            .zone_enabled_in_instance
            .insert((idx, instance_id), enabled);
    }
}

/// `ZoneManager.getZoneByName(name).setEnabled(enabled)`. Java's lookup
/// returns the first zone with that name, and the scripts null-check it, so
/// a name that isn't loaded does nothing.
///
/// Java only flips the flag. A player already listed in the zone stays listed
/// until they walk out of its shape, because `revalidateInZone` returns early
/// for an unaffected member instead of removing them. Here membership is
/// recomputed on the next revalidate, so the change applies to them at once
/// (Not kept: the stale membership).
pub(crate) fn set_zone_enabled_by_name(world: &mut World, name: &str, enabled: bool) {
    if let Some(idx) = world
        .data
        .zone_data
        .zones
        .iter()
        .position(|z| z.name == name)
    {
        world.zone_enabled.insert(idx, enabled);
    }
}

/// The zones containing `pos` that count the player as a member: Java's
/// `revalidateInZone` = `isInsideZone && (!_checkAffected || isAffected)`.
///
/// Of `isAffected` this checks the instance, the enabled switch and the
/// level bounds. Inside an instance only a zone of that instance's template
/// counts, by its switch for that instance; outside, a zone tied to a
/// template never counts. A player outside a zone's level range gets the
/// "your level does not meet the requirements" screen message on **every**
/// revalidate inside it, as in Java (Java quirk kept). Not kept yet: the
/// race/class filters, which no zone on this dist uses together with a kind
/// the port acts on.
fn affected_zones(world: &mut World, object_id: i32, pos: (i32, i32, i32)) -> Vec<usize> {
    let inside: Vec<usize> = world
        .data
        .zone_data
        .zone_indices_at(pos.0, pos.1, pos.2)
        .collect();
    let level = crate::game_loop::helpers::level_of(world, object_id).unwrap_or(1);
    let mut out = Vec::with_capacity(inside.len());
    for idx in inside {
        let gate = world.data.zone_data.zones[idx].gate;
        if gate.check_affected {
            let instance_id = crate::game_loop::helpers::instance_of(world, object_id);
            let enabled = match world.instances.get(instance_id) {
                Some(inst) => {
                    inst.template_id == gate.instance_template_id
                        && zone_enabled_in(world, idx, instance_id)
                }
                None => gate.instance_template_id == 0 && zone_enabled(world, idx),
            };
            if !enabled {
                continue;
            }
            if level < gate.min_level || level > gate.max_level {
                send_to_player(
                    world,
                    object_id,
                    server_packets::ex_show_screen_message_sm(
                        i32::from(
                            server_packets::sm_ids::YOU_CANNOT_ENTER_AS_YOUR_LEVEL_DOES_NOT_MEET_THE_REQUIREMENTS,
                        ),
                        2, // TOP_CENTER
                        10_000,
                    ),
                );
                continue;
            }
        }
        out.push(idx);
    }
    out
}

/// `ZoneType.revalidateInZone` for the zones a script listens on: enter
/// for each newly containing zone, exit for each one left. Takes the zones
/// that already passed the membership gate.
fn revalidate_script_zones(world: &mut World, object_id: i32, affected: &[usize]) {
    let registry = world.quests.clone();
    let now: Vec<i32> = affected
        .iter()
        .map(|&idx| &world.data.zone_data.zones[idx])
        .filter(|z| registry.has_zone_listener(z.id) || registry.has_zone_name_listener(&z.name))
        .map(|z| z.id)
        .collect();
    let before = world
        .objects
        .get_component::<ScriptZones>(&object_id)
        .map(|z| z.0.clone())
        .unwrap_or_default();
    if now == before {
        return;
    }
    world
        .objects
        .add_components(&object_id, ScriptZones(now.clone()));
    for &zone in before.iter().filter(|z| !now.contains(z)) {
        crate::game_loop::quests::dispatch::notify_exit_zone(world, object_id, zone);
    }
    for &zone in now.iter().filter(|z| !before.contains(z)) {
        crate::game_loop::quests::dispatch::notify_enter_zone(world, object_id, zone);
    }
}

/// `ZoneRegion.removeFromZones` on `Player.deleteMe`: exit every script
/// zone the player is listed in.
pub(crate) fn leave_script_zones(world: &mut World, object_id: i32) {
    let Some(zones) = world
        .objects
        .get_component_mut::<ScriptZones>(&object_id)
        .map(|z| std::mem::take(&mut z.0))
    else {
        return;
    };
    for zone in zones {
        crate::game_loop::quests::dispatch::notify_exit_zone(world, object_id, zone);
    }
}

/// `PeaceZone`/`NoPvPZone`'s `Config.PEACE_ZONE_MODE` branches and
/// `JailZone`'s `Config.JAIL_IS_PVP`, applied to the geometry mask before
/// anything reads it.
///
/// Java puts these in each zone's `onEnter`, which is the same place in effect:
/// the membership flag is what every consumer tests, so adjusting the mask as
/// it is computed adjusts exactly what Java adjusts.
///
/// Two things about mode **1** worth writing down. It reads
/// `getSiegeState() != 0`, which is *not* `isInSiege()`: the former is set for
/// any registered clan member for the duration of the siege regardless of
/// where they stand, so a participant is exempt in a town peace zone miles from
/// the castle — see [`pvp::has_siege_state`](crate::game_loop::combat::pvp::has_siege_state).
/// And Java tests it in `onEnter` only, so a player whose siege state changes
/// while standing still keeps the flag they entered with; recomputing on every
/// revalidate is *more* responsive, and the difference is only reachable by
/// registering for a siege without moving.
#[cfg(test)]
pub(crate) fn apply_zone_config_for_test(
    world: &World,
    object_id: i32,
    pos: (i32, i32, i32),
    mask: u8,
) -> u8 {
    apply_zone_config(world, object_id, pos, mask)
}

fn apply_zone_config(world: &World, object_id: i32, pos: (i32, i32, i32), mask: u8) -> u8 {
    use crate::data::zone_data::ZoneKind;
    let mut mask = mask;
    let peace_bit = ZoneKind::Peace.bit();
    if mask & peace_bit != 0 {
        match world.cfg.general.peace_zone_mode {
            // 2 — peace zones are off entirely.
            2 => mask &= !peace_bit,
            // 1 — a siege participant is exempt.
            1 if crate::game_loop::combat::pvp::has_siege_state(world, object_id) => {
                mask &= !peace_bit
            }
            _ => {}
        }
    }
    // `JailZone.onEnter`: `if (JAIL_IS_PVP) setInsideZone(ZoneId.PVP, true)`.
    // The jail is geometry-queried rather than masked, so this asks the same
    // question the keep-in check does.
    if world.cfg.general.jail_is_pvp && world.data.zone_data.in_jail_zone(pos.0, pos.1, pos.2) {
        mask |= ZoneKind::Pvp.bit();
    }
    mask
}

/// `SiegeZone.onEnter/onExit` for one player: a siege zone is a combat zone only
/// while its castle's siege runs, which the membership mask can't express — so
/// the active-siege state is tracked separately. On a change: flip the flag, show
/// the combat-zone message, rebroadcast UserInfo (the in-siege **crown** bit,
/// Java `updatePlayerSiegeStateFlags` → `updateUserInfo`) and RelationChanged
/// (the attackable siege icon), and — on exit — flag the player (`startPvPFlag`),
/// which the PvP task then blinks out.
pub(crate) fn refresh_siege_zone_flag(world: &mut World, object_id: i32) {
    let now_active_siege = pvp::active_siege_castle(world, object_id).is_some()
        || crate::game_loop::siege::orc_fortress::in_active_zone_of(world, object_id);
    let was = world
        .objects
        .get_component::<ZoneFlags>(&object_id)
        .is_some_and(|f| f.in_active_siege);
    if now_active_siege == was {
        return;
    }
    if let Some(f) = world.objects.get_component_mut::<ZoneFlags>(&object_id) {
        f.in_active_siege = now_active_siege;
    }
    let msg = if now_active_siege {
        server_packets::sm_ids::YOU_HAVE_ENTERED_A_COMBAT_ZONE
    } else {
        server_packets::sm_ids::YOU_HAVE_LEFT_A_COMBAT_ZONE
    };
    send_sm_bare_to_player(world, object_id, msg);
    if now_active_siege {
        dismount_for_siege(world, object_id);
    }
    // UserInfo — the in-siege crown bit (0x80) toggles with zone presence.
    crate::game_loop::character::player_info::broadcast_user_info(world, object_id);
    // RelationChanged — the attackable siege icon vs everyone nearby.
    pvp::broadcast_siege_relation(world, object_id);
    if !now_active_siege {
        pvp::start_pvp_flag_on_siege_exit(world, object_id);
    }
}

/// `SiegeZone.onEnter`'s two mount legs, both gated on
/// `AllowRideMountsDuringSiege` (**False** on this dist): a mounted player is
/// **dismounted**, and one wearing a `RIDING_MODE` transformation (the
/// horse/bike rides) is **untransformed**. Silent in Java — neither sends a
/// message.
///
/// The wyvern leg above them is gated on `AllowRideWyvernDuringSiege`, True
/// here, so it never fires.
pub(crate) fn dismount_for_siege(world: &mut World, object_id: i32) {
    if world.cfg.feature.allow_ride_mounts_during_siege {
        return;
    }
    let (mounted, transform_id) = world
        .objects
        .get_component::<crate::model::Player>(&object_id)
        .map_or((false, 0), |p| (p.is_mounted(), p.transform_id));
    if mounted {
        crate::game_loop::admin::mounts::dismount(world, object_id);
    }
    if transform_id != 0
        && world
            .data
            .transforms
            .get(transform_id)
            .is_some_and(|t| t.riding)
    {
        crate::game_loop::admin::transforms::remove_transform(world, object_id);
    }
}

/// Java `Castle.getZone().updateZoneStatusForCharactersInside()` — on siege
/// start/end, re-run the siege-zone check for every in-game player so those
/// standing in the castle's zone gain/lose the in-siege crown + attackable icon
/// the moment the siege flips (they never crossed a zone boundary themselves).
pub(crate) fn refresh_siege_zone_for_all(world: &mut World) {
    let players: Vec<i32> = world.in_game_player_oids().collect();
    for oid in players {
        refresh_siege_zone_flag(world, oid);
    }
}

/// Java `Creature.isInsidePeaceZone(attacker, target)` narrowed to the
/// states that exist: both sides must be players (playable), no karma/
/// GM-override branches (no reputation-based PvP or access levels yet).
/// True ⇒ hostile actions between them are refused.
pub(crate) fn is_inside_peace_zone(world: &World, attacker_oid: i32, target_oid: i32) -> bool {
    let attacker_player = world
        .objects
        .has_component::<crate::model::Player>(&attacker_oid);
    let target_player = world
        .objects
        .has_component::<crate::model::Player>(&target_oid);
    // A fake player counts as a playable target here; it carries no zone
    // flags, so its peace zone is read off its position.
    let target_fake = crate::game_loop::npc::fake_player::is_fake_player(world, target_oid);
    if !attacker_player || !(target_player || target_fake) {
        return false;
    }
    let in_peace = |oid: i32| has_zone_flag(world, oid, ZoneKind::Peace);
    in_peace(attacker_oid)
        || if target_fake {
            in_zone(world, target_oid, ZoneKind::Peace)
        } else {
            in_peace(target_oid)
        }
}

/// Object ids of the in-game players standing inside zone `zone_id`. Empty
/// when the zone isn't in the table (minimal test worlds fall open).
pub(crate) fn players_in_zone(world: &World, zone_id: i32) -> Vec<i32> {
    let Some(zone) = world.data.zone_data.by_id(zone_id) else {
        return Vec::new();
    };
    world
        .in_game_player_oids()
        .filter(|oid| crate::game_loop::helpers::in_zone(world, *oid, zone))
        .collect()
}

/// [`players_in_zone`] for a zone found by name
/// (`ZoneManager.getZoneByName(name).getPlayersInside()`); none for an
/// unknown name.
pub(crate) fn players_in_zone_named(world: &World, name: &str) -> Vec<i32> {
    let Some(zone) = world.data.zone_data.zones.iter().find(|z| z.name == name) else {
        return Vec::new();
    };
    world
        .in_game_player_oids()
        .filter(|oid| crate::game_loop::helpers::in_zone(world, *oid, zone))
        .collect()
}

/// Java `ZoneType.broadcastPacket` — send `pkt` to every in-game player
/// standing inside zone `zone_id`. A player outside the zone sees nothing,
/// which is the point of running it on the zone rather than a region.
///
/// Falls open to everyone online when the zone isn't in the table, matching
/// the boss-zone gates' convention: the dist always carries the zones this is
/// asked about, so only minimal test worlds reach that branch.
pub(crate) fn broadcast_to_zone(world: &World, zone_id: i32, pkt: &[u8]) {
    if world.data.zone_data.by_id(zone_id).is_none() {
        world.broadcast_to_all_online(pkt);
        return;
    }
    for oid in players_in_zone(world, zone_id) {
        send_to_player(world, oid, pkt.to_vec());
    }
}

/// `player.isInsideZone(kind)` — read off the cached [`ZoneFlags`] the movement
/// path maintains for this exact position, rather than walking the zone grid a
/// second time like [`in_zone`]. `false` for an object with no flags yet.
pub(crate) fn has_zone_flag(world: &World, object_id: i32, kind: ZoneKind) -> bool {
    world
        .objects
        .get_component::<ZoneFlags>(&object_id)
        .is_some_and(|f| f.contains(kind))
}

/// Whether an object stands in any zone of `zone_kind` right now.
///
/// The kind-based counterpart to [`crate::game_loop::helpers::in_zone`], which
/// tests one already-resolved zone: this one asks the point index, so it suits
/// the "am I in *a* water/peace/fishing zone?" checks that don't have a
/// particular zone in hand. `false` for an object that has left the world.
pub(crate) fn in_zone(world: &World, object_id: i32, zone_kind: ZoneKind) -> bool {
    maybe_position(world, object_id).is_some_and(|p| {
        world
            .data
            .zone_data
            .zones_at(p.x, p.y, p.z)
            .any(|z| z.kind == zone_kind)
    })
}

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
use crate::model::components::space::{ScriptZones, TeleportZones, ZoneFlags};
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

    let new_mask = apply_zone_config(
        world,
        object_id,
        (pos.x, pos.y, pos.z),
        world.data.zone_data.mask_at(pos.x, pos.y, pos.z),
    );

    let old_mask = flags.mask;
    if let Some(f) = world.objects.get_component_mut::<ZoneFlags>(&object_id) {
        f.mask = new_mask;
        f.last_validate = (pos.x, pos.y, pos.z);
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
                // `WaterZone.onEnter`: `stopTransformation(true)`.
                crate::game_loop::admin::transforms::stop_transformation(world, object_id);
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

    // The TvT event's `onEnterZone`/`onExitZone` for the two colosseum
    // headquarters (enemy kick + the inactivity clock). Edge-triggered: the
    // hook only runs when the named zone actually changes.
    let hq = world.data.zone_data.tvt_hq_zone_at(pos.x, pos.y, pos.z);
    if hq != flags.tvt_hq_zone {
        if let Some(f) = world.objects.get_component_mut::<ZoneFlags>(&object_id) {
            f.tvt_hq_zone = hq;
        }
        crate::game_loop::events::tvt::on_hq_zone_change(world, object_id, flags.tvt_hq_zone, hq);
    }

    // SayuneZone.onEnter/onExit, edge-triggered off the zone the player was
    // listed in.
    let sayune_zone = super::sayune::zone_of(world, object_id);
    super::sayune::on_zone_change(world, object_id, flags.sayune_zone, sayune_zone);

    // SiegeZone.onEnter/onExit — see `refresh_siege_zone_flag`.
    refresh_siege_zone_flag(world, object_id);

    // EffectZone's danger icon and the compass code, which reads the
    // active-siege state just refreshed above.
    update_danger_and_compass(world, object_id, new_mask, (pos.x, pos.y, pos.z));

    // FishingZone.onEnter/onExit → the `ExAutoFishAvailable` poll (G32).
    let in_fishing = in_zone(world, object_id, ZoneKind::Fishing);
    if in_fishing != flags.in_fishing_zone {
        crate::game_loop::activities::fishing::on_fishing_zone_change(world, object_id, in_fishing);
    }

    // NoLandingZone.onEnter/onExit: the wyvern rider's warning and delayed
    // dismount. Geometry-queried (no membership bit).
    let in_no_landing = world.data.zone_data.in_no_landing_zone(pos.x, pos.y, pos.z);
    if in_no_landing != flags.in_no_landing {
        crate::game_loop::admin::mounts::on_no_landing_change(world, object_id, in_no_landing);
    }

    // Peace/NoRestart have no enter/exit side effects — membership itself is
    // the state their consumers check (`is_inside_peace_zone`; NO_RESTART has
    // no reader in this Mobius version beyond the login-inside teleport).

    // JailZone.onExit (G31): a jailed player who has wandered out of the prison
    // is teleported straight back. Geometry-queried (jail claims no mask bit).
    crate::game_loop::moderation::punishment::enforce_jail_keep_in(world, object_id);

    revalidate_script_zones(world, object_id, (pos.x, pos.y, pos.z));
    revalidate_teleport_zones(world, object_id, (pos.x, pos.y, pos.z));
}

/// The instance variable that says zone `name` is off in that instance.
fn teleport_zone_off_key(name: &str) -> String {
    format!("zone_off {name}")
}

/// `zone.setEnabled(enabled, instanceId)` for the `TeleportZone` of that name.
pub(crate) fn set_teleport_zone_enabled(
    world: &mut World,
    instance_id: i32,
    name: &str,
    enabled: bool,
) {
    let off = i64::from(!enabled);
    world
        .instances
        .set_var(instance_id, &teleport_zone_off_key(name), off);
}

fn sayune_on_key(name: &str) -> String {
    format!("zone_on {name}")
}

/// `zone.setEnabled(enabled, instanceId)` for the `SayuneZone` of that name.
pub(crate) fn set_sayune_enabled(world: &mut World, instance_id: i32, name: &str, enabled: bool) {
    world
        .instances
        .set_var(instance_id, &sayune_on_key(name), i64::from(enabled));
}

/// Whether the `SayuneZone` takes off here: one shut by default only where a
/// script has opened it.
pub(crate) fn sayune_enabled(world: &World, instance_id: i32, zone: usize) -> bool {
    let zone = &world.data.zone_data.zones[zone];
    !zone.sayune_shut
        || (instance_id != 0
            && world
                .instances
                .get_var(instance_id, &sayune_on_key(&zone.name))
                != 0)
}

/// `TeleportZone.onEnter`: off with whoever steps in. One that names an
/// instance template works there alone, and while it is on; the others in the
/// open world alone (`ZoneType.isAffected`).
fn revalidate_teleport_zones(world: &mut World, object_id: i32, pos: (i32, i32, i32)) {
    let inside: Vec<usize> = world
        .data
        .zone_data
        .zone_indices_at(pos.0, pos.1, pos.2)
        .filter(|&i| world.data.zone_data.zones[i].kind == ZoneKind::Teleport)
        .collect();
    let before = world
        .objects
        .get_component::<TeleportZones>(&object_id)
        .map(|z| z.0.clone())
        .unwrap_or_default();
    if inside.is_empty() && before.is_empty() {
        return;
    }
    let instance = crate::game_loop::helpers::instance_of(world, object_id);
    let template = world.instances.get(instance).map_or(0, |i| i.template_id);
    let mut listed: Vec<usize> = before
        .iter()
        .copied()
        .filter(|i| inside.contains(i))
        .collect();
    let mut to = None;
    for i in inside {
        let zone = &world.data.zone_data.zones[i];
        let Some(teleport) = zone.teleport.filter(|t| t.template_id == template) else {
            continue;
        };
        let off = instance != 0
            && world
                .instances
                .get_var(instance, &teleport_zone_off_key(&zone.name))
                != 0;
        if !off && !listed.contains(&i) {
            listed.push(i);
            to = Some(teleport.to);
        }
    }
    world
        .objects
        .add_components(&object_id, TeleportZones(listed));
    if let Some((x, y, z)) = to {
        crate::game_loop::death::teleport_player(world, object_id, x, y, z);
    }
}

/// `ZoneType.revalidateInZone` for the zones a script listens on: enter
/// for each newly containing zone, exit for each one left. Geometry only —
/// none of these zones sets a parameter, so `_checkAffected` stays off and
/// Java ignores the instance too.
fn revalidate_script_zones(world: &mut World, object_id: i32, pos: (i32, i32, i32)) {
    let registry = world.quests.clone();
    let now: Vec<i32> = world
        .data
        .zone_data
        .zones_at(pos.0, pos.1, pos.2)
        .map(|z| z.id)
        .filter(|&id| registry.has_zone_listener(id))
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
    // Block Checker `setUpPlayers`: `setInsideZone(ZoneId.PVP, true)` for the
    // match.
    if crate::game_loop::events::block_checker::arena_of(world, object_id).is_some() {
        mask |= ZoneKind::Pvp.bit();
    }
    // `OlympiadStadiumZone.onEnter` and the end of a battle.
    if crate::game_loop::olympiad::stadium::is_combat_zone(world, object_id) {
        mask |= ZoneKind::Pvp.bit();
    }
    // `JailZone.onEnter`: `if (JAIL_IS_PVP) setInsideZone(ZoneId.PVP, true)`.
    // The jail is geometry-queried rather than masked, so this asks the same
    // question the keep-in check does.
    if world.cfg.general.jail_is_pvp && world.data.zone_data.in_jail_zone(pos.0, pos.1, pos.2) {
        mask |= ZoneKind::Pvp.bit();
    }
    if in_pvp_instance(world, object_id) {
        mask = (mask & !peace_bit) | ZoneKind::Pvp.bit();
    }
    crate::scripts::gainak_siege::apply_war(world, pos, mask)
}

/// `EffectZone.onEnter/onExit`'s danger icon — `EtcStatusUpdate` again when
/// `ZoneId.DANGER_AREA` flips — and `Player.revalidateZone`'s compass tail:
/// the first of ALTERED (an effect zone), SIEGEWARZONE2 (an active siege
/// zone), PVPZONE, PEACEZONE, else GENERALZONE, pushed only when the code
/// changes. Java's NOPVPZONE arm has no zone on this datapack. Its
/// `updatePvPStatus` on leaving a siege for GENERAL is the PvP flag
/// [`refresh_siege_zone_flag`] already starts on the way out.
fn update_danger_and_compass(world: &mut World, object_id: i32, mask: u8, pos: (i32, i32, i32)) {
    let (altered, danger) = super::effect_zones::altered_and_danger_at(world, pos);
    let Some(flags) = world
        .objects
        .get_component::<ZoneFlags>(&object_id)
        .copied()
    else {
        return;
    };
    let compass = if altered {
        compass_zone::ALTERED
    } else if flags.in_active_siege {
        compass_zone::SIEGE_WAR
    } else if mask & ZoneKind::Pvp.bit() != 0 && mask & ZoneKind::Peace.bit() == 0 {
        // `isInsideZone(ZoneId.PVP)` is false where a peace zone overlaps
        // the arena, which then reads as PEACEZONE below.
        compass_zone::PVP
    } else if mask & ZoneKind::Peace.bit() != 0 {
        compass_zone::PEACE
    } else {
        compass_zone::GENERAL
    };
    if let Some(f) = world.objects.get_component_mut::<ZoneFlags>(&object_id) {
        f.last_compass = compass;
        f.danger_area = danger;
    }
    if danger != flags.danger_area
        && let Some(client_id) = crate::game_loop::helpers::client_for_player(world, object_id)
    {
        crate::game_loop::helpers::send_etc_status_update(world, client_id, object_id);
    }
    if compass != flags.last_compass {
        send_to_player(
            world,
            object_id,
            server_packets::ex_set_compass_zone_code(compass),
        );
    }
}

/// `getInstanceWorld().isPvP()`.
fn in_pvp_instance(world: &World, object_id: i32) -> bool {
    let instance = crate::game_loop::helpers::instance_of(world, object_id);
    world
        .instances
        .get(instance)
        .and_then(|i| world.data.instance_templates.get(i.template_id))
        .is_some_and(|t| t.is_pvp)
}

/// `SiegeZone.onEnter/onExit` for one player: a siege zone is a combat zone only
/// while its castle's siege runs, which the membership mask can't express — so
/// the active-siege state is tracked separately. On a change: flip the flag, show
/// the combat-zone message, rebroadcast UserInfo (the in-siege **crown** bit,
/// Java `updatePlayerSiegeStateFlags` → `updateUserInfo`) and RelationChanged
/// (the attackable siege icon), and — on exit — flag the player (`startPvPFlag`),
/// which the PvP task then blinks out.
pub(crate) fn refresh_siege_zone_flag(world: &mut World, object_id: i32) {
    update_siege_zone_flag(world, object_id, true);
}

/// The body of [`refresh_siege_zone_flag`]. `walked_out` is false only for a
/// siege zone being switched off under the player (`SiegeZone.
/// updateZoneStatusForCharactersInside` on an inactive zone): they are told
/// they left the combat zone but, unlike `onExit`, are not PvP-flagged.
fn update_siege_zone_flag(world: &mut World, object_id: i32, walked_out: bool) {
    let now_active_siege = pvp::active_siege_residence(world, object_id).is_some();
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
        if walked_out {
            pvp::start_pvp_flag_on_siege_exit(world, object_id);
        }
        crate::game_loop::fort::flags::leave_field(world, object_id);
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

/// [`refresh_siege_zone_for_all`] for a siege that has just ended: the zone
/// went inactive around whoever still stands in it, which Java's
/// `updateZoneStatusForCharactersInside` answers with `YOU_HAVE_LEFT_A_COMBAT_
/// ZONE` and no PvP flag.
pub(crate) fn deactivate_siege_zone_for_all(world: &mut World) {
    let players: Vec<i32> = world.in_game_player_oids().collect();
    for oid in players {
        update_siege_zone_flag(world, oid, false);
    }
}

/// Java `Creature.isInsidePeaceZone(attacker, target)`: both sides must be
/// playable (a pet or servitor counts on either side), a PvP instance never
/// protects (its zones carry no Peace bit, `apply_zone_config`), the karma
/// exception reads the two acting players, an attacker whose acting player
/// has `allowPeaceAttack` is let through, and otherwise either side standing
/// in a peace zone is enough. The dist has no NO_PVP zones. True ⇒ hostile
/// actions between them are refused.
pub(crate) fn is_inside_peace_zone(world: &World, attacker_oid: i32, target_oid: i32) -> bool {
    use crate::game_loop::combat::pvp::acting_player;
    use crate::game_loop::helpers::is_playable;
    if !is_playable(world, attacker_oid) || !is_playable(world, target_oid) {
        return false;
    }
    let player = |oid: i32| world.objects.get_component::<crate::model::Player>(&oid);
    let attacker_player = player(acting_player(world, attacker_oid));
    if world
        .cfg
        .character
        .alt_karma_player_can_be_killed_in_peace_zone
    {
        let target_oid_player = acting_player(world, target_oid);
        if let Some(target_player) = player(target_oid_player) {
            if target_player.reputation < 0 {
                return false;
            }
            let flagged = world
                .objects
                .get_component::<crate::model::components::combat::PvpState>(&target_oid_player)
                .is_some_and(|s| s.flag > 0);
            if attacker_player.is_some_and(|a| a.reputation < 0) && flagged {
                return false;
            }
        }
    }
    if attacker_player.is_some_and(|a| a.access_level_def(&world.data).allow_peace_attack) {
        return false;
    }
    // Players carry the cached flags; a summon has none and asks the zone index.
    let in_peace = |oid: i32| {
        if world.objects.has_component::<ZoneFlags>(&oid) {
            has_zone_flag(world, oid, ZoneKind::Peace)
        } else {
            in_zone(world, oid, ZoneKind::Peace)
        }
    };
    in_peace(target_oid) || in_peace(attacker_oid)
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
    if matches!(zone_kind, ZoneKind::Peace | ZoneKind::Pvp) && in_pvp_instance(world, object_id) {
        return zone_kind == ZoneKind::Pvp;
    }
    maybe_position(world, object_id).is_some_and(|p| {
        world
            .data
            .zone_data
            .zones_at(p.x, p.y, p.z)
            .any(|z| z.kind == zone_kind)
    })
}

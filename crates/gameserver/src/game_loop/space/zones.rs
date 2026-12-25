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

/// `Creature.revalidateZone(force)` for an NPC or a summon: past
/// `MaxDriftRange` of movement for an NPC out of combat (100 in it, and 100
/// always for a summon, which `isNpc()` is not) or when forced, the zones
/// are checked again. Of the zone types only `WaterZone` acts on an NPC:
/// entering or leaving water resends its `NpcInfo` (`ServerObjectInfo` for a
/// speedless one) to every viewer; a summon has no such resend. The first
/// check after a spawn only records the state, which the spawn's own
/// `NpcInfo` already carried. TeleportZone targets players only on this dist
/// (`targetClass="Player"` on all 36). The script zones that hear NPCs are
/// revalidated behind the same distance filter, as Java's one
/// `ZoneRegion.revalidateZones` call is.
pub(crate) fn revalidate_npc_zone(world: &mut World, npc_oid: i32, force: bool) {
    use crate::model::components::space::NpcZoneCheck;
    let summon = crate::game_loop::servitor::owner_of(world, npc_oid).is_some();
    let Some(pos) = maybe_position(world, npc_oid) else {
        return;
    };
    let here = (pos.x, pos.y, pos.z);
    let prev = world
        .objects
        .get_component::<NpcZoneCheck>(&npc_oid)
        .copied();
    if let Some(prev) = prev
        && !force
    {
        let (lx, ly, lz) = prev.last_validate;
        let (dx, dy, dz) = (
            f64::from(pos.x - lx),
            f64::from(pos.y - ly),
            f64::from(pos.z - lz),
        );
        let limit = if summon || crate::game_loop::combat::has_attack_stance(world, npc_oid) {
            100.0
        } else {
            f64::from(world.cfg.npc.max_drift_range)
        };
        if dx * dx + dy * dy + dz * dz < limit * limit {
            return;
        }
    }
    let in_water = !summon && crate::game_loop::space::visibility::in_water_zone(world, npc_oid);
    let check = NpcZoneCheck {
        last_validate: here,
        in_water,
    };
    match world.objects.get_component_mut::<NpcZoneCheck>(&npc_oid) {
        Some(c) => *c = check,
        None => world.objects.add_components(&npc_oid, check),
    }
    if !summon && prev.is_some_and(|p| p.in_water != in_water) {
        crate::game_loop::npc::introduce_npc(world, npc_oid);
    }
    if summon {
        revalidate_summon_swamp(world, npc_oid);
    }
    revalidate_npc_script_zones(world, npc_oid);
}

/// `SwampZone.onEnter`/`onExit` for a summon: `setInsideZone(SWAMP)` takes
/// any creature, and `SpeedFinalizer` slows every playable inside, so a pet or
/// servitor walking into a swamp is slowed like its owner (round 25; the
/// multiplier was players only). On a change the summon's speeds are
/// recomputed and its info resent. The castle-trap defender exemption reads
/// `creature.asPlayer()`, the owner for a summon (inside `swamp_at`).
fn revalidate_summon_swamp(world: &mut World, summon_oid: i32) {
    let (swamp, _) = super::effect_zones::swamp_at(world, summon_oid);
    let changed = world
        .objects
        .get_component::<Speeds>(&summon_oid)
        .is_some_and(|s| s.swamp_multiplier != swamp);
    if !changed {
        return;
    }
    if let Some(speeds) = world.objects.get_component_mut::<Speeds>(&summon_oid) {
        speeds.swamp_multiplier = swamp;
    }
    if world
        .objects
        .has_component::<crate::model::components::summons::PetOf>(&summon_oid)
    {
        crate::game_loop::servitor::recalculate_pet_stats(world, summon_oid);
    } else {
        crate::game_loop::skills::effects::recompute_npc_buffed_stats(world, summon_oid);
    }
    crate::game_loop::skills::effects::refresh_summon_info(world, summon_oid);
}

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

    // `ZoneRegion.revalidateZones` returns at once for a creature mid-teleport
    // (after `Creature.revalidateZone` has stored the spot): the zones it is
    // listed in stay as they were until `onTeleported` forces the check at the
    // arrival.
    if world
        .objects
        .get_component::<crate::model::Player>(&object_id)
        .is_some_and(|p| p.teleporting)
    {
        if let Some(f) = world.objects.get_component_mut::<ZoneFlags>(&object_id) {
            f.last_validate = (pos.x, pos.y, pos.z);
        }
        return;
    }

    let geo_mask = world.data.zone_data.mask_at(pos.x, pos.y, pos.z);
    let new_mask = apply_zone_config(world, object_id, (pos.x, pos.y, pos.z), geo_mask);

    let old_mask = flags.mask;
    if let Some(f) = world.objects.get_component_mut::<ZoneFlags>(&object_id) {
        f.mask = new_mask;
        f.last_validate = (pos.x, pos.y, pos.z);
    }

    // `ArenaZone.onEnter/onExit` and `JailZone`'s `JAIL_IS_PVP` arm.
    combat_zone_messages(
        world,
        object_id,
        &flags,
        (old_mask, new_mask),
        geo_mask,
        &pos,
    );

    // `MotherTreeZone.onEnter/onExit`: the zone's own messages.
    let mother_tree = mother_tree_zone_of(world, object_id);
    if mother_tree != flags.mother_tree {
        if let Some(f) = world.objects.get_component_mut::<ZoneFlags>(&object_id) {
            f.mother_tree = mother_tree;
        }
        let msg = |i: Option<usize>, enter: bool| {
            i.and_then(|i| world.data.zone_data.zones[i].mother_tree)
                .map_or(0, |m| {
                    if enter {
                        m.enter_msg_id
                    } else {
                        m.leave_msg_id
                    }
                })
        };
        let (left, entered) = (msg(flags.mother_tree, false), msg(mother_tree, true));
        for id in [left, entered] {
            if id != 0 {
                send_sm_bare_to_player(world, object_id, id as i16);
            }
        }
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
    let (swamp, swamp_event) = if new_mask & crate::data::zone_data::ZoneKind::Swamp.bit() != 0 {
        super::effect_zones::swamp_at(world, object_id)
    } else {
        (1.0, 0)
    };
    // `SwampZone.onEnter`/`onExit`: a zone with an `eventId` turns its
    // `OnEventTrigger` on for a player who walks in, off for one who leaves.
    if swamp_event != flags.swamp_event {
        if let Some(f) = world.objects.get_component_mut::<ZoneFlags>(&object_id) {
            f.swamp_event = swamp_event;
        }
        if flags.swamp_event > 0 {
            crate::game_loop::helpers::send_to_player(
                world,
                object_id,
                crate::network::enter_world::event_trigger(flags.swamp_event, false),
            );
        }
        if swamp_event > 0 {
            crate::game_loop::helpers::send_to_player(
                world,
                object_id,
                crate::network::enter_world::event_trigger(swamp_event, true),
            );
        }
    }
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

    // `NoPvPZone.onEnter/onExit`: "Send player info to nearby players"
    // (`broadcastInfo`, the `CharInfo` and relations to each onlooker) — on
    // entry unless the `PeaceZoneMode` 1 siege-participant return came first
    // (mode 2 sets no flag but still sends), on exit unless mid-teleport.
    let in_no_pvp_zone = world
        .data
        .zone_data
        .zones_at(pos.x, pos.y, pos.z)
        .any(|z| z.kind == ZoneKind::NoPvp);
    if in_no_pvp_zone != flags.in_no_pvp_zone {
        if let Some(f) = world.objects.get_component_mut::<ZoneFlags>(&object_id) {
            f.in_no_pvp_zone = in_no_pvp_zone;
        }
        let send = if in_no_pvp_zone {
            !(world.cfg.general.peace_zone_mode == 1 && pvp::has_siege_state(world, object_id))
        } else {
            !world
                .objects
                .get_component::<crate::model::Player>(&object_id)
                .is_some_and(|p| p.teleporting)
        };
        if send {
            crate::game_loop::character::player_info::broadcast_char_info_now(world, object_id);
        }
    }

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
    // no reader in this Mobius version beyond the login-inside teleport,
    // `on_player_login_inside`).

    // JailZone.onExit (G31): a jailed player who has stepped out of the
    // prison is sent back. Geometry-queried (jail claims no mask bit);
    // `combat_zone_messages` above refreshed `in_jail`, so the snapshot holds
    // the side of the wall they were on before.
    crate::game_loop::moderation::punishment::enforce_jail_keep_in(world, object_id, flags.in_jail);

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
/// for each newly containing zone, exit for each one left. A zone with a
/// parameter (`default_enabled`, `instanceId`: three on this dist) lists only
/// whom `isAffected` lets in.
fn revalidate_script_zones(world: &mut World, object_id: i32, pos: (i32, i32, i32)) {
    let registry = world.quests.clone();
    let now: Vec<i32> = world
        .data
        .zone_data
        .zones_at(pos.0, pos.1, pos.2)
        .filter(|z| is_affected(world, object_id, z))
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

/// `Creature.revalidateZone` for an NPC, as far as the script hooks that hear
/// NPCs reach (`QuestScript::zone_hears_npcs`): Java revalidates every
/// creature's zones as it moves, so a summon walking into Apherus' shut
/// prison or onto a Seed of Annihilation way fires the zone's hook. Only the
/// zones of such scripts are tracked; with none registered this is one check.
pub(crate) fn revalidate_npc_script_zones(world: &mut World, object_id: i32) {
    if !world.quests.any_npc_zone_listener() {
        return;
    }
    let Some(pos) = maybe_position(world, object_id) else {
        return;
    };
    let registry = world.quests.clone();
    let now: Vec<i32> = world
        .data
        .zone_data
        .zones_at(pos.x, pos.y, pos.z)
        .filter(|z| registry.has_npc_zone_listener(z.id))
        .filter(|z| is_affected(world, object_id, z))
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
    // `RequestGetOnVehicle`'s `setInsideZone(ZoneId.PEACE, true)` and
    // `RequestGetOffVehicle`'s `false`: a ferry's deck is a peace zone, past
    // `PeaceZoneMode`. Java counts it by hand, so a rider put ashore by
    // `payForRide` or a teleport keeps the extra count (J, fixed: here it
    // lasts exactly as long as the ride).
    if world
        .objects
        .get_component::<crate::model::boat::InVehicle>(&object_id)
        .is_some_and(|v| {
            world
                .objects
                .has_component::<crate::model::boat::Boat>(&v.boat_object_id)
        })
    {
        mask |= peace_bit;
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
    // `Creature.isInsideZone(PVP)`: `PVP > 0 && PEACE == 0 && NO_PVP == 0`,
    // short of a PvP instance (below).
    if no_pvp_at(world, object_id, pos) {
        mask &= !ZoneKind::Pvp.bit();
    }
    if in_pvp_instance(world, object_id) {
        mask = (mask & !peace_bit) | ZoneKind::Pvp.bit();
    }
    (world.script_hooks.apply_war)(world, pos, mask)
}

/// `EffectZone.onEnter/onExit`'s danger icon — `EtcStatusUpdate` again when
/// `ZoneId.DANGER_AREA` flips — and `Player.revalidateZone`'s compass tail:
/// the first of ALTERED (an effect zone), SIEGEWARZONE2 (an active siege
/// zone), PVPZONE, PEACEZONE, else GENERALZONE, pushed only when the code
/// changes (NOPVPZONE, after PEACEZONE, has PEACEZONE's code). Its
/// `updatePvPStatus` on leaving a siege for GENERAL is the PvP flag
/// [`refresh_siege_zone_flag`] already starts on the way out.
fn update_danger_and_compass(world: &mut World, object_id: i32, mask: u8, pos: (i32, i32, i32)) {
    let (altered, danger) = super::effect_zones::altered_and_danger_at(world, object_id, pos);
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
    } else if no_pvp_at(world, object_id, pos) {
        // `NOPVPZONE`, the same code as `PEACEZONE`.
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
    let residence = pvp::active_siege_residence(world, object_id);
    let now_active_siege = residence.is_some();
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
    if let Some(residence) = residence {
        dismount_for_siege(world, object_id, residence);
    } else if world
        .objects
        .get_component::<crate::model::Player>(&object_id)
        .is_some_and(|p| p.mount_type == MOUNT_WYVERN)
    {
        // `onExit` / the zone going inactive: `exitedNoLanding()`.
        crate::game_loop::admin::mounts::exited_no_landing(world, object_id);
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

/// `MountType.WYVERN` / `MountType.STRIDER`.
const MOUNT_WYVERN: u8 = 2;
const MOUNT_STRIDER: u8 = 1;

/// `SiegeZone.onEnter`'s mount rules, all skipped with
/// `AllowRideMountsDuringSiege` (**False** on this dist). A GM is told the
/// restriction is waived. A wyvern rider who is not the castle's lord (the
/// owning clan's leader) is warned and dismounted 5 s later unless they leave
/// (`enteredNoLanding(DISMOUNT_DELAY)`); any other mount is dropped at once,
/// save the lord's strider; and a `RIDING_MODE` transformation (the horse and
/// bike rides) ends. `residence` is the castle or fortress of the zone — a
/// fortress or Gainak (0) has no castle, so nobody is its lord.
pub(crate) fn dismount_for_siege(world: &mut World, object_id: i32, residence: i32) {
    if world.cfg.feature.allow_ride_mounts_during_siege {
        return;
    }
    if crate::game_loop::helpers::is_gm(world, object_id) {
        if let Some(cid) = crate::game_loop::helpers::client_for_player(world, object_id) {
            crate::game_loop::helpers::send_message(
                world,
                cid,
                "You have entered a siege zone. GM dismount restrictions are ignored.",
            );
        }
        return;
    }
    let Some((mount_type, mounted, transform_id, clan_id, leader)) = world
        .objects
        .get_component::<crate::model::Player>(&object_id)
        .map(|p| {
            (
                p.mount_type,
                p.is_mounted(),
                p.transform_id,
                p.clan_id,
                p.clan_leader,
            )
        })
    else {
        return;
    };
    let castle_lord = residence > 0
        && !crate::data::zone_data::is_fort(residence)
        && leader
        && clan_id != 0
        && crate::game_loop::siege::owner_clan_id_opt(world, residence) == Some(clan_id);
    if mount_type == MOUNT_WYVERN {
        if !castle_lord {
            crate::game_loop::admin::mounts::entered_no_landing(world, object_id);
        }
    } else if mounted && !(mount_type == MOUNT_STRIDER && castle_lord) {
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
/// in a peace or `NO_PVP` zone is enough. True ⇒ hostile
/// actions between them are refused.
pub(crate) fn is_inside_peace_zone(world: &World, attacker_oid: i32, target_oid: i32) -> bool {
    use crate::game_loop::combat::pvp::acting_player;
    use crate::game_loop::helpers::is_playable;
    // `(target.isPlayable() || target.isFakePlayer()) && attacker.isPlayable()`.
    if !is_playable(world, attacker_oid)
        || !(is_playable(world, target_oid)
            || crate::game_loop::npc::fake_player::is_fake(world, target_oid))
    {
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
    in_peace(target_oid)
        || in_peace(attacker_oid)
        || in_no_pvp(world, target_oid)
        || in_no_pvp(world, attacker_oid)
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

/// `Player.isInsideZone(PEACE)`: the peace-zone gate several actions share
/// (mail attachments, spawn protection, scripts).
pub(crate) fn in_peace_zone(world: &World, object_id: i32) -> bool {
    has_zone_flag(world, object_id, ZoneKind::Peace)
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
    maybe_position(world, object_id).is_some_and(|p| match zone_kind {
        // Gainak's war takes the town's peace and makes its battlefield a
        // siege ground, for a summon or an NPC (which carry no cached flags)
        // as much as for a player: the same mask the zone check computes.
        // `isInsideZone(PVP)` is false inside a `NO_PVP` zone.
        ZoneKind::Pvp if no_pvp_at(world, object_id, (p.x, p.y, p.z)) => false,
        ZoneKind::Peace | ZoneKind::Pvp | ZoneKind::Siege => {
            let mask = world.data.zone_data.mask_at(p.x, p.y, p.z);
            (world.script_hooks.apply_war)(world, (p.x, p.y, p.z), mask) & zone_kind.bit() != 0
        }
        _ => world
            .data
            .zone_data
            .zones_at(p.x, p.y, p.z)
            .any(|z| z.kind == zone_kind),
    })
}

/// Java `isInsideZone(ZoneId.NO_PVP)`: inside a `NoPvPZone`, past its
/// `onEnter` gates — with `PeaceZoneMode` 2 the zone sets nothing, and with
/// mode 1 a player with a siege state is let through (as for a peace zone, see
/// [`apply_zone_config`]). The datapack defines no such zone.
pub(crate) fn in_no_pvp(world: &World, object_id: i32) -> bool {
    maybe_position(world, object_id).is_some_and(|p| no_pvp_at(world, object_id, (p.x, p.y, p.z)))
}

fn no_pvp_at(world: &World, object_id: i32, (x, y, z): (i32, i32, i32)) -> bool {
    match world.cfg.general.peace_zone_mode {
        2 => return false,
        1 if world
            .objects
            .has_component::<crate::model::Player>(&object_id)
            && pvp::has_siege_state(world, object_id) =>
        {
            return false;
        }
        _ => {}
    }
    world
        .data
        .zone_data
        .zones_at(x, y, z)
        .any(|zn| zn.kind == ZoneKind::NoPvp)
}

/// `ArenaZone.onEnter/onExit`: the combat-zone messages, sent only when the
/// player was not (on entry) or is no longer (on exit) inside a PvP zone —
/// Java's `isInsideZone(ZoneId.PVP)`, which a peace zone overlapping the arena
/// turns off. And `JailZone`'s `JAIL_IS_PVP` arm, which sends them on every
/// crossing of the prison wall.
fn combat_zone_messages(
    world: &mut World,
    object_id: i32,
    flags: &ZoneFlags,
    (old_mask, new_mask): (u8, u8),
    geo_mask: u8,
    pos: &crate::model::components::space::Position,
) {
    let pvp = |m: u8| m & ZoneKind::Pvp.bit() != 0 && m & ZoneKind::Peace.bit() == 0;
    let in_arena = geo_mask & ZoneKind::Pvp.bit() != 0;
    let in_jail = world.data.zone_data.in_jail_zone(pos.x, pos.y, pos.z);
    if let Some(f) = world.objects.get_component_mut::<ZoneFlags>(&object_id) {
        f.in_arena = in_arena;
        f.in_jail = in_jail;
    }
    let jail_pvp = world.cfg.general.jail_is_pvp;
    let mut msgs = Vec::new();
    if flags.in_arena && !in_arena && !pvp(new_mask) {
        msgs.push(server_packets::sm_ids::YOU_HAVE_LEFT_A_COMBAT_ZONE);
    }
    if jail_pvp && flags.in_jail && !in_jail {
        msgs.push(server_packets::sm_ids::YOU_HAVE_LEFT_A_COMBAT_ZONE);
    }
    if in_arena && !flags.in_arena && !pvp(old_mask) {
        msgs.push(server_packets::sm_ids::YOU_HAVE_ENTERED_A_COMBAT_ZONE);
    }
    if jail_pvp && in_jail && !flags.in_jail {
        msgs.push(server_packets::sm_ids::YOU_HAVE_ENTERED_A_COMBAT_ZONE);
    }
    for msg in msgs {
        send_sm_bare_to_player(world, object_id, msg);
    }
}

/// The `MotherTreeZone` (index into `ZoneData::zones`) whose list the player
/// is on: the first one here that affects them (`affectedRace` keeps the
/// Elven Village trees for elves).
fn mother_tree_zone_of(world: &World, object_id: i32) -> Option<usize> {
    let pos = maybe_position(world, object_id)?;
    world
        .data
        .zone_data
        .zone_indices_at(pos.x, pos.y, pos.z)
        .find(|&i| {
            let zone = &world.data.zone_data.zones[i];
            zone.kind == ZoneKind::MotherTree && is_affected(world, object_id, zone)
        })
}

/// Java `isInsideZone(ZoneId.MOTHER_TREE)` + `ZoneManager.getZone(player,
/// MotherTreeZone.class)`: the regen bonuses of the mother tree the player is
/// listed in.
pub(crate) fn mother_tree_of(
    world: &World,
    object_id: i32,
) -> Option<&crate::data::zone_data::MotherTreeParams> {
    mother_tree_zone_of(world, object_id)
        .and_then(|i| world.data.zone_data.zones[i].mother_tree.as_ref())
}

/// Java `ZoneType.isAffected` for a player: whether the zone puts them on its
/// list at all. Only a zone with `_checkAffected` filters. Such a zone works
/// in the open world unless it names an instance template, and inside an
/// instance only when it names that instance's template; then it must be
/// enabled, the level within its band, the class allowed (`targetClass`) and
/// the race listed when it lists races.
pub(crate) fn is_affected(
    world: &World,
    object_id: i32,
    zone: &crate::data::zone_data::Zone,
) -> bool {
    let rules = &zone.rules;
    if !rules.check_affected {
        return true;
    }
    let instance = crate::game_loop::helpers::instance_of(world, object_id);
    let template = world.instances.get(instance).map_or(0, |i| i.template_id);
    if (instance != 0 || rules.instance_template_id > 0) && template != rules.instance_template_id {
        return false;
    }
    if !zone_enabled(zone) {
        return false;
    }
    let level = crate::game_loop::helpers::level_of(world, object_id).unwrap_or(0);
    if level < rules.min_level || level > rules.max_level {
        return false;
    }
    // `targetClass="Npc"`: a player is not that instance type.
    if zone.effect.as_ref().is_some_and(|e| !e.casts_on_players) {
        return false;
    }
    let race = crate::game_loop::helpers::player_race_or_human(world, object_id) as i32;
    rules.races.is_empty() || rules.races.contains(&race)
}

/// `ZoneType.isEnabled()`: the live flag of the kinds that carry one, else
/// the zone's `default_enabled`.
fn zone_enabled(zone: &crate::data::zone_data::Zone) -> bool {
    if let Some(e) = &zone.effect {
        return e.enabled;
    }
    if let Some(d) = &zone.damage {
        return d.enabled;
    }
    if let Some(s) = &zone.swamp {
        return s.enabled;
    }
    !zone.rules.disabled
}

/// Java `isInsideZone(ZoneId.NO_SUMMON_FRIEND)`: a `NoSummonFriendZone` or a
/// `ResidenceTeleportZone` here, or a siege zone whose siege is running
/// (`SiegeZone.onEnter` sets the flag while active) — Gainak's castle-less
/// battlefield at war included.
pub(crate) fn in_no_summon_friend(world: &World, object_id: i32) -> bool {
    maybe_position(world, object_id).is_some_and(|pos| {
        world
            .data
            .zone_data
            .in_no_summon_friend_zone(pos.x, pos.y, pos.z)
    }) || pvp::active_siege_residence(world, object_id).is_some()
        || (world.script_hooks.on_battlefield_at_war)(world, object_id)
}

/// `ZoneType.onPlayerLoginInside` for the zones the player logs in to, from
/// `Player.onPlayerEnter`. `NoRestartZone`: one who was away longer than the
/// zone's `restartTime`, on a server up longer than its `restartAllowedTime`,
/// wakes in town. `BalthusKnightZone`'s turn is the `BalthusStigMach`
/// script's login hook.
pub(crate) fn on_player_login_inside(world: &mut World, object_id: i32, last_access_ms: i64) {
    let Some(pos) = maybe_position(world, object_id) else {
        return;
    };
    let now = world.now_millis();
    // `GameServer.getStartTime()`: the loop ticks from boot.
    let uptime = (world.tick * 100) as i64;
    let send_home = world
        .data
        .zone_data
        .zones_at(pos.x, pos.y, pos.z)
        .filter(|z| z.kind == ZoneKind::NoRestart && !z.rules.disabled)
        .any(|z| {
            now - last_access_ms > z.rules.restart_time_ms
                && uptime > z.rules.restart_allowed_time_ms
        });
    if send_home {
        let pick = town_pick(world);
        crate::game_loop::death::teleport_to_town(world, object_id, pick);
    }
}

/// The respawn point a `teleToLocation(TeleportWhereType.TOWN)` takes:
/// random with `RandomRespawnInTownEnabled`, else the first.
fn town_pick(world: &World) -> usize {
    if world.cfg.character.random_respawn_in_town {
        world.roll(i32::MAX) as usize
    } else {
        0
    }
}

/// `ZoneType.onPlayerLogoutInside` from `Player.deleteMe`. `SiegeZone`: one
/// who logs out on a running siege's battlefield and is not of the clan that
/// holds it is stored in town. Java compares the player's clan id with the
/// *castle* id, which never match, and has no active check, so everyone in
/// any siege zone at any time would be sent off (J, fixed: the owner's clan
/// stays, and only while the siege runs). Java's teleport also comes after
/// `storeMe`, so it never reached the database (J, fixed: the position is
/// moved before the save).
///
/// Gainak's battlefield (a `SiegeZone` of no castle, `siegableId` -1) sends
/// everyone home the same way, read here as only while its war runs.
pub(crate) fn on_player_logout_inside(world: &mut World, object_id: i32) {
    let foreign = match pvp::active_siege_residence(world, object_id) {
        Some(residence) => {
            let clan_id = crate::game_loop::clans::clan_of_or_zero(world, object_id);
            let owner = if crate::data::zone_data::is_fort(residence) {
                world.forts.get(&residence).map_or(0, |f| f.owner_id)
            } else {
                crate::game_loop::siege::owner_clan_id_opt(world, residence).unwrap_or(0)
            };
            clan_id == 0 || clan_id != owner
        }
        None => (world.script_hooks.on_battlefield_at_war)(world, object_id),
    };
    if !foreign {
        return;
    }
    let pick = town_pick(world);
    if let Some((x, y, z)) =
        crate::game_loop::combat::death::restart::town_location(world, object_id, pick)
        && let Some(pos) = world
            .objects
            .get_component_mut::<crate::model::components::space::Position>(&object_id)
    {
        pos.x = x;
        pos.y = y;
        pos.z = z;
    }
}

/// `ResidenceZone.banishForeigners(owningClanId)` for a castle's `CastleZone`
/// or a fortress' `FortZone`: everyone on the grounds who is not of the
/// owning clan (everyone, when nobody owns it) goes to the zone's banish
/// points (`getBanishSpawnLoc()`, which answers with the owner-restart points
/// when the zone lists none), scattered (`teleToLocation(loc, true)`).
///
/// The castle used to ask the `ResidenceTeleportZone` instead — the small
/// owner-restart patch — and drop the banished on its own points, inside the
/// castle.
pub(crate) fn banish_foreigners(world: &mut World, residence_id: i32, owner_clan: i32) {
    let Some(points) = world
        .data
        .residence_restart_points
        .get(&residence_id)
        .map(|p| {
            if p.banish.is_empty() {
                p.spawn.clone()
            } else {
                p.banish.clone()
            }
        })
        .filter(|p| !p.is_empty())
    else {
        return;
    };
    let fort = crate::data::zone_data::is_fort(residence_id);
    let foreigners: Vec<i32> = world
        .in_game_player_oids()
        .filter(|&oid| {
            let clan_id = crate::game_loop::clans::clan_of_or_zero(world, oid);
            !(owner_clan != 0 && clan_id == owner_clan)
                && maybe_position(world, oid).is_some_and(|p| {
                    let zones = &world.data.zone_data;
                    let at = if fort {
                        zones.fort_zone_at(p.x, p.y, p.z)
                    } else {
                        zones.castle_zone_at(p.x, p.y, p.z)
                    };
                    at == Some(residence_id)
                })
        })
        .collect();
    for oid in foreigners {
        let pick = town_pick(world) % points.len();
        let (x, y, z) = points[pick];
        crate::game_loop::death::teleport_player_scattered(world, oid, x, y, z);
    }
}

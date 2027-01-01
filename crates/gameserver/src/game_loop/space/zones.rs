use crate::game_loop::combat::pvp;
use crate::game_loop::space::distance::dist3d_xyz;
use crate::game_loop::space::position::maybe_position;
use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::model::components::space::{ScriptZones, TeleportZones, ZoneFlags};
use data::model::components::stats::Speeds;
use data::zone_data::ZoneKind;
use network::server_packets::{self, compass_zone};

use crate::game_loop::helpers::{send_sm_bare_to_player, send_to_player};

/// NPC and summon zone check, throttled by distance moved unless forced. The
/// first check after spawn only records state, which the spawn's `NpcInfo`
/// already carried.
pub(crate) fn revalidate_npc_zone(world: &mut World, npc_oid: i32, force: bool) {
    use data::model::components::space::NpcZoneCheck;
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
        let limit = if summon || crate::game_loop::combat::has_attack_stance(world, npc_oid) {
            100.0
        } else {
            f64::from(world.cfg.npc.max_drift_range)
        };
        if dist3d_xyz(pos.x, pos.y, pos.z, lx, ly, lz) < limit {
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

#[expect(clippy::float_cmp, reason = "any change at all counts")]
fn swamp_changed(world: &World, object_id: i32, swamp: f64) -> bool {
    world
        .objects
        .get_component::<Speeds>(&object_id)
        .is_some_and(|s| s.swamp_multiplier != swamp)
}

fn revalidate_summon_swamp(world: &mut World, summon_oid: i32) {
    let (swamp, _) = super::effect_zones::swamp_at(world, summon_oid);
    if !swamp_changed(world, summon_oid, swamp) {
        return;
    }
    if let Some(speeds) = world.objects.get_component_mut::<Speeds>(&summon_oid) {
        speeds.swamp_multiplier = swamp;
    }
    crate::game_loop::servitor::recalculate_summon_stats(world, summon_oid);
    crate::game_loop::skills::effects::refresh_summon_info(world, summon_oid);
}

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

    if !force {
        let (lx, ly, lz) = flags.last_validate;
        // f64: the fresh-player sentinel `i32::MIN` would overflow an integer
        // square.
        let (dx, dy, dz) = (
            f64::from(pos.x) - f64::from(lx),
            f64::from(pos.y) - f64::from(ly),
            f64::from(pos.z) - f64::from(lz),
        );
        if dx * dx + dy * dy + dz * dz < 100.0 * 100.0 {
            return;
        }
    }

    // Mid-teleport the zone lists stay as they were until the arrival forces a
    // check.
    if world
        .objects
        .get_component::<data::model::Player>(&object_id)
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

    combat_zone_messages(
        world,
        object_id,
        &flags,
        (old_mask, new_mask),
        geo_mask,
        &pos,
    );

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
                send_sm_bare_to_player(world, object_id, id.to_i16());
            }
        }
    }

    // No exit half: the fame task stops re-arming itself once the player is no
    // longer in the siege.
    let siege_bit = data::zone_data::ZoneKind::Siege.bit();
    if (old_mask ^ new_mask) & siege_bit != 0
        && new_mask & siege_bit != 0
        && crate::game_loop::combat::pvp::is_in_siege(world, object_id)
    {
        crate::game_loop::siege::arm_fame_task(world, object_id);
    }

    let water_bit = data::zone_data::ZoneKind::Water.bit();
    if (old_mask ^ new_mask) & water_bit != 0 {
        let swimming = new_mask & water_bit != 0;
        if let Some(speeds) = world.objects.get_component_mut::<Speeds>(&object_id) {
            speeds.swimming = swimming;
        }
        if swimming {
            let cant_swim = world
                .objects
                .get_component::<data::model::Player>(&object_id)
                .map(|p| p.transform_id)
                .filter(|&id| id != 0)
                .is_some_and(|id| world.data.transforms.get(id).is_some_and(|tf| !tf.can_swim));
            if cant_swim {
                crate::game_loop::admin::transforms::stop_transformation(world, object_id);
            } else {
                crate::game_loop::character::player_info::broadcast_user_info(world, object_id);
            }
        } else if !world
            .objects
            .get_component::<data::model::Player>(&object_id)
            .is_some_and(|p| p.teleporting)
        {
            crate::game_loop::character::player_info::broadcast_user_info(world, object_id);
        }
    }

    // Checked on every revalidate, not on the edge, so a player who enters the
    // world already submerged starts drowning.
    if world.cfg.general.allow_water {
        crate::game_loop::space::water::check_water_state(world, object_id);
    }

    let (swamp, swamp_event) = if new_mask & data::zone_data::ZoneKind::Swamp.bit() != 0 {
        super::effect_zones::swamp_at(world, object_id)
    } else {
        (1.0, 0)
    };
    if swamp_event != flags.swamp_event {
        if let Some(f) = world.objects.get_component_mut::<ZoneFlags>(&object_id) {
            f.swamp_event = swamp_event;
        }
        if flags.swamp_event > 0 {
            crate::game_loop::helpers::send_to_player(
                world,
                object_id,
                network::enter_world::event_trigger(flags.swamp_event, false),
            );
        }
        if swamp_event > 0 {
            crate::game_loop::helpers::send_to_player(
                world,
                object_id,
                network::enter_world::event_trigger(swamp_event, true),
            );
        }
    }
    if swamp_changed(world, object_id, swamp) {
        if let Some(speeds) = world.objects.get_component_mut::<Speeds>(&object_id) {
            speeds.swamp_multiplier = swamp;
        }
        crate::game_loop::helpers::recalculate_player_stats(world, object_id);
        crate::game_loop::character::player_info::broadcast_user_info(world, object_id);
    }

    let hq = world.data.zone_data.tvt_hq_zone_at(pos.x, pos.y, pos.z);
    if hq != flags.tvt_hq_zone {
        if let Some(f) = world.objects.get_component_mut::<ZoneFlags>(&object_id) {
            f.tvt_hq_zone = hq;
        }
        crate::game_loop::events::tvt::on_hq_zone_change(world, object_id, flags.tvt_hq_zone, hq);
    }

    let sayune_zone = super::sayune::zone_of(world, object_id);
    super::sayune::on_zone_change(world, object_id, flags.sayune_zone, sayune_zone);

    refresh_siege_zone_flag(world, object_id);

    update_danger_and_compass(world, object_id, new_mask, (pos.x, pos.y, pos.z));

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
                .get_component::<data::model::Player>(&object_id)
                .is_some_and(|p| p.teleporting)
        };
        if send {
            crate::game_loop::character::player_info::broadcast_char_info_now(world, object_id);
        }
    }

    let in_fishing = in_zone(world, object_id, ZoneKind::Fishing);
    if in_fishing != flags.in_fishing_zone {
        crate::game_loop::activities::fishing::on_fishing_zone_change(world, object_id, in_fishing);
    }

    let in_no_landing = world.data.zone_data.in_no_landing_zone(pos.x, pos.y, pos.z);
    if in_no_landing != flags.in_no_landing {
        crate::game_loop::admin::mounts::on_no_landing_change(world, object_id, in_no_landing);
    }

    crate::game_loop::moderation::punishment::enforce_jail_keep_in(world, object_id, flags.in_jail);

    revalidate_script_zones(world, object_id, (pos.x, pos.y, pos.z));
    revalidate_teleport_zones(world, object_id, (pos.x, pos.y, pos.z));
}

fn teleport_zone_off_key(name: &str) -> String {
    format!("zone_off {name}")
}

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

pub(crate) fn set_sayune_enabled(world: &mut World, instance_id: i32, name: &str, enabled: bool) {
    world
        .instances
        .set_var(instance_id, &sayune_on_key(name), i64::from(enabled));
}

pub(crate) fn sayune_enabled(world: &World, instance_id: i32, zone: usize) -> bool {
    let zone = &world.data.zone_data.zones[zone];
    !zone.sayune_shut
        || (instance_id != 0
            && world
                .instances
                .get_var(instance_id, &sayune_on_key(&zone.name))
                != 0)
}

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
        .map_or_default(|z| z.0.clone());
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
    set_script_zones(world, object_id, &now);
}

fn set_script_zones(world: &mut World, object_id: i32, now: &[i32]) {
    let before = world
        .objects
        .get_component::<ScriptZones>(&object_id)
        .map_or_default(|z| z.0.clone());
    if now == before {
        return;
    }
    world
        .objects
        .add_components(&object_id, ScriptZones(now.to_vec()));
    for &zone in before.iter().filter(|z| !now.contains(z)) {
        crate::game_loop::quests::dispatch::notify_exit_zone(world, object_id, zone);
    }
    for &zone in now.iter().filter(|z| !before.contains(z)) {
        crate::game_loop::quests::dispatch::notify_enter_zone(world, object_id, zone);
    }
}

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
    set_script_zones(world, object_id, &now);
}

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

/// Applies `PeaceZoneMode` and `JailIsPvp` to the zone mask. Mode 1 exempts
/// anyone with a siege state, which holds for registered members wherever they
/// stand, not only those in the siege.
pub(crate) fn apply_zone_config(
    world: &World,
    object_id: i32,
    pos: (i32, i32, i32),
    mask: u8,
) -> u8 {
    use data::zone_data::ZoneKind;
    let mut mask = mask;
    let peace_bit = ZoneKind::Peace.bit();
    if mask & peace_bit != 0 {
        match world.cfg.general.peace_zone_mode {
            2 => mask &= !peace_bit,
            1 if crate::game_loop::combat::pvp::has_siege_state(world, object_id) => {
                mask &= !peace_bit;
            }
            _ => {}
        }
    }
    // A ferry's deck is a peace zone for exactly as long as the ride, whatever
    // `PeaceZoneMode` says.
    if crate::game_loop::activities::fishing::in_boat(world, object_id) {
        mask |= peace_bit;
    }
    if crate::game_loop::events::block_checker::arena_of(world, object_id).is_some() {
        mask |= ZoneKind::Pvp.bit();
    }
    if crate::game_loop::olympiad::stadium::is_combat_zone(world, object_id) {
        mask |= ZoneKind::Pvp.bit();
    }
    if world.cfg.general.jail_is_pvp && world.data.zone_data.in_jail_zone(pos.0, pos.1, pos.2) {
        mask |= ZoneKind::Pvp.bit();
    }
    if no_pvp_at(world, object_id, pos) {
        mask &= !ZoneKind::Pvp.bit();
    }
    if in_pvp_instance(world, object_id) {
        mask = (mask & !peace_bit) | ZoneKind::Pvp.bit();
    }
    (world.script_hooks.apply_war)(world, pos, mask)
}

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
        // False where a peace zone overlaps the arena, which then reads as a
        // peace zone.
        compass_zone::PVP
    } else if mask & ZoneKind::Peace.bit() != 0 || no_pvp_at(world, object_id, pos) {
        compass_zone::PEACE
    } else {
        compass_zone::GENERAL
    };
    if let Some(f) = world.objects.get_component_mut::<ZoneFlags>(&object_id) {
        f.last_compass = compass;
        f.danger_area = danger;
    }
    if danger != flags.danger_area {
        crate::game_loop::helpers::send_etc_status_update(world, object_id);
    }
    if compass != flags.last_compass {
        send_to_player(
            world,
            object_id,
            server_packets::ex_set_compass_zone_code(compass),
        );
    }
}

fn in_pvp_instance(world: &World, object_id: i32) -> bool {
    let instance = crate::game_loop::helpers::instance_of(world, object_id);
    world
        .instances
        .get(instance)
        .and_then(|i| world.data.instance_templates.get(i.template_id))
        .is_some_and(|t| t.is_pvp)
}

pub(crate) fn refresh_siege_zone_flag(world: &mut World, object_id: i32) {
    update_siege_zone_flag(world, object_id, true);
}

/// `walked_out` is false only when the siege zone is switched off under the
/// player: then no `PvP` flag.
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
        .get_component::<data::model::Player>(&object_id)
        .is_some_and(|p| p.mount_type == MOUNT_WYVERN)
    {
        crate::game_loop::admin::mounts::exited_no_landing(world, object_id);
    }
    crate::game_loop::character::player_info::broadcast_user_info(world, object_id);
    pvp::broadcast_siege_relation(world, object_id);
    if !now_active_siege {
        if walked_out {
            pvp::start_pvp_flag_on_siege_exit(world, object_id);
        }
        crate::game_loop::fort::flags::leave_field(world, object_id);
    }
}

const MOUNT_WYVERN: u8 = 2;
const MOUNT_STRIDER: u8 = 1;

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
        .get_component::<data::model::Player>(&object_id)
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
        && !data::zone_data::is_fort(residence)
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

pub(crate) fn refresh_siege_zone_for_all(world: &mut World) {
    for_each_player(world, refresh_siege_zone_flag);
}

pub(crate) fn for_each_player(world: &mut World, act: impl Fn(&mut World, i32)) {
    let players: Vec<i32> = world.in_game_player_oids().collect();
    for oid in players {
        act(world, oid);
    }
}

pub(crate) fn deactivate_siege_zone_for_all(world: &mut World) {
    for_each_player(world, |world, oid| {
        update_siege_zone_flag(world, oid, false);
    });
}

/// True means hostile actions are refused. Both sides must be playable; a `PvP`
/// instance never protects.
pub(crate) fn is_inside_peace_zone(world: &World, attacker_oid: i32, target_oid: i32) -> bool {
    use crate::game_loop::combat::pvp::acting_player;
    use crate::game_loop::helpers::is_playable;
    if !is_playable(world, attacker_oid)
        || !(is_playable(world, target_oid)
            || crate::game_loop::npc::fake_player::is_fake(world, target_oid))
    {
        return false;
    }
    let player = |oid: i32| world.objects.get_component::<data::model::Player>(&oid);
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
                .get_component::<data::model::components::combat::PvpState>(&target_oid_player)
                .is_some_and(|s| s.flag > 0);
            if attacker_player.is_some_and(|a| a.reputation < 0) && flagged {
                return false;
            }
        }
    }
    if attacker_player.is_some_and(|a| a.access_level_def(&world.data).allow_peace_attack) {
        return false;
    }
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

pub(crate) fn open_world_players_in_zone(world: &World, zone_id: i32) -> Vec<i32> {
    let mut players = players_in_zone(world, zone_id);
    players.retain(|&player| crate::game_loop::helpers::instance_of(world, player) == 0);
    players
}

pub(crate) fn players_in_zone(world: &World, zone_id: i32) -> Vec<i32> {
    let Some(zone) = world.data.zone_data.by_id(zone_id) else {
        return Vec::new();
    };
    world
        .in_game_player_oids()
        .filter(|oid| crate::game_loop::helpers::in_zone(world, *oid, zone))
        .collect()
}

/// Falls open to everyone online when the zone is not in the table (minimal
/// test worlds).
pub(crate) fn broadcast_to_zone(world: &World, zone_id: i32, pkt: &[u8]) {
    if world.data.zone_data.by_id(zone_id).is_none() {
        world.broadcast_to_all_online(pkt);
        return;
    }
    for oid in players_in_zone(world, zone_id) {
        send_to_player(world, oid, pkt.to_vec());
    }
}

pub(crate) fn has_zone_flag(world: &World, object_id: i32, kind: ZoneKind) -> bool {
    world.comp_is::<ZoneFlags>(object_id, |f| f.contains(kind))
}

pub(crate) fn in_peace_zone(world: &World, object_id: i32) -> bool {
    has_zone_flag(world, object_id, ZoneKind::Peace)
}

pub(crate) fn in_zone(world: &World, object_id: i32, zone_kind: ZoneKind) -> bool {
    if matches!(zone_kind, ZoneKind::Peace | ZoneKind::Pvp) && in_pvp_instance(world, object_id) {
        return zone_kind == ZoneKind::Pvp;
    }
    maybe_position(world, object_id).is_some_and(|p| match zone_kind {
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

pub(crate) fn in_no_pvp(world: &World, object_id: i32) -> bool {
    maybe_position(world, object_id).is_some_and(|p| no_pvp_at(world, object_id, (p.x, p.y, p.z)))
}

fn no_pvp_at(world: &World, object_id: i32, (x, y, z): (i32, i32, i32)) -> bool {
    match world.cfg.general.peace_zone_mode {
        2 => return false,
        1 if world
            .objects
            .has_component::<data::model::Player>(&object_id)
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

fn combat_zone_messages(
    world: &mut World,
    object_id: i32,
    flags: &ZoneFlags,
    (old_mask, new_mask): (u8, u8),
    geo_mask: u8,
    pos: &data::model::components::space::Position,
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

pub(crate) fn mother_tree_of(
    world: &World,
    object_id: i32,
) -> Option<&data::zone_data::MotherTreeParams> {
    mother_tree_zone_of(world, object_id)
        .and_then(|i| world.data.zone_data.zones[i].mother_tree.as_ref())
}

/// Whether an affected-checking zone lists the player: instance template,
/// enabled state, level band, class and race.
pub(crate) fn is_affected(world: &World, object_id: i32, zone: &data::zone_data::Zone) -> bool {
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
    if zone.effect.as_ref().is_some_and(|e| !e.casts_on_players) {
        return false;
    }
    let race = crate::game_loop::helpers::player_race_or_human(world, object_id) as i32;
    rules.races.is_empty() || rules.races.contains(&race)
}

fn zone_enabled(zone: &data::zone_data::Zone) -> bool {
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

pub(crate) fn in_no_summon_friend(world: &World, object_id: i32) -> bool {
    maybe_position(world, object_id).is_some_and(|pos| {
        world
            .data
            .zone_data
            .in_no_summon_friend_zone(pos.x, pos.y, pos.z)
    }) || pvp::active_siege_residence(world, object_id).is_some()
        || (world.script_hooks.on_battlefield_at_war)(world, object_id)
}

pub(crate) fn on_player_login_inside(world: &mut World, object_id: i32, last_access_ms: i64) {
    let Some(pos) = maybe_position(world, object_id) else {
        return;
    };
    let now = world.now_millis();
    let uptime = (world.tick * 100).to_i64();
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

fn town_pick(world: &World) -> usize {
    if world.cfg.character.random_respawn_in_town {
        world.roll(i32::MAX).to_usize()
    } else {
        0
    }
}

/// Logging out on a running siege battlefield (or Gainak's at war) stores a
/// player not of the holding clan in town; the position must be set before the
/// save.
pub(crate) fn on_player_logout_inside(world: &mut World, object_id: i32) {
    let foreign = match pvp::active_siege_residence(world, object_id) {
        Some(residence) => {
            let clan_id = crate::game_loop::clans::clan_of_or_zero(world, object_id);
            let owner = if data::zone_data::is_fort(residence) {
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
            .get_component_mut::<data::model::components::space::Position>(&object_id)
    {
        pos.x = x;
        pos.y = y;
        pos.z = z;
    }
}

/// Sends everyone not of the owning clan (everyone, if unowned) off a castle's
/// or fortress' grounds to the zone's banish points.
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
    let fort = data::zone_data::is_fort(residence_id);
    let foreigners: Vec<i32> = world
        .in_game_player_oids()
        .filter(|&oid| {
            let clan_id = crate::game_loop::clans::clan_of_or_zero(world, oid);
            !(owner_clan != 0 && clan_id == owner_clan)
                && maybe_position(world, oid).is_some_and(|p| {
                    let zones = &world.data.zone_data;
                    let at = if fort {
                        zones
                            .zone_at(ZoneKind::Fort, p.x, p.y, p.z)
                            .map(|zn| zn.castle_id)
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

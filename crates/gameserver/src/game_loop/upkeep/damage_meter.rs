//! Java `DamageMeterManager`: the server side of the client's Damage Meter
//! window. Each player has their own meter (`model::damage_meter`), fed with
//! the damage their party, pets and servitors deal, split into fights. Open
//! meters get an update every second while the data changes.
//!
//! Java reads `System.currentTimeMillis()` throughout; each entry point here
//! has an `_at` twin taking the time, which is what the tests drive.

use std::collections::HashMap;

use crate::game_loop::combat::DamageHit;
use crate::game_loop::helpers;
use crate::game_loop::npc;
use crate::game_loop::party;
use crate::game_loop::servitor;
use crate::model::Player;
use crate::model::components::summons::{PetOf, ServitorOf};
use crate::model::damage_meter::{
    HEARTBEAT_TIMEOUT_MS, HitTarget, KIND_PET, KIND_PLAYER, KIND_SERVITOR, OPTION_KEEP_RECORDING,
    PUSH_INTERVAL_MS, RosterView, RowKey, SKILL_ATTACK, SKILL_REFLECT, ViewSettings,
};
use crate::network::server_packets as sp;
use crate::scheduler::{ScheduledTask, ms_to_ticks};
use crate::world::World;

/// `RequestEx2Packet.REQUEST_DAMAGE_METER_SUBSCRIBE` and the only version
/// it accepts.
const REQUEST_DAMAGE_METER_SUBSCRIBE: u8 = 0x11;
const DAMAGE_METER_VERSION: u8 = 2;

/// `isEnabled`: the `ClientUiFeatureFlags` Damage Meter bit.
fn is_enabled(world: &World) -> bool {
    world.cfg.client_ui.flags & sp::UI_FEATURE_DAMAGE_METER != 0
}

/// What the roster shows of `oid`, `None` when they are not in the world
/// (Java `World.getPlayer` answering `null`).
fn roster_view(world: &World, oid: i32) -> Option<RosterView> {
    let p = world.objects.get_component::<Player>(&oid)?;
    let pet = servitor::pet::pet_of(world, oid).map(|pet| {
        let npc_id = npc::npc_id_of(world, pet).unwrap_or(0);
        (
            npc_id,
            world.data.pet_data.get(npc_id).map_or(0, |t| t.index),
            world
                .objects
                .get_component::<PetOf>(&pet)
                .map_or(0, |p| p.level),
            npc::npc_name_or_empty(world, pet),
        )
    });
    let servitor = servitor::servitor_of(world, oid).map(|s| {
        (
            npc::npc_id_of(world, s).unwrap_or(0),
            npc::lvl_of_npc(world, s).unwrap_or(0),
            npc::npc_name_or_empty(world, s),
        )
    });
    Some(RosterView {
        name: p.name.clone(),
        class_id: p.class_id,
        level: p.level,
        pet,
        servitor,
    })
}

/// `onDamage`, from `Creature.reduceCurrentHp` after the attacker's damage
/// message, for a playable attacker.
pub(crate) fn on_damage(
    world: &mut World,
    attacker: i32,
    target: i32,
    amount: f64,
    hit: DamageHit,
) {
    on_damage_at(
        world,
        attacker,
        target,
        amount,
        hit,
        commons::util::now_millis(),
    );
}

/// Records damage dealt by a playable into the meter of every recording
/// viewer in the attacker's party.
pub(crate) fn on_damage_at(
    world: &mut World,
    attacker: i32,
    target: i32,
    amount: f64,
    hit: DamageHit,
    now: i64,
) {
    let damage = amount as i64;
    if damage <= 0 || world.damage_meter.viewers.is_empty() || !is_enabled(world) {
        return;
    }
    // `attacker.asPlayer()`: the player, or a summon's owner.
    let owner = if world.objects.has_component::<Player>(&attacker) {
        attacker
    } else {
        match servitor::owner_of(world, attacker) {
            Some(owner) => owner,
            None => return,
        }
    };
    if target == owner {
        return;
    }
    let Some(owner_view) = roster_view(world, owner) else {
        return;
    };

    let kind = if world.objects.has_component::<PetOf>(&attacker) {
        KIND_PET
    } else if world.objects.has_component::<ServitorOf>(&attacker) {
        KIND_SERVITOR
    } else {
        KIND_PLAYER
    };
    let (skill_id, level, sub_level) = if hit.reflect {
        (SKILL_REFLECT, 0, 0)
    } else if !hit.skill {
        (SKILL_ATTACK, 0, 0)
    } else {
        (
            world.data.skill_data.display_id(hit.skill_id),
            hit.skill_level,
            hit.skill_sub_level,
        )
    };
    let key = RowKey {
        kind,
        skill_id,
        level,
        sub_level,
        dot: hit.dot,
    };
    let hit_target = HitTarget {
        npc_id: npc::npc_id_of(world, target).unwrap_or(0),
        raid: npc::is_raid_npc(world, target),
        playable: helpers::is_playable(world, target),
        npc: helpers::is_npc(world, target),
    };
    let npc_id = npc::npc_id_of(world, attacker).unwrap_or(0);

    for member in party::group_or_self(world, owner) {
        if let Some(viewer) = world.damage_meter.viewers.get_mut(&member)
            && viewer.is_recording(now)
        {
            viewer.data.record(
                owner,
                &owner_view,
                kind,
                npc_id,
                hit_target,
                key,
                damage,
                hit.critical,
                now,
            );
        }
    }
}

/// `EX_DPSVR` (`RequestEx2Packet`): only the version-2 Damage Meter subscribe
/// with its full ten bytes is handled; any other EX2 request is dropped.
pub(crate) fn handle_ex2(world: &mut World, client_id: u32, body: &[u8]) {
    handle_ex2_at(world, client_id, body, commons::util::now_millis());
}

pub(crate) fn handle_ex2_at(world: &mut World, client_id: u32, body: &[u8], now: i64) {
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    let mut r = commons::network::PacketReader::new(body);
    if r.read_u8() != Some(REQUEST_DAMAGE_METER_SUBSCRIBE) || r.remaining() < 10 {
        return;
    }
    let (Some(version), Some(open), Some(segment)) = (r.read_u8(), r.read_u8(), r.read_i32())
    else {
        return;
    };
    let (Some(tip), Some(detail), Some(options), Some(reset_seq)) =
        (r.read_u8(), r.read_u8(), r.read_u8(), r.read_u8())
    else {
        return;
    };
    if version != DAMAGE_METER_VERSION {
        return;
    }
    on_subscribe_at(
        world,
        oid,
        ViewSettings {
            open: i32::from(open),
            segment,
            tip_source: i32::from(tip),
            detail_source: i32::from(detail),
            options: i32::from(options),
            reset_seq: i32::from(reset_seq),
        },
        now,
    );
}

/// Java `onSubscribe`: the client's subscribe request, which is also its
/// heartbeat, its reset and its window close.
pub(crate) fn on_subscribe_at(world: &mut World, oid: i32, req: ViewSettings, now: i64) {
    if !is_enabled(world) {
        helpers::send_to_player(world, oid, sp::ex_damage_meter_disabled());
        return;
    }
    let stop_delay = world.cfg.client_ui.damage_meter_stop_delay_ms;
    let viewer = world.damage_meter.viewers.entry(oid).or_default();
    // The client keeps its reset counter across relogs, so the first value
    // of a session is adopted.
    if viewer.reset_seq < 0 {
        viewer.reset_seq = req.reset_seq;
    } else if viewer.reset_seq != req.reset_seq {
        // Not greater than: the value wraps from 255 to 0.
        viewer.reset_seq = req.reset_seq;
        viewer.data.clear();
    }
    viewer.open = req.open;
    viewer.segment = req.segment;
    viewer.tip_source = req.tip_source;
    viewer.detail_source = req.detail_source;
    viewer.options = req.options;
    viewer.last_heartbeat = now;
    if req.open != 0 {
        viewer.subscribed = true;
        viewer.recording_started = true;
        viewer.stop_at = 0;
    } else if req.options & OPTION_KEEP_RECORDING != 0 {
        // Closed, but recording continues. The client heartbeats this
        // request every 20 seconds.
        viewer.subscribed = true;
        viewer.stop_at = 0;
    } else {
        viewer.subscribed = false;
        viewer.stop_at = now + stop_delay;
    }

    if !world.damage_meter.push_running {
        world.damage_meter.push_running = true;
        schedule_push(world);
    }
    if req.open != 0 {
        send(world, oid, now);
    }
}

fn schedule_push(world: &mut World) {
    world.scheduler.schedule(
        world.tick + ms_to_ticks(PUSH_INTERVAL_MS),
        ScheduledTask::DamageMeterPush,
    );
}

/// The fixed-rate push task.
pub(crate) fn handle_push(world: &mut World) {
    update_at(world, commons::util::now_millis());
    schedule_push(world);
}

/// Java `update`: drop the logged out, time out silent clients, close and
/// expire fights, and push to every open meter whose data moved.
pub(crate) fn update_at(world: &mut World, now: i64) {
    let mut ids: Vec<i32> = world.damage_meter.viewers.keys().copied().collect();
    ids.sort_unstable();
    for oid in ids {
        // Everything is dropped on logout, including the reset counter.
        if !world.objects.has_component::<Player>(&oid) {
            world.damage_meter.viewers.remove(&oid);
            continue;
        }
        let Some(viewer) = world.damage_meter.viewers.get_mut(&oid) else {
            continue;
        };
        // Without heartbeats the client is treated as closed without keep
        // recording.
        if viewer.subscribed && now - viewer.last_heartbeat > HEARTBEAT_TIMEOUT_MS {
            viewer.subscribed = false;
            viewer.open = 0;
            viewer.stop_at = now;
        }
        viewer.data.close_expired_fight(now);
        if viewer.data.is_expired(now) {
            viewer.data.clear();
        }
        let push = viewer.open != 0
            && (viewer.data.has_live_fight() || viewer.data.version != viewer.last_version);
        if push {
            send(world, oid, now);
        }
    }
}

/// Java `send`: sync the roster, then write the meter to its owner.
fn send(world: &mut World, oid: i32, now: i64) {
    let members: Vec<(i32, RosterView)> = party::group_or_self(world, oid)
        .into_iter()
        .filter_map(|m| roster_view(world, m).map(|v| (m, v)))
        .collect();
    let Some(viewer) = world.damage_meter.viewers.get(&oid) else {
        return;
    };
    let others: HashMap<i32, Option<RosterView>> = viewer
        .data
        .roster
        .iter()
        .flatten()
        .map(|e| e.object_id)
        .filter(|id| !members.iter().any(|(m, _)| m == id))
        .map(|id| (id, roster_view(world, id)))
        .collect();

    let Some(viewer) = world.damage_meter.viewers.get_mut(&oid) else {
        return;
    };
    viewer.data.sync_roster(&members, |id| {
        members
            .iter()
            .find(|(m, _)| *m == id)
            .map(|(_, v)| v.clone())
            .or_else(|| others.get(&id).cloned().flatten())
    });
    viewer.last_version = viewer.data.version;
    let settings = ViewSettings {
        open: viewer.open,
        segment: viewer.segment,
        tip_source: viewer.tip_source,
        detail_source: viewer.detail_source,
        options: viewer.options,
        reset_seq: viewer.reset_seq,
    };
    let pkt = sp::ex_damage_meter(&viewer.data, &settings, now);
    helpers::send_to_player(world, oid, pkt);
}

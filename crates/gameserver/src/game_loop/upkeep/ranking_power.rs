//! Java `RankingPowerManager`: Leader's Power, the ranking leader's buff
//! zone. For 20,000,000 adena in a peace zone the player leaves a clone of
//! themselves (Java's `Decoy`) and a Leader Statue (18485) where they stand
//! for 12 hours; every 10 seconds the clone gives Leader's Power (52018) to
//! the players within 300 who have had theirs for more than a minute. The
//! place and the cooldown are global variables the ranking window reads
//! (`RequestExRankingCharSpawnBuffzoneNpc`,
//! `RequestExRankingCharBuffzoneNpcPosition`).
//!
//! Java quirks kept:
//! - The request does not check the rank: anyone who sends it may use the
//!   power (the client offers it to the server's first only).
//! - The server's start clears the place and the cooldown, so after a
//!   restart the power may be used again at once.
//! - A ranked first asking for the place is also sent the cooldown.
//!
//! Not kept: the clone's status update at its spawn; Java's clone is drawn
//! from the leader's live `Player` object, here from the leader when online
//! and from a snapshot taken at the spawn otherwise.

use crate::game_loop::helpers;
use crate::game_loop::net::broadcast;
use crate::game_loop::upkeep::global_vars;
use crate::model::Player;
use crate::model::components::skills::Buffs;
use crate::model::components::space::{Position, RegionCell};
use crate::model::ranking::LeaderDecoy;
use crate::network::server_packets::{self as sp, SmParam, sm_ids};
use crate::scheduler::{ScheduledTask, ms_to_ticks};
use crate::world::World;

/// `RankingPowerManager.COOLDOWN`, 12 hours.
const COOLDOWN_MS: i64 = 43_200_000;
const LEADER_STATUE: i32 = 18485;
/// `LEADER_POWER`.
const LEADER_POWER: i32 = 52018;
/// `RequestExRankingCharSpawnBuffzoneNpc.COST`.
const COST: i64 = 20_000_000;
const RANGE: f64 = 300.0;
const TICK_MS: i64 = 10_000;
/// `GlobalVariablesManager.RANKING_POWER_COOLDOWN` / `_LOCATION`.
const COOLDOWN_VAR: &str = "RANKING_POWER_COOLDOWN";
const LOCATION_VAR: &str = "RANKING_POWER_LOCATION";

fn cooldown(world: &World) -> i64 {
    global_vars::get_i64(world, COOLDOWN_VAR, 0)
}

/// `ExRankingBuffZoneNpcInfo`: the seconds left, 0 when it may be used.
fn npc_info(world: &World, now: i64) -> Vec<u8> {
    let cooldown = cooldown(world);
    let reuse = if cooldown > now {
        ((cooldown - now) / 1000) as i32
    } else {
        0
    };
    sp::ex_ranking_buff_zone_npc_info(reuse)
}

/// `ExRankingBuffZoneNpcPosition`: the place while the power is up. `None`
/// where Java throws on a missing place, and nothing is sent.
fn npc_position(world: &World, now: i64) -> Option<Vec<u8>> {
    if cooldown(world) <= now {
        return Some(sp::ex_ranking_buff_zone_npc_position(None));
    }
    let place: Vec<i32> = world
        .global_vars
        .get(LOCATION_VAR)?
        .split(',')
        .map(str::parse)
        .collect::<Result<_, _>>()
        .ok()?;
    let [x, y, z, ..] = place[..] else {
        return None;
    };
    Some(sp::ex_ranking_buff_zone_npc_position(Some((x, y, z))))
}

/// `RequestExRankingCharSpawnBuffzoneNpc`.
pub(crate) fn handle_spawn_request(world: &mut World, client_id: u32) {
    handle_spawn_request_at(world, client_id, commons::util::now_millis());
}

pub(crate) fn handle_spawn_request_at(world: &mut World, client_id: u32, now: i64) {
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    if cooldown(world) > now {
        helpers::send_sm_bare_to_client(world, client_id, sm_ids::LEADER_POWER_COOLDOWN);
        return;
    }
    let in_store = world
        .objects
        .get_component::<Player>(&oid)
        .is_some_and(|p| p.store_type != 0);
    if !crate::game_loop::space::zones::has_zone_flag(
        world,
        oid,
        crate::data::zone_data::ZoneKind::Peace,
    ) || in_store
    {
        helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::YOU_CANNOT_USE_LEADER_S_POWER_HERE,
        );
        return;
    }
    if crate::game_loop::character::inventory::adena(world, oid) < COST {
        helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::NOT_ENOUGH_MONEY_TO_USE_THE_FUNCTION,
        );
        return;
    }
    crate::game_loop::character::inventory::destroy_item_by_item_id(
        world,
        client_id,
        oid,
        crate::data::item_data::ADENA_ID,
        COST,
        true,
    );
    activate(world, oid, now);
    if let Some(pkt) = npc_position(world, now) {
        helpers::send_to_client(world, client_id, pkt);
    }
    helpers::send_to_client(world, client_id, npc_info(world, now));
}

/// `RequestExRankingCharBuffzoneNpcPosition`.
pub(crate) fn handle_position_request(world: &mut World, client_id: u32) {
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    let now = commons::util::now_millis();
    if world.char_ranking.global_rank(oid) == 1 {
        helpers::send_to_client(world, client_id, npc_info(world, now));
    }
    if let Some(pkt) = npc_position(world, now) {
        helpers::send_to_client(world, client_id, pkt);
    }
}

/// `activatePower`: the place and the cooldown stored, the clone and the
/// statue up, the timers started, and everyone told.
fn activate(world: &mut World, oid: i32, now: i64) {
    let Some(pos) = world.objects.get_component::<Position>(&oid).copied() else {
        return;
    };
    global_vars::set(
        world,
        LOCATION_VAR,
        format!("{},{},{}", pos.x, pos.y, pos.z),
    );
    global_vars::set(world, COOLDOWN_VAR, now + COOLDOWN_MS);
    create_clone(world, oid, pos);
    let seq = world.ranking_power.seq;
    world.scheduler.schedule(
        world.tick + ms_to_ticks(1000i64),
        ScheduledTask::RankingPowerTick { seq },
    );
    world.scheduler.schedule(
        world.tick + ms_to_ticks(COOLDOWN_MS),
        ScheduledTask::RankingPowerReset { seq },
    );
    let name = world
        .objects
        .get_component::<Player>(&oid)
        .map(|p| p.name.clone())
        .unwrap_or_default();
    world.broadcast_to_all_online(&sp::system_message_with(
        sm_ids::THE_RANKING_LEADER_C1_HAS_USED_LEADER_S_POWER_IN_S2,
        &[
            SmParam::Text(name),
            SmParam::ZoneName {
                x: pos.x,
                y: pos.y,
                z: pos.z,
            },
        ],
    ));
}

/// The leader's `ExCharInfo` as the clone `oid` standing at `pos`.
fn clone_info(world: &World, owner: i32, oid: i32, pos: &Position) -> Option<Vec<u8>> {
    let v = crate::model::PlayerView::of_world(world, owner)?;
    let v = crate::model::PlayerView { pos, ..v };
    let cubics = world
        .objects
        .get_component::<crate::game_loop::skills::cubic::Cubics>(&owner)
        .map(|c| c.ids())
        .unwrap_or_default();
    let mut bytes = sp::ex_char_info(
        &v,
        &crate::game_loop::abnormal::visual_effects(world, owner),
        &cubics,
        &crate::game_loop::character::player_info::char_info_state(world, owner),
    );
    // The object id follows the opcode and the block's size.
    bytes[5..9].copy_from_slice(&oid.to_le_bytes());
    Some(bytes)
}

/// `Decoy.sendInfo`: the clone as the leader looks now, or as at its spawn
/// while the leader is away.
pub(crate) fn decoy_info(world: &World, oid: i32) -> Option<Vec<u8>> {
    let decoy = world.objects.get_component::<LeaderDecoy>(&oid)?;
    let pos = world.objects.get_component::<Position>(&oid)?;
    Some(clone_info(world, decoy.owner, oid, pos).unwrap_or_else(|| decoy.snapshot.clone()))
}

/// `createClone`: the clone where the leader stands, and a Leader Statue
/// beside it that leaves after the cooldown.
fn create_clone(world: &mut World, owner: i32, pos: Position) {
    let oid = world.next_npc_object_id;
    world.next_npc_object_id += 1;
    let Some(snapshot) = clone_info(world, owner, oid, &pos) else {
        return;
    };
    let region = crate::world::region_of(pos.x, pos.y, pos.z);
    world.objects.spawn(
        oid,
        (
            pos,
            RegionCell(region),
            LeaderDecoy {
                owner,
                snapshot: snapshot.clone(),
            },
        ),
    );
    world.static_regions.entry(region).or_default().push(oid);
    world.ranking_power.decoy = Some(oid);
    broadcast::broadcast_near_region(world, region, &snapshot);
    if let Some(statue) =
        crate::game_loop::npc::spawn_npc_at(world, LEADER_STATUE, pos.x, pos.y, pos.z, pos.heading)
    {
        crate::game_loop::npc::introduce_npc(world, statue);
        world.scheduler.schedule(
            world.tick + ms_to_ticks(COOLDOWN_MS),
            ScheduledTask::DespawnNpc { npc_oid: statue },
        );
    }
}

/// `BuffInfo.getTime() < abnormalTime - 60`: no Leader's Power, or one
/// held for more than a minute.
fn wants_power(world: &World, oid: i32, abnormal_time: i32) -> bool {
    let Some(buff) = world
        .objects
        .get_component::<Buffs>(&oid)
        .and_then(|b| b.0.iter().find(|b| b.skill_id == LEADER_POWER))
    else {
        return true;
    };
    let total = ms_to_ticks(i64::from(buff.abnormal_time) * 1000);
    let left = buff.expires_at_tick.saturating_sub(world.tick);
    let elapsed_secs = (total.saturating_sub(left) / 10) as i32;
    buff.abnormal_time - elapsed_secs < abnormal_time - 60
}

/// One of the clone's rounds.
pub(crate) fn handle_tick(world: &mut World, seq: u64) {
    if seq != world.ranking_power.seq {
        return;
    }
    let Some(decoy) = world.ranking_power.decoy else {
        return;
    };
    let Some(pos) = world.objects.get_component::<Position>(&decoy).copied() else {
        return;
    };
    let Some(skill) = world.data.skill_data.get(LEADER_POWER, 1).cloned() else {
        return;
    };
    let region = crate::world::region_of(pos.x, pos.y, pos.z);
    let near: Vec<i32> = world
        .players_visible_from(region)
        .filter(|&p| helpers::instance_of(world, p) == 0)
        .filter(|p| {
            world.objects.get_component::<Position>(p).is_some_and(|q| {
                let dz = f64::from(q.z - pos.z);
                q.distance_2d(&pos).hypot(dz) <= RANGE
            })
        })
        .collect();
    for target in near {
        if !wants_power(world, target, skill.abnormal_time) {
            continue;
        }
        let Some(tpos) = world.objects.get_component::<Position>(&target).copied() else {
            continue;
        };
        if let Some(client_id) = world.clients.client_of_player(target) {
            helpers::send_to_client(
                world,
                client_id,
                sp::magic_skill_use_raw(
                    (decoy, pos.x, pos.y, pos.z),
                    (target, tpos.x, tpos.y, tpos.z),
                    LEADER_POWER,
                    1,
                    0,
                ),
            );
        }
        crate::game_loop::skills::effects::apply_skill_effects(world, decoy, target, &skill);
    }
    if world.roll(2) == 0 {
        world.scheduler.schedule(
            world.tick + ms_to_ticks(4500i64),
            ScheduledTask::RankingPowerSocial { seq },
        );
    }
    world.scheduler.schedule(
        world.tick + ms_to_ticks(TICK_MS),
        ScheduledTask::RankingPowerTick { seq },
    );
}

/// `broadcastSocialAction(2)`.
pub(crate) fn handle_social(world: &mut World, seq: u64) {
    if seq != world.ranking_power.seq {
        return;
    }
    if let Some(decoy) = world.ranking_power.decoy {
        broadcast::broadcast_from(world, decoy, &sp::social_action(decoy, 2));
    }
}

/// `reset`: the timers stopped, the clone gone, the place and the cooldown
/// cleared. Also the server's start.
pub(crate) fn reset(world: &mut World) {
    world.ranking_power.seq += 1;
    if let Some(decoy) = world.ranking_power.decoy.take() {
        if let Some(region) = world
            .objects
            .get_component::<RegionCell>(&decoy)
            .map(|r| r.0)
        {
            broadcast::broadcast_near_region(world, region, &sp::delete_object(decoy));
            if let Some(ids) = world.static_regions.get_mut(&region) {
                ids.retain(|&id| id != decoy);
            }
        }
        world.objects.despawn(&decoy);
    }
    global_vars::remove(world, COOLDOWN_VAR);
    global_vars::remove(world, LOCATION_VAR);
}

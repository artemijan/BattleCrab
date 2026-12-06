//! Salvation clan missions: `DailyMissionData` shown and claimed through the
//! pledge V2 window. That's `RequestExPledgeMissionInfo` (ex 0x142),
//! `RequestExPledgeMissionReward` (ex 0x143), `ExPledgeMissionInfo` (0x1E0)
//! and `ExPledgeMissionRewardCount` (0x1E1), with
//! `AbstractDailyMissionHandler` and `LevelDailyMissionHandler` behind them.
//!
//! The shipped missions are all one-time level rewards: reach a main-class
//! (or dual-class) level while in a clan, then claim clan reputation, fame
//! and an item once.
//!
//! Java bug fixed (plan F14): `requestReward` passes whenever
//! `isLevelUpMission()`, which the level handler always answers true. So any
//! clan member could claim every main-class level reward at any level. The
//! port pays only once the level is reached, the condition the handler's own
//! `isAvailable` and the info packet's "completed" state use.
//!
//! The port has no dual class, so `isDualClassActive()` is always false and
//! the dual-class missions never show. Java's 300 ms `RewardRequest` lock is
//! not needed: the game loop is single-threaded and a claim is recorded
//! before the next packet runs.

use crate::data::daily_mission_data::{DailyMission, MissionHandler};
use crate::db::DbCommand;
use crate::game_loop::helpers;
use crate::model::Player;
use crate::model::components::player::{
    DailyMissionEntries, MissionEntry, MissionStatus, PlayerVariables,
};
use crate::network::server_packets::{self, SmParam, sm_ids};
use crate::world::World;
use commons::network::PacketReader;

/// Java `PlayerVariables` keys.
pub const DAILY_MISSION_COUNT: &str = "DAILY_MISSION_COUNT";
pub const DAILY_MISSION_ONE_TIME: &str = "DAILY_MISSION_ONE_TIME";

/// `SpecialItemType` reward ids.
const CLAN_REPUTATION: i32 = -200;
const FAME: i32 = -300;

/// Java `Player.isDualClassActive()`; the port has no dual class.
fn is_dual_class_active(_world: &World, _oid: i32) -> bool {
    false
}

fn entry(world: &World, oid: i32, id: i32) -> Option<MissionEntry> {
    world
        .objects
        .get_component::<DailyMissionEntries>(&oid)
        .and_then(|e| e.0.get(&id).copied())
}

fn one_time_claimed(world: &World, oid: i32) -> Vec<i32> {
    world
        .objects
        .get_component::<PlayerVariables>(&oid)
        .map(|v| v.get_int_list(DAILY_MISSION_ONE_TIME))
        .unwrap_or_default()
}

/// `DailyMissionDataHolder.getStatus`: the entry's, or not available.
fn status(world: &World, oid: i32, m: &DailyMission) -> MissionStatus {
    if m.handler == MissionHandler::None {
        return MissionStatus::NotAvailable;
    }
    entry(world, oid, m.id).map_or(MissionStatus::NotAvailable, |e| e.status)
}

/// `DailyMissionDataHolder.getProgress`: the level handler answers its
/// `minLevel`; no handler answers `NOT_AVAILABLE`'s client id (2), as Java's
/// fallback does.
fn progress(m: &DailyMission) -> i32 {
    match m.handler {
        MissionHandler::Level => m.min_level,
        MissionHandler::None => MissionStatus::NotAvailable.client_id(),
    }
}

/// `DailyMissionDataHolder.isDisplayable`.
fn is_displayable(world: &World, oid: i32, m: &DailyMission) -> bool {
    let Some(p) = world.objects.get_component::<Player>(&oid) else {
        return false;
    };
    let dual = is_dual_class_active(world, oid);
    if m.is_main_class_only && (p.class_index != 0 || dual) {
        return false;
    }
    if m.is_dual_class_only && !dual {
        return false;
    }
    if !m.class_restriction.is_empty() && !m.class_restriction.contains(&p.class_id) {
        return false;
    }
    let status = status(world, oid, m);
    if !m.is_displayed_when_not_available && status == MissionStatus::NotAvailable {
        return false;
    }
    let recently = m.handler != MissionHandler::None
        && entry(world, oid, m.id).is_some_and(|e| e.recently_completed);
    !m.is_one_time || recently || status != MissionStatus::Completed
}

/// The level handler's condition: the level is reached in the matching class
/// kind.
fn level_reached(world: &World, oid: i32, m: &DailyMission) -> bool {
    let level = helpers::level_of(world, oid).unwrap_or(0);
    level >= m.min_level && is_dual_class_active(world, oid) == m.is_dual_class_only
}

/// One `ExPledgeMissionInfo` row, as Java's `writeImpl` computes it.
fn info_row(world: &World, oid: i32, m: &DailyMission, claimed: &[i32]) -> (i32, i32, u8) {
    let level = helpers::level_of(world, oid).unwrap_or(0);
    let mut progress = progress(m);
    let status = if claimed.contains(&m.id) {
        0
    } else if level < m.min_level {
        1
    } else if m.handler == MissionHandler::Level {
        progress = 1;
        let dual = is_dual_class_active(world, oid);
        if (dual && m.is_main_class_only) || (!dual && m.is_dual_class_only) {
            0
        } else {
            3
        }
    } else if m.required_completions == progress {
        3
    } else {
        2
    };
    (m.id, progress, status)
}

/// `new ExPledgeMissionInfo(player[, holder])`. Java writes nothing at all
/// when no missions are loaded or the player has no clan; the port then
/// sends nothing.
fn send_info(world: &World, oid: i32, missions: &[DailyMission]) {
    let in_clan = world
        .objects
        .get_component::<Player>(&oid)
        .is_some_and(|p| world.clans.contains_key(&p.clan_id));
    if !world.data.daily_missions.is_available() || !in_clan {
        return;
    }
    let claimed = one_time_claimed(world, oid);
    let rows: Vec<(i32, i32, u8)> = missions
        .iter()
        .map(|m| info_row(world, oid, m, &claimed))
        .collect();
    helpers::send_to_player(world, oid, server_packets::ex_pledge_mission_info(&rows));
}

/// `ExPledgeMissionRewardCount`: the repeatable claims made this week,
/// against 16 (18 for a noble; Java's 20 for an honorable noble has no
/// counterpart here).
fn send_reward_count(world: &World, oid: i32) {
    let done = world
        .objects
        .get_component::<PlayerVariables>(&oid)
        .map_or(0, |v| v.get_int(DAILY_MISSION_COUNT, 0));
    let available = if world
        .objects
        .get_component::<Player>(&oid)
        .is_some_and(|p| p.is_noble)
    {
        18
    } else {
        16
    };
    helpers::send_to_player(
        world,
        oid,
        server_packets::ex_pledge_mission_reward_count(done.min(available), available),
    );
}

fn store(world: &mut World, oid: i32, id: i32, e: MissionEntry) {
    if let Some(entries) = world.objects.get_component_mut::<DailyMissionEntries>(&oid) {
        entries.0.insert(id, e);
    }
    let _ = world.db.send(DbCommand::StoreDailyMission {
        char_id: oid,
        reward_id: id,
        status: e.status.client_id(),
        progress: e.progress,
        last_completed: e.last_completed,
    });
}

/// `RequestExPledgeMissionInfo` (ex 0x142): the displayable missions, then
/// the claim count.
pub(crate) fn handle_info(world: &mut World, client_id: u32) {
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    let missions: Vec<DailyMission> = world
        .data
        .daily_missions
        .missions()
        .filter(|m| is_displayable(world, oid, m))
        .cloned()
        .collect();
    send_info(world, oid, &missions);
    send_reward_count(world, oid);
}

/// `AbstractDailyMissionHandler.giveRewards`.
fn give_rewards(world: &mut World, oid: i32, m: &DailyMission) {
    for &(item_id, count) in &m.rewards {
        match item_id {
            CLAN_REPUTATION => {
                let clan_id = world
                    .objects
                    .get_component::<Player>(&oid)
                    .map_or(0, |p| p.clan_id);
                super::add_clan_reputation(world, clan_id, count as i32);
                helpers::send_sm_to_player(
                    world,
                    oid,
                    sm_ids::YOU_EARNED_S1_CLAN_REPUTATION_POINTS_FOR_YOUR_CLAN,
                    &[SmParam::Long(i64::from(count as i32))],
                );
            }
            FAME => {
                crate::game_loop::siege::set_fame_clamped(world, oid, |f| f + count as i32);
                helpers::send_sm_to_player(
                    world,
                    oid,
                    sm_ids::YOU_ACQUIRED_S1_INDIVIDUAL_FAME,
                    &[SmParam::Long(i64::from(count as i32))],
                );
                crate::game_loop::character::player_info::broadcast_user_info(world, oid);
            }
            _ => {
                // `addItem(REWARD, …, true)`: "You have obtained", then the
                // inventory update.
                helpers::send_to_player(
                    world,
                    oid,
                    server_packets::obtained_item_sm(item_id, count),
                );
                if let Some(changes) =
                    crate::game_loop::character::inventory::add_inventory_item_changes(
                        world, oid, item_id, count,
                    )
                {
                    crate::game_loop::character::inventory::send_inventory_update(
                        world, oid, changes,
                    );
                }
            }
        }
    }
}

/// `AbstractDailyMissionHandler.requestReward`, level handler, with F14
/// fixed. Returns whether the reward was paid.
fn request_reward(world: &mut World, oid: i32, m: &DailyMission) -> bool {
    if m.handler != MissionHandler::Level || !level_reached(world, oid, m) {
        return false;
    }
    give_rewards(world, oid, m);
    let mut e = entry(world, oid, m.id).unwrap_or_default();
    if m.is_one_time {
        e.status = MissionStatus::Completed;
        let mut claimed = one_time_claimed(world, oid);
        claimed.push(m.id);
        if let Some(v) = world.objects.get_component_mut::<PlayerVariables>(&oid) {
            v.set_int_list(DAILY_MISSION_ONE_TIME, &claimed);
        }
    } else {
        let done = world
            .objects
            .get_component::<PlayerVariables>(&oid)
            .map_or(0, |v| v.get_int(DAILY_MISSION_COUNT, 0));
        helpers::set_player_var_int(world, oid, DAILY_MISSION_COUNT, done + 1);
        e.status = MissionStatus::NotAvailable;
        e.progress = 0;
    }
    e.last_completed = commons::util::now_millis();
    e.recently_completed = true;
    store(world, oid, m.id, e);
    true
}

/// `RequestExPledgeMissionReward` (ex 0x143, PlayerAction flood slot): claim
/// every displayable, unclaimed mission filed under `id`, answering each with
/// its info row; then the claim count.
pub(crate) fn handle_reward(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(id) = PacketReader::new(body).read_i32() else {
        return;
    };
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    let in_clan = world
        .objects
        .get_component::<Player>(&oid)
        .is_some_and(|p| world.clans.contains_key(&p.clan_id));
    if !in_clan {
        return;
    }
    let missions: Vec<DailyMission> = world.data.daily_missions.by_id(id).cloned().collect();
    if missions.is_empty() {
        return;
    }
    for m in &missions {
        let unclaimed = !m.is_one_time || !one_time_claimed(world, oid).contains(&id);
        if is_displayable(world, oid, m) && unclaimed {
            request_reward(world, oid, m);
            send_info(world, oid, std::slice::from_ref(m));
        }
    }
    send_reward_count(world, oid);
}

/// `LevelDailyMissionHandler.onPlayerLevelChanged`: a clan member at or past
/// a mission's level, in the matching class kind, has its entry made
/// available. The window gets that row and the claim count.
pub(crate) fn on_level_changed(world: &mut World, oid: i32) {
    let in_clan = world
        .objects
        .get_component::<Player>(&oid)
        .is_some_and(|p| p.clan_id != 0);
    if !in_clan {
        return;
    }
    let missions: Vec<DailyMission> = world
        .data
        .daily_missions
        .missions()
        .filter(|m| m.handler == MissionHandler::Level)
        .cloned()
        .collect();
    for m in &missions {
        if !level_reached(world, oid, m) {
            continue;
        }
        let mut e = entry(world, oid, m.id).unwrap_or_default();
        if e.status == MissionStatus::NotAvailable {
            e.status = MissionStatus::Available;
            store(world, oid, m.id, e);
            send_info(world, oid, std::slice::from_ref(m));
            send_reward_count(world, oid);
        }
    }
}

/// `DailyResetManager.resetDailyMissionRewards` (Wednesday): the weekly
/// claim count clears for every character.
pub(crate) fn weekly_reset(world: &mut World) {
    let online: Vec<i32> = world.in_game_player_oids().collect();
    for oid in online {
        helpers::unset_player_var(world, oid, DAILY_MISSION_COUNT);
    }
    let _ = world.db.send(DbCommand::DeleteCharVarForAll {
        var: DAILY_MISSION_COUNT.to_string(),
    });
    tracing::info!("Clan Mission Rewards have been reset.");
}

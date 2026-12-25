//! Salvation clan missions: `DailyMissionData` shown and claimed through the
//! pledge V2 window. That's `RequestExPledgeMissionInfo` (ex 0x142),
//! `RequestExPledgeMissionReward` (ex 0x143), `ExPledgeMissionInfo` (0x1E0)
//! and `ExPledgeMissionRewardCount` (0x1E1), with
//! `AbstractDailyMissionHandler` and `LevelDailyMissionHandler` behind them.
//!
//! The shipped missions are all one-time level rewards: reach a main-class
//! (or dual-class) level while in a clan, then claim clan reputation, fame
//! and an item once. The other nine handlers are here too, each fed from the
//! event Java registers it on:
//!
//! - counting: `boss` (a raid boss killed in an instance), `fishing` (a fish
//!   landed), `olympiad` (a match fought), `quest` (a daily quest finished)
//!   and `ceremonyofchaos` (a match fought to the end);
//! - opened outright: `joinclan`, `loginmonth`, `loginweekend` and `siege`.
//!
//! Java bug fixed (plan F14): `requestReward` passes whenever
//! `isLevelUpMission()`, which the level handler always answers true. So any
//! clan member could claim every main-class level reward at any level. The
//! port pays only once the level is reached, the condition the handler's own
//! `isAvailable` and the info packet's "completed" state use.
//!
//! Java bugs fixed:
//! - F117: a counting handler's `isAvailable` promotes a finished
//!   `NOT_AVAILABLE` entry to `AVAILABLE` but answers false, so that claim
//!   failed and only the next one paid. The port pays on the first.
//! - F118: `loginweekend` tested `hour < 6 && minute < 30` on Saturday,
//!   Sunday and Monday, so only the first half of each hour before 06:00
//!   counted. The port opens it all Saturday and Sunday, and on Monday until
//!   the 06:30 reset.
//! - F119: `joinclan` marked a second join `COMPLETED`, so leaving and
//!   rejoining before claiming lost the reward. A later join now leaves the
//!   entry as it is.
//!
//! Java's 300 ms `RewardRequest` lock is kept (round 17): it is not only a
//! thread guard — a second claim inside the window is dropped, which the
//! client can see when two rows are claimed in quick succession.

use crate::data::daily_mission_data::{DailyMission, MissionHandler};
use crate::db::DbCommand;
use crate::game_loop::helpers;
use crate::game_loop::time::{MILLIS_PER_DAY, MILLIS_PER_HOUR, MILLIS_PER_MINUTE};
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

/// Java `Player.isDualClassActive()`.
fn is_dual_class_active(world: &World, oid: i32) -> bool {
    world
        .objects
        .get_component::<Player>(&oid)
        .is_some_and(Player::is_dual_class_active)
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
/// `minLevel`, the others the entry's count (0 without one); no handler
/// answers `NOT_AVAILABLE`'s client id (2), as Java's fallback does.
fn progress(world: &World, oid: i32, m: &DailyMission) -> i32 {
    match m.handler {
        MissionHandler::Level => m.min_level,
        MissionHandler::None => MissionStatus::NotAvailable.client_id(),
        _ => entry(world, oid, m.id).map_or(0, |e| e.progress),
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
    let mut progress = progress(world, oid, m);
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

/// `new ExPledgeMissionInfo(player)`: every displayable mission.
fn send_displayable_info(world: &World, oid: i32) {
    let missions: Vec<DailyMission> = world
        .data
        .daily_missions
        .missions()
        .filter(|m| is_displayable(world, oid, m))
        .cloned()
        .collect();
    send_info(world, oid, &missions);
}

/// `ExPledgeMissionRewardCount`: the repeatable claims made this week,
/// against 16 (18 for a noble, 20 for an exalted one: Java's noble level 1
/// and 2).
fn send_reward_count(world: &World, oid: i32) {
    let done = world
        .objects
        .get_component::<PlayerVariables>(&oid)
        .map_or(0, |v| v.get_int(DAILY_MISSION_COUNT, 0));
    let available = match world.objects.get_component::<Player>(&oid) {
        Some(p) if p.is_exalted => 20,
        Some(p) if p.is_noble => 18,
        _ => 16,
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
    send_displayable_info(world, oid);
    send_reward_count(world, oid);
}

/// `Clan.addClanMember`'s `ExPledgeMissionRewardCount` and
/// `ExPledgeMissionInfo` to the new member.
pub(crate) fn send_to_new_member(world: &World, oid: i32) {
    send_reward_count(world, oid);
    send_displayable_info(world, oid);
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

/// The handlers' `isAvailable`, with F117 fixed. The level handler is
/// F14's: the level itself, not the entry.
fn is_available(world: &mut World, oid: i32, m: &DailyMission) -> bool {
    let e = entry(world, oid, m.id);
    match m.handler {
        MissionHandler::None => false,
        MissionHandler::Level => level_reached(world, oid, m),
        MissionHandler::Boss
        | MissionHandler::Fishing
        | MissionHandler::Olympiad
        | MissionHandler::Quest
        | MissionHandler::CeremonyOfChaos => match e {
            Some(mut e) if e.status == MissionStatus::NotAvailable => {
                if e.progress < m.required_completions {
                    return false;
                }
                e.status = MissionStatus::Available;
                store(world, oid, m.id, e);
                true
            }
            Some(e) => e.status == MissionStatus::Available,
            None => false,
        },
        MissionHandler::JoinClan
        | MissionHandler::LoginMonth
        | MissionHandler::LoginWeekend
        | MissionHandler::Siege => e.is_some_and(|e| e.status == MissionStatus::Available),
    }
}

/// `AbstractDailyMissionHandler.requestReward`, with F14 and F117 fixed.
/// Returns whether the reward was paid.
fn request_reward(world: &mut World, oid: i32, m: &DailyMission) -> bool {
    if !is_available(world, oid, m) {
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
    // `hasRequest(RewardRequest.class)` → return; else `addRequest`, dropped
    // 300 ms later whatever the claim found.
    use crate::model::components::social::RewardRequest;
    if world
        .objects
        .get_component::<RewardRequest>(&oid)
        .is_some_and(|r| world.tick < r.until_tick)
    {
        return;
    }
    let until_tick = world.tick + crate::model::ticks::ms_to_ticks(300);
    world
        .objects
        .add_components(&oid, RewardRequest { until_tick });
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
        // `PlayerStat.addLevel` sends `ExPledgeMissionRewardCount` whether or
        // not the player is in a clan.
        send_reward_count(world, oid);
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

/// The missions of one handler kind.
fn missions_of(world: &World, handler: MissionHandler) -> Vec<DailyMission> {
    world
        .data
        .daily_missions
        .missions()
        .filter(|m| m.handler == handler)
        .cloned()
        .collect()
}

fn level_in(world: &World, oid: i32, m: &DailyMission) -> bool {
    let level = helpers::level_of(world, oid).unwrap_or(0);
    level >= m.min_level && level <= m.max_level
}

/// The counting handlers' `processPlayerProgress`: one more on a
/// `NOT_AVAILABLE` entry, made `AVAILABLE` at the required count.
fn count_one(world: &mut World, oid: i32, m: &DailyMission) {
    let mut e = entry(world, oid, m.id).unwrap_or_default();
    if e.status != MissionStatus::NotAvailable {
        return;
    }
    e.progress += 1;
    if e.progress >= m.required_completions {
        e.status = MissionStatus::Available;
    }
    store(world, oid, m.id, e);
}

/// `BossDailyMissionHandler.onAttackableKill`: a raid boss killed inside an
/// instance counts for the killer, or, in a party, for every member of the
/// party (or its command channel) within `AltPartyRange` of the boss.
/// `killer` is the acting player (a summon's owner).
pub(crate) fn on_attackable_kill(world: &mut World, killer: i32, npc_oid: i32) {
    if world.objects.get_component::<Player>(&killer).is_none() {
        return;
    }
    let is_raid = crate::game_loop::npc::npc_id_of(world, npc_oid)
        .and_then(|id| world.data.npc_data.get(id))
        .is_some_and(|t| t.is_raid());
    if !is_raid || helpers::instance_of(world, npc_oid) <= 0 {
        return;
    }
    let missions = missions_of(world, MissionHandler::Boss);
    if missions.is_empty() {
        return;
    }
    let party = world
        .objects
        .get_component::<crate::model::components::social::PartyRef>(&killer)
        .map(|r| r.0);
    let members = match party {
        Some(party_id) => {
            let range = f64::from(world.cfg.character.alt_party_range);
            crate::game_loop::party::command_channel::cc_or_party_members(world, party_id)
                .into_iter()
                .filter(|&m| crate::game_loop::space::distance::within_3d(world, m, npc_oid, range))
                .collect()
        }
        None => vec![killer],
    };
    for m in &missions {
        for &member in &members {
            count_one(world, member, m);
        }
    }
}

/// `FishingDailyMissionHandler.onPlayerFishing`: a landed fish counts within
/// the level window. Java raises the event only when bait was spent.
pub(crate) fn on_fishing(world: &mut World, oid: i32, win: bool) {
    for m in &missions_of(world, MissionHandler::Fishing) {
        if level_in(world, oid, m) && win {
            count_one(world, oid, m);
        }
    }
}

/// `OlympiadDailyMissionHandler.onOlympiadMatchResult`: the winner counts,
/// and the loser unless `winOnly`.
pub(crate) fn on_olympiad_result(world: &mut World, winner: Option<i32>, loser: Option<i32>) {
    for m in &missions_of(world, MissionHandler::Olympiad) {
        if let Some(w) = winner {
            count_one(world, w, m);
        }
        if !m.win_only
            && let Some(l) = loser
        {
            count_one(world, l, m);
        }
    }
}

/// `CeremonyOfChaosDailyMissionHandler.onCeremonyOfChaosMatchResult`: everyone
/// who fought.
pub(crate) fn on_ceremony_result(world: &mut World, oid: i32) {
    for m in &missions_of(world, MissionHandler::CeremonyOfChaos) {
        count_one(world, oid, m);
    }
}

/// `QuestDailyMissionHandler.onQuestComplete`: only a quest finished as
/// `DAILY` counts.
pub(crate) fn on_quest_complete(
    world: &mut World,
    oid: i32,
    kind: crate::game_loop::quests::QuestType,
) {
    if kind != crate::game_loop::quests::QuestType::Daily {
        return;
    }
    for m in &missions_of(world, MissionHandler::Quest) {
        count_one(world, oid, m);
    }
}

/// `SiegeDailyMissionHandler.onSiegeStart`: every online member, within the
/// level window, of each attacker and then each defender clan has the entry
/// opened, even one already completed.
pub(crate) fn on_siege_start(world: &mut World, castle_id: i32) {
    use crate::model::siege::SiegeClanType;
    let missions = missions_of(world, MissionHandler::Siege);
    if missions.is_empty() {
        return;
    }
    let Some(siege) = world.sieges.get(&castle_id) else {
        return;
    };
    let attackers = siege
        .clans
        .iter()
        .filter(|c| c.kind == SiegeClanType::Attacker);
    let defenders = siege
        .clans
        .iter()
        .filter(|c| matches!(c.kind, SiegeClanType::Defender | SiegeClanType::Owner));
    let clan_ids: Vec<i32> = attackers.chain(defenders).map(|c| c.clan_id).collect();
    for clan_id in clan_ids {
        if !world.clans.contains_key(&clan_id) {
            continue;
        }
        for oid in super::clan_skills::online_members(world, clan_id) {
            for m in &missions {
                if !level_in(world, oid, m) {
                    continue;
                }
                let mut e = entry(world, oid, m.id).unwrap_or_default();
                e.status = MissionStatus::Available;
                store(world, oid, m.id, e);
            }
        }
    }
}

/// `JoinClanDailyMissionHandler`, on `ON_PLAYER_CLAN_JOIN` and
/// `ON_PLAYER_CLAN_CREATE`: the first time opens the reward. A later time
/// leaves the entry alone (F119).
pub(crate) fn on_clan_join(world: &mut World, oid: i32) {
    for m in &missions_of(world, MissionHandler::JoinClan) {
        let mut e = entry(world, oid, m.id).unwrap_or_default();
        if e.progress != 1 {
            e.progress = 1;
            e.status = MissionStatus::Available;
        }
        store(world, oid, m.id, e);
    }
}

/// `loginweekend`'s window, with F118 fixed: Saturday, Sunday, or Monday
/// before the 06:30 reset (UTC, as every server clock here).
fn is_weekend(now_millis: i64) -> bool {
    // 0 = Sunday … 6 = Saturday; 1970-01-01 was a Thursday.
    let weekday = (now_millis.div_euclid(MILLIS_PER_DAY) + 4).rem_euclid(7);
    let into_day = now_millis.rem_euclid(MILLIS_PER_DAY);
    match weekday {
        6 | 0 => true,
        1 => into_day < 6 * MILLIS_PER_HOUR + 30 * MILLIS_PER_MINUTE,
        _ => false,
    }
}

/// The `ON_PLAYER_LOGIN` handlers: `loginmonth` opens on every login and
/// `loginweekend` on a weekend one, unless completed. Both store the entry
/// either way, as Java does.
pub(crate) fn on_login(world: &mut World, oid: i32) {
    let weekend = is_weekend(commons::util::now_millis());
    let missions: Vec<DailyMission> = world
        .data
        .daily_missions
        .missions()
        .filter(|m| {
            matches!(
                m.handler,
                MissionHandler::LoginMonth | MissionHandler::LoginWeekend
            )
        })
        .cloned()
        .collect();
    for m in &missions {
        let mut e = entry(world, oid, m.id).unwrap_or_default();
        let open = m.handler == MissionHandler::LoginMonth || weekend;
        if e.status != MissionStatus::Completed && open {
            e.progress = 1;
            e.status = MissionStatus::Available;
        }
        store(world, oid, m.id, e);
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

#[cfg(test)]
mod tests {
    use super::is_weekend;

    /// 2026-12-12 was a Saturday.
    const SATURDAY: i64 = 1_797_033_600_000;
    const HOUR: i64 = 3_600_000;

    #[test]
    fn the_weekend_runs_to_mondays_reset() {
        assert!(!is_weekend(SATURDAY - 1), "Friday 23:59:59");
        assert!(is_weekend(SATURDAY));
        assert!(is_weekend(SATURDAY + 15 * HOUR), "Saturday afternoon");
        assert!(
            is_weekend(SATURDAY + 24 * HOUR + 20 * HOUR),
            "Sunday evening"
        );
        assert!(
            is_weekend(SATURDAY + 48 * HOUR + 6 * HOUR + 29 * 60_000),
            "Monday 06:29"
        );
        assert!(
            !is_weekend(SATURDAY + 48 * HOUR + 6 * HOUR + 30 * 60_000),
            "Monday 06:30"
        );
        assert!(!is_weekend(SATURDAY + 72 * HOUR), "Tuesday");
    }
}

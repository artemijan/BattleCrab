//! The Essence daily missions: `DailyMissionDataHolder`, the
//! `AbstractDailyMissionHandler` family from `handlers/dailymissions`, and
//! the `dailymission` packets of the mission window.
//!
//! An entry is one `character_daily_rewards` row in [`DailyMissions`]; it
//! loads and saves with the character instead of being written on every
//! change. Java's handler cache also carries the in-memory
//! `recentlyCompleted` flag, kept here in `World::daily_mission_recent`.

use std::collections::HashSet;

use crate::data::daily_mission_data::{
    CLAN_EXP, DailyMission, MISSION_LEVEL_POINTS, MissionHandler,
};
use crate::db::DailyMissionRow;
use crate::game_loop::character::{inventory, mission_level};
use crate::game_loop::helpers;
use crate::game_loop::time::MILLIS_PER_DAY;
use crate::model::components::player::DailyMissions;
use crate::network::server_packets::{self, MissionRow, SmParam, sm_ids};
use crate::world::World;
use commons::network::PacketReader;

/// `DailyMissionStatus` client ids.
pub(crate) const AVAILABLE: i32 = 1;
pub(crate) const NOT_AVAILABLE: i32 = 2;
pub(crate) const COMPLETED: i32 = 3;

/// The reward-request lock `RequestOneDayRewardReceive` holds for 300 ms
/// (Java's `RewardRequest`), as the tick it lifts at.
#[derive(bevy_ecs::component::Component, Debug, Clone, Copy)]
pub(crate) struct RewardRequest(pub u64);

/// What `isDisplayable` and the list packets read of a character: enough to
/// answer from the enter-world bundle as well as from the world.
pub(crate) struct Who<'a> {
    pub oid: i32,
    pub class_id: i32,
    pub level: i32,
    pub subclass_active: bool,
    pub entries: &'a DailyMissions,
    pub recent: &'a HashSet<(i32, i32)>,
}

impl Who<'_> {
    fn entry(&self, id: i32) -> Option<&DailyMissionRow> {
        self.entries.0.get(&id)
    }

    /// `getStatus`.
    fn status(&self, m: &DailyMission) -> i32 {
        match m.handler {
            Some(_) => self.entry(m.id).map_or(NOT_AVAILABLE, |e| e.status),
            None => NOT_AVAILABLE,
        }
    }

    /// `getProgress`: the level handler reports its level; no handler
    /// reports `NOT_AVAILABLE`'s client id, as Java writes it.
    fn progress(&self, m: &DailyMission) -> i32 {
        match m.handler {
            Some(MissionHandler::Level { min_level, .. }) => min_level,
            Some(_) => self.entry(m.id).map_or(0, |e| e.progress),
            None => NOT_AVAILABLE,
        }
    }

    fn recently_completed(&self, m: &DailyMission) -> bool {
        m.handler.is_some() && self.recent.contains(&(self.oid, m.id))
    }

    /// `isDisplayable`. Essence has no dual class.
    fn is_displayable(&self, m: &DailyMission) -> bool {
        if m.main_class_only && self.subclass_active {
            return false;
        }
        if m.dual_class_only {
            return false;
        }
        if !m.class_restriction.is_empty() && !m.class_restriction.contains(&self.class_id) {
            return false;
        }
        let status = self.status(m);
        if !m.displayed_when_not_available && status == NOT_AVAILABLE {
            return false;
        }
        !m.is_one_time || self.recently_completed(m) || status != COMPLETED
    }
}

fn with_who<R>(world: &World, oid: i32, f: impl FnOnce(&Who) -> R) -> Option<R> {
    let p = world.objects.get_component::<crate::model::Player>(&oid)?;
    let empty = DailyMissions::default();
    let entries = world
        .objects
        .get_component::<DailyMissions>(&oid)
        .unwrap_or(&empty);
    Some(f(&Who {
        oid,
        class_id: p.class_id,
        level: p.level,
        subclass_active: p.class_index != 0,
        entries,
        recent: &world.daily_mission_recent,
    }))
}

/// `ExOneDayReceiveRewardList(player, true)`; nothing when no mission
/// loaded (`DailyMissionData.isAvailable`).
pub(crate) fn reward_list_packet(world: &World, who: &Who) -> Option<Vec<u8>> {
    let data = &world.data.daily_missions;
    if !data.is_available() {
        return None;
    }
    let rows: Vec<MissionRow> = data
        .all()
        .iter()
        .filter(|m| who.is_displayable(m))
        .map(|m| {
            let status = who.status(m);
            MissionRow {
                id: m.id,
                status,
                progress: if m.level_param != -1 {
                    who.level
                } else if status == AVAILABLE {
                    0
                } else {
                    who.progress(m)
                },
                required: m.required_completions,
            }
        })
        .collect();
    let now = commons::util::now_millis();
    Some(server_packets::ex_one_day_receive_reward_list(
        remaining(now),
        who.class_id,
        ((now.div_euclid(MILLIS_PER_DAY) + 3).rem_euclid(7)) as i32,
        &rows,
    ))
}

/// `ExConnectedTimeAndGettableReward`: the displayable missions ready to
/// claim.
pub(crate) fn gettable_packet(world: &World, who: &Who) -> Option<Vec<u8>> {
    let data = &world.data.daily_missions;
    if !data.is_available() {
        return None;
    }
    let available = data
        .all()
        .iter()
        .filter(|m| who.is_displayable(m) && who.status(m) == AVAILABLE)
        .count();
    Some(server_packets::ex_connected_time_and_gettable_reward(
        available as i32,
    ))
}

/// The reset countdowns of `ExOneDayReceiveRewardList`, in seconds: the
/// next 06:30, the next Monday 06:30 and the next 1st of the month 06:30.
fn remaining(now: i64) -> (i32, i32, i32) {
    const AT: i64 = (6 * 3600 + 30 * 60) * 1000;
    let today = now.div_euclid(MILLIS_PER_DAY);
    let next_day = |from: i64, ok: &dyn Fn(i64) -> bool| -> i64 {
        (from..)
            .find(|&d| ok(d) && d * MILLIS_PER_DAY + AT > now)
            .map_or(now, |d| d * MILLIS_PER_DAY + AT)
    };
    let daily = next_day(today, &|_| true);
    let weekly = next_day(today, &|d| (d + 3).rem_euclid(7) == 0);
    let monthly = next_day(today, &|d| commons::util::civil_from_days(d).2 == 1);
    let secs = |at: i64| ((at - now) / 1000) as i32;
    (secs(daily), secs(weekly), secs(monthly))
}

/// Both mission packets, `EnterWorld`'s pair and `RequestOneDayRewardReceive`'s.
fn send_window(world: &World, oid: i32) {
    let packets = with_who(world, oid, |who| {
        (reward_list_packet(world, who), gettable_packet(world, who))
    });
    if let Some((list, gettable)) = packets {
        for p in [list, gettable].into_iter().flatten() {
            helpers::send_to_player(world, oid, p);
        }
    }
}

/// `ExOneDayReceiveRewardList(player, true)` on its own.
pub(crate) fn send_list(world: &World, oid: i32) {
    if let Some(p) = with_who(world, oid, |who| reward_list_packet(world, who)).flatten() {
        helpers::send_to_player(world, oid, p);
    }
}

/// `PlayerStat.addLevel`: the claimable count, and (after the level-up
/// burst) the list.
/// The count and the list together.
#[cfg(test)]
pub(crate) fn on_level_changed(world: &mut World, oid: i32) {
    on_level_changed_count(world, oid);
    send_list(world, oid);
}

/// `PlayerStat.addLevel`: the level missions that open, and the claimable count (`ExConnectedTimeAndGettableReward`).
pub(crate) fn on_level_changed_count(world: &mut World, oid: i32) {
    for m in missions(world) {
        if let Some(MissionHandler::Level {
            min_level,
            dual_class,
        }) = m.handler
            && helpers::level_of(world, oid).is_some_and(|l| l >= min_level)
            && !dual_class
        {
            let e = entry_mut(world, oid, m.id);
            if e.status == NOT_AVAILABLE {
                e.status = AVAILABLE;
            }
        }
    }
    let gettable = with_who(world, oid, |who| gettable_packet(world, who)).flatten();
    if let Some(p) = gettable {
        helpers::send_to_player(world, oid, p);
    }
}

fn missions(world: &World) -> Vec<DailyMission> {
    world.data.daily_missions.all().to_vec()
}

/// `getPlayerEntry(objectId, true)`.
fn entry_mut(world: &mut World, oid: i32, id: i32) -> &mut DailyMissionRow {
    if !world.objects.has_component::<DailyMissions>(&oid) {
        world.objects.add_components(&oid, DailyMissions::default());
    }
    world
        .objects
        .get_component_mut::<DailyMissions>(&oid)
        .expect("just added")
        .0
        .entry(id)
        .or_insert(new_entry(id))
}

/// `new DailyMissionPlayerEntry(objectId, rewardId)`.
fn new_entry(id: i32) -> DailyMissionRow {
    DailyMissionRow {
        reward_id: id,
        status: NOT_AVAILABLE,
        progress: 0,
        last_completed: 0,
    }
}

/// The counting handlers' `processPlayerProgress`: one more, and available
/// at the goal.
fn count_one(world: &mut World, oid: i32, m: &DailyMission) {
    let e = entry_mut(world, oid, m.id);
    if e.status == NOT_AVAILABLE {
        e.progress += 1;
        if e.progress >= m.required_completions {
            e.status = AVAILABLE;
        }
    }
}

/// `MonsterDailyMissionHandler.onAttackableKill`: `killer` is the acting
/// player. Party members within `AltPartyRange` and no more than five levels
/// under the monster count too; a solo killer is not level-checked.
pub(crate) fn on_kill(world: &mut World, killer: i32, npc_oid: i32, npc_id: i32) {
    if !world.objects.has_component::<crate::model::Player>(&killer) {
        return;
    }
    let monster_level = helpers::level_of(world, npc_oid).unwrap_or(0);
    let player_level = helpers::level_of(world, killer).unwrap_or(0);
    let raid_in_instance = world.data.npc_data.get(npc_id).is_some_and(|t| t.is_raid())
        && helpers::instance_of(world, npc_oid) > 0;
    for m in missions(world) {
        if m.handler == Some(MissionHandler::Boss) {
            if raid_in_instance {
                on_boss_kill(world, killer, npc_oid, &m);
            }
            continue;
        }
        let Some(MissionHandler::Monster {
            min_level,
            max_level,
            ids,
        }) = &m.handler
        else {
            continue;
        };
        if !ids.is_empty() && !ids.contains(&npc_id) {
            continue;
        }
        if *min_level > 0
            && (monster_level < *min_level
                || monster_level > *max_level
                || player_level - monster_level > 15)
        {
            continue;
        }
        match crate::game_loop::party::command_channel::party_id_of(world, killer) {
            Some(party) => {
                let range = f64::from(world.cfg.character.alt_party_range);
                for member in
                    crate::game_loop::party::command_channel::cc_or_party_members(world, party)
                {
                    if helpers::level_of(world, member).unwrap_or(0) >= monster_level - 5
                        && crate::geo::distance::within_3d(world, member, npc_oid, range)
                    {
                        count_one(world, member, &m);
                    }
                }
            }
            None => count_one(world, killer, &m),
        }
    }
}

/// `BossDailyMissionHandler.onAttackableKill`: a raid boss killed inside an
/// instance counts for the killer, or for every member of their command
/// channel (else party) within `AltPartyRange` of it — no level check.
fn on_boss_kill(world: &mut World, killer: i32, npc_oid: i32, m: &DailyMission) {
    match crate::game_loop::party::command_channel::party_id_of(world, killer) {
        Some(party) => {
            let range = f64::from(world.cfg.character.alt_party_range);
            for member in
                crate::game_loop::party::command_channel::cc_or_party_members(world, party)
            {
                if crate::geo::distance::within_3d(world, member, npc_oid, range) {
                    count_one(world, member, m);
                }
            }
        }
        None => count_one(world, killer, m),
    }
}

/// The level window the fishing, purge and siege handlers share.
fn level_in(world: &World, oid: i32, min_level: i32, max_level: i32) -> bool {
    let level = helpers::level_of(world, oid).unwrap_or(0);
    level >= min_level && level <= max_level
}

/// `FishingDailyMissionHandler.onPlayerFishing`: a won reel-in that spent
/// its bait, within the level window.
pub(crate) fn on_fishing(world: &mut World, oid: i32, win: bool) {
    for m in missions(world) {
        let Some(MissionHandler::Fishing {
            min_level,
            max_level,
        }) = m.handler
        else {
            continue;
        };
        if level_in(world, oid, min_level, max_level) && win {
            count_one(world, oid, &m);
        }
    }
}

/// `PurgeRewardDailyMissionHandler.onItemPurgeReward`: one count per
/// subjugation gacha reward, within the level window.
pub(crate) fn on_purge_reward(world: &mut World, oid: i32) {
    for m in missions(world) {
        let Some(MissionHandler::Purge {
            min_level,
            max_level,
        }) = m.handler
        else {
            continue;
        };
        if level_in(world, oid, min_level, max_level) {
            count_one(world, oid, &m);
        }
    }
}

/// `UseItemDailyMissionHandler.onItemUse`: the level window, then a
/// non-empty `itemIds` holding the used item.
pub(crate) fn on_item_use(world: &mut World, oid: i32, item_id: i32) {
    for m in missions(world) {
        let Some(MissionHandler::UseItem {
            min_level,
            max_level,
            ref item_ids,
        }) = m.handler
        else {
            continue;
        };
        if level_in(world, oid, min_level, max_level)
            && !item_ids.is_empty()
            && item_ids.contains(&item_id)
        {
            count_one(world, oid, &m);
        }
    }
}

/// `QuestDailyMissionHandler.onQuestComplete`: only a `DAILY` exit counts.
pub(crate) fn on_quest_complete(
    world: &mut World,
    oid: i32,
    kind: crate::game_loop::quests::QuestType,
) {
    if kind != crate::game_loop::quests::QuestType::Daily {
        return;
    }
    for m in missions(world) {
        if m.handler == Some(MissionHandler::Quest) {
            count_one(world, oid, &m);
        }
    }
}

/// `SiegeDailyMissionHandler.onSiegeStart`: the online members of each
/// attacker, then defender, clan within the level window are set
/// `AVAILABLE` outright — even an entry already `COMPLETED`.
pub(crate) fn on_castle_siege_start(world: &mut World, clan_ids: &[i32]) {
    for m in missions(world) {
        let Some(MissionHandler::Siege {
            min_level,
            max_level,
        }) = m.handler
        else {
            continue;
        };
        for &clan_id in clan_ids {
            for oid in crate::game_loop::clans::clan_skills::online_members(world, clan_id) {
                if level_in(world, oid, min_level, max_level) {
                    entry_mut(world, oid, m.id).status = AVAILABLE;
                }
            }
        }
    }
}

/// `OlympiadDailyMissionHandler.onOlympiadMatchResult`: the winner, and the
/// loser unless `winOnly`.
pub(crate) fn on_olympiad_result(world: &mut World, winner: Option<i32>, loser: Option<i32>) {
    for m in missions(world) {
        let Some(MissionHandler::Olympiad { win_only }) = m.handler else {
            continue;
        };
        if let Some(w) = winner {
            count_one(world, w, &m);
        }
        if !win_only && let Some(l) = loser {
            count_one(world, l, &m);
        }
    }
}

/// `EnchantHennaDailyMissionHandler.onPlayerHennaEnchant`: one count per
/// potential enchant. Its `minLevel`/`maxLevel` params are never read.
pub(crate) fn on_henna_enchant(world: &mut World, oid: i32) {
    for m in missions(world) {
        if m.handler == Some(MissionHandler::EnchantHenna) {
            count_one(world, oid, &m);
        }
    }
}

/// The `ON_PLAYER_LOGIN` handlers, run on the entering character's loaded
/// entries: `EnterWorld` raises the event before it sends the list.
/// `loginweekend` opens only on a Saturday, Sunday or Monday before 06:00
/// and in the first 30 minutes of an hour, as Java's test reads.
pub(crate) fn on_login(data: &crate::data::GameData, entries: &mut DailyMissions, now: i64) {
    let day = now.div_euclid(MILLIS_PER_DAY);
    let ms = now.rem_euclid(MILLIS_PER_DAY);
    // 0 = Sunday … 6 = Saturday.
    let weekday = (day + 4).rem_euclid(7);
    let (hour, minute) = (ms / 3_600_000, ms / 60_000 % 60);
    let weekend = matches!(weekday, 6 | 0 | 1) && hour < 6 && minute < 30;
    for m in data.daily_missions.all() {
        let open = match m.handler {
            Some(MissionHandler::LoginMonth) => true,
            Some(MissionHandler::LoginWeekend) => weekend,
            _ => continue,
        };
        let e = entries.0.entry(m.id).or_insert(new_entry(m.id));
        if e.status != COMPLETED && open {
            e.progress = 1;
            e.status = AVAILABLE;
        }
    }
}

/// `JoinClanDailyMissionHandler`, on joining or founding a clan: the first
/// time opens the reward; any later time marks it completed, reward or not.
pub(crate) fn on_clan_join(world: &mut World, oid: i32) {
    for m in missions(world) {
        if m.handler != Some(MissionHandler::JoinClan) {
            continue;
        }
        let e = entry_mut(world, oid, m.id);
        if e.progress == 1 {
            e.status = COMPLETED;
        } else {
            e.progress = 1;
            e.status = AVAILABLE;
        }
    }
}

/// The handlers' `isAvailable`. The counting and level handlers promote a
/// finished `NOT_AVAILABLE` entry here but still answer `false` this time.
fn is_available(world: &mut World, oid: i32, m: &DailyMission) -> bool {
    let level = helpers::level_of(world, oid).unwrap_or(0);
    let Some(e) = world
        .objects
        .get_component_mut::<DailyMissions>(&oid)
        .and_then(|d| d.0.get_mut(&m.id))
    else {
        return false;
    };
    let promote = match &m.handler {
        Some(
            MissionHandler::Monster { .. }
            | MissionHandler::Olympiad { .. }
            | MissionHandler::EnchantHenna
            | MissionHandler::Boss
            | MissionHandler::Fishing { .. }
            | MissionHandler::Purge { .. }
            | MissionHandler::Quest
            | MissionHandler::UseItem { .. },
        ) => e.progress >= m.required_completions,
        Some(MissionHandler::Level {
            min_level,
            dual_class,
        }) => level >= *min_level && !*dual_class,
        _ => return e.status == AVAILABLE,
    };
    match e.status {
        NOT_AVAILABLE => {
            if promote {
                e.status = AVAILABLE;
            }
            false
        }
        AVAILABLE => true,
        _ => false,
    }
}

/// `AbstractDailyMissionHandler.requestReward`.
fn request_reward(world: &mut World, client_id: u32, oid: i32, m: &DailyMission) {
    if !is_available(world, oid, m) {
        return;
    }
    give_rewards(world, client_id, oid, m);
    let e = entry_mut(world, oid, m.id);
    e.status = COMPLETED;
    e.last_completed = commons::util::now_millis();
    world.daily_mission_recent.insert((oid, m.id));
}

/// `giveRewards`: clan exp to the clan, mission points to the mission level
/// (both announced under the mission points' name), anything else as an
/// item.
fn give_rewards(world: &mut World, client_id: u32, oid: i32, m: &DailyMission) {
    for &(item_id, count) in &m.rewards {
        match item_id {
            CLAN_EXP => {
                if let Some(clan_id) = crate::game_loop::clans::clan_of(world, oid) {
                    crate::game_loop::clans::pledge_v3::add_exp(world, clan_id, oid, count as i32);
                    obtained_points(world, client_id, count);
                }
            }
            MISSION_LEVEL_POINTS => {
                mission_level::add_exp(world, oid, count as i32);
                mission_level::store(world, oid);
                obtained_points(world, client_id, count);
            }
            _ => {
                inventory::give_reward(world, client_id, oid, item_id, count);
            }
        }
    }
}

fn obtained_points(world: &World, client_id: u32, count: i64) {
    helpers::send_sm_to_client(
        world,
        client_id,
        sm_ids::YOU_HAVE_OBTAINED_S1_X_S2,
        &[
            SmParam::ItemName(MISSION_LEVEL_POINTS),
            SmParam::Long(i64::from(count as i32)),
        ],
    );
}

/// `RequestTodoList` (0xD0:0x120): `tab`, `showAllLevels`. Tab 9 is the
/// daily missions.
pub(crate) fn handle_todo_list(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(tab) = PacketReader::new(body).read_u8() else {
        return;
    };
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    if tab == 9 {
        let list = with_who(world, oid, |who| reward_list_packet(world, who)).flatten();
        if let Some(p) = list {
            helpers::send_to_player(world, oid, p);
        }
    }
}

/// `RequestOneDayRewardReceive` (0xD0:0x122): a mission id as a short.
pub(crate) fn handle_one_day_reward_receive(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(id) = PacketReader::new(body).read_i16() else {
        return;
    };
    let id = i32::from(id);
    if !crate::game_loop::client::flood::gate(
        world,
        client_id,
        crate::config::flood_protector::FloodAction::PlayerAction,
    ) {
        return;
    }
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    if has_reward_request(world, oid) {
        return;
    }
    let rewards: Vec<DailyMission> = world.data.daily_missions.by_id(id).cloned().collect();
    if rewards.is_empty() {
        return;
    }
    let until = world.tick + crate::scheduler::ms_to_ticks(300);
    world.objects.add_components(&oid, RewardRequest(until));
    for m in &rewards {
        if m.handler.is_some() && with_who(world, oid, |who| who.is_displayable(m)).unwrap_or(false)
        {
            request_reward(world, client_id, oid, m);
        }
    }
    send_window(world, oid);
}

/// `player.hasRequest(RewardRequest.class)`: held until its 300 ms run out.
pub(crate) fn has_reward_request(world: &World, oid: i32) -> bool {
    world
        .objects
        .get_component::<RewardRequest>(&oid)
        .is_some_and(|r| world.tick < r.0)
}

/// `DailyResetManager.resetDailyMissionRewards`: every mission with
/// `dailyReset` (the level handler excepted) drops its completed entries,
/// offline ones through the database, and forgets its recent completions.
///
/// Java's `duration` is read as a `MissionResetType` from a string, which
/// never matches, so every mission takes the daily branch.
pub(crate) fn reset(world: &mut World) {
    for m in missions(world) {
        if !m.daily_reset || matches!(m.handler, None | Some(MissionHandler::Level { .. })) {
            continue;
        }
        let _ = world
            .db
            .send(crate::db::DbCommand::ResetDailyMission { reward_id: m.id });
        let online: Vec<i32> = world.in_game_player_oids().collect();
        for oid in online {
            if let Some(d) = world.objects.get_component_mut::<DailyMissions>(&oid)
                && d.0.get(&m.id).is_some_and(|e| e.status == COMPLETED)
            {
                d.0.remove(&m.id);
            }
        }
        world.daily_mission_recent.retain(|&(_, id)| id != m.id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_countdowns_reach_the_next_0630s() {
        // 2026-11-03, a Tuesday, 05:00 UTC.
        let now = commons::util::days_from_civil(2026, 11, 3) * MILLIS_PER_DAY + 5 * 3_600_000;
        assert_eq!(
            remaining(now),
            (5400, 6 * 86_400 + 5400, 28 * 86_400 + 5400)
        );
        // Past 06:30 the daily one rolls to tomorrow.
        assert_eq!(remaining(now + 2 * 3_600_000).0, 86_400 - 1800);
    }
}

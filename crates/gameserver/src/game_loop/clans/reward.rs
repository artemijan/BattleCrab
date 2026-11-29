//! Essence's clan bonus (Java `ClanRewardType`, the clan-reward half of
//! `Clan` and `ClanMember`, and the `pledgebonus` packets).
//!
//! Members online add a minute to their roster entry each minute; a member
//! past `AltClanMembersTimeForBonus` counts toward the day's
//! `MAX_ONLINE_MEMBERS`. Kills add `HUNTING_POINTS`. The daily reset moves
//! both into `PREVIOUS_*`, and those decide the level a member may claim the
//! next day, once each.

use crate::data::clan_reward_data::ClanRewardType;
use crate::db::DbCommand;
use crate::game_loop::helpers::send_to_client;
use crate::model::Player;
use crate::model::components::player::{
    CLAIMED_CLAN_REWARDS, CLAN_DONATION_POINTS, PlayerVariables,
};
use crate::network::server_packets::{self, SmParam, sm_ids};
use crate::scheduler::{ScheduledTask, ms_to_ticks};
use crate::world::World;

const MAX_ONLINE_MEMBERS: &str = "MAX_ONLINE_MEMBERS";
const HUNTING_POINTS: &str = "HUNTING_POINTS";

/// `Player._onlineTimeUpdateTask`'s period.
const ONLINE_TIME_PERIOD_MS: i64 = 60_000;

/// `ClanRewardType.getAvailableBonus(clan)`: the level the clan's previous
/// count reached.
fn available(world: &World, clan_id: i32, kind: ClanRewardType) -> Option<i32> {
    let points = world
        .clans
        .get(&clan_id)?
        .vars
        .get_int(kind.previous_points_var());
    world
        .data
        .clan_rewards
        .available(kind, points)
        .map(|b| b.level)
}

/// `Clan(int clanId)`'s tail: a restored clan starts with its reachable
/// levels already announced.
pub(crate) fn init_announced_levels(world: &mut World) {
    let ids: Vec<i32> = world.clans.keys().copied().collect();
    for clan_id in ids {
        for kind in ClanRewardType::ALL {
            let level = available(world, clan_id, kind);
            if let Some(clan) = world.clans.get_mut(&clan_id) {
                clan.vars.last_reward_level[kind.client_id()] = level;
            }
        }
    }
}

/// Announce `kind`'s level if it rose past the last one announced.
fn announce_level(world: &mut World, clan_id: i32, kind: ClanRewardType) {
    let Some(level) = available(world, clan_id, kind) else {
        return;
    };
    let Some(clan) = world.clans.get_mut(&clan_id) else {
        return;
    };
    let last = &mut clan.vars.last_reward_level[kind.client_id()];
    if last.is_some_and(|l| l >= level) {
        return;
    }
    *last = Some(level);
    let message = match kind {
        ClanRewardType::MembersOnline => sm_ids::YOUR_CLAN_HAS_ACHIEVED_LOGIN_BONUS_LV_S1,
        ClanRewardType::HuntingMonsters => sm_ids::YOUR_CLAN_HAS_ACHIEVED_HUNTING_BONUS_LV_S1,
    };
    let pkt = server_packets::system_message_with(message, &[SmParam::Byte(level)]);
    super::broadcast_to_clan(world, clan_id, &pkt);
}

/// `Player.startOnlineTimeUpdateTask`, at login: a fresh sequence retires a
/// task left from an earlier session.
pub(crate) fn start_online_time_task(world: &mut World, object_id: i32) {
    let seq = world.next_reco_give_seq();
    if let Some(p) = world.objects.get_component_mut::<Player>(&object_id) {
        p.online_time_seq = seq;
    }
    world.scheduler.schedule(
        world.tick + ms_to_ticks(ONLINE_TIME_PERIOD_MS as u64),
        ScheduledTask::ClanOnlineTime { object_id, seq },
    );
}

/// `Player.updateOnlineTime`, every minute while online.
pub(crate) fn handle_online_time(world: &mut World, object_id: i32, seq: u64) {
    let Some(clan_id) = world
        .objects
        .get_component::<Player>(&object_id)
        .filter(|p| p.online_time_seq == seq)
        .map(|p| p.clan_id)
    else {
        return;
    };
    world.scheduler.schedule(
        world.tick + ms_to_ticks(ONLINE_TIME_PERIOD_MS as u64),
        ScheduledTask::ClanOnlineTime { object_id, seq },
    );
    if clan_id != 0 {
        add_member_online_time(world, clan_id, object_id);
    }
}

/// `Clan.addMemberOnlineTime`.
fn add_member_online_time(world: &mut World, clan_id: i32, object_id: i32) {
    let bonus_ms = world.cfg.character.alt_clan_members_time_for_bonus_ms;
    let Some(clan) = world.clans.get_mut(&clan_id) else {
        return;
    };
    if let Some(m) = clan.members.iter_mut().find(|m| m.char_id == object_id) {
        m.online_time_ms += ONLINE_TIME_PERIOD_MS;
        // Java's own 30 minutes, not the config's.
        if m.online_time_ms == 30 * 60 * 1000 {
            let pkt =
                server_packets::pledge_show_member_list_update(m, m.online_status(true, bonus_ms));
            super::broadcast_to_clan(world, clan_id, &pkt);
        }
    }
    announce_level(world, clan_id, ClanRewardType::MembersOnline);
    let Some(clan) = world.clans.get_mut(&clan_id) else {
        return;
    };
    let current = clan
        .members
        .iter()
        .filter(|m| m.online_time_ms > bonus_ms)
        .count() as i32;
    if clan.vars.get_int(MAX_ONLINE_MEMBERS) < current {
        clan.vars.set(MAX_ONLINE_MEMBERS, current);
    }
}

/// `Clan.addHuntingPoints`: a kill's exp, after the vitality bonus when the
/// kill uses it, at one point per 2960.
pub(crate) fn add_hunting_points(world: &mut World, player_oid: i32, exp: f64) {
    let Some(clan_id) = world
        .objects
        .get_component::<Player>(&player_oid)
        .map(|p| p.clan_id)
        .filter(|&id| id != 0)
    else {
        return;
    };
    let points = (exp as i32) / 2960;
    if points <= 0 {
        return;
    }
    let Some(clan) = world.clans.get_mut(&clan_id) else {
        return;
    };
    let total = clan.vars.get_int(HUNTING_POINTS).wrapping_add(points);
    clan.vars.set(HUNTING_POINTS, total);
    // The level reads yesterday's points, so a kill only re-announces it.
    announce_level(world, clan_id, ClanRewardType::HuntingMonsters);
}

/// `Clan.resetClanBonus` for every clan, from the daily reset.
pub(crate) fn reset_clan_bonus(world: &mut World) {
    let ids: Vec<i32> = world.clans.keys().copied().collect();
    for clan_id in ids {
        let Some(clan) = world.clans.get_mut(&clan_id) else {
            continue;
        };
        let max_online = clan.vars.get_int(MAX_ONLINE_MEMBERS);
        let hunting = clan.vars.get_int(HUNTING_POINTS);
        clan.vars.set(
            ClanRewardType::MembersOnline.previous_points_var(),
            max_online,
        );
        clan.vars.set(
            ClanRewardType::HuntingMonsters.previous_points_var(),
            hunting,
        );
        // `ClanMember.resetBonus`. `MAX_ONLINE_MEMBERS` stays.
        let mut members = Vec::with_capacity(clan.members.len());
        for m in &mut clan.members {
            m.online_time_ms = 0;
            members.push(m.char_id);
        }
        clan.vars.remove(HUNTING_POINTS);
        for char_id in members {
            set_claimed_mask(world, char_id, 0);
        }
        store_variables(world, clan_id);
        super::broadcast_to_clan(
            world,
            clan_id,
            &server_packets::ex_pledge_activity_mark_reset(),
        );
    }
}

/// `ClanMember.getVariables().set(CLAIMED_CLAN_REWARDS, …)`: the live
/// player's variables, or the stored row for one offline.
fn set_claimed_mask(world: &mut World, char_id: i32, mask: i32) {
    if let Some(vars) = world.objects.get_component_mut::<PlayerVariables>(&char_id) {
        vars.set(CLAIMED_CLAN_REWARDS, mask);
    } else {
        let _ = world.db.send(DbCommand::StoreCharVar {
            char_id,
            var: CLAIMED_CLAN_REWARDS.to_string(),
            value: mask.to_string(),
        });
    }
}

/// `ClanMember.isRewardClaimed` — every type counts as claimed until the
/// first daily reset writes the mask.
fn is_claimed(world: &World, player_oid: i32, kind: ClanRewardType) -> bool {
    let mask = world
        .objects
        .get_component::<PlayerVariables>(&player_oid)
        .map_or(ClanRewardType::default_mask(), |v| {
            v.get_int(CLAIMED_CLAN_REWARDS, ClanRewardType::default_mask())
        });
    mask & kind.mask() == kind.mask()
}

/// `Clan.canClaimBonusReward`.
fn can_claim(world: &World, clan_id: i32, player_oid: i32, kind: ClanRewardType) -> bool {
    world
        .clans
        .get(&clan_id)
        .is_some_and(|c| c.member(player_oid).is_some())
        && available(world, clan_id, kind).is_some()
        && !is_claimed(world, player_oid, kind)
}

/// `ClanVariables.storeMe` for one clan, when it changed.
fn store_variables(world: &mut World, clan_id: i32) {
    let Some(clan) = world.clans.get_mut(&clan_id) else {
        return;
    };
    if !clan.vars.dirty {
        return;
    }
    clan.vars.dirty = false;
    let mut values: Vec<(String, String)> = clan
        .vars
        .values
        .iter()
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    values.sort();
    let _ = world
        .db
        .send(DbCommand::StoreClanVariables { clan_id, values });
}

/// Every changed clan's variables: Java's per-clan
/// `ClanVariablesStoreInterval` task, and `ClanTable.shutdown`.
pub(crate) fn store_all_variables(world: &mut World) {
    let ids: Vec<i32> = world.clans.keys().copied().collect();
    for clan_id in ids {
        store_variables(world, clan_id);
    }
}

/// Arm the periodic clan variable store; off at an interval of 0.
pub(crate) fn schedule_variable_store(world: &mut World) {
    let minutes = world.cfg.general.clan_variables_store_interval_minutes;
    if minutes > 0 {
        world.scheduler.schedule(
            world.tick + ms_to_ticks(minutes as u64 * 60_000),
            ScheduledTask::StoreClanVariables,
        );
    }
}

/// The periodic store firing.
pub(crate) fn handle_variable_store(world: &mut World) {
    store_all_variables(world);
    schedule_variable_store(world);
}

/// `RequestPledgeBonusOpen`: the bonus window, then the donation info.
pub(crate) fn handle_bonus_open(world: &mut World, client_id: u32) {
    let Some(player_oid) = world.player_oid(client_id) else {
        return;
    };
    let Some((clan_id, ..)) = super::clan_membership(world, player_oid) else {
        return;
    };
    if let Some(pkt) = bonus_open(world, clan_id, player_oid) {
        send_to_client(world, client_id, pkt);
    }
    let (points, join_expiry) =
        world
            .objects
            .get_component::<Player>(&player_oid)
            .map_or((3, 0), |p| {
                let points = world
                    .objects
                    .get_component::<PlayerVariables>(&player_oid)
                    .map_or(3, |v| v.get_int(CLAN_DONATION_POINTS, 3));
                (points, p.clan_join_expiry_time)
            });
    let joined = join_expiry - i64::from(world.cfg.character.alt_clan_join_mins) * 60_000;
    let accepted = joined + 86_400_000 < commons::util::now_millis();
    send_to_client(
        world,
        client_id,
        server_packets::ex_pledge_donation_info(points, accepted),
    );
}

/// `ExPledgeBonusOpen`; `None` where Java writes nothing (a type with no
/// levels, or a top level without a skill).
fn bonus_open(world: &World, clan_id: i32, player_oid: i32) -> Option<Vec<u8>> {
    let clan = world.clans.get(&clan_id)?;
    let line = |kind: ClanRewardType, current_var: &str| {
        let highest = world.data.clan_rewards.highest(kind)?;
        let (skill_id, _) = highest.skill?;
        Some(server_packets::PledgeBonusLine {
            highest_required: highest.required_amount,
            current: clan.vars.get_int(current_var),
            highest_skill_id: skill_id,
            level: available(world, clan_id, kind),
            can_claim: can_claim(world, clan_id, player_oid, kind),
        })
    };
    let online = line(ClanRewardType::MembersOnline, MAX_ONLINE_MEMBERS)?;
    let hunting = line(ClanRewardType::HuntingMonsters, HUNTING_POINTS)?;
    Some(server_packets::ex_pledge_bonus_open(&online, &hunting))
}

/// `RequestPledgeBonusRewardList`: every level's skill id, by level.
pub(crate) fn handle_bonus_reward_list(world: &mut World, client_id: u32) {
    let Some(player_oid) = world.player_oid(client_id) else {
        return;
    };
    if super::clan_membership(world, player_oid).is_none() {
        return;
    }
    let ids = |kind: ClanRewardType| {
        let mut bonuses: Vec<_> = world.data.clan_rewards.bonuses(kind).iter().collect();
        bonuses.sort_by_key(|b| b.level);
        bonuses
            .into_iter()
            .map(|b| b.skill.map_or(0, |(id, _)| id))
            .collect::<Vec<i32>>()
    };
    let pkt = server_packets::ex_pledge_bonus_list(
        &ids(ClanRewardType::MembersOnline),
        &ids(ClanRewardType::HuntingMonsters),
    );
    send_to_client(world, client_id, pkt);
}

/// `RequestPledgeBonusReward`: the claimed level's skill lands on the
/// member, and the type is marked claimed until the next reset.
pub(crate) fn handle_bonus_reward(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(raw) = commons::network::PacketReader::new(body).read_u8() else {
        return;
    };
    let Some(player_oid) = world.player_oid(client_id) else {
        return;
    };
    let Some((clan_id, ..)) = super::clan_membership(world, player_oid) else {
        return;
    };
    // Java lets 2 past its range check and then throws indexing `values()`.
    let Some(&kind) = ClanRewardType::ALL
        .get(raw as i8 as usize)
        .filter(|_| raw as i8 >= 0)
    else {
        return;
    };
    if !can_claim(world, clan_id, player_oid, kind) {
        return;
    }
    let points = world
        .clans
        .get(&clan_id)
        .map_or(0, |c| c.vars.get_int(kind.previous_points_var()));
    let Some(bonus) = world.data.clan_rewards.available(kind, points).cloned() else {
        tracing::warn!("{player_oid} attempting to claim a reward clan {clan_id} doesn't have");
        return;
    };
    if let Some((id, level)) = bonus.skill
        && let Some(skill) = crate::game_loop::skills::skill_by_id(world, id, level)
    {
        crate::game_loop::skills::cast::activate_skill(world, player_oid, &[player_oid], &skill);
    }
    let mask = world
        .objects
        .get_component::<PlayerVariables>(&player_oid)
        .map_or(ClanRewardType::default_mask(), |v| {
            v.get_int(CLAIMED_CLAN_REWARDS, ClanRewardType::default_mask())
        });
    set_claimed_mask(world, player_oid, mask | kind.mask());
}

use crate::game_loop::helpers;
use crate::game_loop::time::{MILLIS_PER_DAY, MILLIS_PER_HOUR, MILLIS_PER_MINUTE};
use crate::game_loop::world::World;
use commons::network::PacketReader;
use commons::number::ToNumber;
use data::daily_mission_data::{DailyMission, MissionHandler};
use data::model::Player;
use data::model::components::player::{
    DailyMissionEntries, MissionEntry, MissionStatus, PlayerVariables,
};
use db::DbCommand;
use network::server_packets::{self, SmParam, sm_ids};

pub const DAILY_MISSION_COUNT: &str = "DAILY_MISSION_COUNT";
pub const DAILY_MISSION_ONE_TIME: &str = "DAILY_MISSION_ONE_TIME";

const CLAN_REPUTATION: i32 = -200;
const FAME: i32 = -300;

fn is_dual_class_active(world: &World, oid: i32) -> bool {
    world.comp_is::<Player>(oid, Player::is_dual_class_active)
}

pub(crate) fn entry(world: &World, oid: i32, id: i32) -> Option<MissionEntry> {
    let entries = world.comp_opt::<DailyMissionEntries>(oid)?;
    entries.0.get(&id).copied()
}

fn one_time_claimed(world: &World, oid: i32) -> Vec<i32> {
    world.comp_or(oid, Vec::new(), |v: &PlayerVariables| {
        v.get_int_list(DAILY_MISSION_ONE_TIME)
    })
}

fn status(world: &World, oid: i32, m: &DailyMission) -> MissionStatus {
    if m.handler == MissionHandler::None {
        return MissionStatus::NotAvailable;
    }
    entry(world, oid, m.id).map_or(MissionStatus::NotAvailable, |e| e.status)
}

/// Without a handler the answer is 2, the client's id for "not available".
fn progress(world: &World, oid: i32, m: &DailyMission) -> i32 {
    match m.handler {
        MissionHandler::Level => m.min_level,
        MissionHandler::None => MissionStatus::NotAvailable.client_id(),
        _ => entry(world, oid, m.id).map_or(0, |e| e.progress),
    }
}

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

fn level_reached(world: &World, oid: i32, m: &DailyMission) -> bool {
    let level = helpers::level_of(world, oid).unwrap_or(0);
    level >= m.min_level && is_dual_class_active(world, oid) == m.is_dual_class_only
}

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

pub(crate) fn handle_info(world: &mut World, client_id: u32) {
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    send_displayable_info(world, oid);
    send_reward_count(world, oid);
}

pub(crate) fn send_to_new_member(world: &World, oid: i32) {
    send_reward_count(world, oid);
    send_displayable_info(world, oid);
}

fn give_rewards(world: &mut World, oid: i32, m: &DailyMission) {
    for &(item_id, count) in &m.rewards {
        match item_id {
            CLAN_REPUTATION => {
                let clan_id = world
                    .objects
                    .get_component::<Player>(&oid)
                    .map_or(0, |p| p.clan_id);
                super::add_clan_reputation(world, clan_id, count.to_i32());
                helpers::send_sm_to_player(
                    world,
                    oid,
                    sm_ids::YOU_EARNED_S1_CLAN_REPUTATION_POINTS_FOR_YOUR_CLAN,
                    &[SmParam::Long(i64::from(count.to_i32()))],
                );
            }
            FAME => {
                crate::game_loop::siege::set_fame_clamped(world, oid, |f| {
                    f.saturating_add(count.to_i32())
                });
                helpers::send_sm_to_player(
                    world,
                    oid,
                    sm_ids::YOU_ACQUIRED_S1_INDIVIDUAL_FAME,
                    &[SmParam::Long(i64::from(count.to_i32()))],
                );
                crate::game_loop::character::player_info::broadcast_user_info(world, oid);
            }
            _ => {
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
                        world, oid, &changes,
                    );
                }
            }
        }
    }
}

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

pub(crate) fn handle_reward(world: &mut World, client_id: u32, body: &[u8]) {
    use data::model::components::social::RewardRequest;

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
    // A second claim within 300 ms is dropped, whatever the first one found;
    // the client can see this.
    if world
        .objects
        .get_component::<RewardRequest>(&oid)
        .is_some_and(|r| world.tick < r.until_tick)
    {
        return;
    }
    let until_tick = world.tick + data::model::ticks::ms_to_ticks(300);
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

pub(crate) fn on_level_changed(world: &mut World, oid: i32) {
    let in_clan = world
        .objects
        .get_component::<Player>(&oid)
        .is_some_and(|p| p.clan_id != 0);
    if !in_clan {
        // The reward count is sent even to a player with no clan.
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

pub(crate) fn on_attackable_kill(world: &mut World, killer: i32, npc_oid: i32) {
    if world.objects.get_component::<Player>(&killer).is_none() {
        return;
    }
    let is_raid = crate::game_loop::npc::npc_id_of(world, npc_oid)
        .and_then(|id| world.data.npc_data.get(id))
        .is_some_and(data::npc_data::NpcTemplate::is_raid);
    if !is_raid || helpers::instance_of(world, npc_oid) <= 0 {
        return;
    }
    let missions = missions_of(world, MissionHandler::Boss);
    if missions.is_empty() {
        return;
    }
    let party = world
        .objects
        .get_component::<data::model::components::social::PartyRef>(&killer)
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

pub(crate) fn on_fishing(world: &mut World, oid: i32, win: bool) {
    for m in &missions_of(world, MissionHandler::Fishing) {
        if level_in(world, oid, m) && win {
            count_one(world, oid, m);
        }
    }
}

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

pub(crate) fn on_ceremony_result(world: &mut World, oid: i32) {
    for m in &missions_of(world, MissionHandler::CeremonyOfChaos) {
        count_one(world, oid, m);
    }
}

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

/// The entry is opened even when already completed.
pub(crate) fn on_siege_start(world: &mut World, castle_id: i32) {
    use data::model::siege::SiegeClanType;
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

/// Saturday, Sunday, or Monday before the 06:30 reset (UTC).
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

//! Java `MissionLevelPlayerDataHolder`: the season's mission level, kept in
//! the `MISSION_LEVEL_PROGRESS_<season>` player variable and parsed once per
//! session into [`MissionLevelProgress`]; and the mission level window
//! (`RequestMissionRewardList`, `RequestMissionLevelReceiveReward`,
//! `RequestMissionLevelJumpLevel` → `ExMissionLevelRewardList`).

use crate::game_loop::character::{daily_missions, inventory};
use crate::game_loop::helpers;
use crate::model::components::player::{MissionLevelProgress, PlayerVariables};
use crate::network::server_packets::{self, sm_ids};
use crate::world::World;
use commons::network::PacketReader;

/// `PlayerVariables.MISSION_LEVEL_PROGRESS`.
const MISSION_LEVEL_PROGRESS: &str = "MISSION_LEVEL_PROGRESS_";

fn variable(world: &World) -> String {
    format!(
        "{MISSION_LEVEL_PROGRESS}{}",
        world.data.mission_level.current_season()
    )
}

/// `new MissionLevelPlayerDataHolder(variable)`. A stored bonus flag is
/// dropped when the season pays the bonus per level; a stored bonus list
/// sets it when it does not.
fn parse(world: &World, raw: &str) -> MissionLevelProgress {
    let by_level_up = world
        .data
        .mission_level
        .current()
        .is_some_and(|s| s.bonus_reward_by_level_up);
    let mut p = MissionLevelProgress::default();
    for data in raw.split(';').filter(|d| !d.is_empty()) {
        let mut values = data.split(':');
        let key = values.next().unwrap_or("");
        let value = values.next().unwrap_or("");
        let list = || -> Vec<i32> {
            value
                .split(',')
                .filter(|s| !s.is_empty())
                .filter_map(|s| s.parse().ok())
                .collect()
        };
        match key {
            "CurrentLevel" => p.level = value.parse().unwrap_or(0),
            "LevelXP" => p.exp = value.parse().unwrap_or(0),
            "SpecialReward" => p.special_reward = value.eq_ignore_ascii_case("true"),
            "BonusReward" => {
                p.bonus_reward = value.eq_ignore_ascii_case("true") && !by_level_up;
            }
            "ListOfNormalRewards" => p.normal_rewards.extend(list()),
            "ListOfKeyRewards" => p.key_rewards.extend(list()),
            "ListOfBonusRewards" => {
                p.bonus_rewards.extend(list());
                if !p.bonus_reward && !p.bonus_rewards.is_empty() && !by_level_up {
                    p.bonus_reward = true;
                }
            }
            _ => {}
        }
    }
    p
}

/// `getStringFromList`: comma-joined, stopping at the first value whose last
/// occurrence is the list's tail, so a repeated tail value cuts it short.
fn join(list: &[i32]) -> String {
    let mut out = String::new();
    for &value in list {
        out.push_str(&value.to_string());
        if list.iter().rposition(|&v| v == value) == Some(list.len() - 1) {
            break;
        }
        out.push(',');
    }
    out
}

/// `getVariablesFromInfo`.
fn serialize(p: &MissionLevelProgress) -> String {
    format!(
        "CurrentLevel:{};LevelXP:{};ListOfNormalRewards:{};ListOfKeyRewards:{};SpecialReward:{};BonusReward:{};ListOfBonusRewards:{};",
        p.level,
        p.exp,
        join(&p.normal_rewards),
        join(&p.key_rewards),
        p.special_reward,
        p.bonus_reward,
        join(&p.bonus_rewards),
    )
}

/// `Player.getMissionLevelProgress()`'s first call, from `EnterWorld`: the
/// stored variable, or a fresh holder written straight back.
pub(crate) fn on_enter_world(world: &mut World, oid: i32) {
    let key = variable(world);
    let stored = world
        .objects
        .get_component::<PlayerVariables>(&oid)
        .and_then(|v| v.0.get(&key).cloned());
    let progress = match stored {
        Some(raw) => parse(world, &raw),
        None => {
            let fresh = MissionLevelProgress::default();
            helpers::set_player_var(world, oid, &key, serialize(&fresh));
            fresh
        }
    };
    world.objects.add_components(&oid, progress);
}

/// `storeInfoInVariable`.
pub(crate) fn store(world: &mut World, oid: i32) {
    let Some(raw) = world
        .objects
        .get_component::<MissionLevelProgress>(&oid)
        .map(serialize)
    else {
        return;
    };
    let key = variable(world);
    helpers::set_player_var(world, oid, &key, raw);
}

/// `calculateEXP`: level up while the gain covers the next level's row. At
/// the cap, or once the next row is missing (Java's caught NPE), the rest is
/// dropped.
pub(crate) fn add_exp(world: &mut World, oid: i32, exp: i32) {
    let Some(season) = world.data.mission_level.current() else {
        return;
    };
    let Some(p) = world
        .objects
        .get_component_mut::<MissionLevelProgress>(&oid)
    else {
        return;
    };
    if p.level >= season.max_level {
        return;
    }
    let mut give = exp;
    while let Some(need) = season.xp_for(p.level + 1) {
        let take = need - (p.exp + give);
        if take <= 0 {
            give = take.abs();
            p.level += 1;
            p.exp = 0;
        } else {
            p.exp += give;
            break;
        }
    }
}

/// The season's reward levels in Java's `HashMap` key order.
fn levels(map: &std::collections::HashMap<i32, (i32, i64)>) -> Vec<i32> {
    crate::data::pet_data::java_hash_order(map.keys().copied().collect())
}

/// `ExMissionLevelRewardList(player)`; `None` with no season (Java's NPE).
pub(crate) fn reward_list_packet(world: &World, oid: i32) -> Option<Vec<u8>> {
    let data = &world.data.mission_level;
    let season = data.current()?;
    let p = world.objects.get_component::<MissionLevelProgress>(&oid)?;
    let tag = data.current_season().to_string();
    let year = tag.get(0..4)?.parse().ok()?;
    let month = tag.get(4..6)?.parse().ok()?;
    let max_normal = season.bonus_level;
    let (max, level) = (season.max_level, p.level);
    let by_level_up = season.bonus_reward_is_available && season.bonus_reward_by_level_up;
    let open_bonus = || (max_normal..=max).find(|&l| l <= level && !p.bonus_rewards.contains(&l));

    let rows: Vec<(i32, i32, i32)> = if level == 0 {
        vec![(3, -1, 0)]
    } else {
        let mut rows = Vec::new();
        for l in levels(&season.normal_rewards) {
            if l <= level {
                rows.push((1, l, if p.normal_rewards.contains(&l) { 2 } else { 1 }));
            }
        }
        for l in levels(&season.key_rewards) {
            if l <= level {
                rows.push((2, l, if p.key_rewards.contains(&l) { 2 } else { 1 }));
            }
        }
        if season.bonus_reward_by_level_up
            && p.special_reward
            && season.bonus_reward_is_available
            && max_normal <= level
        {
            rows.push((3, open_bonus().unwrap_or(max), 2));
        } else if p.special_reward && season.bonus_reward_is_available && max_normal <= level {
            rows.push((3, max, 2));
        } else if max_normal <= level {
            rows.push((3, max, i32::from(!p.special_reward)));
        }
        rows
    };

    // `getAvailableRewards`.
    let mut available = season
        .normal_rewards
        .keys()
        .filter(|l| **l <= level && !p.normal_rewards.contains(l))
        .count() as i32
        + season
            .key_rewards
            .keys()
            .filter(|l| **l <= level && !p.key_rewards.contains(l))
            .count() as i32;
    if by_level_up && p.special_reward {
        available += i32::from(open_bonus().is_some());
    } else if (by_level_up && level >= max_normal)
        || (season.bonus_reward_is_available && level >= max && !p.bonus_reward && p.special_reward)
        || (level >= max && !p.bonus_reward)
    {
        available += 1;
    }

    let extra_available = if by_level_up {
        open_bonus().is_some()
    } else {
        season.bonus_reward_is_available && p.special_reward && !p.bonus_reward
    };
    // `getPercent`: the exp over the *current* level's row.
    let percent = if level >= max {
        100
    } else {
        (f64::from(p.exp) / f64::from(season.xp_for(level)?) * 100.0) as i32
    };
    Some(server_packets::ex_mission_level_reward_list(
        &rows,
        &server_packets::MissionLevelInfo {
            level,
            percent,
            year,
            month,
            available,
            extra_available,
        },
    ))
}

fn send_reward_list(world: &World, oid: i32) {
    if let Some(p) = reward_list_packet(world, oid) {
        helpers::send_to_player(world, oid, p);
    }
}

/// `RequestMissionRewardList` (0xD0:0x239).
pub(crate) fn handle_reward_list(world: &mut World, client_id: u32) {
    if let Some(oid) = world.player_oid(client_id) {
        send_reward_list(world, oid);
    }
}

/// `RequestMissionLevelReceiveReward` (0xD0:0x23A): `level`, `rewardType`
/// (1 normal, 2 key, 3 special, 4 bonus). Each needs the level reached and
/// the reward not yet taken; the bonus also needs the special one. A
/// season paying the bonus per level hands out the lowest open bonus level,
/// whatever level was asked. Any other type only answers the list.
pub(crate) fn handle_receive_reward(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = PacketReader::new(body);
    let (Some(level), Some(kind)) = (r.read_i32(), r.read_i32()) else {
        return;
    };
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    if daily_missions::has_reward_request(world, oid) {
        return;
    }
    let Some(season) = world.data.mission_level.current().cloned() else {
        return;
    };
    let Some(p) = world
        .objects
        .get_component::<MissionLevelProgress>(&oid)
        .cloned()
    else {
        return;
    };
    let reached = p.level >= level;
    let reward = match kind {
        1 | 2 => {
            let (map, taken) = if kind == 1 {
                (&season.normal_rewards, &p.normal_rewards)
            } else {
                (&season.key_rewards, &p.key_rewards)
            };
            match map.get(&level) {
                Some(&reward) if !taken.contains(&level) && reached => Some(reward),
                _ => return,
            }
        }
        3 => match season.special_reward {
            Some(reward) if !p.special_reward && reached => Some(reward),
            _ => return,
        },
        4 => {
            let Some(reward) = season.bonus_reward else {
                return;
            };
            if !season.bonus_reward_is_available || !p.special_reward || p.bonus_reward || !reached
            {
                return;
            }
            if season.bonus_reward_by_level_up
                && !(season.bonus_level..=season.max_level)
                    .any(|l| l <= p.level && !p.bonus_rewards.contains(&l))
            {
                return;
            }
            Some(reward)
        }
        _ => None,
    };
    let until = world.tick + crate::scheduler::ms_to_ticks(300);
    world
        .objects
        .add_components(&oid, daily_missions::RewardRequest(until));
    if let Some((item_id, count)) = reward {
        inventory::give_reward(world, client_id, oid, item_id, count);
        if let Some(p) = world
            .objects
            .get_component_mut::<MissionLevelProgress>(&oid)
        {
            match kind {
                1 => p.normal_rewards.push(level),
                2 => p.key_rewards.push(level),
                3 => p.special_reward = true,
                _ if season.bonus_reward_by_level_up => {
                    let open = (season.bonus_level..=season.max_level)
                        .find(|&l| l <= p.level && !p.bonus_rewards.contains(&l));
                    p.bonus_rewards.extend(open);
                }
                _ => p.bonus_reward = true,
            }
        }
        store(world, oid);
    }
    send_reward_list(world, oid);
}

/// `RequestMissionLevelJumpLevel` (0xD0:0x23B): 1000 L-Coins, silently
/// taken, set the level to 30 (Java's literal, not the season's cap) and
/// keep the exp. The answer is the daily mission list.
pub(crate) fn handle_jump_level(world: &mut World, client_id: u32) {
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
    if inventory::destroy_item_by_item_id(
        world,
        client_id,
        oid,
        crate::data::item_data::LCOIN_ID,
        1000,
        false,
    ) {
        if let Some(p) = world
            .objects
            .get_component_mut::<MissionLevelProgress>(&oid)
        {
            p.level = 30;
        }
        store(world, oid);
        daily_missions::send_list(world, oid);
    } else {
        helpers::send_sm_bare_to_client(
            world,
            client_id,
            sm_ids::YOU_DO_NOT_HAVE_ENOUGH_L2_COINS_ADD_MORE_L2_COINS_AND_TRY_AGAIN,
        );
        helpers::send_action_failed(world, client_id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_join_stops_at_the_tails_last_copy() {
        assert_eq!(join(&[]), "");
        assert_eq!(join(&[1, 2, 3]), "1,2,3");
        // Java's `lastIndexOf` quirk: the first copy of the tail value ends it.
        assert_eq!(join(&[3, 1, 3]), "3");
    }

    #[test]
    fn serialize_matches_javas_layout() {
        let p = MissionLevelProgress {
            level: 4,
            exp: 12,
            normal_rewards: vec![1, 2],
            key_rewards: vec![4],
            special_reward: false,
            bonus_reward: true,
            bonus_rewards: Vec::new(),
        };
        assert_eq!(
            serialize(&p),
            "CurrentLevel:4;LevelXP:12;ListOfNormalRewards:1,2;ListOfKeyRewards:4;SpecialReward:false;BonusReward:true;ListOfBonusRewards:;"
        );
    }
}

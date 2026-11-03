//! Java `MissionLevelPlayerDataHolder`: the season's mission level, kept in
//! the `MISSION_LEVEL_PROGRESS_<season>` player variable and parsed once per
//! session into [`MissionLevelProgress`].

use crate::game_loop::helpers;
use crate::model::components::player::{MissionLevelProgress, PlayerVariables};
use crate::world::World;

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

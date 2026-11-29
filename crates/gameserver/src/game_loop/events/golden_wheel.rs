//! Port of `PaybackManager` and the `events/GoldenWheel` script that feeds
//! it: coins spent in the event's multisell count toward a ladder of
//! rewards, each claimed once from the payback window.
//!
//! The script loads `rewards.xml` only when the event is current at boot;
//! the client packets reach the manager whatever the dates.
//!
//! Java quirks kept:
//! - Outside the event (nothing loaded) both requests throw and do nothing:
//!   the list on the missing level-message table, the claim on the missing
//!   progress.
//! - The spent count is read back through `getInt`, so it wraps past
//!   `i32::MAX`.
//! - A reward row's chance is rolled as `Rnd.get(100) <= chance`, so 0
//!   still hits one time in a hundred.
//! - A claim index past the progress list (or 0) throws and answers nothing;
//!   an index inside it with no reward row answers a failure.
//! - A purchase counts its coins only once even if the entry lists the coin
//!   twice.
//! - Progress saved under an earlier reward table keeps its old length; a
//!   longer table then fails its list and claims past the end.
//!
//! - The level message is picked by the player's language (`en` without
//!   one): the script registers `ru` and `en` strings, and any other language
//!   finds no table, so the lookup throws and nothing is sent.
//!
//! Not kept:
//! - `reloadRewards` is only reachable from an admin command the port lacks.

use std::collections::{BTreeMap, HashMap};

use quick_xml::events::Event;

use crate::data::xml;
use crate::game_loop::helpers;
use crate::network::server_packets::{self as sp, sm_ids};
use crate::world::World;

const SCRIPT: &str = "GoldenWheel";
const REWARDS_FILE: &str = "data/scripts/events/GoldenWheel/rewards.xml";
/// `GOLDEN_WHEEL_VAR`.
pub(crate) const PROGRESS_VAR: &str = "GOLDEN_WHEEL_VAR";
/// `addLocalString`'s `minLevel`/`maxLevel` by language.
const LEVEL_MSGS: [(&str, &str, &str); 2] = [
    (
        "ru",
        "Ваш уровень слишком низкий для участия в этом событии",
        "Ваш уровень слишком большой для участия в этом событии",
    ),
    (
        "en",
        "Your level so low for be participant in this event",
        "Your level so high for be participant in this event",
    ),
];

/// An `ItemChanceHolder` of a payback row.
#[derive(Debug, Clone, PartialEq)]
pub struct PaybackItem {
    pub item_id: i32,
    pub count: i64,
    pub chance: f64,
    pub enchant: i32,
}

/// `PaybackManagerHolder`.
#[derive(Debug, Clone, PartialEq)]
pub struct PaybackRewards {
    pub count: i64,
    pub items: Vec<PaybackItem>,
}

/// A player's `_playerProgress` entry.
#[derive(Debug, Clone, PartialEq)]
pub struct Progress {
    /// `MISSION_PROGRESS`: 1 for a claimed row, by row id - 1.
    pub missions: Vec<i32>,
    /// `CONSUMED_COINS`.
    pub consumed: i64,
}

/// `PaybackManager`.
#[derive(Debug, Default)]
pub struct GoldenWheel {
    /// The script loaded its rewards (in period at boot); the language
    /// strings come with them.
    pub loaded: bool,
    pub coin_id: i32,
    pub min_level: i32,
    pub max_level: i32,
    pub multisells: Vec<i64>,
    pub end_time: i64,
    /// By row id; Java's `ConcurrentHashMap` of small ints walks in id order.
    pub rewards: BTreeMap<i32, PaybackRewards>,
    pub progress: HashMap<i32, Progress>,
}

/// The constructor: in period, load the rewards.
pub(crate) fn init(world: &mut World) {
    let Some(ev) = world.long_time_events.get(SCRIPT) else {
        return;
    };
    if !ev.is_event_period() {
        return;
    }
    let end = ev.end.unwrap_or(0);
    let path = format!("{}{REWARDS_FILE}", world.data.root);
    let content = std::fs::read_to_string(path).unwrap_or_default();
    parse_rewards(&mut world.golden_wheel, &content, end);
    world.golden_wheel.loaded = true;
    tracing::info!(
        "PaybackManager: Loaded {} rewards.",
        world.golden_wheel.rewards.len()
    );
}

/// `parseDocument`.
pub(crate) fn parse_rewards(gw: &mut GoldenWheel, content: &str, end_time: i64) {
    gw.end_time = end_time;
    let mut row: Option<(i32, PaybackRewards)> = None;
    let mut in_multisells = false;
    for event in xml::events(content) {
        match event {
            Event::Start(ref e) | Event::Empty(ref e) => {
                let is_start = matches!(event, Event::Start(_));
                match e.name().as_ref() {
                    "params" => {
                        gw.coin_id = xml::attr_i32(e, "coinId").unwrap_or(94834);
                        gw.min_level = xml::attr_i32(e, "minLevel").unwrap_or(0);
                        gw.max_level = xml::attr_i32(e, "maxLevel").unwrap_or(0);
                    }
                    "multisells" => in_multisells = is_start,
                    "payback" => {
                        let id = xml::attr_i32(e, "id").unwrap_or(0);
                        let count = xml::attr_i64(e, "count").unwrap_or(0);
                        let rewards = PaybackRewards {
                            count,
                            items: Vec::new(),
                        };
                        if is_start {
                            row = Some((id, rewards));
                        } else {
                            gw.rewards.insert(id, rewards);
                        }
                    }
                    "item" => {
                        if let Some((_, r)) = row.as_mut() {
                            r.items.push(PaybackItem {
                                item_id: xml::attr_i32(e, "id").unwrap_or(0),
                                count: xml::attr_i64(e, "count").unwrap_or(0),
                                chance: xml::attr_f64(e, "chance").unwrap_or(100.0),
                                enchant: xml::attr_i32(e, "enchantLevel").unwrap_or(0),
                            });
                        }
                    }
                    _ => {}
                }
            }
            Event::Text(ref t) if in_multisells => {
                let text: &str = t.as_ref();
                for id in text.trim().split(';') {
                    if let Ok(id) = id.trim().parse::<i64>() {
                        gw.multisells.push(id);
                    }
                }
            }
            Event::End(ref e) => match e.name().as_ref() {
                "multisells" => in_multisells = false,
                "payback" => {
                    if let Some((id, r)) = row.take() {
                        gw.rewards.insert(id, r);
                    }
                }
                _ => {}
            },
            _ => {}
        }
    }
}

/// `getStringVariable`.
fn progress_string(p: &Progress) -> String {
    let list: Vec<String> = p.missions.iter().map(i32::to_string).collect();
    format!(
        "MISSION_PROGRESS=[{}]:CONSUMED_COINS={}",
        list.join(","),
        p.consumed
    )
}

/// `getStatSetVariable`; `None` where Java throws.
pub(crate) fn parse_progress(s: &str) -> Option<Progress> {
    let parts: Vec<&str> = s.split(':').collect();
    let missions = parts
        .first()?
        .split('=')
        .nth(1)?
        .split(',')
        .map(|t| t.replace(['[', ']', ' '], "").parse::<i32>().ok())
        .collect::<Option<Vec<i32>>>()?;
    let consumed = parts.get(1)?.split('=').nth(1)?.parse::<i64>().ok()?;
    Some(Progress { missions, consumed })
}

/// `storePlayerProgress`. An empty list is a removed `StatSet` key, which
/// Java's `getString` throws on.
fn store(world: &mut World, player: i32) {
    let Some(p) = world.golden_wheel.progress.get(&player) else {
        return;
    };
    if p.missions.is_empty() {
        return;
    }
    let value = progress_string(p);
    helpers::set_player_var(world, player, PROGRESS_VAR, value);
}

/// `onPlayerLogin`.
pub(crate) fn on_login(world: &mut World, client_id: u32, player: i32) {
    if !world.long_time_events.is_event_period(SCRIPT) {
        return;
    }
    let progress = match helpers::player_var(world, player, PROGRESS_VAR) {
        None => Some(Progress {
            missions: vec![0; world.golden_wheel.rewards.len()],
            consumed: 0,
        }),
        Some(v) => parse_progress(v),
    };
    // A malformed variable throws before the launcher goes out.
    let Some(progress) = progress else {
        return;
    };
    world.golden_wheel.progress.insert(player, progress);
    helpers::send_to_client(world, client_id, sp::payback_ui_launcher(true));
}

/// `onPlayerLogout`.
pub(crate) fn on_logout(world: &mut World, player: i32) {
    if world.long_time_events.is_event_period(SCRIPT) {
        world.golden_wheel.progress.remove(&player);
    }
}

/// `onMultisellBuyItem`: the coins an event multisell took count as spent.
pub(crate) fn on_multisell_buy(
    world: &mut World,
    player: i32,
    list_id: i32,
    amount: i64,
    ingredients: &[(i32, i64)],
) {
    if !world.long_time_events.is_event_period(SCRIPT) {
        return;
    }
    let gw = &mut world.golden_wheel;
    if !gw.multisells.contains(&i64::from(list_id)) {
        return;
    }
    let Some(&(_, count)) = ingredients.iter().find(|&&(id, _)| id == gw.coin_id) else {
        return;
    };
    let Some(p) = gw.progress.get_mut(&player) else {
        return;
    };
    p.consumed = i64::from(p.consumed as i32) + amount * count;
    store(world, player);
}

/// `ExPaybackList`.
pub(crate) fn handle_list(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(&event_id) = body.first() else {
        return;
    };
    let Some(player) = helpers::player_of(world, client_id) else {
        return;
    };
    let gw = &world.golden_wheel;
    let level = helpers::level_of(world, player).unwrap_or(0);
    // `getLocalString(player.getLang() == null ? "en" : player.getLang())`.
    let lang = world
        .objects
        .get_component::<crate::model::Player>(&player)
        .and_then(|p| p.lang.as_deref())
        .unwrap_or("en");
    let local = LEVEL_MSGS
        .iter()
        .find(|(l, _, _)| *l == lang)
        .filter(|_| gw.loaded);
    let msg = if level < gw.min_level {
        Some(local.map(|(_, min, _)| *min))
    } else if gw.max_level != -1 && level > gw.max_level {
        Some(local.map(|(_, _, max)| *max))
    } else {
        None
    };
    if let Some(msg) = msg {
        // Without the strings Java throws on the lookup.
        if let Some(msg) = msg {
            helpers::send_to_client(world, client_id, sp::ex_show_screen_message(msg, 2, 2000));
        }
        return;
    }
    let Some(p) = gw.progress.get(&player) else {
        return;
    };
    if p.missions.is_empty() {
        return;
    }
    let mut rows = Vec::new();
    let items: Vec<Vec<(i32, i64)>> = gw
        .rewards
        .values()
        .map(|r| r.items.iter().map(|i| (i.item_id, i.count)).collect())
        .collect();
    for ((&id, r), items) in gw.rewards.iter().zip(&items) {
        // `rewardStatus.get(id - 1)` past the list throws mid-write.
        let Some(&status) = usize::try_from(id - 1).ok().and_then(|i| p.missions.get(i)) else {
            return;
        };
        rows.push(sp::PaybackRow {
            rewards: items,
            id,
            count: r.count,
            status,
        });
    }
    let pkt = sp::payback_list(
        &rows,
        i32::from(event_id as i8),
        (gw.end_time / 1000) as i32,
        gw.coin_id,
        p.consumed as i32,
    );
    helpers::send_to_client(world, client_id, pkt);
}

/// `ExPaybackGiveReward`.
pub(crate) fn handle_give_reward(world: &mut World, client_id: u32, body: &[u8]) {
    let (Some(&event_id), Some(&index)) = (body.first(), body.get(1)) else {
        return;
    };
    let (event_id, index) = (i32::from(event_id as i8), i32::from(index as i8));
    let Some(player) = helpers::player_of(world, client_id) else {
        return;
    };
    let gw = &world.golden_wheel;
    let Some(p) = gw.progress.get(&player) else {
        return;
    };
    let Some(slot) = usize::try_from(index - 1)
        .ok()
        .filter(|&i| i < p.missions.len())
    else {
        return;
    };
    let fail = sp::payback_give_reward(false, event_id, index);
    let Some(row) = gw.rewards.get(&index).cloned() else {
        helpers::send_to_client(world, client_id, fail);
        return;
    };
    if p.missions[slot] == 1 || row.count > i64::from(p.consumed as i32) {
        helpers::send_to_client(world, client_id, fail);
        return;
    }
    for item in &row.items {
        if item.item_id == -1 {
            helpers::send_to_client(
                world,
                client_id,
                sp::system_message_with(sm_ids::NOTHING_HAPPENED, &[]),
            );
        } else if f64::from(world.roll(100)) <= item.chance {
            crate::game_loop::character::inventory::give_item_with_earned_message_enchanted(
                world,
                client_id,
                player,
                item.item_id,
                item.count,
                item.enchant,
            );
        }
    }
    if let Some(p) = world.golden_wheel.progress.get_mut(&player) {
        p.missions[slot] = 1;
    }
    store(world, player);
    helpers::send_to_client(
        world,
        client_id,
        sp::payback_give_reward(true, event_id, index),
    );
}

//! Port of `BalthusEventManager`, loaded by `events/BalthusFestival`
//! (Sibi's dialog lives in `scripts/long_time_events.rs`).
//!
//! Through the event's period the manager runs an hourly lottery: each
//! hour picks the prize for that hour, then rolls up to five times at
//! random minutes for a winner among the participants. Its window shows
//! the hour's prize and progress, and the Sibi's Coins a player has banked.
//!
//! Java quirks kept:
//! - Nothing ever adds a participant (`addPlayerToList` has no caller), so
//!   no one wins, no prize is mailed, and no coins are banked. The
//!   winner, announcement and mail branches cannot run and are not ported.
//! - With nobody to win, a prize with `chance` over 2 stops the cycle at the
//!   hour's first roll, and a missing prize (an hour no reward row covers)
//!   throws and stops it too. The shipped table covers every hour at
//!   chance 1, so the hour plays out its rolls and the next hour starts.
//! - Boot skips the first roll slot that is still ahead: `init` walks to
//!   it and `initNextRoll` steps once more.
//! - Once started the cycle runs past the event's end until a restart.
//! - The window's hour is `Calendar.HOUR`, the twelve-hour clock.
//! - Sibi's supply box is gated on level, the fee and the daily mark
//!   whatever the dates; Sibi only stands in town during the event.
//! - A player's banked coins are read with `getInt`; a non-zero count is
//!   paid out through `RequestEventBalthusToken` whatever the dates.
//!
//! Not kept:
//! - Times are UTC (the port keeps no time zone).
//! - Rows are tried in file order, not Java's `HashMap` order; the shipped
//!   hours do not overlap.
//! - A negative banked count (nothing writes one) is ignored rather than
//!   handed to `addItem`.

use quick_xml::events::Event;

use crate::data::xml;
use crate::game_loop::helpers;
use crate::network::server_packets::{self as sp, sm_ids};
use crate::scheduler::ScheduledTask;
use crate::world::World;

const SCRIPT: &str = "BalthusFestival";
const REWARDS_FILE: &str = "data/scripts/events/BalthusFestival/rewards.xml";
/// `PlayerVariables.BALTHUS_REWARD`: Sibi's Coins banked.
pub(crate) const REWARD_VAR: &str = "BALTHUS_REWARD";
/// `PlayerVariables.BALTHUS_BAG`: when the next supply box may be taken.
pub(crate) const BAG_VAR: &str = "BALTHUS_BAG";
const HOUR_MS: i64 = 3_600_000;
const MINUTE_MS: i64 = 60_000;

/// `BalthusItemHolder`.
#[derive(Debug, Clone, PartialEq)]
pub struct BalthusItem {
    pub item_id: i32,
    pub count: i64,
    pub chance: f64,
    pub enchant: i32,
    pub lottery_chance: f64,
    pub redeem_in_any_case: bool,
}

/// `BalthusEventManager`.
#[derive(Debug)]
pub struct Balthus {
    /// By hour range (`from`, `to`), in file order.
    pub rewards: Vec<((i32, i32), Vec<BalthusItem>)>,
    pub reward_item: Option<BalthusItem>,
    pub running: bool,
    pub participation_reward_on_redeem: bool,
    pub minimum_level: i32,
    pub max_roll_per_hour: i32,
    pub consolation: (i32, i64),
    pub daily_supply_item: Option<(i32, i64)>,
    pub daily_supply_fee_item: Option<(i32, i64)>,
    pub current_roll: i32,
    pub curr_progress: i32,
    pub time_for_roll: Vec<i64>,
    /// The event's dates (`setEventPeriod`).
    pub period: Option<(i64, i64)>,
    /// `_cycleConcurrentScheduling`: a task with an older seq was cancelled.
    pub seq: u32,
}

impl Default for Balthus {
    fn default() -> Self {
        Self {
            rewards: Vec::new(),
            reward_item: None,
            running: false,
            participation_reward_on_redeem: false,
            minimum_level: 65,
            max_roll_per_hour: 5,
            consolation: (49783, 100),
            daily_supply_item: Some((49782, 1)),
            daily_supply_fee_item: Some((57, 1)),
            current_roll: 0,
            curr_progress: -1,
            time_for_roll: Vec::new(),
            period: None,
            seq: 0,
        }
    }
}

/// The script's constructor: load the rewards and start the manager.
pub(crate) fn load(world: &mut World, now: i64) {
    world.balthus.period = world
        .long_time_events
        .get(SCRIPT)
        .and_then(|ev| ev.start.zip(ev.end));
    let path = format!("{}{REWARDS_FILE}", world.data.root);
    let content = std::fs::read_to_string(path).unwrap_or_default();
    parse_rewards(&mut world.balthus, &content);
    init(world, now);
}

/// `parseDocument` up to `manager.init()`.
pub(crate) fn parse_rewards(b: &mut Balthus, content: &str) {
    let mut params: Vec<(String, String)> = Vec::new();
    let mut in_params = false;
    let mut range: Option<(i32, i32)> = None;
    for event in xml::events(content) {
        match event {
            Event::Start(ref e) | Event::Empty(ref e) => match e.name().as_ref() {
                "parameters" => {
                    in_params = matches!(event, Event::Start(_));
                    if !in_params {
                        init_parameters(b, &[]);
                    }
                }
                "param" if in_params => {
                    if let (Some(name), Some(value)) =
                        (xml::attr_str(e, "name"), xml::attr_str(e, "value"))
                    {
                        params.retain(|(n, _)| *n != name);
                        params.push((name, value));
                    }
                }
                "reward" => {
                    range = Some((
                        xml::attr_i32(e, "from").unwrap_or(0),
                        xml::attr_i32(e, "to").unwrap_or(0),
                    ));
                }
                "item" => {
                    let Some(period) = range else { continue };
                    let item = BalthusItem {
                        item_id: xml::attr_i32(e, "id").unwrap_or(0),
                        count: xml::attr_i64(e, "count").unwrap_or(1),
                        chance: xml::attr_f64(e, "chance").unwrap_or(0.0),
                        enchant: xml::attr_i32(e, "enchant").unwrap_or(0),
                        lottery_chance: xml::attr_f64(e, "lotteryChance").unwrap_or(0.0),
                        redeem_in_any_case: xml::attr_str(e, "redeemInAnyCase")
                            .is_some_and(|v| v.eq_ignore_ascii_case("true")),
                    };
                    // `computeIfAbsent(period)`: equal ranges share a list.
                    match b.rewards.iter_mut().find(|(p, _)| *p == period) {
                        Some((_, items)) => items.push(item),
                        None => b.rewards.push((period, vec![item])),
                    }
                }
                _ => {}
            },
            Event::End(ref e) => match e.name().as_ref() {
                "parameters" => {
                    in_params = false;
                    init_parameters(b, &params);
                    params.clear();
                }
                "reward" => range = None,
                _ => {}
            },
            _ => {}
        }
    }
}

/// `initParameters`. The winner, announcement and mail settings are read
/// by Java for branches that never run.
fn init_parameters(b: &mut Balthus, params: &[(String, String)]) {
    let get = |name: &str| {
        params
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.as_str())
    };
    let boolean = |name: &str, d: bool| get(name).map_or(d, |v| v.eq_ignore_ascii_case("true"));
    let int = |name: &str, d: i32| get(name).and_then(|v| v.trim().parse().ok()).unwrap_or(d);
    let long = |name: &str, d: i64| get(name).and_then(|v| v.trim().parse().ok()).unwrap_or(d);
    b.participation_reward_on_redeem = boolean("give_coin_only_if_redeem", true);
    b.minimum_level = int("minLevel", 65);
    b.max_roll_per_hour = int("try_to_roll_per_hour", 5).clamp(1, 40);
    b.consolation = (int("coin_id", 49783), long("coin_count", 100));
    b.daily_supply_item = boolean("daily_supply_enabled", true)
        .then(|| (int("daily_supply_id", 49782), long("daily_supply_count", 1)));
    b.daily_supply_fee_item = boolean("daily_supply_fee_enabled", true).then(|| {
        (
            int("daily_supply_fee_id", 57),
            long("daily_supply_fee_count", 1),
        )
    });
}

/// `init`.
pub(crate) fn init(world: &mut World, now: i64) {
    let Some((start, end)) = world.balthus.period else {
        return;
    };
    if start >= end || now < start || now > end {
        if now <= end {
            let delay = start - now;
            if delay > 0 {
                world.balthus.seq += 1;
                let seq = world.balthus.seq;
                crate::game_loop::time::schedule_in_ms(
                    world,
                    delay,
                    ScheduledTask::BalthusInit { seq },
                );
            }
        }
        return;
    }
    let hour_start = now - now.rem_euclid(HOUR_MS);
    if !init_roll_time(world, hour_start, now) {
        return;
    }
    if world.balthus.current_roll > world.balthus.max_roll_per_hour
        && !init_roll_time(world, hour_start + HOUR_MS, now)
    {
        return;
    }
    roll_next_reward(world, now);
    init_next_roll(world, now);
    world.balthus.running = true;
}

/// `initRollTime`: walk the roll counter to the first slot still ahead.
/// `false` where Java runs off the array.
fn init_roll_time(world: &mut World, millis: i64, now: i64) -> bool {
    world.balthus.time_for_roll = calculate_time_for_rolls(world, millis);
    for _ in 1..=world.balthus.max_roll_per_hour {
        world.balthus.current_roll += 1;
        let Some(&t) = world
            .balthus
            .time_for_roll
            .get(world.balthus.current_roll as usize)
        else {
            return false;
        };
        if t > now {
            break;
        }
    }
    true
}

/// `calculateTimeForRolls`: the hour's start, its rolls at random steps of
/// one minute up to `60 / max` minutes, and the next hour.
fn calculate_time_for_rolls(world: &World, requested: i64) -> Vec<i64> {
    let max = world.balthus.max_roll_per_hour;
    let low = MINUTE_MS;
    let high = i64::from(60 / max) * MINUTE_MS;
    let mut times = vec![0i64; max as usize + 2];
    times[0] = requested;
    for i in 1..=max as usize {
        // `Rnd.get(min, max)`, both ends included.
        times[i] = times[i - 1] + low + world.roll_i64(high - low + 1);
    }
    times[max as usize + 1] = requested + HOUR_MS;
    times
}

/// `initNextRoll`.
fn init_next_roll(world: &mut World, now: i64) {
    let Some((start, end)) = world.balthus.period else {
        return;
    };
    if start >= end {
        tracing::warn!("BalthusEventManager: Event period is not valid. Event end.");
        return;
    }
    if world.balthus.current_roll > world.balthus.max_roll_per_hour {
        roll_next_reward(world, now);
        world.balthus.running = true;
        world.balthus.current_roll = 0;
        world.balthus.time_for_roll = calculate_time_for_rolls(world, now);
        world.balthus.curr_progress = -1;
    }
    world.balthus.current_roll += 1;
    let Some(&t) = world
        .balthus
        .time_for_roll
        .get(world.balthus.current_roll as usize)
    else {
        return;
    };
    world.balthus.seq += 1;
    let seq = world.balthus.seq;
    crate::game_loop::time::schedule_in_ms(
        world,
        (t - now).max(1),
        ScheduledTask::BalthusRedeem { seq },
    );
    broadcast_window(world, now);
}

/// `redeemReward`, a roll of the hour.
fn redeem_reward(world: &mut World, now: i64) {
    if !world.balthus.running {
        init_next_roll(world, now);
        return;
    }
    let Some(item) = world.balthus.reward_item.clone() else {
        // Java warns, then throws on the prize.
        tracing::warn!("BalthusEventManager: No reward, careful!");
        return;
    };
    let max = world.balthus.max_roll_per_hour;
    if (!item.redeem_in_any_case || world.balthus.current_roll < max) && item.chance <= 2.0 {
        init_next_roll(world, now);
        return;
    }
    // No participant can be drawn, so there is no winner.
    if world.balthus.current_roll >= max {
        world.balthus.curr_progress = world.balthus.current_roll;
        world.balthus.running = false;
        world.balthus.current_roll = max + 1;
        if !world.balthus.participation_reward_on_redeem {
            broadcast_window(world, now);
        }
        let next = world.balthus.time_for_roll[max as usize + 1];
        world.balthus.seq += 1;
        let seq = world.balthus.seq;
        crate::game_loop::time::schedule_in_ms(
            world,
            (next - now).max(1),
            ScheduledTask::BalthusNextRoll { seq },
        );
    }
}

/// `rollNextReward`: the prize for the current hour.
fn roll_next_reward(world: &mut World, now: i64) {
    let hour = commons::util::civil_from_millis(now).3 as i32;
    let row = world
        .balthus
        .rewards
        .iter()
        .find(|((from, to), _)| *from <= hour && *to >= hour)
        .map(|(_, items)| items.clone());
    if let Some(items) = row {
        let rnd = 100.0 * world.roll_f64();
        let mut val = 0.0;
        for reward in items {
            val += reward.lottery_chance;
            if rnd <= val {
                world.balthus.reward_item = Some(reward);
                break;
            }
        }
    }
    match &world.balthus.reward_item {
        None => tracing::warn!("BalthusEventManager: No reward, careful!"),
        Some(r) => tracing::info!(
            "BalthusEventManager: Reward for next {hour} hour {}",
            r.item_id
        ),
    }
}

/// The scheduled steps; a stale seq was cancelled.
pub(crate) fn handle_task(world: &mut World, task: ScheduledTask, now: i64) {
    match task {
        ScheduledTask::BalthusInit { seq } if seq == world.balthus.seq => init(world, now),
        ScheduledTask::BalthusRedeem { seq } if seq == world.balthus.seq => {
            redeem_reward(world, now)
        }
        ScheduledTask::BalthusNextRoll { seq } if seq == world.balthus.seq => {
            init_next_roll(world, now)
        }
        _ => {}
    }
}

/// `new ExBalthusEvent(player)`.
pub(crate) fn window(world: &World, player: i32, now: i64) -> Vec<u8> {
    let b = &world.balthus;
    let progress = if b.curr_progress == -1 {
        b.current_roll
    } else {
        b.curr_progress
    };
    sp::ex_balthus_event(&sp::BalthusView {
        hour: commons::util::civil_from_millis(now).3 as i32 % 12,
        progress: progress * 20,
        reward_item_id: b.reward_item.as_ref().map_or(57, |r| r.item_id),
        reward_tokens: helpers::player_var_int(world, player, REWARD_VAR, 0),
        consolation_count: b.consolation.1.min(i64::from(i32::MAX)) as i32,
        participant: false,
        running: b.running,
    })
}

/// The window to every player in game.
fn broadcast_window(world: &mut World, now: i64) {
    for (client_id, player) in in_game(world) {
        let pkt = window(world, player, now);
        helpers::send_to_client(world, client_id, pkt);
    }
}

fn in_game(world: &World) -> Vec<(u32, i32)> {
    world
        .clients
        .iter()
        .filter_map(|(&id, cs)| match cs {
            crate::session::ClientSession::InGame(s) => Some((id, s.player_object_id())),
            _ => None,
        })
        .collect()
}

/// The script's `onPlayerLogin`.
pub(crate) fn on_login(world: &mut World, client_id: u32, player: i32) {
    if world.long_time_events.is_event_period(SCRIPT) {
        let pkt = window(world, player, commons::util::now_millis());
        helpers::send_to_client(world, client_id, pkt);
    }
}

/// `RequestEventBalthusToken`: pay out the banked coins.
pub(crate) fn handle_token(world: &mut World, client_id: u32) {
    let Some(player) = helpers::player_of(world, client_id) else {
        return;
    };
    let count = helpers::player_var_int(world, player, REWARD_VAR, 0);
    if count == 0 {
        helpers::send_to_client(
            world,
            client_id,
            sp::system_message_with(sm_ids::NO_SIBI_S_COINS_AVAILABLE, &[]),
        );
        return;
    }
    // `addItem` refuses a negative count.
    if count < 0 {
        return;
    }
    let coin = world.balthus.consolation.0;
    let given = crate::game_loop::character::inventory::give_item_with_earned_message_enchanted(
        world,
        client_id,
        player,
        coin,
        i64::from(count),
        0,
    );
    if !given.is_empty() {
        helpers::set_player_var_int(world, player, REWARD_VAR, 0);
        let pkt = window(world, player, commons::util::now_millis());
        helpers::send_to_client(world, client_id, pkt);
    }
}

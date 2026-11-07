//! The Season Pass: Java `HuntPass` and `clientpackets/huntpass`. Off in this
//! dist (`EnabledHuntPass = False`).
//!
//! Kills earn points; every `PointsForStep` of them is a step, and each step
//! unlocks a free reward and, with the premium track bought, a premium one.
//! The free rewards are mostly Sayha's Grace sustention points: seconds
//! during which, toggled on, vitality neither drains nor fills. The state is
//! per account, restored with the character and stored with every save; the
//! season resets on `DayOfMonth`.
//!
//! Java quirks kept:
//! - Each character holds its own copy of the account's pass, and whichever
//!   saves last writes the row.
//! - The season's end is computed when a character loads, into one value
//!   for the server, and is never moved on otherwise.
//! - `setRewardStep` is refused on a premium pass whose premium track is not
//!   ahead, which the season reset hits too: it zeroes the reward step before
//!   it clears the premium flag.
//! - Turning the sustention on while on restarts its clock and charges
//!   nothing for the stretch before; a logout while on charges nothing.
//! - The premium track can be bought again, at the full price.
//! - The account check counts characters, so it refuses with an offline
//!   shop or player of the same account up. It is skipped only when both
//!   `OfflineDisconnectSameAccount` and `OfflinePlayDisconnectSameAccount`
//!   are on.
//!
//! Not kept:
//! - Java stores the row as a character loads, after a reward and at the
//!   reset; here the character's next save writes it.
//! - With the pass off, Java's reward and premium requests throw, the
//!   premium one after taking its price; here they do nothing.

use commons::network::PacketReader;

use crate::db::{DbCommand, HuntPassRow};
use crate::game_loop::character::daily_missions::{RewardRequest, has_reward_request};
use crate::game_loop::character::inventory;
use crate::game_loop::helpers;
use crate::model::Player;
use crate::model::components::player::HuntPass;
use crate::network::server_packets::{self as sp, SmParam, sm_ids};
use crate::scheduler::{ScheduledTask, ms_to_ticks};
use crate::world::World;

/// Sayha's Grace Sustention Points: a reward of this item is minutes of
/// sustention, not an item.
const SAYHA_POINTS_ITEM: i32 = 72286;
/// The vitality the sustention needs to turn on.
const SAYHA_MIN_VITALITY: i32 = 35000;

fn enabled(world: &World) -> bool {
    world.cfg.hunt_pass.enabled
}

/// `player.getHuntPass()`: `None` with the pass off.
pub(crate) fn pass(world: &World, oid: i32) -> Option<&HuntPass> {
    if !enabled(world) {
        return None;
    }
    world.objects.get_component::<HuntPass>(&oid)
}

fn pass_mut(world: &mut World, oid: i32) -> Option<&mut HuntPass> {
    if !enabled(world) {
        return None;
    }
    world.objects.get_component_mut::<HuntPass>(&oid)
}

fn now_secs() -> i32 {
    (commons::util::now_millis() / 1000) as i32
}

pub(crate) fn row_of(p: &HuntPass) -> HuntPassRow {
    HuntPassRow {
        current_step: p.current_step,
        points: p.points,
        reward_step: p.reward_step,
        premium: p.premium,
        premium_reward_step: p.premium_reward_step,
        sayha_available: p.sayha_available,
        sayha_used: p.sayha_used,
        reward_alert: p.reward_alert,
    }
}

/// The save's `(account, row)`, `None` with the pass off.
pub(crate) fn row(world: &World, oid: i32) -> Option<(String, HuntPassRow)> {
    let p = pass(world, oid)?;
    let account = world.objects.get_component::<Player>(&oid)?.account.clone();
    Some((account, row_of(p)))
}

/// `huntPassDayEnd`: the day `DayOfMonth` of this month at 6:30, the seconds
/// and milliseconds kept, or a month on once past; epoch seconds. A day past
/// the month's end rolls into the next, as Java's lenient `Calendar` does.
pub(crate) fn day_end(now: i64, period: i32) -> i32 {
    const DAY: i64 = 86_400_000;
    let (year, month, _, _, _, second) = commons::util::civil_from_millis(now);
    let ms = now.rem_euclid(1000);
    let time_of_day = (6 * 3600 + 30 * 60 + second) * 1000 + ms;
    let day = commons::util::days_from_civil(year, month, 1) + i64::from(period) - 1;
    let mut end = day * DAY + time_of_day;
    if end < now {
        // `Calendar.add(MONTH, 1)`: the same day of the next month, clamped
        // to its length.
        let (y, m, d) = commons::util::civil_from_days(day);
        let (ny, nm) = if m == 12 { (y + 1, 1) } else { (y, m + 1) };
        let (ay, am) = if nm == 12 { (ny + 1, 1) } else { (ny, nm + 1) };
        let len =
            commons::util::days_from_civil(ay, am, 1) - commons::util::days_from_civil(ny, nm, 1);
        end = (commons::util::days_from_civil(ny, nm, 1) + d.min(len) - 1) * DAY + time_of_day;
    }
    (end / 1000) as i32
}

/// `new HuntPass(player)`'s `huntPassDayEnd()`, at the character's load: the
/// server-wide season end every `HuntPassInfo` reads.
pub(crate) fn on_load(world: &mut World) {
    if enabled(world) {
        world.hunt_pass_day_end = day_end(commons::util::now_millis(), world.cfg.hunt_pass.period);
    }
}

/// `EnterWorld`: `HuntPassSimpleInfo` with the pass on.
pub(crate) fn simple_info(world: &World, oid: i32) -> Option<Vec<u8>> {
    pass(world, oid).map(sp::hunt_pass_simple_info)
}

fn send_info(world: &World, oid: i32, interface_type: i32) {
    if let Some(p) = pass(world, oid) {
        helpers::send_to_player(
            world,
            oid,
            sp::hunt_pass_info(p, interface_type, world.hunt_pass_day_end),
        );
    }
}

fn send_sayha_info(world: &World, oid: i32) {
    if let Some(p) = pass(world, oid) {
        helpers::send_to_player(world, oid, sp::hunt_pass_sayha_support_info(p, now_secs()));
    }
}

fn send_simple_info(world: &World, oid: i32) {
    if let Some(pkt) = simple_info(world, oid) {
        helpers::send_to_player(world, oid, pkt);
    }
}

/// `addPassPoint`: a kill that earned exp. One point, two in a timed
/// hunting zone; each `PointsForStep` of them is a step.
pub(crate) fn add_pass_point(world: &mut World, oid: i32) {
    let per_step = world.cfg.hunt_pass.points_for_step;
    let steps = world.data.hunt_pass.rewards_count();
    let timed = crate::game_loop::space::timed_hunting::in_timed_hunting_zone(world, oid);
    let Some(p) = pass_mut(world, oid) else {
        return;
    };
    let mut points = p.points + 1;
    if timed {
        points += 1;
    }
    let mut new_level = false;
    while points >= per_step {
        points -= per_step;
        p.current_step = (p.current_step + 1).clamp(0, steps);
        new_level = true;
    }
    p.points = points;
    if new_level {
        p.reward_alert = true;
        send_simple_info(world, oid);
    }
}

/// `setRewardStep`: refused on a premium pass whose premium track is not
/// ahead of the free one.
fn set_reward_step(p: &mut HuntPass, step: i32, steps: i32) {
    if p.premium && p.premium_reward_step <= p.reward_step {
        return;
    }
    p.reward_step = step.clamp(0, steps);
}

/// `Player.updateVitalityPoints`' guard: with the sustention on, vitality
/// does not move.
pub(crate) fn sustention_on(world: &World, oid: i32) -> bool {
    pass(world, oid).is_some_and(|p| p.sayha_on)
}

/// `setSayhasSustention`.
fn set_sustention(world: &mut World, oid: i32, active: bool, now: i32) {
    let Some(p) = pass_mut(world, oid) else {
        return;
    };
    p.sayha_on = active;
    if active {
        p.toggle_start = now;
        // Cancelling the running task charges nothing.
        p.sayha_task = true;
        p.sayha_seq += 1;
        let seq = p.sayha_seq;
        let left = (p.sayha_available - p.sayha_used).max(0);
        helpers::send_sm_bare_to_player(
            world,
            oid,
            sm_ids::SAYHA_S_GRACE_SUSTENTION_EFFECT_OF_THE_SEASON_PASS_IS_ACTIVATED_AVAILABLE_SAYHA_S_GRACE_SUSTENTION_TIME_IS_BEING_CONSUMED,
        );
        world.scheduler.schedule(
            world.tick + ms_to_ticks(i64::from(left) * 1000),
            ScheduledTask::HuntPassSayhaEnd {
                object_id: oid,
                seq,
            },
        );
    } else if p.sayha_task {
        p.sayha_used += now - p.toggle_start;
        p.toggle_start = 0;
        p.sayha_task = false;
        p.sayha_seq += 1;
        helpers::send_sm_bare_to_player(
            world,
            oid,
            sm_ids::SAYHA_S_GRACE_SUSTENTION_EFFECT_OF_THE_SEASON_PASS_HAS_BEEN_DEACTIVATED_THE_SUSTENTION_TIME_YOU_HAVE_DOES_NOT_DECREASE,
        );
    }
}

/// `onSayhaEndTime`: the sustention time ran out.
pub(crate) fn handle_sayha_end(world: &mut World, oid: i32, seq: u64) {
    if pass(world, oid).is_some_and(|p| p.sayha_task && p.sayha_seq == seq) {
        set_sustention(world, oid, false, now_secs());
    }
}

/// `RequestHuntPassInfo` (0xD0:0x225): `passType`.
pub(crate) fn handle_info(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(kind) = PacketReader::new(body).read_u8() else {
        return;
    };
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    send_info(world, oid, i32::from(kind));
    send_sayha_info(world, oid);
}

/// `HuntpassSayhasToggle` (0xD0:0x229): on or off.
pub(crate) fn handle_sayha_toggle(world: &mut World, client_id: u32, body: &[u8]) {
    handle_sayha_toggle_at(world, client_id, body, now_secs());
}

pub(crate) fn handle_sayha_toggle_at(world: &mut World, client_id: u32, body: &[u8], now: i32) {
    let Some(on) = PacketReader::new(body).read_u8() else {
        return;
    };
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    let Some((earned, used)) = pass(world, oid).map(|p| (p.sayha_available, p.sayha_used)) else {
        return;
    };
    let vitality = world
        .objects
        .get_component::<Player>(&oid)
        .map_or(0, |p| p.vitality_points);
    if vitality < SAYHA_MIN_VITALITY {
        helpers::send_sm_bare_to_player(
            world,
            oid,
            sm_ids::UNABLE_TO_ACTIVATE_YOU_CAN_USE_SAYHA_S_GRACE_SUSTENTION_EFFECT_OF_THE_SEASON_PASS_ONLY_IF_YOU_HAVE_AT_LEAST_35_000_SAYHA_S_GRACE_POINTS,
        );
        return;
    }
    let active = on != 0 && earned > 0 && earned > used;
    set_sustention(world, oid, active, now);
    if let Some(p) = pass(world, oid) {
        helpers::send_to_player(world, oid, sp::hunt_pass_sayha_support_info(p, now));
    }
}

/// `RequestHuntPassBuyPremium` (0xD0:0x228): `passType`. Not sold in the
/// half hour before the season ends.
pub(crate) fn handle_buy_premium(world: &mut World, client_id: u32, body: &[u8]) {
    handle_buy_premium_at(world, client_id, body, commons::util::now_millis());
}

pub(crate) fn handle_buy_premium_at(world: &mut World, client_id: u32, body: &[u8], now: i64) {
    let Some(kind) = PacketReader::new(body).read_u8() else {
        return;
    };
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    if pass(world, oid).is_none() {
        return;
    }
    let (_, _, day, hour, minute, _) = commons::util::civil_from_millis(now);
    if day == i64::from(world.cfg.hunt_pass.period) && hour == 6 && minute < 30 {
        helpers::send_sm_bare_to_player(
            world,
            oid,
            sm_ids::CURRENTLY_UNAVAILABLE_FOR_PURCHASE_YOU_CAN_BUY_THE_SEASON_PASS_ADDITIONAL_REWARDS_ONLY_UNTIL_6_30_A_M_OF_THE_SEASON_S_LAST_DAY,
        );
        return;
    }
    let (item, count) = (
        world.cfg.hunt_pass.premium_item_id,
        world.cfg.hunt_pass.premium_item_count,
    );
    if !inventory::destroy_item_by_item_id(world, client_id, oid, item, count, true) {
        helpers::send_sm_bare_to_player(world, oid, sm_ids::NOT_ENOUGH_MONEY_TO_USE_THE_FUNCTION);
        return;
    }
    if let Some(p) = pass_mut(world, oid) {
        p.premium = true;
    }
    send_sayha_info(world, oid);
    send_info(world, oid, i32::from(kind));
}

/// The account check both reward requests open with: refused while another
/// character of the account is in the world.
fn account_shared(world: &World, client_id: u32, oid: i32) -> bool {
    if world.cfg.offline_trade.disconnect_same_account
        && world.cfg.offline_play.disconnect_same_account
    {
        return false;
    }
    let Some(account) = world
        .objects
        .get_component::<Player>(&oid)
        .map(|p| p.account.clone())
    else {
        return true;
    };
    // `World.getPlayers()`: the in-game players and the unattended shops.
    let same = world
        .in_game_player_oids()
        .chain(world.offline_traders.keys().copied())
        .filter(|o| {
            world
                .objects
                .get_component::<Player>(o)
                .is_some_and(|p| p.account == account)
        })
        .count();
    if same > 1 {
        helpers::send_message(
            world,
            client_id,
            "Hunting rewards are shared across the account and cannot be received if more than one character is online simultaneously.",
        );
        return true;
    }
    false
}

/// The step the next claim pays, as `RequestHuntPassReward` picks it.
fn next_reward(world: &World, p: &HuntPass) -> Option<(i32, i64)> {
    let data = &world.data.hunt_pass;
    let (ri, pi) = (p.reward_step, p.premium_reward_step);
    if !p.premium {
        (ri < p.current_step)
            .then(|| data.rewards().get(ri as usize).copied())
            .flatten()
    } else if ri < data.rewards_count() {
        (ri < p.current_step)
            .then(|| data.rewards().get(ri as usize).copied())
            .flatten()
    } else if pi < data.premium_rewards_count() {
        (pi < p.current_step)
            .then(|| data.premium_rewards().get(pi as usize).copied())
            .flatten()
    } else {
        None
    }
}

/// `validateWeight` and `validateCapacity` for the reward.
fn fits(world: &World, oid: i32, (id, count): (i32, i64)) -> bool {
    let t = world.data.item_data.get(id);
    let weight = t.map_or(0, |t| i64::from(t.weight)) * count;
    let slots = if t.is_some_and(|t| t.is_stackable) {
        1
    } else {
        count
    };
    crate::game_loop::stats::weight::validate_weight(world, oid, weight)
        && crate::game_loop::stats::weight::validate_capacity(world, oid, slots)
}

/// `rewardItem`: sustention points are minutes of sustention.
fn reward_item(world: &mut World, client_id: u32, oid: i32, (id, count): (i32, i64)) {
    if id == SAYHA_POINTS_ITEM {
        let count = count as i32;
        if let Some(p) = pass_mut(world, oid) {
            p.sayha_available += count * 60;
        }
        helpers::send_sm_to_player(
            world,
            oid,
            sm_ids::YOU_VE_GOT_S1_SAYHA_S_GRACE_SUSTENTION_POINT_S,
            &[SmParam::Int(count)],
        );
    } else {
        inventory::give_reward(world, client_id, oid, id, count);
    }
}

/// `premiumReward`: the premium step's item, with the premium track.
fn premium_reward(world: &mut World, client_id: u32, oid: i32) {
    let Some(p) = pass(world, oid) else {
        return;
    };
    let index = p.premium_reward_step;
    if index >= world.data.hunt_pass.premium_rewards_count() || !p.premium {
        return;
    }
    let reward = world.data.hunt_pass.premium_rewards()[index as usize];
    reward_item(world, client_id, oid, reward);
    let count = world.data.hunt_pass.premium_rewards_count();
    if let Some(p) = pass_mut(world, oid) {
        p.premium_reward_step = (index + 1).clamp(0, count);
    }
}

/// `normalReward`: the free step's item, held back on a premium pass whose
/// premium track is behind or done.
fn normal_reward(world: &mut World, client_id: u32, oid: i32) {
    let Some(p) = pass(world, oid) else {
        return;
    };
    let index = p.reward_step;
    let data = &world.data.hunt_pass;
    if index >= data.rewards_count() {
        return;
    }
    if p.premium
        && (p.premium_reward_step < index || p.premium_reward_step >= data.premium_rewards_count())
    {
        return;
    }
    let reward = data.rewards()[index as usize];
    reward_item(world, client_id, oid, reward);
}

/// Both reward requests take the 300 ms reward lock.
fn lock(world: &mut World, oid: i32) {
    let until = world.tick + ms_to_ticks(300);
    world.objects.add_components(&oid, RewardRequest(until));
}

fn unlock(world: &mut World, oid: i32) {
    world.objects.remove_component::<RewardRequest>(&oid);
}

/// `RequestHuntPassReward` (0xD0:0x226): `passType`, then a premium byte
/// nobody reads.
pub(crate) fn handle_reward(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(kind) = PacketReader::new(body).read_u8() else {
        return;
    };
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    if pass(world, oid).is_none()
        || account_shared(world, client_id, oid)
        || has_reward_request(world, oid)
    {
        return;
    }
    lock(world, oid);
    let Some(p) = pass(world, oid).cloned() else {
        return;
    };
    let data = &world.data.hunt_pass;
    if p.reward_step >= data.rewards_count()
        && p.premium_reward_step >= data.premium_rewards_count()
    {
        unlock(world, oid);
        return;
    }
    let Some(reward) = next_reward(world, &p) else {
        unlock(world, oid);
        return;
    };
    if !fits(world, oid, reward) {
        helpers::send_sm_bare_to_player(
            world,
            oid,
            sm_ids::YOUR_INVENTORY_S_WEIGHT_SLOT_LIMIT_HAS_BEEN_EXCEEDED_SO_YOU_CANNOT_RECEIVE_THE_REWARD_PLEASE_FREE_UP_SOME_SPACE_AND_TRY_AGAIN,
        );
        unlock(world, oid);
        return;
    }
    normal_reward(world, client_id, oid);
    premium_reward(world, client_id, oid);
    let steps = world.data.hunt_pass.rewards_count();
    if let Some(pm) = pass_mut(world, oid) {
        set_reward_step(pm, p.reward_step + 1, steps);
        pm.reward_alert = false;
    }
    send_info(world, oid, i32::from(kind));
    send_sayha_info(world, oid);
    send_simple_info(world, oid);
}

/// `RequestHuntPassRewardAll` (0xD0:0x227): `passType`. Claims step after
/// step until none is left or the inventory is full.
pub(crate) fn handle_reward_all(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(kind) = PacketReader::new(body).read_u8() else {
        return;
    };
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    if pass(world, oid).is_none()
        || account_shared(world, client_id, oid)
        || has_reward_request(world, oid)
    {
        return;
    }
    lock(world, oid);
    let mut inventory_full = false;
    loop {
        let Some(p) = pass(world, oid).cloned() else {
            return;
        };
        let data = &world.data.hunt_pass;
        let (ri, pi) = (p.reward_step, p.premium_reward_step);
        if ri >= data.rewards_count() && pi >= data.premium_rewards_count() {
            break;
        }
        // Unlike the single claim, a premium pass stops on the premium
        // track's step alone.
        let reward = if !p.premium {
            if ri >= p.current_step {
                break;
            }
            data.rewards().get(ri as usize).copied()
        } else {
            if pi >= p.current_step {
                break;
            }
            if ri < data.rewards_count() {
                data.rewards().get(ri as usize).copied()
            } else {
                data.premium_rewards().get(pi as usize).copied()
            }
        };
        let Some(reward) = reward else {
            break;
        };
        if !fits(world, oid, reward) {
            helpers::send_sm_bare_to_player(
                world,
                oid,
                sm_ids::YOUR_INVENTORY_S_WEIGHT_SLOT_LIMIT_HAS_BEEN_EXCEEDED_SO_YOU_CANNOT_RECEIVE_THE_REWARD_PLEASE_FREE_UP_SOME_SPACE_AND_TRY_AGAIN,
            );
            inventory_full = true;
            break;
        }
        normal_reward(world, client_id, oid);
        premium_reward(world, client_id, oid);
        let steps = world.data.hunt_pass.rewards_count();
        if let Some(pm) = pass_mut(world, oid) {
            set_reward_step(pm, ri + 1, steps);
        }
    }
    if !inventory_full && let Some(p) = pass_mut(world, oid) {
        p.reward_alert = false;
    }
    send_info(world, oid, i32::from(kind));
    send_sayha_info(world, oid);
    send_simple_info(world, oid);
}

/// `DailyResetManager`: on `DayOfMonth`, with the pass on, the season
/// resets.
pub(crate) fn on_daily_reset(world: &mut World, day_of_month: i64) {
    if enabled(world) && day_of_month == i64::from(world.cfg.hunt_pass.period) {
        reset(world);
    }
}

/// `resetHuntPass`: every stored pass deleted, every online one zeroed
/// through its setters (the sustention toggle left as it is).
pub(crate) fn reset(world: &mut World) {
    let _ = world.db.send(DbCommand::DeleteAllHuntPass);
    let steps = world.data.hunt_pass.rewards_count();
    let oids: Vec<i32> = world
        .in_game_player_oids()
        .chain(world.offline_traders.keys().copied())
        .collect();
    for oid in oids {
        if let Some(p) = pass_mut(world, oid) {
            p.points = 0;
            p.current_step = 0;
            set_reward_step(p, 0, steps);
            p.premium = false;
            p.premium_reward_step = 0;
            p.sayha_available = 0;
            p.sayha_used = 0;
            p.reward_alert = false;
        }
    }
    tracing::info!("HuntPassData have been reset.");
}

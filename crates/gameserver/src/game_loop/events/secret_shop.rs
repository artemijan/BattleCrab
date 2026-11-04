//! Port of `SecretShopEventManager`, the `events/SecretShop` script that
//! loads it and its two `ExRequestFestivalBm*` packets.
//!
//! In period, the shop opens every day between the data's start and end
//! times (UTC here, the JVM's zone in Java). Each opening draws the day's
//! rewards: three of the day's top-grade rewards, shuffled, plus every
//! two- and one-star reward. Each Heavenly Ticket buys one weighted draw
//! among the rewards still in stock. A top-grade win is announced to the
//! server and mails every other online member of the winner's clan a
//! reward. The shop closes early once no top-grade reward is left.
//!
//! Java quirks kept:
//! - The draw's gate (`hasAvailableRewards`) checks the stock's total, not
//!   what is left. With nothing left, a ticket request draws nothing and
//!   takes nothing.
//! - Opening the shop schedules its close in a slot nothing can cancel. An
//!   early close (no top-grade reward left) schedules the next opening and
//!   leaves the original close running: it fires at the end time all the
//!   same, empties the stock again and schedules a second opening. From
//!   then on the shop opens twice a day at the start time, each opening
//!   drawing the rewards again.
//! - Only the opening scheduled by the event's start can be cancelled; the
//!   ones a close schedules always run (and do nothing out of period).
//! - A close checks no period, so a close after the event's end still
//!   empties the stock and sends the open windows the item lists.
//! - Before the first opening of the event the reward list is Java's
//!   `null`: a ticket request then draws nothing, and the window request
//!   sends the ticket count only (Java throws on the list).
//! - A day with no reward data opens the shop with an empty list and
//!   neither broadcasts, refreshes nor schedules a close (Java throws
//!   mid-way), so it stays open with nothing to win.
//! - The window's time is the milliseconds left as an int, divided by 1000.
//! - The opening and closing times never cross midnight: an end before the
//!   start never opens through `isExchangePeriod`.
//! - The clan reward mail is sent only to online members, as Java's
//!   `getOnlineMembers`, the winner excluded.
//!
//! Not kept:
//! - Java keeps a ticket queue per player forever; here a player's queue
//!   goes when it empties and at logout, and a queued ticket of a player
//!   who has logged out is dropped (Java draws on the stale player).
//! - The refresh list holds players by object id and drops them at logout,
//!   so a relog does not inherit the old window (Java holds the old
//!   `Player`, which the next refresh drops).

use std::collections::HashMap;

use quick_xml::events::Event;

use crate::data::xml;
use crate::game_loop::character::inventory;
use crate::game_loop::helpers;
use crate::model::Player;
use crate::network::server_packets::{self as sp, FestivalBmItem, sm_ids};
use crate::scheduler::ScheduledTask;
use crate::world::World;

const SCRIPT: &str = "SecretShop";
const DATA_FILE: &str = "data/scripts/events/SecretShop/SecretShop.xml";
const UPDATE_INTERVAL: i64 = 5000;
const QUEUE_INTERVAL: i64 = 100;
const CLAN_REWARD_ITEM_ID: i32 = 94834;
const CLAN_REWARD_ITEM_COUNT: i64 = 1000;
const TICKET_AMOUNT_PER_GAME: i32 = 1;
const DAY: i64 = 86_400_000;
const TOP_GRADE: i32 = 1;
const MIDDLE_GRADE: i32 = 2;
const LOW_GRADE: i32 = 3;

/// `SecretShopRewardHolder`.
#[derive(Debug, Clone, PartialEq)]
pub struct Reward {
    pub id: i32,
    pub count: i64,
    pub grade: i32,
    pub total_amount: i64,
    pub current_amount: i64,
    pub chance: f64,
}

impl Reward {
    fn view(&self) -> FestivalBmItem {
        FestivalBmItem {
            grade: self.grade as u8,
            id: self.id,
            current: self.current_amount as i32,
            total: self.total_amount as i32,
        }
    }
}

/// `SecretShopEventManager`.
#[derive(Debug, Default)]
pub struct SecretShop {
    /// `_initialized` of the script.
    pub loaded: bool,
    /// The rewards by `Calendar.DAY_OF_WEEK` (1 = Sunday).
    pub reward_data: HashMap<i32, Vec<Reward>>,
    /// `_activeRewards`; `None` before the first opening.
    pub active: Option<Vec<Reward>>,
    pub event_period: bool,
    pub exchange_enabled: bool,
    pub ticket_id: i32,
    pub start: (i64, i64),
    pub end: (i64, i64),
    /// `_startTask`: an opening carrying an older seq is cancelled; seq 0
    /// marks the uncancellable ones a close schedules.
    pub start_seq: u32,
    /// `_updateTask`.
    pub update_seq: u32,
    /// `LIST_TO_UPDATE`.
    pub watchers: Vec<i32>,
    /// `PLAYER_REWARD_QUEUES`: the tickets queued per player, present
    /// while the queue is being worked.
    pub queues: HashMap<i32, u32>,
}

/// The script's `startEvent` after `LongTimeEvent.startEvent`.
pub(crate) fn on_event_start(world: &mut World, now: i64) {
    if !world.secret_shop.loaded {
        let path = format!("{}{DATA_FILE}", world.data.root);
        let content = std::fs::read_to_string(path).unwrap_or_default();
        parse(&mut world.secret_shop, &content);
        world.secret_shop.loaded = true;
        tracing::info!(
            "SecretShop: Loaded {} secret shop entries.",
            world.secret_shop.reward_data.len()
        );
    }
    start_event(world, now);
}

/// The script's `stopEvent`.
pub(crate) fn on_event_stop(world: &mut World) {
    world.secret_shop.event_period = false;
}

/// `parseDocument`: the defaults are Java's.
pub(crate) fn parse(ss: &mut SecretShop, content: &str) {
    ss.reward_data.clear();
    ss.ticket_id = 94871;
    ss.start = (12, 0);
    ss.end = (13, 0);
    let mut text_of: Option<String> = None;
    let mut day = 0;
    for event in xml::events(content) {
        match event {
            Event::Start(ref e) | Event::Empty(ref e) => {
                let name = e.name().as_ref().to_string();
                match name.as_str() {
                    "ticketId" | "startTime" | "endTime" => text_of = Some(name),
                    "rewards" => day = xml::attr_i32(e, "day").unwrap_or(0),
                    "item" => {
                        let total = xml::attr_i64(e, "totalAmount").unwrap_or(0);
                        ss.reward_data.entry(day).or_default().push(Reward {
                            id: xml::attr_i32(e, "id").unwrap_or(0),
                            count: xml::attr_i64(e, "count").unwrap_or(0),
                            grade: xml::attr_i32(e, "grade").unwrap_or(0),
                            total_amount: total,
                            current_amount: total,
                            chance: xml::attr_f64(e, "chance").unwrap_or(0.0),
                        });
                    }
                    _ => {}
                }
            }
            Event::Text(ref t) => {
                let Some(name) = text_of.take() else { continue };
                let text: &str = t.as_ref();
                let text = text.trim();
                if name == "ticketId" {
                    if let Ok(v) = text.parse() {
                        ss.ticket_id = v;
                    }
                    continue;
                }
                let mut parts = text.split(':').map(|p| p.parse::<i64>().ok());
                if let (Some(Some(h)), Some(Some(m))) = (parts.next(), parts.next()) {
                    if name == "startTime" {
                        ss.start = (h, m);
                    } else {
                        ss.end = (h, m);
                    }
                }
            }
            Event::End(_) => text_of = None,
            _ => {}
        }
    }
}

/// Today's `hour:minute`, UTC.
fn today_at(now: i64, (hour, minute): (i64, i64)) -> i64 {
    now - now.rem_euclid(DAY) + (hour * 3600 + minute * 60) * 1000
}

/// `getNextStartTime`: the delay.
fn next_start_time(ss: &SecretShop, now: i64) -> i64 {
    let mut at = today_at(now, ss.start);
    if now > at {
        at += DAY;
    }
    (at - now).max(0)
}

/// `getNextEndTime`: the delay; 0 while closed.
fn next_end_time(ss: &SecretShop, now: i64) -> i64 {
    if !ss.exchange_enabled {
        return 0;
    }
    (today_at(now, ss.end) - now).max(0)
}

/// `isExchangePeriod`.
fn is_exchange_period(ss: &SecretShop, now: i64) -> bool {
    if !ss.event_period {
        return false;
    }
    let (_, _, _, hour, minute, _) = commons::util::civil_from_millis(now);
    let (sh, sm) = ss.start;
    let (eh, em) = ss.end;
    (hour > sh || (hour == sh && minute >= sm)) && (hour < eh || (hour == eh && minute < em))
}

/// `SecretShopEventManager.startEvent`.
pub(crate) fn start_event(world: &mut World, now: i64) {
    let ss = &mut world.secret_shop;
    if ss.reward_data.is_empty() {
        return;
    }
    ss.event_period = true;
    ss.start_seq = ss.start_seq.wrapping_add(1).max(1);
    ss.update_seq = ss.update_seq.wrapping_add(1);
    ss.watchers.clear();
    if is_exchange_period(ss, now) {
        start(world, now);
    } else {
        let delay = next_start_time(ss, now);
        let seq = ss.start_seq;
        crate::game_loop::time::schedule_in_ms(
            world,
            delay,
            ScheduledTask::SecretShopStart { seq },
        );
    }
}

/// `start`: the shop opens.
pub(crate) fn start(world: &mut World, now: i64) {
    let ss = &mut world.secret_shop;
    if !ss.event_period {
        return;
    }
    ss.exchange_enabled = true;
    let end_time = next_end_time(ss, now);
    let day = crate::game_loop::upkeep::restart::calendar_day_of_week(now);
    if !init_rewards(world, day) {
        return;
    }
    broadcast_info(world, now);
    let ss = &mut world.secret_shop;
    ss.update_seq = ss.update_seq.wrapping_add(1);
    let seq = ss.update_seq;
    crate::game_loop::time::schedule_in_ms(world, 500, ScheduledTask::SecretShopUpdate { seq });
    crate::game_loop::time::schedule_in_ms(world, end_time, ScheduledTask::SecretShopStop);
}

/// `stop`: the shop closes.
pub(crate) fn stop(world: &mut World, now: i64) {
    let ss = &mut world.secret_shop;
    ss.exchange_enabled = false;
    let start_time = next_start_time(ss, now);
    if let Some(active) = ss.active.as_mut() {
        for reward in active {
            reward.current_amount = 0;
        }
    }
    ss.update_seq = ss.update_seq.wrapping_add(1);
    update_info(world, now);
    world.secret_shop.watchers.clear();
    broadcast_info(world, now);
    crate::game_loop::time::schedule_in_ms(
        world,
        start_time,
        ScheduledTask::SecretShopStart { seq: 0 },
    );
}

/// `initRewards`. `false` when the day has no data (Java throws after
/// emptying the list).
fn init_rewards(world: &mut World, day: i32) -> bool {
    let Some(data) = world.secret_shop.reward_data.get(&day).cloned() else {
        world.secret_shop.active = Some(Vec::new());
        return false;
    };
    let mut top = Vec::new();
    let mut rest = Vec::new();
    for reward in data {
        match reward.grade {
            LOW_GRADE | MIDDLE_GRADE => rest.push(reward),
            TOP_GRADE => top.push(reward),
            grade => tracing::warn!("SecretShopEventManager: Incorrect reward grade {grade}"),
        }
    }
    // `Collections.shuffle`.
    for i in (1..top.len()).rev() {
        let j = world.roll(i as i32 + 1) as usize;
        top.swap(i, j);
    }
    top.truncate(3);
    top.extend(rest);
    world.secret_shop.active = Some(top);
    true
}

/// The task handler.
pub(crate) fn handle_task(world: &mut World, task: ScheduledTask, now: i64) {
    match task {
        ScheduledTask::SecretShopStart { seq }
            if seq == 0 || seq == world.secret_shop.start_seq =>
        {
            start(world, now)
        }
        ScheduledTask::SecretShopStop => stop(world, now),
        ScheduledTask::SecretShopUpdate { seq } if seq == world.secret_shop.update_seq => {
            update_info(world, now);
            crate::game_loop::time::schedule_in_ms(
                world,
                UPDATE_INTERVAL,
                ScheduledTask::SecretShopUpdate { seq },
            );
        }
        ScheduledTask::SecretShopQueue { player } => process_queue(world, player),
        _ => {}
    }
}

fn top_item_info(ss: &SecretShop, now: i64) -> Vec<u8> {
    let time = if ss.exchange_enabled {
        next_end_time(ss, now)
    } else {
        next_start_time(ss, now)
    };
    let items: Option<Vec<FestivalBmItem>> = ss
        .active
        .as_ref()
        .map(|a| a.iter().map(Reward::view).collect());
    sp::ex_festival_bm_top_item_info(time, ss.exchange_enabled, items.as_deref())
}

/// `getSortedRewards`, as `ExFestivalBmAllItemInfo`.
fn all_item_info(ss: &SecretShop) -> Option<Vec<u8>> {
    let mut items: Vec<FestivalBmItem> = ss.active.as_ref()?.iter().map(Reward::view).collect();
    items.sort_by_key(|i| i.id);
    Some(sp::ex_festival_bm_all_item_info(&items))
}

/// `sendInfo`.
pub(crate) fn send_info(world: &World, player: i32, now: i64) {
    let ss = &world.secret_shop;
    if !ss.event_period {
        return;
    }
    helpers::send_to_player(world, player, top_item_info(ss, now));
}

fn broadcast_info(world: &World, now: i64) {
    let ss = &world.secret_shop;
    if !ss.event_period {
        return;
    }
    world.broadcast_to_all_online(&top_item_info(ss, now));
}

/// `updateInfo`: every open window, online, gets the top rewards and the
/// item list.
fn update_info(world: &mut World, now: i64) {
    let watchers = world.secret_shop.watchers.clone();
    for player in watchers {
        if helpers::client_for_player(world, player).is_none() {
            world.secret_shop.watchers.retain(|&p| p != player);
            continue;
        }
        send_info(world, player, now);
        if let Some(pkt) = all_item_info(&world.secret_shop) {
            helpers::send_to_player(world, player, pkt);
        }
    }
}

/// `show`.
pub(crate) fn show(world: &mut World, player: i32, open: bool) {
    let ss = &mut world.secret_shop;
    if !ss.event_period {
        return;
    }
    if !open {
        ss.watchers.retain(|&p| p != player);
        return;
    }
    if !ss.watchers.contains(&player) {
        ss.watchers.push(player);
    }
    let ticket_id = ss.ticket_id;
    let tickets = inventory::count_of(world, player, ticket_id) as i32;
    helpers::send_to_player(
        world,
        player,
        sp::ex_festival_bm_info(ticket_id, tickets, TICKET_AMOUNT_PER_GAME),
    );
    if let Some(pkt) = all_item_info(&world.secret_shop) {
        helpers::send_to_player(world, player, pkt);
    }
}

/// `ExRequestFestivalBmInfo`.
pub(crate) fn handle_info(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(player) = helpers::player_of(world, client_id) else {
        return;
    };
    let open = body.first().is_some_and(|&b| b != 0);
    show(world, player, open);
}

/// `ExRequestFestivalBmGame` → `addTickets`: queued, one draw every 100 ms.
pub(crate) fn handle_game(world: &mut World, client_id: u32) {
    let Some(player) = helpers::player_of(world, client_id) else {
        return;
    };
    let queued = world.secret_shop.queues.contains_key(&player);
    *world.secret_shop.queues.entry(player).or_default() += 1;
    if !queued {
        process_queue(world, player);
    }
}

/// One step of `processPlayerQueue`: a full inventory skips its ticket
/// without the pause; a draw is followed by 100 ms; an empty queue ends.
fn process_queue(world: &mut World, player: i32) {
    if helpers::client_for_player(world, player).is_none() {
        world.secret_shop.queues.remove(&player);
        return;
    }
    loop {
        let Some(left) = world.secret_shop.queues.get_mut(&player) else {
            return;
        };
        if *left == 0 {
            world.secret_shop.queues.remove(&player);
            return;
        }
        *left -= 1;
        if crate::game_loop::stats::weight::is_inventory_under_80(world, player) {
            break;
        }
        helpers::send_sm_to_player(world, player, sm_ids::YOUR_INVENTORY_IS_FULL, &[]);
    }
    exchange(world, player, commons::util::now_millis());
    crate::game_loop::time::schedule_in_ms(
        world,
        QUEUE_INTERVAL,
        ScheduledTask::SecretShopQueue { player },
    );
}

/// `exchange`: one ticket's draw.
pub(crate) fn exchange(world: &mut World, player: i32, now: i64) {
    let ss = &world.secret_shop;
    if !ss.event_period {
        return;
    }
    let Some(active) = ss.active.as_ref() else {
        return;
    };
    if !active.iter().any(|r| r.total_amount > 0) {
        return;
    }
    let ticket_id = ss.ticket_id;
    let mut tickets = inventory::count_of(world, player, ticket_id) as i32;
    if tickets < TICKET_AMOUNT_PER_GAME {
        return;
    }
    let Some(client_id) = helpers::client_for_player(world, player) else {
        return;
    };
    let possible: f64 = active
        .iter()
        .filter(|r| r.current_amount > 0)
        .map(|r| r.chance)
        .sum();
    // `Rnd.get(0, total)`.
    let chance = if possible > 0.0 {
        world.roll_f64() * possible
    } else {
        0.0
    };
    let mut total = 0.0;
    let mut hit = None;
    for (i, reward) in active.iter().enumerate() {
        if reward.current_amount <= 0 {
            continue;
        }
        total += reward.chance;
        if total >= chance {
            hit = Some(i);
            break;
        }
    }
    if let Some(i) = hit {
        let reward = {
            let active = world.secret_shop.active.as_mut().expect("checked above");
            active[i].current_amount -= 1;
            active[i].clone()
        };
        inventory::destroy_item_by_item_id(
            world,
            client_id,
            player,
            ticket_id,
            TICKET_AMOUNT_PER_GAME as i64,
            true,
        );
        tickets -= TICKET_AMOUNT_PER_GAME;
        inventory::give_item_with_earned_message(world, client_id, player, reward.id, reward.count);
        helpers::send_to_client(
            world,
            client_id,
            sp::ex_festival_bm_game(
                ticket_id,
                tickets,
                TICKET_AMOUNT_PER_GAME,
                reward.grade as u8,
                reward.id,
                reward.count as i32,
                1,
            ),
        );
        if reward.grade == TOP_GRADE {
            let name = world
                .objects
                .get_component::<Player>(&player)
                .map(|p| p.name.clone())
                .unwrap_or_default();
            world.broadcast_to_all_online(&sp::ex_item_announce(
                sp::ITEM_ANNOUNCE_EVENT_PARTICIPATE,
                &name,
                reward.id,
                0,
            ));
            send_clan_reward(world, player);
            let none_left = !world
                .secret_shop
                .active
                .iter()
                .flatten()
                .any(|r| r.grade == TOP_GRADE && r.current_amount > 0);
            if none_left {
                show(world, player, true);
                update_info(world, now);
                stop(world, now);
                return;
            }
            broadcast_info(world, now);
        }
    }
    show(world, player, true);
}

/// `sendClanReward`: a mail to each other online clan member.
fn send_clan_reward(world: &mut World, player: i32) {
    let clan_id = world
        .objects
        .get_component::<Player>(&player)
        .map_or(0, |p| p.clan_id);
    if clan_id == 0 {
        return;
    }
    let members = crate::game_loop::clans::clan_skills::online_members(world, clan_id);
    for member in members.into_iter().filter(|&m| m != player) {
        crate::game_loop::mail::send_system_mail_with_item(
            world,
            member,
            "Secret Shop Clan Reward".to_string(),
            "Your clan member won one of the main prize of the event. All (online) clan members receive an additional reward.".to_string(),
            crate::model::mail::MailType::Regular,
            (CLAN_REWARD_ITEM_ID, CLAN_REWARD_ITEM_COUNT),
        );
    }
}

/// The script's `onPlayerLogin`.
pub(crate) fn on_login(world: &World, player: i32, now: i64) {
    if !world.long_time_events.is_event_period(SCRIPT) {
        return;
    }
    send_info(world, player, now);
}

/// The player leaves the refresh list and the ticket queue.
pub(crate) fn on_logout(world: &mut World, player: i32) {
    world.secret_shop.watchers.retain(|&p| p != player);
    world.secret_shop.queues.remove(&player);
}

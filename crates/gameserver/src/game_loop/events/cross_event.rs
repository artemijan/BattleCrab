//! Port of `CrossEventManager`, the `events/CrossEvent` script that loads
//! it, the player's board (`Player.restoreCrossEvent`/`storeCrossEvent`)
//! and the five `RequestCrossEvent*` packets.
//!
//! A 4x4 board: each Spring Flower Coupon opens a random closed cell and
//! pays its reward. A full row or column earns an advanced (rare) reward.
//! The board can be cleared a few times a day for adena.
//!
//! The board, its rows and the advanced count are restored at login and
//! kept in the player's variables whatever the dates; the requests answer
//! whatever the dates too.
//!
//! Java quirks kept:
//! - `RequestCrossEventRareReward` never checks that a reward is owed: in
//!   period every request pays one and takes the count below zero.
//! - A reset never checks the adena: when the player has less than the fee,
//!   nothing is taken and the board is cleared all the same. The fee is
//!   taken without an inventory update.
//! - A reset leaves the advanced count as it is, so rows completed before
//!   it can be paid after it.
//! - Out of period (no cell table) a coupon is taken and the cell lookup
//!   throws, so it buys nothing. A full board takes the coupon and recurses
//!   until the stack gives out, opening nothing.
//! - A cell whose reward amount is 0 opens without paying or showing.
//! - The rows earned are kept per account, the cells per character: a
//!   character's login replaces the account's rows with its own.
//! - The window's end time is the seconds left at boot, never counted down.
//! - The advanced pick rolls every reward again until at least one hits;
//!   with no advanced table (out of period) it recurses until the stack
//!   gives out, so the request pays nothing.
//!
//! Not kept:
//! - Java writes the board to the variables when the character is saved;
//!   here they are written as the board changes, which the save then
//!   stores.

use std::collections::HashMap;

use quick_xml::events::Event;

use crate::data::xml;
use crate::game_loop::character::inventory;
use crate::game_loop::helpers;
use crate::model::Player;
use crate::model::inventory::Inventory;
use crate::network::server_packets as sp;
use crate::world::World;

const SCRIPT: &str = "CrossEvent";
const DATA_FILE: &str = "data/scripts/events/CrossEvent/CrossEvent.xml";
/// `PlayerVariables.CROSS_EVENT_*`.
pub(crate) const DAILY_RESET_VAR: &str = "CROSS_EVENT_DAILY_RESET_COUNT";
pub(crate) const CELLS_VAR: &str = "CROSS_EVENT_CELLS";
pub(crate) const REWARDS_VAR: &str = "CROSS_EVENT_REWARDS";
pub(crate) const ADVANCED_VAR: &str = "CROSS_EVENT_ADVANCED_COUNT";
const RESET_ITEM: i32 = 57;

/// `CrossEventAdvancedRewardHolder`: the chance in thousandths of a percent.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AdvancedReward {
    pub item_id: i32,
    pub count: i64,
    pub chance: i32,
}

/// `CrossEventManager`.
#[derive(Debug)]
pub struct CrossEvent {
    /// `(cell id, reward id, amount)`, in file order.
    pub regular: Vec<(i32, i32, i32)>,
    pub advanced: Vec<AdvancedReward>,
    /// `_rewardsAvailable`: the rows earned, by account.
    pub rewards: HashMap<String, Vec<i32>>,
    pub ticket_id: i32,
    pub display_id: i32,
    pub end_time: i32,
    pub daily_resets: i32,
    pub reset_cost: i32,
}

impl Default for CrossEvent {
    fn default() -> Self {
        Self {
            regular: Vec::new(),
            advanced: Vec::new(),
            rewards: HashMap::new(),
            ticket_id: 72458,
            display_id: 1,
            end_time: 0,
            daily_resets: 0,
            reset_cost: 0,
        }
    }
}

/// A player's board: `_crossCell` and `_crossAdvancedReward`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Board {
    pub cells: Vec<i32>,
    pub advanced: i32,
}

/// The script's constructor.
pub(crate) fn init(world: &mut World, now: i64) {
    let Some(ev) = world.long_time_events.get(SCRIPT) else {
        return;
    };
    if !ev.is_event_period() {
        return;
    }
    let end = ev.end.unwrap_or(now);
    let path = format!("{}{DATA_FILE}", world.data.root);
    let content = std::fs::read_to_string(path).unwrap_or_default();
    parse(&mut world.cross_event, &content);
    world.cross_event.end_time = ((end - now) / 1000) as i32;
    tracing::info!(
        "CrossEvent: Loaded: {} normal rewards, {} advanced rewards.",
        world.cross_event.regular.len(),
        world.cross_event.advanced.len()
    );
}

/// `parseDocument`.
pub(crate) fn parse(ce: &mut CrossEvent, content: &str) {
    ce.regular.clear();
    ce.advanced.clear();
    let mut text_of: Option<String> = None;
    let mut in_advanced = false;
    for event in xml::events(content) {
        match event {
            Event::Start(ref e) | Event::Empty(ref e) => {
                let name = e.name().as_ref().to_string();
                match name.as_str() {
                    "displayId" | "ticketId" | "dailyResets" | "dailyResetsCostAmount" => {
                        text_of = Some(name);
                    }
                    "advancedRewards" => in_advanced = matches!(event, Event::Start(_)),
                    "cell" => ce.regular.push((
                        xml::attr_i32(e, "id").unwrap_or(0),
                        xml::attr_i32(e, "rewardId").unwrap_or(0),
                        xml::attr_i32(e, "rewardAmount").unwrap_or(0),
                    )),
                    "item" if in_advanced => ce.advanced.push(AdvancedReward {
                        item_id: xml::attr_i32(e, "id").unwrap_or(0),
                        count: xml::attr_i64(e, "count").unwrap_or(1),
                        chance: (xml::attr_f64(e, "chance").unwrap_or(0.0) * 1000.0) as i32,
                    }),
                    _ => {}
                }
            }
            Event::Text(ref t) => {
                let Some(name) = text_of.take() else { continue };
                let text: &str = t.as_ref();
                let Ok(v) = text.trim().parse::<i32>() else {
                    continue;
                };
                match name.as_str() {
                    "displayId" => ce.display_id = v,
                    "ticketId" => ce.ticket_id = v,
                    "dailyResets" => ce.daily_resets = v,
                    _ => ce.reset_cost = v,
                }
            }
            Event::End(ref e) => {
                if e.name().as_ref() == "advancedRewards" {
                    in_advanced = false;
                }
                text_of = None;
            }
            _ => {}
        }
    }
}

fn account_of(world: &World, player: i32) -> String {
    world
        .objects
        .get_component::<Player>(&player)
        .map(|p| p.account.clone())
        .unwrap_or_default()
}

/// `StatSet.getIntegerList`: a comma list; a bad entry throws, which the
/// port reads as an empty list.
fn int_list(world: &World, player: i32, key: &str) -> Vec<i32> {
    helpers::player_var(world, player, key)
        .and_then(|v| v.split(',').map(|t| t.parse().ok()).collect())
        .unwrap_or_default()
}

/// `StatSet.setIntegerList`: an empty list removes the key.
fn set_int_list(world: &mut World, player: i32, key: &str, list: &[i32]) {
    if list.is_empty() {
        helpers::unset_player_var(world, player, key);
    } else {
        let s: Vec<String> = list.iter().map(i32::to_string).collect();
        helpers::set_player_var(world, player, key, s.join(","));
    }
}

/// `storeCrossEvent`, done as the board changes: the variables are what the
/// character's save writes.
fn store(world: &mut World, player: i32) {
    let board = world.cross_boards.get(&player).cloned().unwrap_or_default();
    let account = account_of(world, player);
    let rewards = world
        .cross_event
        .rewards
        .get(&account)
        .cloned()
        .unwrap_or_default();
    set_int_list(world, player, CELLS_VAR, &board.cells);
    set_int_list(world, player, REWARDS_VAR, &rewards);
    helpers::set_player_var_int(world, player, ADVANCED_VAR, board.advanced);
}

/// `restoreCrossEvent` at login, whatever the dates; then, in period, the
/// script's login packets.
pub(crate) fn on_login(world: &mut World, client_id: u32, player: i32) {
    let account = account_of(world, player);
    world.cross_event.rewards.remove(&account);
    let cells = int_list(world, player, CELLS_VAR);
    let rewards = int_list(world, player, REWARDS_VAR);
    if !rewards.is_empty() {
        world
            .cross_event
            .rewards
            .entry(account)
            .or_default()
            .extend(rewards);
    }
    let advanced = helpers::player_var_int(world, player, ADVANCED_VAR, 0);
    world.cross_boards.insert(player, Board { cells, advanced });
    if world.long_time_events.is_event_period(SCRIPT) {
        send_data_and_info(world, client_id, player);
    }
}

/// The board leaves memory with the character.
pub(crate) fn on_logout(world: &mut World, player: i32) {
    world.cross_boards.remove(&player);
}

/// `getPlayerResetCount`.
fn reset_count(world: &World, player: i32) -> i32 {
    helpers::player_var_int(
        world,
        player,
        DAILY_RESET_VAR,
        world.cross_event.daily_resets,
    )
}

/// `new ExCrossEventInfo(player)`.
fn info(world: &World, player: i32) -> Vec<u8> {
    let ce = &world.cross_event;
    let board = world.cross_boards.get(&player).cloned().unwrap_or_default();
    let mut open = [false; 16];
    for &c in &board.cells {
        if let Some(slot) = usize::try_from(c).ok().and_then(|i| open.get_mut(i)) {
            *slot = true;
        }
    }
    sp::ex_cross_event_info(&sp::CrossEventInfo {
        open,
        coupons: inventory::count_of(world, player, ce.ticket_id) as i32,
        advanced: board.advanced,
        resets_left: reset_count(world, player),
        daily_resets: ce.daily_resets,
        end_time: ce.end_time,
    })
}

fn send_data_and_info(world: &mut World, client_id: u32, player: i32) {
    let ce = &world.cross_event;
    let cells: Vec<(i32, i64)> = ce
        .regular
        .iter()
        .map(|&(_, id, amount)| (id, i64::from(amount)))
        .collect();
    let advanced: Vec<(i32, i64)> = ce.advanced.iter().map(|a| (a.item_id, a.count)).collect();
    let data = sp::ex_cross_event_data(&cells, &advanced, i64::from(ce.reset_cost), ce.display_id);
    helpers::send_to_client(world, client_id, data);
    let pkt = info(world, player);
    helpers::send_to_client(world, client_id, pkt);
}

/// `RequestCrossEventInfo`.
pub(crate) fn handle_info(world: &mut World, client_id: u32) {
    if let Some(player) = helpers::player_of(world, client_id) {
        send_data_and_info(world, client_id, player);
    }
}

/// `RequestCrossEventNormalReward`: a coupon opens a random closed cell.
pub(crate) fn handle_normal_reward(world: &mut World, client_id: u32) {
    let Some(player) = helpers::player_of(world, client_id) else {
        return;
    };
    let ticket = world.cross_event.ticket_id;
    // `getGameTickets`: the first stack's count, cast to int.
    if inventory::count_of(world, player, ticket) as i32 == 0 {
        return;
    }
    inventory::destroy_item_by_item_id(world, client_id, player, ticket, 1, false);
    let mut board = world.cross_boards.get(&player).cloned().unwrap_or_default();
    // A full board recurses until the stack overflows.
    if board.cells.len() >= 16 {
        return;
    }
    let (cell, reward) = loop {
        let cell = world.roll(16);
        let Some(&(_, reward_id, amount)) = world.cross_event.regular.get(cell as usize) else {
            return;
        };
        if !board.cells.contains(&cell) {
            break (cell, (reward_id, amount));
        }
    };
    board.cells.push(cell);
    world.cross_boards.insert(player, board);
    let (vertical, horizontal) = (cell / 4, cell % 4);
    if reward.1 > 0 {
        helpers::send_to_client(
            world,
            client_id,
            sp::ex_cross_event_normal_reward(vertical, horizontal, reward.1),
        );
        let pkt = info(world, player);
        helpers::send_to_client(world, client_id, pkt);
        inventory::give_item_with_earned_message(
            world,
            client_id,
            player,
            reward.0,
            i64::from(reward.1),
        );
    }
    check_advanced_reward(world, client_id, player);
    store(world, player);
}

/// `checkAdvancedRewardAvailable`: rows 1 to 4 are the horizontals, 5 to 8
/// the verticals.
fn check_advanced_reward(world: &mut World, client_id: u32, player: i32) {
    let account = account_of(world, player);
    let cells = world
        .cross_boards
        .get(&player)
        .map(|b| b.cells.clone())
        .unwrap_or_default();
    for line in 0..8 {
        let reward = line + 1;
        let full = cells
            .iter()
            .filter(|&&c| {
                if line < 4 {
                    c % 4 == line
                } else {
                    c / 4 == line - 4
                }
            })
            .count()
            == 4;
        let earned = world
            .cross_event
            .rewards
            .get(&account)
            .is_some_and(|r| r.contains(&reward));
        if !earned && full {
            world
                .cross_event
                .rewards
                .entry(account.clone())
                .or_default()
                .push(reward);
            if let Some(b) = world.cross_boards.get_mut(&player) {
                b.advanced += 1;
            }
        }
    }
    let pkt = info(world, player);
    helpers::send_to_client(world, client_id, pkt);
}

/// `RequestCrossEventRareReward`.
pub(crate) fn handle_rare_reward(world: &mut World, client_id: u32) {
    let Some(player) = helpers::player_of(world, client_id) else {
        return;
    };
    if world.cross_event.advanced.is_empty() {
        return;
    }
    let item = loop {
        let table = world.cross_event.advanced.clone();
        let hits: Vec<AdvancedReward> = table
            .into_iter()
            .filter(|r| world.roll(100_000) <= r.chance)
            .collect();
        if !hits.is_empty() {
            break hits[world.roll(hits.len() as i32) as usize];
        }
    };
    helpers::send_to_client(
        world,
        client_id,
        sp::ex_cross_event_rare_reward(true, item.item_id),
    );
    if let Some(b) = world.cross_boards.get_mut(&player) {
        b.advanced -= 1;
    }
    inventory::give_item_with_earned_message(world, client_id, player, item.item_id, item.count);
    let pkt = info(world, player);
    helpers::send_to_client(world, client_id, pkt);
    store(world, player);
}

/// `RequestCrossEventReset`.
pub(crate) fn handle_reset(world: &mut World, client_id: u32) {
    let Some(player) = helpers::player_of(world, client_id) else {
        return;
    };
    let left = reset_count(world, player);
    if left < 1 {
        return;
    }
    helpers::send_to_client(world, client_id, sp::ex_cross_event_reset());
    helpers::set_player_var_int(world, player, DAILY_RESET_VAR, left - 1);
    if let Some(b) = world.cross_boards.get_mut(&player) {
        b.cells.clear();
    }
    let account = account_of(world, player);
    world.cross_event.rewards.remove(&account);
    let pkt = info(world, player);
    helpers::send_to_client(world, client_id, pkt);
    // `getInventory().destroyItemByItemId`: no update packet, and nothing
    // taken from a smaller stack.
    let cost = i64::from(world.cross_event.reset_cost);
    if inventory::count_of(world, player, RESET_ITEM) >= cost
        && let Some(inv) = world.objects.get_component_mut::<Inventory>(&player)
    {
        inv.remove_item(RESET_ITEM, cost);
    }
    store(world, player);
}

/// The script's `onDailyReset`: the reset count back to the full daily
/// allowance, stored and online.
pub(crate) fn on_daily_reset(world: &mut World) {
    if !world.long_time_events.is_event_period(SCRIPT) {
        return;
    }
    let _ = world.db.send(crate::db::DbCommand::DeleteCharVarForAll {
        var: DAILY_RESET_VAR.to_string(),
    });
    let online: Vec<i32> = world.in_game_player_oids().collect();
    for oid in online {
        helpers::unset_player_var(world, oid, DAILY_RESET_VAR);
    }
    tracing::info!("CrossEvent has been reset.");
}

//! Port of the mable board game (`data/xml/MableGameData`'s player half,
//! `MableGamePlayerState.handleCell` and the `mablegame` client packets).
//! Off in this dist; the board is `data::mable_game_data`.
//!
//! Each account walks a board of cells with dice: common dice (item 93885,
//! `commonDiceLimit` of them per round) roll 1–6, enhanced dice (93886) roll
//! 5 or 6. The cell landed on acts by its colour: a buff that grows (40205,
//! up to level 8), a move back or forward, a dice duel with a boss, a prison
//! left only on a 5 or 6 within three rolls, or an item. Reaching the last
//! cell pays the round reward; a reset (10,000 adena here) starts the next
//! round, up to `dailyAvailableRounds`.
//!
//! The states are by account, created on first use, and written every 30
//! minutes (`DailyResetManager.onSave`).
//!
//! Java quirks kept:
//! - Nothing refills the rounds or the common dice but a reset: the
//!   "daily" rounds never come back.
//! - The states are written only by the 30-minute save, not at shutdown, and
//!   that save only updates rows: a state created since its row failed to
//!   insert is never stored.
//! - Closing the game works with it off, and creates the account's state.
//! - A common roll spends a free roll before the die, so a missing die
//!   still costs the free roll. A dice type other than 0 or 1 rolls a common
//!   die without counting it.
//! - Out of prison, the piece moves one cell, whatever the die said.
//! - In the boss duel a lucky number doubles the reward, unless it is adena.
//!   A missing reward line pays 1 adena.
//! - A move cell's step is drawn after its direction; the duel draws the
//!   lucky number, then the player's die, then the boss's.
//! - The pop-up's confirmation moves the piece to the pending cell before
//!   anything else; a buff cell only acts again after a move cell sent the
//!   piece there.
//!
//! Not kept: a board with a gap in its cell ids throws in Java when a piece
//! lands in the gap; here the move shows no colour.

use std::collections::HashMap;

use commons::network::PacketReader;

use crate::data::item_data::ADENA_ID;
use crate::data::mable_game_data::CellColor;
use crate::db::{DbCommand, MableRow};
use crate::game_loop::World;
use crate::game_loop::character::inventory;
use crate::game_loop::helpers;
use crate::model::Player;
use crate::network::server_packets::{self as sp, MableMinigame, MableStateView, sm_ids};

/// `COMMON_DICE_ITEM_ID`.
pub(crate) const COMMON_DICE_ITEM_ID: i32 = 93885;
/// `ENHANCED_DICE_ITEM_ID`.
pub(crate) const ENHANCED_DICE_ITEM_ID: i32 = 93886;
/// `MIN_PRISON_DICE` / `MAX_PRISON_DICE`.
const MIN_PRISON_DICE: i32 = 5;
const MAX_PRISON_DICE: i32 = 6;
/// `BUFF_ID`, levels 1–8.
pub(crate) const BUFF_ID: i32 = 40205;
const BUFF_MAX_LEVEL: i32 = 8;

/// `MableGamePlayerState`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MableState {
    pub round: i32,
    pub current_cell_id: i32,
    pub remain_common_dice: i32,
    pub remain_prison_rolls: i32,
    /// -1 for none.
    pub pending_cell_popup: i32,
    pub pending_reward: Option<(i32, i64)>,
    pub moved: bool,
}

impl MableState {
    fn new(round: i32, cell: i32, dice: i32, prison: i32) -> Self {
        Self {
            round,
            current_cell_id: cell,
            remain_common_dice: dice,
            remain_prison_rolls: prison,
            pending_cell_popup: -1,
            pending_reward: None,
            moved: false,
        }
    }

    fn row(&self, account_name: &str) -> MableRow {
        MableRow {
            account_name: account_name.to_owned(),
            round: self.round,
            current_cell_id: self.current_cell_id,
            remain_common_dice: self.remain_common_dice,
            remain_prison_rolls: self.remain_prison_rolls,
        }
    }
}

/// The boot load, kept only with the game on and nothing loaded yet.
pub(crate) fn on_loaded(world: &mut World, rows: Vec<MableRow>) {
    if !world.data.mable_game.enabled || !world.mable_states.is_empty() {
        return;
    }
    world.mable_states = rows
        .into_iter()
        .map(|r| {
            let state = MableState::new(
                r.round,
                r.current_cell_id,
                r.remain_common_dice,
                r.remain_prison_rolls,
            );
            (r.account_name, state)
        })
        .collect::<HashMap<_, _>>();
    tracing::info!("MableGameData: {} player states.", world.mable_states.len());
}

/// `save`, from the 30-minute `onSave`.
pub(crate) fn save(world: &World) {
    if !world.data.mable_game.enabled {
        return;
    }
    let rows: Vec<MableRow> = world
        .mable_states
        .iter()
        .map(|(account, s)| s.row(account))
        .collect();
    let _ = world.db.send(DbCommand::SaveMableGame { rows });
}

fn account_of(world: &World, oid: i32) -> Option<String> {
    world
        .objects
        .get_component::<Player>(&oid)
        .map(|p| p.account.clone())
}

/// `getPlayerState`: the account's state, created and inserted on first use.
fn state_mut<'a>(world: &'a mut World, account: &str) -> &'a mut MableState {
    if !world.mable_states.contains_key(account) {
        let state = MableState::new(1, 1, world.data.mable_game.common_dice_limit, 0);
        let _ = world.db.send(DbCommand::InsertMableGame {
            row: state.row(account),
        });
        world.mable_states.insert(account.to_owned(), state);
    }
    world.mable_states.get_mut(account).expect("inserted above")
}

fn cell_type(world: &World, cell_id: i32) -> i32 {
    world
        .data
        .mable_game
        .cell(cell_id)
        .map_or(0, |c| c.color.client_id())
}

fn send_player_state(world: &mut World, oid: i32, account: &str) {
    let state = state_mut(world, account).clone();
    let data = &world.data.mable_game;
    let packet = sp::ex_mable_game_show_player_state(&MableStateView {
        round: state.round,
        current_cell_id: state.current_cell_id,
        remain_common_dice: state.remain_common_dice,
        common_dice_limit: data.common_dice_limit,
        highest_cell_id: data.highest_cell_id(),
        daily_available_rounds: data.daily_available_rounds,
        round_reward: data.round_reward,
        reset_items: &data.reset_items,
    });
    helpers::send_to_player(world, oid, packet);
}

fn send_prison(world: &World, oid: i32, remain: i32) {
    helpers::send_to_player(
        world,
        oid,
        sp::ex_mable_game_prison(MIN_PRISON_DICE, MAX_PRISON_DICE, remain),
    );
}

/// `EnterWorld`'s mable block: the game's button, with the game on.
pub(crate) fn on_enter_world(world: &World, oid: i32) {
    if world.data.mable_game.enabled {
        helpers::send_to_player(world, oid, sp::ex_mable_game_ui_launcher());
    }
}

/// `MableGamePlayerState.handleCell`.
fn handle_cell(world: &mut World, oid: i32, account: &str, cell_id: i32) {
    let Some(cell) = world.data.mable_game.cell(cell_id).cloned() else {
        return;
    };
    match cell.color {
        CellColor::LightBlue => {
            if cell.id == world.data.mable_game.highest_cell_id()
                && let Some(reward) = world.data.mable_game.round_reward
            {
                let s = state_mut(world, account);
                s.pending_cell_popup = cell.id;
                s.pending_reward = Some(reward);
                helpers::send_to_player(
                    world,
                    oid,
                    sp::ex_mable_game_reward_item(reward.0, reward.1),
                );
            }
        }
        CellColor::Yellow => {
            let back = world.roll(2) == 1;
            let step = cell.params[world.roll(cell.params.len() as i32) as usize];
            let highest = world.data.mable_game.highest_cell_id();
            let new_cell = if back {
                (cell.id - step).max(1)
            } else {
                (cell.id + step).min(highest)
            };
            let s = state_mut(world, account);
            s.pending_cell_popup = new_cell;
            s.current_cell_id = new_cell;
            s.moved = true;
            let kind = cell_type(world, new_cell);
            helpers::send_to_player(
                world,
                oid,
                sp::ex_mable_game_move(new_cell - cell.id, new_cell, kind),
            );
        }
        CellColor::Purple => {
            let current = crate::game_loop::skills::effects::maybe_buff_level(world, oid, BUFF_ID)
                .unwrap_or(0);
            let level = (current + 1).min(BUFF_MAX_LEVEL);
            if let Some(skill) = crate::game_loop::skills::skill_by_id(world, BUFF_ID, level) {
                crate::game_loop::skills::effects::apply_skill_effects(world, oid, oid, &skill);
            }
            helpers::send_to_player(world, oid, sp::ex_mable_game_skill_info(BUFF_ID, level));
        }
        CellColor::Red | CellColor::BurningRed => {
            let lucky_number = 1 + world.roll(6);
            let dice = 1 + world.roll(6);
            let boss_dice = 1 + world.roll(6);
            let (result, index) = if dice < boss_dice {
                (0, 0)
            } else if dice == boss_dice {
                (2, 1)
            } else {
                (1, 2)
            };
            let is_lucky = lucky_number == dice;
            let (item_id, base) = cell.rewards.get(index).copied().unwrap_or((ADENA_ID, 1));
            let count = base
                * if is_lucky && item_id != ADENA_ID {
                    2
                } else {
                    1
                };
            let s = state_mut(world, account);
            s.pending_cell_popup = cell.id;
            s.pending_reward = Some((item_id, count));
            helpers::send_to_player(
                world,
                oid,
                sp::ex_mable_game_minigame(&MableMinigame {
                    boss_type: cell.params[0],
                    lucky_number,
                    dice,
                    boss_dice,
                    result,
                    is_lucky,
                    item_id,
                    count,
                }),
            );
        }
        CellColor::DarkRed => {
            crate::game_loop::skills::effects::handle_buff_expire(world, oid, BUFF_ID);
            state_mut(world, account).remain_prison_rolls = 3;
            send_prison(world, oid, 3);
        }
        CellColor::Green => {
            if let Some(&reward) = cell.rewards.first() {
                let s = state_mut(world, account);
                s.pending_cell_popup = cell.id;
                s.pending_reward = Some(reward);
                helpers::send_to_player(
                    world,
                    oid,
                    sp::ex_mable_game_reward_item(reward.0, reward.1),
                );
            }
        }
        CellColor::DarkPurple => {
            crate::game_loop::skills::effects::handle_buff_expire(world, oid, BUFF_ID);
        }
    }
}

/// `ExRequestMableGameOpen`.
pub(crate) fn handle_open(world: &mut World, client_id: u32) {
    if !world.data.mable_game.enabled {
        return;
    }
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    let Some(account) = account_of(world, oid) else {
        return;
    };
    send_player_state(world, oid, &account);
    let prison = state_mut(world, &account).remain_prison_rolls;
    if prison > 0 {
        send_prison(world, oid, prison);
    }
}

/// `ExRequestMableGameRollDice`.
pub(crate) fn handle_roll_dice(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(dice_type) = PacketReader::new(body).read_u8().map(|b| b as i8) else {
        return;
    };
    if !world.data.mable_game.enabled {
        return;
    }
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    let Some(account) = account_of(world, oid) else {
        return;
    };
    let highest = world.data.mable_game.highest_cell_id();
    let s = state_mut(world, &account);
    s.moved = false;
    if s.current_cell_id >= highest {
        return;
    }
    if dice_type == 0 {
        if s.remain_common_dice <= 0 {
            return;
        }
        s.remain_common_dice -= 1;
    }
    let die_item = if dice_type == 1 {
        ENHANCED_DICE_ITEM_ID
    } else {
        COMMON_DICE_ITEM_ID
    };
    if !inventory::destroy_item_by_item_id(world, client_id, oid, die_item, 1, true) {
        return;
    }
    let mut dice = if dice_type == 1 {
        5 + world.roll(2)
    } else {
        1 + world.roll(6)
    };
    let mut dice_changed = false;
    let s = state_mut(world, &account).clone();
    if s.remain_prison_rolls > 0 {
        let next = s.current_cell_id + 1;
        if (MIN_PRISON_DICE..=MAX_PRISON_DICE).contains(&dice) {
            state_mut(world, &account).remain_prison_rolls = 0;
            let kind = cell_type(world, next);
            helpers::send_to_player(
                world,
                oid,
                sp::ex_mable_game_dice_result(dice, next, kind, s.remain_common_dice),
            );
            dice = 1;
            dice_changed = true;
        } else {
            let remain = s.remain_prison_rolls - 1;
            state_mut(world, &account).remain_prison_rolls = remain;
            if remain <= 0 {
                let kind = cell_type(world, next);
                helpers::send_to_player(
                    world,
                    oid,
                    sp::ex_mable_game_dice_result(dice, next, kind, s.remain_common_dice),
                );
                dice = 1;
                dice_changed = true;
            } else {
                let kind = cell_type(world, s.current_cell_id);
                helpers::send_to_player(
                    world,
                    oid,
                    sp::ex_mable_game_dice_result(
                        dice,
                        s.current_cell_id,
                        kind,
                        s.remain_common_dice,
                    ),
                );
                send_prison(world, oid, remain);
                return;
            }
        }
    }
    let new_cell = (s.current_cell_id + dice).min(highest);
    state_mut(world, &account).current_cell_id = new_cell;
    if !dice_changed {
        let kind = cell_type(world, new_cell);
        helpers::send_to_player(
            world,
            oid,
            sp::ex_mable_game_dice_result(dice, new_cell, kind, s.remain_common_dice),
        );
    }
    handle_cell(world, oid, &account, new_cell);
}

/// `ExRequestMableGamePopupOk`.
pub(crate) fn handle_popup_ok(world: &mut World, client_id: u32, body: &[u8]) {
    // The cell type, unused.
    if PacketReader::new(body).read_u8().is_none() {
        return;
    }
    if !world.data.mable_game.enabled {
        return;
    }
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    let Some(account) = account_of(world, oid) else {
        return;
    };
    let pending = state_mut(world, &account).pending_cell_popup;
    if pending < 1 {
        return;
    }
    let Some(color) = world.data.mable_game.cell(pending).map(|c| c.color) else {
        return;
    };
    let s = state_mut(world, &account);
    s.current_cell_id = pending;
    s.pending_cell_popup = -1;
    let (reward, moved) = (s.pending_reward, s.moved);
    match color {
        CellColor::LightBlue | CellColor::Green | CellColor::Red | CellColor::BurningRed => {
            if let Some((item_id, count)) = reward {
                inventory::give_item_with_earned_message(world, client_id, oid, item_id, count);
                state_mut(world, &account).pending_reward = None;
            } else if moved {
                handle_cell(world, oid, &account, pending);
            }
        }
        CellColor::Yellow => {}
        CellColor::Purple => {
            if moved {
                handle_cell(world, oid, &account, pending);
            }
        }
        CellColor::DarkRed | CellColor::DarkPurple => {
            tracing::warn!(
                "ExRequestMableGamePopupOk: Unhandled Cell Id:{pending} Color:{color:?}"
            );
        }
    }
}

/// `ExRequestMableGameReset`: the next round.
pub(crate) fn handle_reset(world: &mut World, client_id: u32, body: &[u8]) {
    // The reset item type, always 1.
    if PacketReader::new(body).read_i32().is_none() {
        return;
    }
    if !world.data.mable_game.enabled {
        return;
    }
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    let Some(account) = account_of(world, oid) else {
        return;
    };
    let highest = world.data.mable_game.highest_cell_id();
    let rounds = world.data.mable_game.daily_available_rounds;
    let s = state_mut(world, &account);
    if s.current_cell_id < highest || s.round == rounds {
        return;
    }
    let items = world.data.mable_game.reset_items.clone();
    if items
        .iter()
        .any(|&(id, count)| inventory::count_of(world, oid, id) < count)
    {
        helpers::send_sm_bare_to_client(world, client_id, sm_ids::INCORRECT_ITEM_COUNT);
        return;
    }
    for (id, count) in items {
        if !inventory::destroy_item_by_item_id(world, client_id, oid, id, count, true) {
            helpers::send_sm_bare_to_client(world, client_id, sm_ids::INCORRECT_ITEM_COUNT);
            return;
        }
    }
    let limit = world.data.mable_game.common_dice_limit;
    let s = state_mut(world, &account);
    s.round += 1;
    s.current_cell_id = 1;
    s.remain_common_dice = limit;
    send_player_state(world, oid, &account);
}

/// `ExRequestMableGameClose`: the pending pop-up dropped.
pub(crate) fn handle_close(world: &mut World, client_id: u32) {
    let Some(oid) = world.player_oid(client_id) else {
        return;
    };
    let Some(account) = account_of(world, oid) else {
        return;
    };
    let s = state_mut(world, &account);
    s.moved = false;
    s.pending_cell_popup = -1;
    s.pending_reward = None;
}

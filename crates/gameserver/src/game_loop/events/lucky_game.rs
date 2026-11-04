//! Port of `RequestLuckyGamePlay`: Eve the Fortune Teller's game
//! (`events/EveTheFortuneTeller` opens it). Each reading spends one ticket
//! and rolls the common table. Games 40 to 50 of a player's run of fifty may
//! also roll the rare table, once per run, and the fiftieth gives a rare
//! outright. Every reading also counts toward a server-wide game number; the
//! unique rewards go to whoever plays the matching number.
//!
//! Java quirks kept:
//! - A type past `LUXURY` is out of the enum's bounds and the request is
//!   dropped; type 0 (`NONE`) plays the normal game and reports type 0.
//! - The common tables' chances sum to a fraction of a percent, so most
//!   readings give nothing.
//! - The black-cat flag (rare already won) is set but never cleared, so a
//!   player who wins a rare never rolls the rare table again.
//! - The fiftieth game gives its rare even when the roll in the same game
//!   just gave one.
//! - The capacity check counts reward grades, not items, and the weight
//!   check counts one of each reward whatever its count.
//! - Only the first unique reward of a play is given (and announced); the
//!   rest are shown in the result but never handed out.
//! - The server-wide game number starts again from 0 at every boot.

use crate::data::lucky_game_data::ChanceReward;
use crate::game_loop::character::inventory;
use crate::game_loop::helpers;
use crate::network::server_packets::{self as sp, SmParam, sm_ids};
use crate::world::World;

pub(crate) const FORTUNE_READING_TICKET: i32 = 23767;
pub(crate) const LUXURY_FORTUNE_READING_TICKET: i32 = 23768;
/// `PlayerVariables.FORTUNE_TELLING_VARIABLE`.
pub(crate) const FORTUNE_TELLING_VARIABLE: &str = "FortuneTelling";
/// `PlayerVariables.FORTUNE_TELLING_BLACK_CAT_VARIABLE`.
pub(crate) const FORTUNE_TELLING_BLACK_CAT_VARIABLE: &str = "FortuneTellingBlackCat";
/// `LuckyGameType` ordinals.
pub(crate) const NORMAL: i32 = 1;
pub(crate) const LUXURY: i32 = 2;
/// `LuckyGameItemType` client ids.
const COMMON: i32 = 1;
const UNIQUE: i32 = 2;
const RARE: i32 = 3;
/// `LuckyGameResultType` client ids.
const SUCCESS: i32 = 1;
const INVALID_ITEM_COUNT: i32 = -1;
const INVALID_CAPACITY: i32 = -2;

fn ticket_of(game_type: i32) -> i32 {
    if game_type == LUXURY {
        LUXURY_FORTUNE_READING_TICKET
    } else {
        FORTUNE_READING_TICKET
    }
}

/// The first reward whose running chance reaches a `100 * nextDouble` roll.
fn roll_table(world: &World, table: &[ChanceReward]) -> Option<(i32, i64)> {
    let chance = 100.0 * world.roll_f64();
    let mut total = 0.0;
    for r in table {
        total += r.chance;
        if total >= chance {
            return Some((r.item_id, r.count));
        }
    }
    None
}

/// `RequestLuckyGamePlay`.
pub(crate) fn handle_play(world: &mut World, client_id: u32, body: &[u8]) {
    let mut r = commons::network::PacketReader::new(body);
    let (Some(game_type), Some(reading)) = (r.read_i32(), r.read_i32()) else {
        return;
    };
    let game_type = game_type.clamp(0, 3);
    if game_type == 3 {
        return;
    }
    let reading = reading.clamp(0, 50);
    let Some(player) = helpers::player_of(world, client_id) else {
        return;
    };
    let index = if game_type == LUXURY { 102 } else { 2 };
    let Some(game) = world.data.lucky_game.get(index).cloned() else {
        return;
    };
    let ticket = ticket_of(game_type);
    if inventory::count_of(world, player, ticket) < i64::from(reading) {
        helpers::send_to_client(
            world,
            client_id,
            sp::system_message_with(
                sm_ids::YOU_DO_NOT_HAVE_ENOUGH_TICKETS_YOU_CANNOT_CONTINUE_THE_GAME,
                &[],
            ),
        );
        helpers::send_to_client(
            world,
            client_id,
            sp::ex_betting_lucky_game_result(INVALID_ITEM_COUNT, game_type, 0, &[]),
        );
        return;
    }

    let mut play_count = helpers::player_var_int(world, player, FORTUNE_TELLING_VARIABLE, 0);
    let mut black_cat = helpers::player_var(world, player, FORTUNE_TELLING_BLACK_CAT_VARIABLE)
        .is_some_and(|v| v.eq_ignore_ascii_case("true"));
    // `EnumMap<LuckyGameItemType, List>`: grade order.
    let mut common: Vec<(i32, i64)> = Vec::new();
    let mut unique: Vec<(i32, i64)> = Vec::new();
    let mut rare: Vec<(i32, i64)> = Vec::new();
    for _ in 0..reading {
        if let Some(item) = roll_table(world, &game.common) {
            common.push(item);
        }
        play_count += 1;
        if play_count >= game.min_modify_game && play_count <= game.max_modify_game && !black_cat {
            if let Some(item) = roll_table(world, &game.modify) {
                rare.push(item);
                black_cat = true;
            }
            if play_count == game.max_modify_game && !game.modify.is_empty() {
                let pick = &game.modify[world.roll(game.modify.len() as i32) as usize];
                rare.push((pick.item_id, pick.count));
                black_cat = true;
            }
        }
    }

    let grades = [&common, &rare].iter().filter(|l| !l.is_empty()).count() as i64;
    let total_weight: i64 = common
        .iter()
        .chain(&rare)
        .map(|&(id, _)| {
            world
                .data
                .item_data
                .get(id)
                .map_or(0, |t| i64::from(t.weight))
        })
        .sum();
    if grades > 0
        && (!crate::game_loop::stats::weight::validate_capacity(world, player, grades)
            || !crate::game_loop::stats::weight::validate_weight(world, player, total_weight))
    {
        helpers::send_to_client(
            world,
            client_id,
            sp::ex_betting_lucky_game_result(INVALID_CAPACITY, game_type, 0, &[]),
        );
        helpers::send_to_client(
            world,
            client_id,
            sp::system_message_with(sm_ids::YOUR_INVENTORY_IS_EITHER_FULL_OR_OVERWEIGHT, &[]),
        );
        return;
    }
    if !inventory::destroy_item_by_item_id(
        world,
        client_id,
        player,
        ticket,
        i64::from(reading),
        true,
    ) {
        helpers::send_to_client(
            world,
            client_id,
            sp::ex_betting_lucky_game_result(INVALID_ITEM_COUNT, game_type, 0, &[]),
        );
        return;
    }
    for _ in 0..reading {
        world.lucky_game_plays += 1;
        let number = world.lucky_game_plays;
        for u in game.unique.iter().filter(|u| u.points == number) {
            unique.push((u.item_id, u.count));
        }
    }

    let shown: Vec<(i32, i32, i64)> = [(COMMON, &common), (UNIQUE, &unique), (RARE, &rare)]
        .into_iter()
        .flat_map(|(grade, list)| list.iter().map(move |&(id, count)| (grade, id, count)))
        .collect();
    let left = inventory::count_of(world, player, ticket) as i32;
    helpers::send_to_client(
        world,
        client_id,
        sp::ex_betting_lucky_game_result(SUCCESS, game_type, left, &shown),
    );
    for &(id, count) in &common {
        inventory::give_item_with_earned_message(world, client_id, player, id, count);
    }
    if let Some(&(id, count)) = unique.first() {
        inventory::give_item_with_earned_message(world, client_id, player, id, count);
        let msg = if game_type == LUXURY {
            sm_ids::CONGRATULATIONS_C1_HAS_OBTAINED_S2_X_S3_IN_THE_PREMIUM_LUCKY_GAME
        } else {
            sm_ids::CONGRATULATIONS_C1_HAS_OBTAINED_S2_X_S3_IN_THE_STANDARD_LUCKY_GAME
        };
        let pkt = sp::system_message_with(
            msg,
            &[
                SmParam::PlayerName(helpers::player_name_or_empty(world, player)),
                SmParam::Long(count),
                SmParam::ItemName(id),
            ],
        );
        crate::game_loop::net::broadcast::broadcast_including_self(world, player, &pkt);
    }
    for &(id, count) in &rare {
        inventory::give_item_with_earned_message(world, client_id, player, id, count);
    }
    inventory::send_inventory_item_list(world, player);

    let stored = if play_count >= 50 {
        play_count - 50
    } else {
        play_count
    };
    helpers::set_player_var_int(world, player, FORTUNE_TELLING_VARIABLE, stored);
    if black_cat && play_count < 50 {
        helpers::set_player_var(world, player, FORTUNE_TELLING_BLACK_CAT_VARIABLE, "true");
    }
}

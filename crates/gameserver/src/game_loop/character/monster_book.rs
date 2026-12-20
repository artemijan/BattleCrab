//! The Monster Book: `Player.updateMonsterBook` and its neighbours, the script
//! `MonsterBook` and `clientpackets/monsterbook`.

use crate::data::monster_book::Card;
use crate::game_loop::helpers::{
    level_of, player_var_int, send_sm_to_player, send_to_player, set_player_var_int,
};
use crate::game_loop::party;
use crate::game_loop::space::position::maybe_position;
use crate::network::server_packets::{self, SmParam, opcodes, sm_ids};
use crate::world::World;

const MIN_LEVEL: i32 = 99;
const RANGE: f64 = 2500.0;

fn kills(world: &World, player: i32, card: i32) -> i32 {
    player_var_int(world, player, &format!("MONSTER_BOOK_KILLS_{card}"), 0)
}

/// The rewards taken, of four.
fn rewarded(world: &World, player: i32, card: i32) -> usize {
    player_var_int(world, player, &format!("MONSTER_BOOK_LEVEL_{card}"), 0).max(0) as usize
}

fn may_reward(world: &World, player: i32, card: &Card) -> bool {
    card.rewards
        .get(rewarded(world, player, card.id))
        .is_some_and(|r| kills(world, player, card.id) >= r.kills)
}

/// `MonsterBook.onKill`: everyone of the killer's party or channel nearby.
pub(crate) fn on_kill(world: &mut World, killer: i32, npc_id: i32) {
    let Some(card) = world.data.monster_book.by_monster(npc_id).cloned() else {
        return;
    };
    let Some(at) = maybe_position(world, killer) else {
        return;
    };
    let members = match party::command_channel::party_id_of(world, killer) {
        Some(id) => party::command_channel::cc_or_party_members(world, id),
        None => vec![killer],
    };
    for member in members {
        let near = maybe_position(world, member)
            .is_some_and(|p| f64::from(p.x - at.x).hypot(f64::from(p.y - at.y)) < RANGE);
        if near && level_of(world, member).is_some_and(|l| l >= MIN_LEVEL) {
            count(world, member, &card);
        }
    }
}

/// `Player.updateMonsterBook`, up to what the last reward asks for.
fn count(world: &mut World, player: i32, card: &Card) {
    let killed = kills(world, player, card.id);
    if card.rewards.last().is_none_or(|r| killed >= r.kills) {
        return;
    }
    let name = format!("MONSTER_BOOK_KILLS_{}", card.id);
    set_player_var_int(world, player, &name, killed + 1);
    // "in case it is open"
    send_bare(world, player, opcodes::EX_MONSTER_BOOK_CLOSE_FORCE);
    if may_reward(world, player, card) {
        send_bare(world, player, opcodes::EX_MONSTER_BOOK_REWARD_ICON);
    }
}

fn send_bare(world: &World, player: i32, opcode: i16) {
    send_to_player(world, player, server_packets::ex_compound_bare(opcode));
}

fn send_book(world: &World, player: i32) {
    let cards: Vec<(i32, i32, i32)> = world
        .data
        .monster_book
        .cards
        .iter()
        .map(|c| {
            let taken = rewarded(world, player, c.id) as i32;
            (c.id, taken, kills(world, player, c.id))
        })
        .filter(|&(_, _, kills)| kills > 0)
        .collect();
    send_to_player(world, player, server_packets::ex_monster_book(&cards));
}

/// `RequestMonsterBookOpen` (ex 0x12D).
pub(crate) fn handle_open(world: &World, client_id: u32) {
    if let Some(player) = world.player_oid(client_id) {
        send_to_player(
            world,
            player,
            server_packets::ex_monster_book_open_result(true),
        );
        send_book(world, player);
    }
}

/// `RequestMonsterBookClose` (ex 0x12E).
pub(crate) fn handle_close(world: &World, client_id: u32) {
    if let Some(player) = world.player_oid(client_id) {
        send_bare(world, player, opcodes::EX_MONSTER_BOOK_CLOSE_FORCE);
    }
}

/// `RequestMonsterBookReward` (ex 0x12F) → `Player.rewardMonsterBook`. F261: a
/// card without one, or with all four taken, threw an exception.
pub(crate) fn handle_reward(world: &mut World, client_id: u32, body: &[u8]) {
    let Some(card_id) = commons::network::PacketReader::new(body).read_i16() else {
        return;
    };
    let Some(player) = world.player_oid(client_id) else {
        return;
    };
    if level_of(world, player).is_none_or(|l| l < MIN_LEVEL) {
        send_sm_to_player(
            world,
            player,
            sm_ids::ONLY_CHARACTERS_OF_LEVEL_S1_OR_HIGHER_ARE_ELIGIBLE_FOR_REWARDS,
            &[SmParam::Int(MIN_LEVEL)],
        );
        return;
    }
    let Some(card) = world
        .data
        .monster_book
        .by_id(card_id.into())
        .cloned()
        .filter(|card| may_reward(world, player, card))
    else {
        return;
    };
    let taken = rewarded(world, player, card.id);
    let reward = card.rewards[taken];
    let name = format!("MONSTER_BOOK_LEVEL_{}", card.id);
    set_player_var_int(world, player, &name, taken as i32 + 1);
    crate::game_loop::death::add_exp_and_sp(
        world,
        player,
        reward.exp as f64,
        reward.sp as f64,
        false,
    );
    super::faction::add_points(world, player, card.faction, reward.points);
    send_book(world, player);
}

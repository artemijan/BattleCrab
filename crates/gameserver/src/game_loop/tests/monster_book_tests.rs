//! The Monster Book (R21), on the shipped cards.

use super::*;
use crate::game_loop::character::monster_book;
use crate::network::server_packets::{opcodes, sm_ids};

const KILLER: i32 = 8411;
const FRIEND: i32 = 8412;
const FAR: i32 = 8413;
/// Card 1, of the Blackbird Clan.
const MONSTER: i32 = 23812;

fn hunters() -> (World, Vec<UnboundedReceiver<bytes::Bytes>>) {
    let (mut world, ..) = quest_test_world();
    world.data = dist::game_data_owned();
    let mut rxs = Vec::new();
    for (i, (oid, x)) in [(KILLER, 0), (FRIEND, 2000), (FAR, 3000)]
        .into_iter()
        .enumerate()
    {
        rxs.push(ingame_player(&mut world, 1 + i as u32, oid, x, 0, 0));
        let exp = world.data.experience.exp_for_level(99);
        let p = world.objects.get_component_mut::<Player>(&oid).unwrap();
        p.level = 99;
        p.exp = exp;
    }
    make_party(&mut world, &[KILLER, FRIEND, FAR], LootRule::FindersKeepers);
    for rx in &mut rxs {
        drain(rx);
    }
    (world, rxs)
}

fn reward(world: &mut World, card: i16) {
    monster_book::handle_reward(world, 1, &card.to_le_bytes());
}

fn ex(out: &[Vec<u8>], opcode: i16) -> bool {
    out.iter().any(|p| is_ex(p, opcode))
}

#[test]
fn a_kill_counts_for_the_party_near_and_pays_four_times() {
    let (mut world, mut rxs) = hunters();
    let rewards = world.data.monster_book.by_id(1).unwrap().rewards.clone();
    let kills = |world: &World, oid: i32| {
        game_loop::helpers::player_var_int(world, oid, "MONSTER_BOOK_KILLS_1", 0)
    };
    // The first reward is due with the first kill.
    assert_eq!(rewards[0].kills, 1);
    reward(&mut world, 1);
    assert!(!ex(&drain(&mut rxs[0]), opcodes::EX_MONSTER_BOOK), "early");

    monster_book::on_kill(&mut world, KILLER, MONSTER);
    let out = drain(&mut rxs[0]);
    assert!(ex(&out, opcodes::EX_MONSTER_BOOK_CLOSE_FORCE));
    assert!(ex(&out, opcodes::EX_MONSTER_BOOK_REWARD_ICON));
    assert_eq!(kills(&world, KILLER), rewards[0].kills);
    assert_eq!(kills(&world, FRIEND), rewards[0].kills);
    assert_eq!(kills(&world, FAR), 0);

    reward(&mut world, 1);
    assert!(ex(&drain(&mut rxs[0]), opcodes::EX_MONSTER_BOOK));
    let points =
        |world: &World| game_loop::helpers::player_var_int(world, KILLER, "BLACKBIRD_CLAN", 0);
    assert_eq!(points(&world), rewards[0].points);

    monster_book::on_kill(&mut world, KILLER, MONSTER);
    let out = drain(&mut rxs[0]);
    assert!(!ex(&out, opcodes::EX_MONSTER_BOOK_REWARD_ICON), "far off");

    // To the last reward, after which neither a kill nor a request counts.
    game_loop::helpers::set_player_var_int(
        &mut world,
        KILLER,
        "MONSTER_BOOK_KILLS_1",
        rewards[3].kills,
    );
    for _ in 0..5 {
        reward(&mut world, 1);
    }
    monster_book::on_kill(&mut world, KILLER, MONSTER);
    assert_eq!(kills(&world, KILLER), rewards[3].kills);
    let all: i32 = rewards.iter().map(|r| r.points).sum();
    assert_eq!(points(&world), all);
    // No such card: no answer, where Java threw.
    reward(&mut world, 9999);
}

#[test]
fn the_book_lists_what_was_begun_and_pays_from_99() {
    let (mut world, mut rxs) = hunters();
    monster_book::on_kill(&mut world, KILLER, MONSTER);
    drain(&mut rxs[0]);
    monster_book::handle_open(&world, 1);
    let out = drain(&mut rxs[0]);
    assert!(ex(&out, opcodes::EX_MONSTER_BOOK_OPEN_RESULT));
    let book = out
        .iter()
        .find(|p| is_ex(p, opcodes::EX_MONSTER_BOOK))
        .unwrap();
    // One card: 1, nothing taken, one kill.
    assert_eq!(book[3..], [1, 0, 1, 0, 0, 1, 0, 0, 0]);

    world
        .objects
        .get_component_mut::<Player>(&KILLER)
        .unwrap()
        .level = 98;
    reward(&mut world, 1);
    assert!(has_sm(
        &drain(&mut rxs[0]),
        sm_ids::ONLY_CHARACTERS_OF_LEVEL_S1_OR_HIGHER_ARE_ELIGIBLE_FOR_REWARDS
    ));
    monster_book::on_kill(&mut world, KILLER, MONSTER);
    let kills = game_loop::helpers::player_var_int(&world, KILLER, "MONSTER_BOOK_KILLS_1", 0);
    assert_eq!(kills, 1, "not below 99");
}

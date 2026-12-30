//! Alchemy (R21), on the shipped recipes.

use super::*;
use crate::game_loop::character::inventory::count_of;
use data::model::components::skills::SkillBook;
use network::client_packets::ex_opcodes as exop;
use network::server_packets::{opcodes, sm_ids};

const ME: i32 = 8401;
const ERTHEIA: i32 = 6;
const CUBE: i32 = 17943;
/// Windy Healing Potions: 1 Major Healing Potion and 20 Air Stones make 3.
const WINDY: i32 = 17920;
const MAJOR_HEALING: i32 = 1061;
const AIR_STONE: i32 = 39461;
const WINDY_POTION: i32 = 39466;
const GREATER_WINDY: i32 = 39467;
const ELCYUM: i32 = 36514;
const TEMPEST_STONE: i32 = 39592;

fn alchemist() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = quest_test_world();
    world.data = dist::game_data_owned();
    world.id_pool = 0x4500_0000..0x4500_0100;
    let mut rx = ingame_player(&mut world, 1, ME, 83_400, 148_600, -3400);
    world.objects.get_component_mut::<Player>(&ME).unwrap().race = ERTHEIA;
    world
        .objects
        .get_component_mut::<SkillBook>(&ME)
        .unwrap()
        .0
        .extend([(WINDY, 2), (CUBE, 1)]);
    drain(&mut rx);
    (world, rx)
}

/// What a conversion answers: failed, made, spoiled.
fn convert(
    world: &mut World,
    rx: &mut UnboundedReceiver<bytes::Bytes>,
    times: i32,
    level: i32,
) -> (u8, i32, i32, Vec<Vec<u8>>) {
    let mut w = commons::network::PacketWriter::new();
    w.write_i32(times);
    w.write_i16(0);
    w.write_i32(WINDY);
    w.write_i32(level);
    send_ex(world, exop::REQUEST_ALCHEMY_CONVERSION, &w.into_bytes());
    let out = drain(rx);
    let p = out
        .iter()
        .find(|p| is_ex(p, opcodes::EX_ALCHEMY_CONVERSION))
        .expect("an answer");
    let int = |at: usize| i32::from_le_bytes(p[at..at + 4].try_into().unwrap());
    (p[3], int(4), int(8), out.clone())
}

fn send_ex(world: &mut World, opcode: u16, body: &[u8]) {
    let mut packet = opcode.to_le_bytes().to_vec();
    packet.extend_from_slice(body);
    game_loop::client::dispatch::on_ex_packet(world, 1, &packet);
}

#[test]
fn a_recipe_turns_its_ingredients_into_what_it_promises() {
    let (mut world, mut rx) = alchemist();
    give_item(&mut world, ME, 9801, MAJOR_HEALING, 5);
    give_item(&mut world, ME, 9802, AIR_STONE, 100);
    // Grade 1 never fails.
    let (failed, made, spoiled, _) = convert(&mut world, &mut rx, 2, 1);
    assert_eq!((failed, made, spoiled), (0, 2, 0));
    assert_eq!(count_of(&world, ME, WINDY_POTION), 6);
    assert_eq!(count_of(&world, ME, MAJOR_HEALING), 3);
    assert_eq!(count_of(&world, ME, AIR_STONE), 60);

    // Short of stones for four, and nothing is taken.
    let (failed, .., out) = convert(&mut world, &mut rx, 4, 1);
    assert_eq!(failed, 1);
    assert!(has_sm(&out, sm_ids::NOT_ENOUGH_INGREDIENTS));
    assert_eq!(count_of(&world, ME, AIR_STONE), 60);
}

/// F261: a recipe above the known level was converted all the same.
#[test]
fn an_unknown_recipe_a_fight_and_a_store_stop_the_alchemist() {
    let (mut world, mut rx) = alchemist();
    give_item(&mut world, ME, 9801, GREATER_WINDY, 5);
    give_item(&mut world, ME, 9802, AIR_STONE, 1000);
    assert_eq!(convert(&mut world, &mut rx, 1, 3).0, 1);
    assert_eq!(count_of(&world, ME, AIR_STONE), 1000);

    world
        .objects
        .get_component_mut::<SkillBook>(&ME)
        .unwrap()
        .0
        .insert(WINDY, 3);
    // Grade 2: 80%, and 80 itself is a miss.
    world.force_rolls([79, 80]);
    let (failed, made, spoiled, _) = convert(&mut world, &mut rx, 2, 3);
    assert_eq!((failed, made, spoiled), (0, 1, 1));

    let stance = |stance_until_tick| data::model::components::combat::AttackState {
        attack_end_tick: 0,
        stance_until_tick,
        swing_seq: 0,
        finish_cancelled: false,
        auto_attacking: false,
    };
    let fighting = stance(world.tick + 100);
    world.objects.add_components(&ME, fighting);
    let (failed, .., out) = convert(&mut world, &mut rx, 1, 3);
    assert_eq!(failed, 1);
    assert!(has_sm(&out, sm_ids::YOU_CANNOT_USE_ALCHEMY_DURING_BATTLE));
    world.objects.add_components(&ME, stance(0));

    let p = world.objects.get_component_mut::<Player>(&ME).unwrap();
    p.store_type = 1;
    let (failed, .., out) = convert(&mut world, &mut rx, 1, 3);
    assert_eq!(failed, 1);
    assert!(has_sm(
        &out,
        sm_ids::YOU_CANNOT_USE_ALCHEMY_WHILE_TRADING_OR_USING_A_PRIVATE_STORE_OR_SHOP
    ));
}

/// Outcome, and `(why, item, count)` of what came out.
fn mix(
    world: &mut World,
    rx: &mut UnboundedReceiver<bytes::Bytes>,
    items: &[(i32, i64)],
) -> (u8, Vec<(u8, i32, i64)>) {
    let mut w = commons::network::PacketWriter::new();
    w.write_i32(items.len() as i32);
    for &(oid, count) in items {
        w.write_i32(oid);
        w.write_i64(count);
    }
    send_ex(world, exop::REQUEST_ALCHEMY_TRY_MIX_CUBE, &w.into_bytes());
    let out = drain(rx);
    let p = out
        .iter()
        .find(|p| is_ex(p, opcodes::EX_TRY_MIX_CUBE))
        .expect("an answer");
    let shares = p[8..]
        .chunks(13)
        .map(|c| {
            (
                c[0],
                i32::from_le_bytes(c[1..5].try_into().unwrap()),
                i64::from_le_bytes(c[5..13].try_into().unwrap()),
            )
        })
        .collect();
    (p[3], shares)
}

#[test]
fn the_cube_melts_what_has_a_price_to_air_stones() {
    let (mut world, mut rx) = alchemist();
    give_item(&mut world, ME, 9801, MAJOR_HEALING, 10_000);
    let price = |world: &World, item: i32| world.data.item_data.get(item).unwrap().price;
    let worth = price(&world, MAJOR_HEALING) * 10_000;
    let stones = ((worth / 5000) as f64 * 0.3) as i64;
    assert!(stones > 0);

    let (outcome, shares) = mix(&mut world, &mut rx, &[(9801, 10_000)]);
    assert_eq!((outcome, shares), (0, vec![(0, AIR_STONE, stones)]));
    assert_eq!(count_of(&world, ME, AIR_STONE), stones);
    assert_eq!(count_of(&world, ME, MAJOR_HEALING), 0);

    // F261: one stack in two places.
    give_item(&mut world, ME, 9803, MAJOR_HEALING, 10_000);
    let (outcome, _) = mix(&mut world, &mut rx, &[(9803, 6000), (9803, 6000)]);
    assert_eq!(outcome, 3);
    assert_eq!(count_of(&world, ME, MAJOR_HEALING), 10_000);

    // With an Elcyum Crystal, half the time a Tempest Stone.
    give_item(&mut world, ME, 9804, ELCYUM, 1);
    world.force_rolls([49, 999_999]);
    let (outcome, shares) = mix(&mut world, &mut rx, &[(9803, 10_000), (9804, 1)]);
    assert_eq!(outcome, 0);
    assert_eq!(shares[0], (2, TEMPEST_STONE, 1));
    assert_eq!((shares[1].0, shares[1].1), (0, AIR_STONE));

    // Not without the skill.
    world
        .objects
        .get_component_mut::<SkillBook>(&ME)
        .unwrap()
        .0
        .remove(&CUBE);
    give_item(&mut world, ME, 9805, MAJOR_HEALING, 10_000);
    assert_eq!(mix(&mut world, &mut rx, &[(9805, 10_000)]).0, 4);
}

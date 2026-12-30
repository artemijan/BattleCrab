//! Round 16, network batch 11: command channel requests, duel requests and
//! the duel panel, the Alchemy Cube.

use super::*;
use crate::game_loop::character::inventory;
use crate::game_loop::combat::duel;
use data::model::components::skills::SkillBook;
use network::server_packets::{opcodes, sm_ids};

const STRATEGY_GUIDE: i32 = 8871;
const CLAN_IMPERIUM: i32 = 391;

/// Three two-man parties: A = 3001 + 3002, B = 3003 + 3004, C = 3005 + 3006,
/// leaders first. Returns the six receivers in that order.
fn three_parties(world: &mut World) -> Vec<UnboundedReceiver<bytes::Bytes>> {
    world.id_pool = 0x2000_0000..0x2000_1000;
    let mut rxs = Vec::new();
    for (cid, oid) in [
        (1u32, 3001),
        (2, 3002),
        (3, 3003),
        (4, 3004),
        (5, 3005),
        (6, 3006),
    ] {
        rxs.push(ingame_player(world, cid, oid, 0, 0, 0));
    }
    make_party(world, &[3001, 3002], LootRule::FindersKeepers);
    make_party(world, &[3003, 3004], LootRule::FindersKeepers);
    make_party(world, &[3005, 3006], LootRule::FindersKeepers);
    for rx in &mut rxs {
        drain(rx);
    }
    rxs
}

/// 3001 invites the party of `name`; the client `answer_cid` accepts.
fn invite_and_accept(world: &mut World, name: &str, answer_cid: u32) {
    on_packet(
        world,
        1,
        ex_packet(cp::ex_opcodes::REQUEST_EX_ASK_JOIN_MPCC, &name_body(name)),
    );
    on_packet(
        world,
        answer_cid,
        ex_packet(cp::ex_opcodes::REQUEST_EX_ACCEPT_JOIN_MPCC, &int_body(1)),
    );
}

fn sm_count(pkts: &[Vec<u8>], id: i16) -> usize {
    ids_after_opcode(pkts, opcodes::SYSTEM_MESSAGE)
        .into_iter()
        .filter(|&m| m == id)
        .count()
}

/// `getPledgeClass() >= 5` with Clan Imperium gives the right to form a
/// channel; Java reads the player's own rank and needs no clan.
#[test]
fn a_baron_with_clan_imperium_may_form_a_channel_without_a_clan() {
    let (mut world, ..) = test_world();
    let mut rxs = three_parties(&mut world);
    world
        .objects
        .get_component_mut::<data::model::Player>(&3001)
        .unwrap()
        .pledge_class = 5;
    world
        .objects
        .get_component_mut::<SkillBook>(&3001)
        .unwrap()
        .0
        .insert(CLAN_IMPERIUM, 1);

    on_packet(
        &mut world,
        1,
        ex_packet(
            cp::ex_opcodes::REQUEST_EX_ASK_JOIN_MPCC,
            &name_body("P3003"),
        ),
    );
    assert!(
        drain(&mut rxs[2])
            .iter()
            .any(|p| is_ex(p, opcodes::EX_ASK_JOIN_MPCC)),
        "the invite lands"
    );
}

/// J, fixed: forming and joining tell each side once, not twice.
#[test]
fn forming_and_joining_a_channel_say_so_once() {
    let (mut world, ..) = test_world();
    let mut rxs = three_parties(&mut world);
    inventory::add_inventory_item(&mut world, 3001, STRATEGY_GUIDE, 1);

    invite_and_accept(&mut world, "P3003", 3);
    assert_eq!(world.command_channels.len(), 1);
    assert_eq!(
        sm_count(
            &drain(&mut rxs[0]),
            sm_ids::THE_COMMAND_CHANNEL_HAS_BEEN_FORMED
        ),
        1
    );
    assert_eq!(
        sm_count(
            &drain(&mut rxs[2]),
            sm_ids::YOU_HAVE_JOINED_THE_COMMAND_CHANNEL
        ),
        1
    );

    // A third party joins the standing channel.
    invite_and_accept(&mut world, "P3005", 5);
    assert_eq!(
        sm_count(
            &drain(&mut rxs[4]),
            sm_ids::YOU_HAVE_JOINED_THE_COMMAND_CHANNEL
        ),
        1
    );
    assert_eq!(
        world
            .command_channels
            .values()
            .next()
            .unwrap()
            .parties
            .len(),
        3
    );
}

/// J, fixed: the channel leader naming his own party member ousted his own
/// party in Java.
#[test]
fn the_leader_cannot_oust_his_own_party() {
    let (mut world, ..) = test_world();
    let mut rxs = three_parties(&mut world);
    inventory::add_inventory_item(&mut world, 3001, STRATEGY_GUIDE, 1);
    invite_and_accept(&mut world, "P3003", 3);
    invite_and_accept(&mut world, "P3005", 5);
    for rx in &mut rxs {
        drain(rx);
    }

    on_packet(
        &mut world,
        1,
        ex_packet(
            cp::ex_opcodes::REQUEST_EX_OUST_FROM_MPCC,
            &name_body("P3002"),
        ),
    );
    let cc = world
        .command_channels
        .values()
        .next()
        .expect("channel kept");
    assert_eq!(cc.parties.len(), 3, "no party left the channel");
    assert!(
        !drain(&mut rxs[1])
            .iter()
            .any(|p| is_ex(p, opcodes::EX_CLOSE_MPCC))
    );
}

// ---------------------------------------------------------------------------
// Duels
// ---------------------------------------------------------------------------

const A: i32 = 2001;
const B: i32 = 2002;

fn duellists(
    world: &mut World,
) -> (
    UnboundedReceiver<bytes::Bytes>,
    UnboundedReceiver<bytes::Bytes>,
) {
    let a = ingame_caster(world, 1, A, 0, 0);
    let b = ingame_caster(world, 2, B, 100, 0);
    for oid in [A, B] {
        let v = world.objects.get_component_mut::<Vitals>(&oid).unwrap();
        v.cur_hp = v.max_hp as f64;
        v.cur_mp = v.max_mp as f64;
    }
    let name = world
        .objects
        .get_component::<data::model::Player>(&B)
        .unwrap()
        .name
        .clone();
    let mut w = PacketWriter::new();
    w.write_string(&name);
    w.write_i32(0);
    duel::handle_request_duel_start(world, 1, &w.into_bytes());
    let mut w = PacketWriter::new();
    w.write_i32(0);
    w.write_i32(0);
    w.write_i32(1);
    duel::handle_request_duel_answer(world, 2, &w.into_bytes());
    (a, b)
}

/// `DuelManager.doSurrender` asks `isInDuel()`: a surrender during the
/// countdown does nothing.
#[test]
fn no_surrender_before_the_duel_begins() {
    let (mut world, _db, _l) = cast_test_world();
    let (_oa, _ob) = duellists(&mut world);
    assert_eq!(world.duels.len(), 1);

    duel::handle_request_duel_surrender(&mut world, 2);
    assert_eq!(world.duels.len(), 1, "the countdown runs on");

    advance_ticks(&mut world, 260);
    duel::handle_request_duel_surrender(&mut world, 2);
    // Round 17: the surrender is decided at the next 1 s check and the duel
    // ends 5 s after that.
    advance_ticks(&mut world, 61);
    assert!(world.duels.is_empty(), "a live duel can be given up");
}

/// "In duel MP updated only with CP or HP": the opponent's panel does not
/// follow an MP-only change.
#[test]
fn the_duel_panel_ignores_an_mp_only_change() {
    let (mut world, _db, _l) = cast_test_world();
    let (mut oa, mut ob) = duellists(&mut world);
    advance_ticks(&mut world, 260);
    assert!(world.duels.values().all(|d| d.countdown <= 0));
    // Whatever regeneration moved since the start shows once first.
    crate::game_loop::party::notify_party_vitals(&mut world, A);
    drain(&mut oa);
    drain(&mut ob);
    let panel = |out: &[Vec<u8>]| {
        out.iter()
            .any(|p| is_ex(p, opcodes::EX_DUEL_UPDATE_USER_INFO))
    };

    world
        .objects
        .get_component_mut::<Vitals>(&A)
        .unwrap()
        .cur_mp -= 10.0;
    crate::game_loop::party::notify_party_vitals(&mut world, A);
    assert!(!panel(&drain(&mut ob)), "MP alone: no panel");

    world
        .objects
        .get_component_mut::<Vitals>(&A)
        .unwrap()
        .cur_hp -= 10.0;
    crate::game_loop::party::notify_party_vitals(&mut world, A);
    assert!(panel(&drain(&mut ob)), "HP moved: the panel follows");

    crate::game_loop::party::notify_party_vitals(&mut world, A);
    assert!(!panel(&drain(&mut ob)), "nothing moved: no panel");
}

// ---------------------------------------------------------------------------
// Alchemy Cube
// ---------------------------------------------------------------------------

/// `RequestAlchemyTryMixCube`: an object id the bag does not hold ends the
/// request with no answer (Java returns before any `ExTryMixCube`). Once the
/// bag holds it, the same request is answered.
#[test]
fn the_cube_does_not_answer_for_an_item_not_held() {
    const ME: i32 = 8401;
    let (mut world, ..) = quest_test_world();
    world.data = dist::game_data_owned();
    world.id_pool = 0x4500_0000..0x4500_0100;
    let mut rx = ingame_player(&mut world, 1, ME, 83_400, 148_600, -3400);
    world
        .objects
        .get_component_mut::<data::model::Player>(&ME)
        .unwrap()
        .race = 6; // Ertheia
    world
        .objects
        .get_component_mut::<SkillBook>(&ME)
        .unwrap()
        .0
        .insert(17943, 1);
    drain(&mut rx);

    let mut w = PacketWriter::new();
    w.write_i32(1);
    w.write_i32(0x7777_7777);
    w.write_i64(1);
    let mut packet = cp::ex_opcodes::REQUEST_ALCHEMY_TRY_MIX_CUBE
        .to_le_bytes()
        .to_vec();
    packet.extend_from_slice(&w.into_bytes());
    let mut answered = |world: &mut World| {
        game_loop::client::dispatch::on_ex_packet(world, 1, &packet);
        drain(&mut rx)
            .iter()
            .any(|p| is_ex(p, opcodes::EX_TRY_MIX_CUBE))
    };
    assert!(!answered(&mut world));
    give_item(&mut world, ME, 0x7777_7777, 57, 1);
    assert!(answered(&mut world));
}

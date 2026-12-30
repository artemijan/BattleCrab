//! Couple socials and adena distribution (R12).

use super::*;
use data::item_data::ADENA_ID;
use data::model::components::social::{AdenaDistribution, MultiSocial};
use network::client_packets::ex_opcodes as exop;
use network::server_packets::sm_ids;

const A: i32 = 7801;
const B: i32 = 7802;
const C: i32 = 7803;

fn two_players(
    distance: i32,
) -> (
    World,
    UnboundedReceiver<bytes::Bytes>,
    UnboundedReceiver<bytes::Bytes>,
) {
    let (mut world, ..) = quest_test_world();
    let a = ingame_player(&mut world, 1, A, 1000, 1000, -3000);
    let b = ingame_player(&mut world, 2, B, 1000 + distance, 1000, -3000);
    (world, a, b)
}

fn couple(world: &mut World, action: i32) {
    world
        .objects
        .add_components(&A, data::model::components::combat::TargetRef(Some(B)));
    crate::game_loop::social::couple_action::use_couple_social(world, 1, A, action);
}

fn answer(world: &mut World, action: i32, answer: i32, requester: i32) {
    let mut b = action.to_le_bytes().to_vec();
    b.extend_from_slice(&answer.to_le_bytes());
    b.extend_from_slice(&requester.to_le_bytes());
    on_packet(world, 2, ex_packet(exop::ANSWER_COUPLE_ACTION, &b));
}

#[test]
fn a_couple_social_asks_the_partner() {
    let (mut world, mut a_rx, mut b_rx) = two_players(50);
    drain(&mut a_rx);
    drain(&mut b_rx);
    couple(&mut world, 16);
    assert!(has_sm(
        &drain(&mut a_rx),
        sm_ids::YOU_HAVE_REQUESTED_A_COUPLE_ACTION_WITH_C1
    ));
    let asked = drain(&mut b_rx);
    let ask = asked
        .iter()
        .find(|p| is_ex(p, server_packets::opcodes::EX_ASK_COUPLE_ACTION))
        .expect("ExAskCoupleAction");
    assert_eq!(i32::from_le_bytes(ask[3..7].try_into().unwrap()), 16);
    assert_eq!(i32::from_le_bytes(ask[7..11].try_into().unwrap()), A);
}

#[test]
fn too_far_or_too_close_is_refused() {
    for distance in [10, 200] {
        let (mut world, mut a_rx, mut b_rx) = two_players(distance);
        drain(&mut a_rx);
        drain(&mut b_rx);
        couple(&mut world, 17);
        assert!(has_sm(
            &drain(&mut a_rx),
            sm_ids::THE_REQUEST_CANNOT_BE_COMPLETED_BECAUSE_THE_TARGET_DOES_NOT_MEET_LOCATION_REQUIREMENTS
        ));
        assert!(!world.objects.has_component::<MultiSocial>(&A));
    }
}

#[test]
fn a_busy_partner_is_named() {
    let (mut world, mut a_rx, _b_rx) = two_players(50);
    world.objects.add_components(
        &B,
        MultiSocial {
            action: 18,
            target: C,
        },
    );
    drain(&mut a_rx);
    couple(&mut world, 16);
    assert!(has_sm(
        &drain(&mut a_rx),
        sm_ids::C1_IS_ALREADY_PARTICIPATING_IN_A_COUPLE_ACTION_AND_CANNOT_BE_REQUESTED_FOR_ANOTHER_COUPLE_ACTION
    ));
}

#[test]
fn accepting_plays_both_sides_facing_each_other() {
    let (mut world, mut a_rx, mut b_rx) = two_players(50);
    couple(&mut world, 16);
    drain(&mut a_rx);
    drain(&mut b_rx);
    answer(&mut world, 16, 1, A);
    let seen = drain(&mut a_rx);
    let rotations = seen
        .iter()
        .filter(|p| is_ex(p, server_packets::opcodes::EX_ROTATION))
        .count();
    assert_eq!(rotations, 2);
    assert!(subject_ids(&seen, server_packets::opcodes::SOCIAL_ACTION).contains(&A));
    assert!(subject_ids(&seen, server_packets::opcodes::SOCIAL_ACTION).contains(&B));
    // B faces A: due west.
    let heading = world.objects.get_component::<Position>(&B).unwrap().heading;
    assert_eq!(
        heading,
        data::model::movement::calculate_heading(-50.0, 0.0)
    );
    assert!(!world.objects.has_component::<MultiSocial>(&A));
}

#[test]
fn declining_tells_the_requester() {
    let (mut world, mut a_rx, _b_rx) = two_players(50);
    couple(&mut world, 16);
    drain(&mut a_rx);
    answer(&mut world, 16, 0, A);
    assert!(has_sm(
        &drain(&mut a_rx),
        sm_ids::THE_COUPLE_ACTION_WAS_DENIED
    ));
    assert!(!world.objects.has_component::<MultiSocial>(&A));
}

#[test]
fn an_answer_for_another_action_is_ignored() {
    let (mut world, mut a_rx, _b_rx) = two_players(50);
    couple(&mut world, 16);
    drain(&mut a_rx);
    answer(&mut world, 17, 0, A);
    assert!(drain(&mut a_rx).is_empty());
    assert!(world.objects.has_component::<MultiSocial>(&A));
}

#[test]
fn a_moving_requester_asks_on_arrival() {
    let (mut world, _a_rx, mut b_rx) = two_players(50);
    world.objects.add_components(
        &A,
        data::model::components::space::Movement(data::model::movement::MoveData {
            start_x: 1000,
            start_y: 1000,
            start_z: -3000,
            dest_x: 1010,
            dest_y: 1000,
            dest_z: -3000,
            start_tick: world.tick,
            total_ticks: 100,
            speed: 0.0,
            geo_path: None,
            progress: None,
            last_broadcast_tick: None,
        }),
    );
    drain(&mut b_rx);
    couple(&mut world, 16);
    assert!(
        !drain(&mut b_rx)
            .iter()
            .any(|p| is_ex(p, server_packets::opcodes::EX_ASK_COUPLE_ACTION)),
        "held until A arrives"
    );
    crate::game_loop::social::couple_action::on_arrived(&world, A);
    assert!(
        drain(&mut b_rx)
            .iter()
            .any(|p| is_ex(p, server_packets::opcodes::EX_ASK_COUPLE_ACTION))
    );
}

// ---------------------------------------------------------------------------
// Adena distribution
// ---------------------------------------------------------------------------

fn party_of_three() -> (World, Vec<UnboundedReceiver<bytes::Bytes>>) {
    let (mut world, ..) = quest_test_world();
    insert_adena_template(&mut world);
    world.id_pool = 0x4000_0000..0x4000_0100;
    let rxs = vec![
        ingame_player(&mut world, 1, A, 0, 0, 0),
        ingame_player(&mut world, 2, B, 0, 0, 0),
        ingame_player(&mut world, 3, C, 0, 0, 0),
    ];
    make_party(&mut world, &[A, B, C], LootRule::FindersKeepers);
    inventory::add_inventory_item(&mut world, A, ADENA_ID, 1000).unwrap();
    (world, rxs)
}

fn divide(world: &mut World, client: u32, adena_oid: i32, count: i64) {
    let mut b = adena_oid.to_le_bytes().to_vec();
    b.extend_from_slice(&count.to_le_bytes());
    on_packet(world, client, ex_packet(exop::REQUEST_DIVIDE_ADENA, &b));
}

#[test]
fn the_leader_splits_adena_evenly() {
    let (mut world, mut rxs) = party_of_three();
    on_packet(
        &mut world,
        1,
        ex_packet(exop::REQUEST_DIVIDE_ADENA_START, &[]),
    );
    for rx in &mut rxs {
        assert!(has_sm(&drain(rx), sm_ids::ADENA_DISTRIBUTION_HAS_STARTED));
    }
    assert!(world.objects.has_component::<AdenaDistribution>(&C));
    let adena_oid = item_oid(&world, A, ADENA_ID);
    divide(&mut world, 1, adena_oid, 100);
    // 100 / 3 = 33 each; the leader pays 99 and gets 33 back.
    assert_eq!(adena_of(&world, A), 1000 - 99 + 33);
    assert_eq!(adena_of(&world, B), 33);
    assert_eq!(adena_of(&world, C), 33);
    let together = world.unsaved_moves.take(A);
    assert!(
        together.contains(&B) && together.contains(&C),
        "the three are saved together"
    );
    let done = drain(&mut rxs[1]);
    assert!(
        done.iter()
            .any(|p| is_ex(p, server_packets::opcodes::EX_DIVIDE_ADENA_DONE))
    );
    assert!(!world.objects.has_component::<AdenaDistribution>(&B));
}

#[test]
fn only_the_leader_may_start() {
    let (mut world, mut rxs) = party_of_three();
    on_packet(
        &mut world,
        2,
        ex_packet(exop::REQUEST_DIVIDE_ADENA_START, &[]),
    );
    assert!(has_sm(
        &drain(&mut rxs[1]),
        sm_ids::YOU_CANNOT_PROCEED_AS_YOU_ARE_NOT_A_PARTY_LEADER
    ));
}

#[test]
fn no_party_no_split() {
    let (mut world, ..) = quest_test_world();
    let mut rx = ingame_player(&mut world, 1, A, 0, 0, 0);
    drain(&mut rx);
    on_packet(
        &mut world,
        1,
        ex_packet(exop::REQUEST_DIVIDE_ADENA_START, &[]),
    );
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::YOU_CANNOT_PROCEED_AS_YOU_ARE_NOT_IN_AN_ALLIANCE_OR_PARTY
    ));
}

#[test]
fn a_member_leaving_cancels() {
    let (mut world, mut rxs) = party_of_three();
    on_packet(
        &mut world,
        1,
        ex_packet(exop::REQUEST_DIVIDE_ADENA_START, &[]),
    );
    let pid = crate::game_loop::party::command_channel::party_id_of(&world, A).unwrap();
    world
        .parties
        .get_mut(&pid)
        .unwrap()
        .members
        .retain(|&m| m != C);
    for rx in &mut rxs {
        drain(rx);
    }
    let adena_oid = item_oid(&world, A, ADENA_ID);
    divide(&mut world, 1, adena_oid, 100);
    let out = drain(&mut rxs[0]);
    assert!(has_sm(
        &out,
        sm_ids::THE_DISTRIBUTION_PARTICIPANTS_HAVE_CHANGED_ADENA_DISTRIBUTION_HAS_BEEN_CANCELLED
    ));
    assert!(has_sm(&out, sm_ids::ADENA_DISTRIBUTION_HAS_BEEN_CANCELLED));
    assert_eq!(adena_of(&world, A), 1000);
    assert!(!world.objects.has_component::<AdenaDistribution>(&C));
}

#[test]
fn anyone_in_it_can_cancel() {
    let (mut world, mut rxs) = party_of_three();
    on_packet(
        &mut world,
        1,
        ex_packet(exop::REQUEST_DIVIDE_ADENA_START, &[]),
    );
    for rx in &mut rxs {
        drain(rx);
    }
    on_packet(
        &mut world,
        3,
        ex_packet(exop::REQUEST_DIVIDE_ADENA_CANCEL, &[0]),
    );
    for rx in &mut rxs {
        assert!(
            drain(rx)
                .iter()
                .any(|p| is_ex(p, server_packets::opcodes::EX_DIVIDE_ADENA_CANCEL))
        );
    }
    assert!(!world.objects.has_component::<AdenaDistribution>(&A));
}

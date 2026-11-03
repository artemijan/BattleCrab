//! What Essence keeps of the training camp: the account row, the leaving
//! request and the daily reset.

use super::*;
use crate::game_loop::character::training_camp;
use crate::model::components::combat::Immobilized;
use crate::model::components::player::AccountVariables;
use crate::network::client_packets::ex_opcodes as exop;
use crate::network::server_packets::opcodes;

const ME: i32 = 5801;

fn camp_world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = test_world();
    world.id_pool = 0x5300_0000..0x5300_4000;
    let rx = ingame_player(&mut world, 1, ME, 0, 0, 0);
    (world, rx)
}

fn set_row(world: &mut World, row: &str) {
    world
        .objects
        .get_component_mut::<AccountVariables>(&ME)
        .unwrap()
        .0
        .insert(training_camp::TRAINING_CAMP.to_string(), row.to_string());
}

#[test]
fn only_an_end_time_ahead_is_in_the_camp() {
    let (mut world, _rx) = camp_world();
    assert!(!training_camp::is_in_training_camp(&world, ME));
    let later = commons::util::now_millis() + 60_000;
    // Another character's row counts too: Java checks neither.
    set_row(&mut world, &format!("999;0;40;1;{later}"));
    assert!(training_camp::is_in_training_camp(&world, ME));
    assert!(crate::game_loop::space::teleport_list::cannot_share_location(&world, ME));
    set_row(&mut world, "999;0;40;1;-1");
    assert!(!training_camp::is_in_training_camp(&world, ME), "under way");
    set_row(&mut world, "999;x;40;1;99999999999999");
    assert!(!training_camp::is_in_training_camp(&world, ME), "malformed");
}

#[test]
fn leaving_ends_a_training_under_way() {
    let (mut world, mut rx) = camp_world();
    world.objects.add_components(&ME, Immobilized);
    set_row(&mut world, &format!("{ME};0;40;1;-1"));
    drain(&mut rx);
    on_packet(&mut world, 1, ex_packet(exop::EX_TRAININGZONE_LEAVING, &[]));
    let holder = training_camp::holder_of(&world, ME).unwrap();
    assert!(holder.end_time > 0);
    assert!(!world.objects.has_component::<Immobilized>(&ME));
    assert!(find_ex_opcode(&mut rx, opcodes::EX_TRAININGZONE_LEAVING).is_some());

    // Ended already: nothing.
    on_packet(&mut world, 1, ex_packet(exop::EX_TRAININGZONE_LEAVING, &[]));
    assert!(find_ex_opcode(&mut rx, opcodes::EX_TRAININGZONE_LEAVING).is_none());
    assert_eq!(training_camp::holder_of(&world, ME), Some(holder));
}

#[test]
fn the_daily_reset_drops_the_duration_with_the_camp_on() {
    let (mut world, _rx) = camp_world();
    let duration = |world: &World| {
        crate::game_loop::helpers::account_var_int(
            world,
            ME,
            training_camp::TRAINING_CAMP_DURATION,
            0i64,
        )
    };
    crate::game_loop::helpers::set_account_var_int(
        &mut world,
        ME,
        training_camp::TRAINING_CAMP_DURATION,
        500i64,
    );
    training_camp::on_daily_reset(&mut world);
    assert_eq!(duration(&world), 500, "off: kept");
    world.cfg.training_camp.enabled = true;
    training_camp::on_daily_reset(&mut world);
    assert_eq!(duration(&world), 0);
}

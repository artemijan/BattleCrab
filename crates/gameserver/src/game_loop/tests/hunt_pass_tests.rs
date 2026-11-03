//! The Season Pass (`HuntPass`).

use super::*;
use crate::game_loop::character::hunt_pass;
use crate::model::components::player::{HuntPass, LAST_HUNTING_ZONE_ID, PlayerVariables};
use crate::network::client_packets::ex_opcodes as exop;
use crate::network::server_packets::{opcodes, sm_ids};

const ME: i32 = 5501;
const OTHER: i32 = 5502;
const SAYHA: i32 = 72286;
const ADENA: i32 = crate::data::item_data::ADENA_ID;
/// 2026-11-03 10:00:05 UTC.
const NOW: i64 = 1_793_700_005_000;

fn pass_world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = test_world();
    world.data = dist::game_data_owned();
    world.data.hunt_pass = Default::default();
    world
        .data
        .hunt_pass
        .insert_for_test((SAYHA, 30), (ADENA, 100));
    world
        .data
        .hunt_pass
        .insert_for_test((SAYHA, 60), (ADENA, 200));
    world.data.hunt_pass.insert_for_test((ADENA, 5), (ADENA, 7));
    world.cfg.hunt_pass = crate::config::HuntPassConfig {
        enabled: true,
        points_for_step: 3,
        period: 16,
        ..Default::default()
    };
    world.id_pool = 0x5000_0000..0x5000_4000;
    let rx = ingame_player(&mut world, 1, ME, 0, 0, 0);
    (world, rx)
}

fn pass(world: &World) -> HuntPass {
    world
        .objects
        .get_component::<HuntPass>(&ME)
        .unwrap()
        .clone()
}

fn edit(world: &mut World, f: impl FnOnce(&mut HuntPass)) {
    f(world.objects.get_component_mut::<HuntPass>(&ME).unwrap());
}

fn send(world: &mut World, sub: u16, body: &[u8]) {
    on_packet(world, 1, ex_packet(sub, body));
}

fn adena(world: &World) -> i64 {
    crate::game_loop::character::inventory::adena(world, ME)
}

#[test]
fn the_season_ends_on_its_day_at_half_past_six() {
    // 2026-11-16 06:30:05.
    assert_eq!(hunt_pass::day_end(NOW, 16), 1_794_810_605);
    // The seconds are the clock's, so at 06:30:05 sharp it is not past yet.
    assert_eq!(hunt_pass::day_end(1_794_810_605_000, 16), 1_794_810_605);
    // At 06:31:00 it is: 2026-12-16 06:30:00.
    assert_eq!(hunt_pass::day_end(1_794_810_660_000, 16), 1_797_402_600);
    // A day past the month's end rolls on: November 31 is December 1.
    assert_eq!(hunt_pass::day_end(NOW, 31), 1_796_106_605);
}

#[test]
fn kills_fill_the_steps_and_a_timed_zone_counts_twice() {
    let (mut world, mut rx) = pass_world();
    drain(&mut rx);
    hunt_pass::add_pass_point(&mut world, ME);
    hunt_pass::add_pass_point(&mut world, ME);
    assert_eq!((pass(&world).points, pass(&world).current_step), (2, 0));
    assert!(find_ex_opcode(&mut rx, opcodes::EX_L2PASS_SIMPLE_INFO).is_none());
    hunt_pass::add_pass_point(&mut world, ME);
    assert_eq!((pass(&world).points, pass(&world).current_step), (0, 1));
    assert!(pass(&world).reward_alert);
    let info = find_ex_opcode(&mut rx, opcodes::EX_L2PASS_SIMPLE_INFO).unwrap();
    assert_eq!(info[3..], [1, 0, 0, 0, 0, 1, 1, 0, 0, 0, 0]);

    world
        .objects
        .get_component_mut::<PlayerVariables>(&ME)
        .unwrap()
        .set(LAST_HUNTING_ZONE_ID, 2);
    hunt_pass::add_pass_point(&mut world, ME);
    hunt_pass::add_pass_point(&mut world, ME);
    assert_eq!((pass(&world).points, pass(&world).current_step), (1, 2));
    // The step stops at the last reward.
    for _ in 0..10 {
        hunt_pass::add_pass_point(&mut world, ME);
    }
    assert_eq!(pass(&world).current_step, 3);

    // Off, nothing counts.
    world.cfg.hunt_pass.enabled = false;
    let before = pass(&world).points;
    hunt_pass::add_pass_point(&mut world, ME);
    assert_eq!(pass(&world).points, before);
}

#[test]
fn a_free_claim_pays_sustention_minutes() {
    let (mut world, mut rx) = pass_world();
    edit(&mut world, |p| {
        p.current_step = 1;
        p.reward_alert = true;
    });
    drain(&mut rx);
    send(&mut world, exop::EX_L2PASS_REQUEST_REWARD, &[0, 0]);
    let p = pass(&world);
    assert_eq!((p.reward_step, p.sayha_available), (1, 30 * 60));
    assert!(!p.reward_alert);
    let out = drain(&mut rx);
    assert!(has_sm(
        &out,
        sm_ids::YOU_VE_GOT_S1_SAYHA_S_GRACE_SUSTENTION_POINT_S
    ));
    let info = out
        .iter()
        .find(|p| is_ex(p, opcodes::EX_L2PASS_INFO))
        .unwrap();
    // Type 0, the season end, free, 0 points, step 1, reward 1, premium 0.
    assert_eq!(info[3], 0);
    assert_eq!(
        info[8..],
        [0, 0, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0]
    );

    // Nothing past the current step; the 300 ms lock lifted first.
    advance_ticks(&mut world, 3);
    send(&mut world, exop::EX_L2PASS_REQUEST_REWARD, &[0, 0]);
    assert_eq!(pass(&world).reward_step, 1);
}

#[test]
fn a_premium_claim_pays_both_tracks_and_claim_all_runs_to_the_step() {
    let (mut world, mut rx) = pass_world();
    edit(&mut world, |p| {
        p.current_step = 3;
        p.premium = true;
    });
    let before = adena(&world);
    send(&mut world, exop::EX_L2PASS_REQUEST_REWARD, &[0, 1]);
    let p = pass(&world);
    assert_eq!((p.reward_step, p.premium_reward_step), (1, 1));
    assert_eq!(adena(&world), before + 100);
    assert_eq!(p.sayha_available, 30 * 60);

    advance_ticks(&mut world, 3);
    drain(&mut rx);
    send(&mut world, exop::EX_L2PASS_REQUEST_REWARD_ALL, &[0]);
    let p = pass(&world);
    assert_eq!((p.reward_step, p.premium_reward_step), (3, 3));
    assert_eq!(adena(&world), before + 100 + 200 + 5 + 7);
    assert_eq!(p.sayha_available, 90 * 60);
}

#[test]
fn a_second_character_of_the_account_blocks_the_claim() {
    let (mut world, mut rx) = pass_world();
    let _ = ingame_player(&mut world, 2, OTHER, 100, 0, 0);
    edit(&mut world, |p| p.current_step = 1);
    drain(&mut rx);
    send(&mut world, exop::EX_L2PASS_REQUEST_REWARD_ALL, &[0]);
    assert_eq!(pass(&world).reward_step, 0);
    assert!(!drain(&mut rx).is_empty(), "the refusal is said");
}

#[test]
fn a_full_inventory_keeps_the_reward() {
    let (mut world, mut rx) = pass_world();
    // A non-stackable reward, and no free slot.
    world.data.hunt_pass = Default::default();
    world.data.hunt_pass.insert_for_test((1, 1), (1, 1));
    edit(&mut world, |p| {
        p.current_step = 1;
        p.reward_alert = true;
    });
    for i in 0..300 {
        give_item(&mut world, ME, 0x4000_0000 + i, 1, 1);
    }
    drain(&mut rx);
    send(&mut world, exop::EX_L2PASS_REQUEST_REWARD_ALL, &[0]);
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::YOUR_INVENTORY_S_WEIGHT_SLOT_LIMIT_HAS_BEEN_EXCEEDED_SO_YOU_CANNOT_RECEIVE_THE_REWARD_PLEASE_FREE_UP_SOME_SPACE_AND_TRY_AGAIN
    ));
    assert_eq!(pass(&world).reward_step, 0);
    assert!(
        pass(&world).reward_alert,
        "a full inventory leaves the alert"
    );
}

#[test]
fn the_sustention_needs_vitality_and_time_and_freezes_the_pool() {
    let (mut world, mut rx) = pass_world();
    world.cfg.character.enable_vitality = true;
    world
        .objects
        .get_component_mut::<Player>(&ME)
        .unwrap()
        .vitality_points = 1000;
    drain(&mut rx);
    hunt_pass::handle_sayha_toggle_at(&mut world, 1, &[1], 100);
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::UNABLE_TO_ACTIVATE_YOU_CAN_USE_SAYHA_S_GRACE_SUSTENTION_EFFECT_OF_THE_SEASON_PASS_ONLY_IF_YOU_HAVE_AT_LEAST_35_000_SAYHA_S_GRACE_POINTS
    ));

    world
        .objects
        .get_component_mut::<Player>(&ME)
        .unwrap()
        .vitality_points = 40_000;
    // No time earned: it stays off.
    hunt_pass::handle_sayha_toggle_at(&mut world, 1, &[1], 100);
    assert!(!pass(&world).sayha_on);

    edit(&mut world, |p| {
        p.sayha_available = 2;
        p.sayha_used = 1;
    });
    drain(&mut rx);
    hunt_pass::handle_sayha_toggle_at(&mut world, 1, &[1], 100);
    assert!(pass(&world).sayha_on);
    let out = drain(&mut rx);
    assert!(has_sm(
        &out,
        sm_ids::SAYHA_S_GRACE_SUSTENTION_EFFECT_OF_THE_SEASON_PASS_IS_ACTIVATED_AVAILABLE_SAYHA_S_GRACE_SUSTENTION_TIME_IS_BEING_CONSUMED
    ));
    let info = out
        .iter()
        .find(|p| is_ex(p, opcodes::EX_SAYHAS_SUPPORT_INFO))
        .unwrap();
    assert_eq!(info[3..], [1, 2, 0, 0, 0, 1, 0, 0, 0]);
    assert!(
        !crate::game_loop::character::vitality::update_vitality_points(&mut world, ME, -500, true)
    );
    assert_eq!(
        world
            .objects
            .get_component::<Player>(&ME)
            .unwrap()
            .vitality_points,
        40_000
    );

    // The second left runs out: the end task turns it off.
    advance_ticks(&mut world, 11);
    let p = pass(&world);
    assert!(!p.sayha_on && !p.sayha_task);
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::SAYHA_S_GRACE_SUSTENTION_EFFECT_OF_THE_SEASON_PASS_HAS_BEEN_DEACTIVATED_THE_SUSTENTION_TIME_YOU_HAVE_DOES_NOT_DECREASE
    ));
}

#[test]
fn turning_it_off_charges_the_time_used() {
    let (mut world, _rx) = pass_world();
    world
        .objects
        .get_component_mut::<Player>(&ME)
        .unwrap()
        .vitality_points = 40_000;
    edit(&mut world, |p| p.sayha_available = 600);
    hunt_pass::handle_sayha_toggle_at(&mut world, 1, &[1], 1000);
    hunt_pass::handle_sayha_toggle_at(&mut world, 1, &[0], 1090);
    let p = pass(&world);
    assert!(!p.sayha_on);
    assert_eq!((p.sayha_used, p.toggle_start), (90, 0));
    // The cancelled end task does nothing.
    let seq = p.sayha_seq;
    hunt_pass::handle_sayha_end(&mut world, ME, seq - 1);
    assert_eq!(pass(&world).sayha_used, 90);
}

#[test]
fn the_premium_track_costs_its_price_and_not_in_the_last_half_hour() {
    let (mut world, mut rx) = pass_world();
    drain(&mut rx);
    hunt_pass::handle_buy_premium_at(&mut world, 1, &[0], NOW);
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::NOT_ENOUGH_MONEY_TO_USE_THE_FUNCTION
    ));
    assert!(!pass(&world).premium);

    world.cfg.hunt_pass.premium_item_id = ADENA;
    world.cfg.hunt_pass.premium_item_count = 1000;
    crate::game_loop::character::inventory::add_inventory_item(&mut world, ME, ADENA, 1500);
    // 2026-11-16 06:10 UTC: the season's last half hour.
    hunt_pass::handle_buy_premium_at(&mut world, 1, &[0], 1_794_809_400_000);
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::CURRENTLY_UNAVAILABLE_FOR_PURCHASE_YOU_CAN_BUY_THE_SEASON_PASS_ADDITIONAL_REWARDS_ONLY_UNTIL_6_30_A_M_OF_THE_SEASON_S_LAST_DAY
    ));
    hunt_pass::handle_buy_premium_at(&mut world, 1, &[0], NOW);
    assert!(pass(&world).premium);
    assert_eq!(adena(&world), 500);
    assert!(find_ex_opcode(&mut rx, opcodes::EX_L2PASS_INFO).is_some());
}

#[test]
fn the_season_reset_zeroes_the_pass_but_a_premium_reward_step_can_stay() {
    let (mut world, _rx) = pass_world();
    edit(&mut world, |p| {
        p.points = 2;
        p.current_step = 3;
        p.reward_step = 2;
        p.premium = true;
        p.premium_reward_step = 2;
        p.sayha_available = 600;
    });
    hunt_pass::on_daily_reset(&mut world, 15);
    assert_eq!(pass(&world).current_step, 3, "not the season's day");
    hunt_pass::on_daily_reset(&mut world, 16);
    let p = pass(&world);
    assert_eq!(
        (p.points, p.current_step, p.premium, p.premium_reward_step),
        (0, 0, false, 0)
    );
    assert_eq!(p.sayha_available, 0);
    // `setRewardStep(0)` ran while the pass was still premium with its
    // premium track not ahead: refused.
    assert_eq!(p.reward_step, 2);
}

#[test]
fn enter_world_loads_the_season_end() {
    let (mut world, _rx) = pass_world();
    hunt_pass::on_load(&mut world);
    assert!(world.hunt_pass_day_end > 0);
    world.hunt_pass_day_end = 0;
    world.cfg.hunt_pass.enabled = false;
    hunt_pass::on_load(&mut world);
    assert_eq!(world.hunt_pass_day_end, 0);
    assert!(hunt_pass::simple_info(&world, ME).is_none());
}

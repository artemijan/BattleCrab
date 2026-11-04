//! The passed events with their own managers: Golden Wheel, Balthus
//! Festival, Black Coupon, Cross Event and Secret Shop.

use super::*;
use crate::game_loop::character::inventory;
use crate::game_loop::events::{
    balthus, black_coupon, cross_event, golden_wheel, long_time_event as lte, secret_shop,
};
use crate::scheduler::ScheduledTask;

const ME: i32 = 6501;
const DAY: i64 = 86_400_000;
/// 2026-11-04 00:00 UTC.
const NOW: i64 = 20_761 * DAY;
const COIN: i32 = 94834;
const WHEEL_LIST: i32 = 3247855;

fn setup() -> (World, db::CmdRx, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, _db_tx, db_rx, _link_rx) = test_world();
    world.data = dist::game_data_owned();
    world.id_pool = 0x4700_0000..0x4700_1000;
    let rx = ingame_player(&mut world, 1, ME, 83400, 148600, -3400);
    (world, db_rx, rx)
}

/// Load `script`'s event as current (November 2026).
fn current_event(world: &mut World, script: &'static str) {
    let ev = lte::parse_config(
        script,
        r#"<event name="X" active="01 11 2026-30 11 2026"></event>"#,
        NOW,
        &|_| true,
        &|_| true,
    );
    lte::init_one(world, ev, NOW);
}

fn set_level(world: &mut World, level: i32) {
    world
        .objects
        .get_component_mut::<Player>(&ME)
        .unwrap()
        .level = level;
}

fn i32_at(pkt: &[u8], at: usize) -> i32 {
    i32::from_le_bytes(pkt[at..at + 4].try_into().unwrap())
}

/// The rewards file: the coin, the multisell, seven rows.
#[test]
fn golden_wheel_loads_its_rewards_in_period() {
    let (mut world, _db_rx, _rx) = setup();
    current_event(&mut world, "GoldenWheel");
    golden_wheel::init(&mut world);
    let gw = &world.golden_wheel;
    assert!(gw.loaded);
    assert_eq!((gw.coin_id, gw.min_level, gw.max_level), (COIN, 1, -1));
    assert_eq!(gw.multisells, vec![i64::from(WHEEL_LIST)]);
    assert_eq!(gw.rewards.len(), 7);
    assert_eq!(gw.rewards[&3].count, 450);
    assert_eq!(gw.rewards[&3].items.len(), 2);
}

/// Out of period nothing loads and both requests answer nothing.
#[test]
fn golden_wheel_is_silent_out_of_period() {
    let (mut world, _db_rx, mut rx) = setup();
    drain(&mut rx);
    golden_wheel::init(&mut world);
    assert!(!world.golden_wheel.loaded);
    golden_wheel::on_login(&mut world, 1, ME);
    golden_wheel::handle_list(&mut world, 1, &[1]);
    golden_wheel::handle_give_reward(&mut world, 1, &[1, 1]);
    assert!(drain(&mut rx).is_empty());
}

/// Coins spent in the event multisell count; a row is paid once it is
/// reached, and only once.
#[test]
fn golden_wheel_pays_a_reached_row_once() {
    let (mut world, _db_rx, mut rx) = setup();
    current_event(&mut world, "GoldenWheel");
    golden_wheel::init(&mut world);
    golden_wheel::on_login(&mut world, 1, ME);
    assert!(find_ex_opcode(&mut rx, server_packets::opcodes::EX_PAYBACK_UI_LAUNCHER).is_some());

    golden_wheel::on_multisell_buy(&mut world, ME, 1, 10, &[(COIN, 50)]);
    golden_wheel::on_multisell_buy(&mut world, ME, WHEEL_LIST, 3, &[(57, 1), (COIN, 50)]);
    assert_eq!(world.golden_wheel.progress[&ME].consumed, 150);
    assert_eq!(
        crate::game_loop::helpers::player_var(&world, ME, golden_wheel::PROGRESS_VAR),
        Some("MISSION_PROGRESS=[0,0,0,0,0,0,0]:CONSUMED_COINS=150")
    );

    let result = |rx: &mut UnboundedReceiver<bytes::Bytes>| {
        find_ex_opcode(rx, server_packets::opcodes::EX_PAYBACK_GIVE_REWARD).map(|p| p[3])
    };
    drain(&mut rx);
    golden_wheel::handle_give_reward(&mut world, 1, &[1, 2]);
    assert_eq!(result(&mut rx), Some(0), "row 2 needs 300");
    golden_wheel::handle_give_reward(&mut world, 1, &[1, 1]);
    assert_eq!(result(&mut rx), Some(1));
    assert_eq!(inventory::count_of(&world, ME, 94380), 5);
    golden_wheel::handle_give_reward(&mut world, 1, &[1, 1]);
    assert_eq!(result(&mut rx), Some(0), "already taken");
    assert_eq!(inventory::count_of(&world, ME, 94380), 5);
    // Past the list: Java throws, nothing answers.
    golden_wheel::handle_give_reward(&mut world, 1, &[1, 9]);
    assert_eq!(result(&mut rx), None);
}

/// The saved progress comes back at the next login, and the list shows it.
#[test]
fn golden_wheel_restores_progress_at_login() {
    let (mut world, _db_rx, mut rx) = setup();
    current_event(&mut world, "GoldenWheel");
    golden_wheel::init(&mut world);
    crate::game_loop::helpers::set_player_var(
        &mut world,
        ME,
        golden_wheel::PROGRESS_VAR,
        "MISSION_PROGRESS=[1,0,0,0,0,0,0]:CONSUMED_COINS=320",
    );
    golden_wheel::on_login(&mut world, 1, ME);
    let p = &world.golden_wheel.progress[&ME];
    assert_eq!((p.missions[0], p.consumed), (1, 320));
    drain(&mut rx);
    golden_wheel::handle_list(&mut world, 1, &[1]);
    let list = find_ex_opcode(&mut rx, server_packets::opcodes::EX_PAYBACK_LIST).unwrap();
    assert_eq!(i32_at(&list, 3), 7);
    // The tail: event id, end in seconds, the coin and the coins spent.
    let tail = &list[list.len() - 13..];
    assert_eq!(tail[0], 1);
    assert_eq!(i32_at(tail, 5), COIN);
    assert_eq!(i32_at(tail, 9), 320);

    golden_wheel::on_logout(&mut world, ME);
    assert!(world.golden_wheel.progress.is_empty());
}

/// The lottery's settings and its hour rows.
#[test]
fn balthus_loads_its_rewards() {
    let (mut world, _db_rx, _rx) = setup();
    balthus::load(&mut world, NOW);
    let b = &world.balthus;
    assert!(!b.running, "no event, no lottery");
    assert_eq!(b.rewards.len(), 9);
    assert!(b.participation_reward_on_redeem);
    assert_eq!((b.minimum_level, b.max_roll_per_hour), (65, 5));
    assert_eq!(b.consolation, (49783, 100));
    assert_eq!(b.daily_supply_fee_item, Some((57, 1)));
}

/// An event still to come arms the start; one that is over does nothing.
#[test]
fn balthus_waits_for_its_start() {
    let (mut world, _db_rx, _rx) = setup();
    current_event(&mut world, "BalthusFestival");
    balthus::load(&mut world, NOW - 10 * DAY);
    assert!(!world.balthus.running);
    assert_eq!(world.balthus.seq, 1);
    balthus::handle_task(&mut world, ScheduledTask::BalthusInit { seq: 0 }, NOW);
    assert!(!world.balthus.running, "a cancelled start");
    balthus::handle_task(&mut world, ScheduledTask::BalthusInit { seq: 1 }, NOW);
    assert!(world.balthus.running);

    let (mut world, _db_rx, _rx) = setup();
    current_event(&mut world, "BalthusFestival");
    balthus::load(&mut world, NOW + 40 * DAY);
    assert_eq!((world.balthus.running, world.balthus.seq), (false, 0));
}

/// An hour of the lottery: the hour's prize, five rolls nobody wins, then
/// the next hour.
#[test]
fn balthus_plays_out_an_hour() {
    let (mut world, _db_rx, mut rx) = setup();
    current_event(&mut world, "BalthusFestival");
    // Rolls one minute apart, then the prize roll.
    world.force_rolls([0, 0, 0, 0, 0, 0]);
    balthus::load(&mut world, NOW);
    let b = &world.balthus;
    assert!(b.running);
    // Midnight: the Boss' Weapon Pack.
    assert_eq!(b.reward_item.as_ref().map(|r| r.item_id), Some(96616));
    // Boot steps past the first slot still ahead.
    assert_eq!(b.current_roll, 2);
    assert_eq!(
        b.time_for_roll[1..6],
        [1, 2, 3, 4, 5].map(|m| NOW + m * 60_000)
    );

    for minute in 2..5 {
        let seq = world.balthus.seq;
        balthus::handle_task(
            &mut world,
            ScheduledTask::BalthusRedeem { seq },
            NOW + minute * 60_000,
        );
    }
    assert_eq!(world.balthus.current_roll, 5);
    drain(&mut rx);
    let seq = world.balthus.seq;
    balthus::handle_task(
        &mut world,
        ScheduledTask::BalthusRedeem { seq },
        NOW + 300_000,
    );
    let b = &world.balthus;
    assert!(!b.running);
    assert_eq!((b.curr_progress, b.current_roll), (5, 6));

    // At login the window shows the hour played out.
    balthus::on_login(&mut world, 1, ME);
    let w = find_ex_opcode(&mut rx, server_packets::opcodes::EX_BALTHUS_EVENT).unwrap();
    assert_eq!((i32_at(&w, 7), i32_at(&w, 11)), (100, 96616));

    // The next hour: a new prize roll and new roll times.
    world.force_rolls([0, 0, 0, 0, 0, 0]);
    let seq = world.balthus.seq;
    balthus::handle_task(
        &mut world,
        ScheduledTask::BalthusNextRoll { seq },
        NOW + 3_600_000,
    );
    let b = &world.balthus;
    assert!(b.running);
    assert_eq!((b.current_roll, b.curr_progress), (1, -1));
    // 01:00 is the Sibi's Coin Pack hour.
    assert_eq!(b.reward_item.as_ref().map(|r| r.item_id), Some(49800));
}

/// The banked coins are paid out once.
#[test]
fn balthus_pays_banked_coins() {
    let (mut world, _db_rx, mut rx) = setup();
    balthus::handle_token(&mut world, 1);
    assert!(has_sm(
        &drain(&mut rx),
        server_packets::sm_ids::NO_SIBI_S_COINS_AVAILABLE
    ));
    crate::game_loop::helpers::set_player_var_int(&mut world, ME, balthus::REWARD_VAR, 300);
    balthus::handle_token(&mut world, 1);
    assert_eq!(inventory::count_of(&world, ME, 49783), 300);
    assert_eq!(
        crate::game_loop::helpers::player_var_int(&world, ME, balthus::REWARD_VAR, -1),
        0
    );
    assert!(find_ex_opcode(&mut rx, server_packets::opcodes::EX_BALTHUS_EVENT).is_some());
}

/// Sibi's supply box: level 65, one adena, then not before 06:30.
#[test]
fn sibi_gives_one_supply_box() {
    let (mut world, _db_rx, mut rx) = setup();
    let sibi =
        crate::game_loop::npc::spawn_npc_at(&mut world, 34262, 83450, 148600, -3400, 0).unwrap();
    world.objects.add_components(&ME, LastFolkNpc(sibi));
    let ask = |world: &mut World| {
        crate::game_loop::client::bypass::handle_request_bypass_to_server(
            world,
            1,
            &bypass_body("Script BalthusFestival giveSupplyBox"),
        );
    };
    set_level(&mut world, 64);
    drain(&mut rx);
    ask(&mut world);
    assert!(
        served_html(&mut rx)
            .unwrap()
            .contains("not a Balthus Knight")
    );

    set_level(&mut world, 65);
    let adena = inventory::adena(&world, ME);
    if adena > 0 {
        inventory::destroy_item_by_item_id(&mut world, 1, ME, 57, adena, false);
    }
    ask(&mut world);
    assert!(
        served_html(&mut rx)
            .unwrap()
            .contains("not a Balthus Knight"),
        "no fee"
    );

    inventory::add_inventory_item(&mut world, ME, 57, 10).unwrap();
    ask(&mut world);
    assert_eq!(inventory::count_of(&world, ME, 49782), 1);
    assert_eq!(inventory::adena(&world, ME), 9);
    let next: i64 = crate::game_loop::helpers::player_var(&world, ME, balthus::BAG_VAR)
        .unwrap()
        .parse()
        .unwrap();
    assert_eq!(next.rem_euclid(DAY), 6 * 3_600_000 + 30 * 60_000);

    drain(&mut rx);
    ask(&mut world);
    assert!(
        served_html(&mut rx)
            .unwrap()
            .contains("greed comes before a fall")
    );
    assert_eq!(inventory::count_of(&world, ME, 49782), 1);
}

/// The flushes among the database commands sent.
fn coupon_flushes(
    db_rx: &mut db::CmdRx,
) -> Vec<(Vec<db::BlackCouponRow>, Vec<db::BlackCouponRow>)> {
    drain_db(db_rx)
        .into_iter()
        .filter_map(|c| match c {
            db::DbCommand::FlushBlackCoupon { delete, store } => Some((delete, store)),
            _ => None,
        })
        .collect()
}

/// Out of period a destroyed item is still recorded and saved, but kept
/// for no restore.
#[test]
fn a_destroyed_item_is_saved_out_of_period() {
    let (mut world, mut db_rx, _rx) = setup();
    black_coupon::init(&mut world);
    assert!(!world.black_coupon.event_period);
    black_coupon::create_new_record(&mut world, ME, 92404, 7, NOW);
    assert!(world.black_coupon.records.is_empty());
    drain_db(&mut db_rx);
    black_coupon::store_me(&mut world);
    let flushes = coupon_flushes(&mut db_rx);
    assert_eq!(flushes.len(), 1);
    assert!(flushes[0].0.is_empty());
    assert_eq!(
        flushes[0].1,
        vec![db::BlackCouponRow {
            owner_id: ME,
            item_id: 92404,
            enchant_level: 7,
            add_time: NOW,
        }]
    );
    assert!(world.black_coupon.to_store.is_empty());
    // Nothing pending, nothing sent.
    black_coupon::store_me(&mut world);
    assert!(coupon_flushes(&mut db_rx).is_empty());
}

/// The exchange list: a boss weapon comes back sealed, the sealed one as
/// itself.
#[test]
fn black_coupon_loads_its_exchange_list() {
    let (mut world, _db_rx, _rx) = setup();
    current_event(&mut world, "BlackCoupon");
    black_coupon::init(&mut world);
    let bc = &world.black_coupon;
    assert!(bc.event_period && bc.restore_id_from_xml);
    assert_eq!(bc.coupon, Some((98022, 1)));
    assert_eq!(
        bc.xml_restore[&92404],
        (black_coupon::Category::Weapon, 93291)
    );
    assert_eq!(
        bc.xml_restore[&93291],
        (black_coupon::Category::Weapon, 93291)
    );
    assert_eq!(
        world.data.item_data.get(98022).map(|t| t.handler),
        Some(crate::data::item_data::kinds::ItemHandler::BlackCoupon)
    );
}

/// In period the list shows the record and a coupon buys it back at its
/// enchant level.
#[test]
fn a_coupon_restores_the_destroyed_item() {
    let (mut world, mut db_rx, mut rx) = setup();
    current_event(&mut world, "BlackCoupon");
    black_coupon::init(&mut world);
    black_coupon::create_new_record(&mut world, ME, 92404, 5, NOW);

    drain(&mut rx);
    black_coupon::handle_list(&mut world, 1, &[5]);
    let list = find_ex_opcode(&mut rx, server_packets::opcodes::EX_ITEM_RESTORE_LIST).unwrap();
    assert_eq!((list[3], i32_at(&list, 4)), (0, 1));
    assert_eq!(
        (i32_at(&list, 8), i32_at(&list, 12), list[16]),
        (92404, 93291, 5)
    );

    let mut body = 92404i32.to_le_bytes().to_vec();
    body.push(5);
    let result = |rx: &mut UnboundedReceiver<bytes::Bytes>| {
        find_ex_opcode(rx, server_packets::opcodes::EX_ITEM_RESTORE).map(|p| p[3])
    };
    black_coupon::handle_restore(&mut world, 1, &body);
    assert_eq!(result(&mut rx), Some(1), "no coupon");

    inventory::add_inventory_item(&mut world, ME, 98022, 1).unwrap();
    // Another level answers nothing.
    let mut wrong = 92404i32.to_le_bytes().to_vec();
    wrong.push(4);
    black_coupon::handle_restore(&mut world, 1, &wrong);
    assert_eq!(result(&mut rx), None);

    black_coupon::handle_restore(&mut world, 1, &body);
    assert_eq!(result(&mut rx), Some(0));
    assert_eq!(inventory::count_of(&world, ME, 98022), 0);
    let inv = world.objects.get_component::<Inventory>(&ME).unwrap();
    let restored = inv.items().iter().find(|i| i.item_id == 93291).unwrap();
    assert_eq!(restored.enchant_level, 5);
    let bc = &world.black_coupon;
    assert!(bc.records[&ME][0].is_empty());
    assert!(bc.to_store.is_empty(), "never saved, so nothing to store");
    assert_eq!(bc.to_delete.len(), 1);

    drain_db(&mut db_rx);
    black_coupon::on_logout(&mut world, ME);
    let flushes = coupon_flushes(&mut db_rx);
    assert_eq!((flushes[0].0.len(), flushes[0].1.len()), (1, 0));
    assert!(world.black_coupon.records.is_empty());
}

/// The login load keeps the saved records, less those already restored.
#[test]
fn login_loads_the_saved_records() {
    let (mut world, mut db_rx, _rx) = setup();
    current_event(&mut world, "BlackCoupon");
    black_coupon::init(&mut world);
    drain_db(&mut db_rx);
    black_coupon::on_login(&mut world, ME);
    assert!(
        drain_db(&mut db_rx)
            .iter()
            .any(|c| matches!(c, db::DbCommand::LoadBlackCoupon { owner_id: ME }))
    );

    let row = |item_id, add_time| db::BlackCouponRow {
        owner_id: ME,
        item_id,
        enchant_level: 3,
        add_time,
    };
    world.black_coupon.to_delete.push(black_coupon::Record {
        row: row(92405, 2),
        repair_item_id: 93292,
        need_to_store: false,
    });
    black_coupon::on_loaded(
        &mut world,
        ME,
        vec![row(92404, 1), row(92405, 2), row(1, 3)],
    );
    let weapons = &world.black_coupon.records[&ME][0];
    assert_eq!(weapons.len(), 1);
    assert_eq!(weapons[0].repair_item_id, 93291);
}

fn cross_in_period(world: &mut World) {
    current_event(world, "CrossEvent");
    cross_event::init(world, NOW);
    cross_event::on_login(world, 1, ME);
}

fn var(world: &World, key: &str) -> Option<String> {
    crate::game_loop::helpers::player_var(world, ME, key).map(str::to_string)
}

/// The board's table, the advanced rewards and the settings.
#[test]
fn cross_event_loads_its_board() {
    let (mut world, _db_rx, mut rx) = setup();
    cross_in_period(&mut world);
    let ce = &world.cross_event;
    assert_eq!((ce.regular.len(), ce.advanced.len()), (16, 14));
    assert_eq!(
        (ce.ticket_id, ce.daily_resets, ce.reset_cost, ce.display_id),
        (72458, 3, 10_000_000, 1)
    );
    assert_eq!(ce.regular[5], (6, 94780, 2));
    assert_eq!(ce.advanced[0].chance, 10_000);
    let end = world
        .long_time_events
        .get("CrossEvent")
        .unwrap()
        .end
        .unwrap();
    assert_eq!(ce.end_time, ((end - NOW) / 1000) as i32);
    // The login window.
    let out = drain(&mut rx);
    assert!(
        out.iter()
            .any(|p| is_ex(p, server_packets::opcodes::EX_CROSS_EVENT_DATA))
    );
    assert!(
        out.iter()
            .any(|p| is_ex(p, server_packets::opcodes::EX_CROSS_EVENT_INFO))
    );
}

/// Out of period a coupon is taken for nothing.
#[test]
fn a_cross_coupon_buys_nothing_out_of_period() {
    let (mut world, _db_rx, _rx) = setup();
    cross_event::on_login(&mut world, 1, ME);
    inventory::add_inventory_item(&mut world, ME, 72458, 2).unwrap();
    cross_event::handle_normal_reward(&mut world, 1);
    assert_eq!(inventory::count_of(&world, ME, 72458), 1);
    assert!(world.cross_boards[&ME].cells.is_empty());
}

/// A coupon opens a closed cell and pays it; an open one is rolled again.
#[test]
fn a_cross_coupon_opens_a_closed_cell() {
    let (mut world, _db_rx, mut rx) = setup();
    cross_in_period(&mut world);
    inventory::add_inventory_item(&mut world, ME, 72458, 2).unwrap();
    world.force_rolls([5]);
    drain(&mut rx);
    cross_event::handle_normal_reward(&mut world, 1);
    let reward = find_ex_opcode(
        &mut rx,
        server_packets::opcodes::EX_CROSS_EVENT_NORMAL_REWARD,
    )
    .unwrap();
    assert_eq!(
        (i32_at(&reward, 4), i32_at(&reward, 8), i32_at(&reward, 12)),
        (1, 1, 2)
    );
    assert_eq!(inventory::count_of(&world, ME, 94780), 2);
    world.force_rolls([5, 6]);
    cross_event::handle_normal_reward(&mut world, 1);
    assert_eq!(world.cross_boards[&ME].cells, vec![5, 6]);
    assert_eq!(var(&world, cross_event::CELLS_VAR).as_deref(), Some("5,6"));
    assert_eq!(inventory::count_of(&world, ME, 72458), 0);
}

/// A full column earns an advanced reward, kept for the account; the rare
/// request pays whether one is owed or not.
#[test]
fn a_full_line_earns_an_advanced_reward() {
    let (mut world, _db_rx, _rx) = setup();
    crate::game_loop::helpers::set_player_var(&mut world, ME, cross_event::CELLS_VAR, "0,4,8");
    cross_in_period(&mut world);
    assert_eq!(world.cross_boards[&ME].cells, vec![0, 4, 8]);
    inventory::add_inventory_item(&mut world, ME, 72458, 1).unwrap();
    world.force_rolls([12]);
    cross_event::handle_normal_reward(&mut world, 1);
    assert_eq!(world.cross_boards[&ME].advanced, 1);
    assert_eq!(var(&world, cross_event::REWARDS_VAR).as_deref(), Some("1"));
    assert_eq!(var(&world, cross_event::ADVANCED_VAR).as_deref(), Some("1"));

    // Every reward hits, the first is picked.
    world.force_rolls([0; 15]);
    cross_event::handle_rare_reward(&mut world, 1);
    assert_eq!(inventory::count_of(&world, ME, 94780), 50);
    world.force_rolls([0; 15]);
    cross_event::handle_rare_reward(&mut world, 1);
    assert_eq!(inventory::count_of(&world, ME, 94780), 100);
    assert_eq!(world.cross_boards[&ME].advanced, -1);
}

/// A reset clears the board even when the fee cannot be paid; the daily
/// reset gives the resets back.
#[test]
fn a_cross_reset_clears_the_board() {
    let (mut world, mut db_rx, _rx) = setup();
    crate::game_loop::helpers::set_player_var(&mut world, ME, cross_event::CELLS_VAR, "1,2");
    cross_in_period(&mut world);
    let adena = inventory::adena(&world, ME);
    if adena > 0 {
        inventory::destroy_item_by_item_id(&mut world, 1, ME, 57, adena, false);
    }
    inventory::add_inventory_item(&mut world, ME, 57, 100).unwrap();
    cross_event::handle_reset(&mut world, 1);
    assert!(world.cross_boards[&ME].cells.is_empty());
    assert_eq!(inventory::adena(&world, ME), 100, "nothing taken");
    assert_eq!(
        var(&world, cross_event::DAILY_RESET_VAR).as_deref(),
        Some("2")
    );
    assert_eq!(var(&world, cross_event::CELLS_VAR), None);

    inventory::add_inventory_item(&mut world, ME, 57, 10_000_000).unwrap();
    cross_event::handle_reset(&mut world, 1);
    assert_eq!(inventory::adena(&world, ME), 100);
    cross_event::handle_reset(&mut world, 1);
    cross_event::handle_reset(&mut world, 1);
    assert_eq!(
        var(&world, cross_event::DAILY_RESET_VAR).as_deref(),
        Some("0")
    );

    drain_db(&mut db_rx);
    cross_event::on_daily_reset(&mut world);
    assert_eq!(var(&world, cross_event::DAILY_RESET_VAR), None);
    assert!(drain_db(&mut db_rx).iter().any(|c| matches!(
        c,
        db::DbCommand::DeleteCharVarForAll { var } if var == cross_event::DAILY_RESET_VAR
    )));
}

const TICKET: i32 = 94871;
const NOON: i64 = NOW + 12 * 3_600_000;
const BM_TOP: i16 = server_packets::opcodes::EX_FESTIVAL_BM_TOP_ITEM_INFO;

/// The shop's Wednesday opening, the top rewards left in file order.
fn shop_open(world: &mut World) {
    current_event(world, "SecretShop");
    world.force_rolls([2, 1]);
    secret_shop::handle_task(world, ScheduledTask::SecretShopStart { seq: 1 }, NOON);
}

fn stock(world: &World, id: i32) -> i64 {
    world
        .secret_shop
        .active
        .as_ref()
        .unwrap()
        .iter()
        .find(|r| r.id == id)
        .unwrap()
        .current_amount
}

/// In period from midnight: the file loads and the shop waits for noon.
/// Before the first opening the window shows the tickets only and a ticket
/// draws nothing.
#[test]
fn secret_shop_waits_for_noon() {
    let (mut world, _db_rx, mut rx) = setup();
    current_event(&mut world, "SecretShop");
    let ss = &world.secret_shop;
    assert!(ss.loaded && ss.event_period && !ss.exchange_enabled);
    assert_eq!(ss.reward_data.len(), 7);
    assert_eq!(ss.reward_data[&4].len(), 15);
    assert_eq!((ss.ticket_id, ss.start, ss.end), (TICKET, (12, 0), (13, 0)));
    assert!(ss.active.is_none());

    inventory::add_inventory_item(&mut world, ME, TICKET, 2).unwrap();
    drain(&mut rx);
    secret_shop::show(&mut world, ME, true);
    let out = drain(&mut rx);
    assert!(
        out.iter()
            .any(|p| is_ex(p, server_packets::opcodes::EX_FESTIVAL_BM_INFO))
    );
    assert!(
        !out.iter()
            .any(|p| is_ex(p, server_packets::opcodes::EX_FESTIVAL_BM_ALL_ITEM_INFO))
    );
    secret_shop::exchange(&mut world, ME, NOW);
    assert_eq!(inventory::count_of(&world, ME, TICKET), 2);

    // Closed, opening in 12 hours, no top rewards yet.
    secret_shop::on_login(&world, ME, NOW);
    let top = find_ex_opcode(&mut rx, BM_TOP).unwrap();
    assert_eq!((top[3], i32_at(&top, 8), i32_at(&top, 16)), (2, 43_200, 0));

    secret_shop::handle_task(&mut world, ScheduledTask::SecretShopStart { seq: 7 }, NOON);
    assert!(!world.secret_shop.exchange_enabled, "a cancelled opening");
}

/// Noon: three top rewards and the rest; tickets are drawn one at a time
/// through the queue.
#[test]
fn a_secret_shop_ticket_draws_a_reward() {
    let (mut world, _db_rx, mut rx) = setup();
    drain(&mut rx);
    shop_open(&mut world);
    let ss = &world.secret_shop;
    assert!(ss.exchange_enabled);
    let active = ss.active.as_ref().unwrap();
    assert_eq!(active.len(), 15);
    assert_eq!(
        active[..3].iter().map(|r| r.id).collect::<Vec<_>>(),
        [98044, 97797, 98335]
    );
    // Open, closing in an hour, the first top reward.
    let top = find_ex_opcode(&mut rx, BM_TOP).unwrap();
    assert_eq!(
        (top[3], i32_at(&top, 8), i32_at(&top, 17)),
        (1, 3600, 98044)
    );

    inventory::add_inventory_item(&mut world, ME, TICKET, 2).unwrap();
    // 0.02 of the 52.95 chance: past the tops, the first two-star.
    world.force_rolls([20_000, 20_000]);
    drain(&mut rx);
    secret_shop::handle_game(&mut world, 1);
    secret_shop::handle_game(&mut world, 1);
    let game = find_ex_opcode(&mut rx, server_packets::opcodes::EX_FESTIVAL_BM_GAME).unwrap();
    assert_eq!(game[3], 1);
    assert_eq!((i32_at(&game, 4), i32_at(&game, 8)), (TICKET, 1));
    assert_eq!(
        (game[20], i32_at(&game, 21), i32_at(&game, 25)),
        (2, 97641, 100)
    );
    assert_eq!(inventory::count_of(&world, ME, TICKET), 1);
    assert_eq!(world.secret_shop.queues[&ME], 1, "the second waits 100 ms");
    assert_eq!(world.secret_shop.watchers, vec![ME]);

    secret_shop::handle_task(
        &mut world,
        ScheduledTask::SecretShopQueue { player: ME },
        NOON,
    );
    assert_eq!(inventory::count_of(&world, ME, TICKET), 0);
    assert_eq!(inventory::count_of(&world, ME, 97641), 200);
    assert_eq!(stock(&world, 97641), 1498);
    secret_shop::handle_task(
        &mut world,
        ScheduledTask::SecretShopQueue { player: ME },
        NOON,
    );
    assert!(world.secret_shop.queues.is_empty());

    // Closing the window stops the refreshes.
    secret_shop::handle_info(&mut world, 1, &[0]);
    assert!(world.secret_shop.watchers.is_empty());
}

/// Each top reward is announced and mails the winner's online clan mates;
/// the last one closes the shop early, and the close it scheduled at
/// opening still runs, so the next day opens twice.
#[test]
fn the_last_top_reward_closes_the_secret_shop() {
    const OTHER: i32 = 6502;
    const OFFLINE: i32 = 6503;
    const CLAN: i32 = 77;
    let (mut world, _db_rx, mut rx) = setup();
    let _other_rx = ingame_player(&mut world, 2, OTHER, 83400, 148600, -3400);
    let mut clan = test_clan(CLAN, ME);
    clan.members = [ME, OTHER, OFFLINE].map(clan_member_p).to_vec();
    world.clans.insert(CLAN, clan);
    world
        .objects
        .get_component_mut::<Player>(&ME)
        .unwrap()
        .clan_id = CLAN;
    shop_open(&mut world);
    inventory::add_inventory_item(&mut world, ME, TICKET, 3).unwrap();
    drain(&mut rx);

    world.force_rolls([0]);
    secret_shop::exchange(&mut world, ME, NOON);
    let out = drain(&mut rx);
    let announce = out
        .iter()
        .find(|p| is_ex(p, server_packets::opcodes::EX_ITEM_ANNOUNCE))
        .unwrap();
    assert_eq!(announce[3], 5);
    assert_eq!(inventory::count_of(&world, ME, 98044), 1);
    assert_eq!(stock(&world, 98044), 0);
    let receivers: Vec<i32> = world
        .mail
        .messages
        .values()
        .map(|m| m.receiver_id)
        .collect();
    assert_eq!(receivers, vec![OTHER]);
    assert!(world.secret_shop.exchange_enabled);

    // The next two tops, each first in line once the one before is gone.
    world.force_rolls([0, 0]);
    secret_shop::exchange(&mut world, ME, NOON);
    secret_shop::exchange(&mut world, ME, NOON);
    assert_eq!(world.mail.messages.len(), 3);
    let ss = &world.secret_shop;
    assert!(!ss.exchange_enabled);
    assert!(ss.watchers.is_empty());
    assert!(
        ss.active
            .as_ref()
            .unwrap()
            .iter()
            .all(|r| r.current_amount == 0)
    );

    // The opening's own close still fires; the closes' openings both run.
    secret_shop::handle_task(
        &mut world,
        ScheduledTask::SecretShopStop,
        NOW + 13 * 3_600_000,
    );
    world.force_rolls([0, 0]);
    secret_shop::handle_task(
        &mut world,
        ScheduledTask::SecretShopStart { seq: 0 },
        NOON + DAY,
    );
    assert!(world.secret_shop.exchange_enabled);
    assert_eq!(
        stock(&world, 97641),
        1500,
        "a fresh draw of the day's rewards"
    );

    // Once the event ends no opening runs.
    secret_shop::handle_task(
        &mut world,
        ScheduledTask::SecretShopStop,
        NOON + DAY + 3_600_000,
    );
    secret_shop::on_event_stop(&mut world);
    secret_shop::handle_task(
        &mut world,
        ScheduledTask::SecretShopStart { seq: 0 },
        NOON + 2 * DAY,
    );
    assert!(!world.secret_shop.exchange_enabled);
}

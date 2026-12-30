//! Item auction (G30.5) — the schedule math, the config gate, the boot load
//! (slice 1), and the auction lifecycle + scheduling state machine (slice 2).

use super::*;
use crate::game_loop::character::inventory;

use crate::game_loop::items::item_auction;
use crate::game_loop::scheduler::ScheduledTask;
use data::item_auction_data::{AuctionInstanceCfg, AuctionItem, AuctionSchedule};
use data::model::item_auction::{AuctionState, ExtendState, ItemAuction, next_date};
use db::DbCommand;

const DAY: i64 = 86_400_000;
const HOUR: i64 = 3_600_000;

/// An enabled world with one synthetic auctioneer instance (a daily interval).
fn world_with_instance(instance_id: i32) -> World {
    world_with_instance_db(instance_id).0
}

/// [`world_with_instance`], keeping what it sends to the database.
fn world_with_instance_db(instance_id: i32) -> (World, db::CmdRx) {
    let (mut world, _tx, rx, _link) = test_world();
    world.cfg.general.alt_item_auction_enabled = true;
    world
        .data
        .item_auctions
        .insert_for_test(AuctionInstanceCfg {
            instance_id,
            schedule: AuctionSchedule {
                interval_days: Some(1),
                weekday: None,
                hour: 12,
                minute: 0,
            },
            items: vec![AuctionItem {
                auction_item_id: 1,
                auction_length_min: 300,
                auction_init_bid: 100_000,
                item_id: 9901,
                item_count: 1,
                enchant_level: 0,
            }],
        });
    (world, rx)
}

#[test]
fn next_date_interval_rolls_forward_to_the_next_occurrence() {
    // "Every day at 20:00." From 2024-01-01 10:00 UTC → the same day 20:00.
    let base = 19723 * DAY; // 2024-01-01 00:00 UTC (epoch day 19723)
    let now = base + 10 * HOUR;
    let got = next_date(now, None, Some(1), 20, 0);
    assert_eq!(got, base + 20 * HOUR);
    // From 21:00 (past today's 20:00) → tomorrow 20:00.
    let got2 = next_date(base + 21 * HOUR, None, Some(1), 20, 0);
    assert_eq!(got2, base + DAY + 20 * HOUR);
}

#[test]
fn next_date_weekday_lands_on_the_target_weekday() {
    // 1970-01-01 was Thursday (weekday 3 in Mon=0..Sun=6). Ask for Monday (0).
    let now = 0; // epoch
    let got = next_date(now, Some(0), None, 12, 0);
    // The next Monday at 12:00 is epoch day 4 (1970-01-05).
    assert_eq!(got, 4 * DAY + 12 * HOUR);
    assert_eq!((got.rem_euclid(DAY)) / HOUR, 12);
    // And it is indeed a Monday: (day + 3) % 7 == 0.
    assert_eq!((got / DAY + 3).rem_euclid(7), 0);
}

#[test]
fn a_disabled_auction_house_stays_inert() {
    let (mut world, _tx, _rx, _link) = test_world();
    world.cfg.general.alt_item_auction_enabled = false;
    item_auction::on_loaded(&mut world, 5, vec![]);
    assert!(!world.item_auctions.enabled);
    assert_eq!(world.item_auctions.next_auction_id, 0); // untouched
}

#[test]
fn boot_load_seeds_the_allocator_and_the_live_auctions() {
    let (mut world, _tx, _rx, _link) = test_world();
    world.cfg.general.alt_item_auction_enabled = true;
    let auction = ItemAuction::new(7, 31113, 1, 1000, 2000, AuctionState::Started);
    item_auction::on_loaded(&mut world, 8, vec![auction]);

    assert!(world.item_auctions.enabled);
    assert_eq!(world.item_auctions.next_auction_id, 8);
    assert!(world.item_auctions.auctions.contains_key(&7));
    // The allocator hands out the loaded next id, then advances.
    assert_eq!(world.item_auctions.alloc_auction_id(), 8);
    assert_eq!(world.item_auctions.alloc_auction_id(), 9);
}

#[test]
fn highest_bid_ignores_canceled_bids() {
    use data::model::item_auction::ItemAuctionBid;
    let mut a = ItemAuction::new(1, 1, 1, 0, 0, AuctionState::Started);
    a.bids.push(ItemAuctionBid {
        player_obj_id: 10,
        last_bid: 500,
    });
    a.bids.push(ItemAuctionBid {
        player_obj_id: 20,
        last_bid: -1,
    }); // canceled
    a.bids.push(ItemAuctionBid {
        player_obj_id: 30,
        last_bid: 300,
    });
    for p in [10, 20, 30] {
        a.note_bid(p);
    }
    assert_eq!(a.highest_bid().unwrap().player_obj_id, 10);
}

// --- Lifecycle + scheduling (slice 2) ---

#[test]
fn boot_with_no_auctions_creates_a_next_auction_and_arms_it() {
    let mut world = world_with_instance(31113);
    item_auction::on_loaded(&mut world, 1, vec![]);

    // One CREATED auction, tracked as the instance's `next`, with a state task.
    assert_eq!(world.item_auctions.auctions.len(), 1);
    let (&id, a) = world.item_auctions.auctions.iter().next().unwrap();
    assert_eq!(a.state, AuctionState::Created);
    assert_eq!(a.instance_id, 31113);
    let rt = world.item_auctions.instances[&31113];
    assert_eq!(rt.next, Some(id));
    assert!(rt.current.is_none());
    assert!(
        world
            .scheduler
            .pending_tasks_for_test()
            .contains(&ScheduledTask::ItemAuctionState { auction_id: id })
    );
}

#[test]
fn state_task_runs_created_to_started_to_finished() {
    let mut world = world_with_instance(31113);
    item_auction::on_loaded(&mut world, 1, vec![]);
    let id = *world.item_auctions.auctions.keys().next().unwrap();

    // CREATED → STARTED, and a fresh next auction is created + tracked.
    item_auction::run_state_task(&mut world, id);
    assert_eq!(
        world.item_auctions.auctions[&id].state,
        AuctionState::Started
    );
    assert_eq!(world.item_auctions.instances[&31113].current, Some(id));
    assert_eq!(
        world.item_auctions.auctions.len(),
        2,
        "a next auction was created"
    );

    // STARTED → FINISHED (no bids → no extension), and re-pick current/next.
    item_auction::run_state_task(&mut world, id);
    assert_eq!(
        world.item_auctions.auctions[&id].state,
        AuctionState::Finished
    );
}

#[test]
fn a_started_auction_at_boot_becomes_current() {
    let mut world = world_with_instance(31113);
    let now = commons::util::now_millis();
    let started = ItemAuction::new(7, 31113, 1, now - HOUR, now + HOUR, AuctionState::Started);
    item_auction::on_loaded(&mut world, 8, vec![started]);

    assert_eq!(world.item_auctions.instances[&31113].current, Some(7));
    // A next auction was created alongside the running one.
    assert!(world.item_auctions.instances[&31113].next.is_some());
    assert!(world.item_auctions.auctions.len() >= 2);
}

// --- Bidding + cancel/refund (slice 3) ---

use data::model::inventory::Inventory;

/// An enabled world with one instance, a live STARTED auction (id 1), and an
/// in-game bidder (oid `player`) holding `adena`.
fn bidding_world(player: i32, adena: i64) -> World {
    bidding_world_rx(player, adena).0
}

/// [`bidding_world`], keeping the bidder's (client 1) packet receiver.
fn bidding_world_rx(player: i32, adena: i64) -> (World, UnboundedReceiver<bytes::Bytes>) {
    let mut world = world_with_instance(31113);
    world.id_pool = 0x9000_0000..0x9000_0100;
    insert_adena_template(&mut world);
    // A live auction of catalogue item 1 (init bid 100000), far from ending.
    let now = commons::util::now_millis();
    let a = ItemAuction::new(
        1,
        31113,
        1,
        now - HOUR,
        now + 5 * HOUR,
        AuctionState::Started,
    );
    world.item_auctions.enabled = true;
    world.item_auctions.next_auction_id = 2;
    world.item_auctions.auctions.insert(1, a);
    world.item_auctions.instances.insert(
        31113,
        model::item_auction::InstanceRuntime {
            current: Some(1),
            next: None,
        },
    );
    let rx = ingame_player(&mut world, 1, player, 0, 0, 0);
    inventory::add_inventory_item(&mut world, player, 57, adena);
    (world, rx)
}

fn ia_adena(world: &World, oid: i32) -> i64 {
    world
        .objects
        .get_component::<Inventory>(&oid)
        .map_or(0, |i| i.adena())
}

#[test]
fn a_bid_escrows_adena_and_becomes_highest() {
    let mut world = bidding_world(100, 500_000);
    item_auction::register_bid(&mut world, 31113, 1, 100, 150_000);
    assert_eq!(ia_adena(&world, 100), 350_000); // 500k - 150k escrowed
    let a = &world.item_auctions.auctions[&1];
    assert_eq!(a.highest_bid().unwrap().last_bid, 150_000);
}

#[test]
fn a_bid_below_the_init_bid_is_rejected() {
    let mut world = bidding_world(100, 500_000);
    item_auction::register_bid(&mut world, 31113, 1, 100, 50_000); // < 100000 init
    assert_eq!(ia_adena(&world, 100), 500_000); // untouched
    assert!(world.item_auctions.auctions[&1].highest_bid().is_none());
}

#[test]
fn raising_your_own_bid_charges_only_the_delta() {
    let mut world = bidding_world(100, 500_000);
    item_auction::register_bid(&mut world, 31113, 1, 100, 150_000);
    item_auction::register_bid(&mut world, 31113, 1, 100, 200_000);
    assert_eq!(ia_adena(&world, 100), 300_000); // 500k - 150k - 50k delta
    assert_eq!(
        world.item_auctions.auctions[&1]
            .highest_bid()
            .unwrap()
            .last_bid,
        200_000
    );
}

#[test]
fn canceling_a_losing_bid_refunds_the_adena() {
    let mut world = bidding_world(100, 500_000);
    ingame_player(&mut world, 2, 200, 0, 0, 0);
    inventory::add_inventory_item(&mut world, 200, 57, 500_000);
    // 100 bids 150k, then 200 outbids with 200k → 100 is a loser.
    item_auction::register_bid(&mut world, 31113, 1, 100, 150_000);
    item_auction::register_bid(&mut world, 31113, 1, 200, 200_000);
    assert_eq!(ia_adena(&world, 100), 350_000);

    assert!(item_auction::cancel_bid(&mut world, 1, 1, 100));
    assert_eq!(ia_adena(&world, 100), 500_000); // fully refunded
    assert!(
        world.item_auctions.auctions[&1]
            .bid_of(100)
            .unwrap()
            .is_canceled()
    );
}

#[test]
fn the_highest_bidder_cannot_cancel() {
    let mut world = bidding_world(100, 500_000);
    item_auction::register_bid(&mut world, 31113, 1, 100, 150_000);
    // Returns true (Java's reserve-not-met branch) but does not refund.
    assert!(item_auction::cancel_bid(&mut world, 1, 1, 100));
    assert_eq!(ia_adena(&world, 100), 350_000); // still escrowed
    assert!(
        !world.item_auctions.auctions[&1]
            .bid_of(100)
            .unwrap()
            .is_canceled()
    );
}

#[test]
fn a_last_minute_bid_extends_the_ending_time() {
    let mut world = bidding_world(100, 500_000);
    // Move the end to 5 minutes out (inside the 10-min extend window).
    let now = commons::util::now_millis();
    world
        .item_auctions
        .auctions
        .get_mut(&1)
        .unwrap()
        .ending_time = now + 5 * 60_000;
    let before = world.item_auctions.auctions[&1].ending_time;

    item_auction::register_bid(&mut world, 31113, 1, 100, 150_000);

    let a = &world.item_auctions.auctions[&1];
    assert_eq!(a.extend_state, ExtendState::ExtendBy5Min);
    assert_eq!(a.ending_time, before + 5 * 60_000);
}

// --- Finish: delivery + expiry (slice 4) ---

fn warehouse_count(world: &World, oid: i32, item_id: i32) -> i64 {
    world
        .objects
        .get_component::<model::inventory::Warehouse>(&oid)
        .map_or(0, |wh| wh.0.count_of(item_id))
}

#[test]
fn a_winning_bidder_gets_the_item_in_their_warehouse() {
    let mut world = bidding_world(100, 500_000);
    // Register the auctioned item (9901) so the reward can be built.
    register_reward_template(&mut world);
    // Bid, then finish the auction (end is far out → no extension).
    item_auction::register_bid(&mut world, 31113, 1, 100, 150_000);
    item_auction::run_state_task(&mut world, 1); // STARTED → FINISHED + deliver

    assert_eq!(
        world.item_auctions.auctions[&1].state,
        AuctionState::Finished
    );
    assert_eq!(warehouse_count(&world, 100, 9901), 1, "reward in warehouse");
}

#[test]
fn a_finished_auction_with_no_bids_just_closes() {
    let mut world = bidding_world(100, 500_000);
    item_auction::run_state_task(&mut world, 1); // no bids
    assert_eq!(
        world.item_auctions.auctions[&1].state,
        AuctionState::Finished
    );
    assert_eq!(warehouse_count(&world, 100, 9901), 0);
}

#[test]
fn canceled_bids_are_cleared_when_the_auction_finishes() {
    let mut world = bidding_world(100, 500_000);
    let mut t = data::item_data::template::ItemTemplate::default();
    t.item_id = 9901;
    world.data.item_data.insert_for_test(t);
    ingame_player(&mut world, 2, 200, 0, 0, 0);
    inventory::add_inventory_item(&mut world, 200, 57, 500_000);
    // 100 bids, 200 outbids, 100 cancels (a canceled losing bid remains as a row).
    item_auction::register_bid(&mut world, 31113, 1, 100, 150_000);
    item_auction::register_bid(&mut world, 31113, 1, 200, 200_000);
    item_auction::cancel_bid(&mut world, 1, 1, 100);
    assert_eq!(world.item_auctions.auctions[&1].bids.len(), 2);

    item_auction::run_state_task(&mut world, 1); // finish → clear canceled
    // The canceled bid is gone; the winner's bid remains.
    let bids = &world.item_auctions.auctions[&1].bids;
    assert_eq!(bids.len(), 1);
    assert_eq!(bids[0].player_obj_id, 200);
}

#[test]
fn an_expired_finished_auction_is_dropped_at_boot() {
    let mut world = world_with_instance(31113);
    world.cfg.general.alt_item_auction_expired_after_days = 14;
    let now = commons::util::now_millis();
    let old = now - 30 * DAY; // 30 days ago, past the 14-day window
    let expired = ItemAuction::new(7, 31113, 1, old, old + HOUR, AuctionState::Finished);
    item_auction::on_loaded(&mut world, 8, vec![expired]);
    assert!(
        !world.item_auctions.auctions.contains_key(&7),
        "expired auction dropped"
    );
}

// --- Round 4 parity fixes ---

use network::client_packets::ex_opcodes as exop;
use network::server_packets::sm_ids;

/// A second in-game bidder on client 2 holding `adena`.
fn second_bidder(world: &mut World, player: i32, adena: i64) -> UnboundedReceiver<bytes::Bytes> {
    let rx = ingame_player(world, 2, player, 0, 0, 0);
    inventory::add_inventory_item(world, player, 57, adena);
    rx
}

fn register_reward_template(world: &mut World) {
    let mut t = data::item_data::template::ItemTemplate::default();
    t.item_id = 9901;
    t.name = "Reward".into();
    world.data.item_data.insert_for_test(t);
}

fn auction_infos(out: &[Vec<u8>]) -> usize {
    out.iter()
        .filter(|p| is_ex(p, server_packets::opcodes::EX_ITEM_AUCTION_INFO))
        .count()
}

fn instance_body(instance_id: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_i32(instance_id);
    w.into_bytes()
}

fn bid_body(instance_id: i32, bid: i64) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_i32(instance_id);
    w.write_i64(bid);
    w.into_bytes()
}

/// Java `reduceItemCount` → `Player.reduceAdena(…, true)`: the escrow shows
/// in the inventory and says how much adena went.
#[test]
fn a_bid_shows_the_adena_it_takes() {
    let (mut world, mut rx) = bidding_world_rx(100, 500_000);
    drain(&mut rx);
    item_auction::register_bid(&mut world, 31113, 1, 100, 150_000);
    let out = drain(&mut rx);
    assert!(has_sm(&out, sm_ids::S1_ADENA_DISAPPEARED));
    assert_eq!(ia_adena(&world, 100), 350_000);
    assert!(has_sm(
        &out,
        sm_ids::YOU_HAVE_SUBMITTED_A_BID_FOR_THE_AUCTION_OF_S1
    ));
}

/// Short of adena: Java's "not enough adena", then the bid refusal (which
/// Java repeats; once here).
#[test]
fn a_bid_without_the_adena_is_refused_once() {
    let (mut world, mut rx) = bidding_world_rx(100, 120_000);
    drain(&mut rx);
    item_auction::register_bid(&mut world, 31113, 1, 100, 150_000);
    let out = drain(&mut rx);
    assert!(has_sm(&out, sm_ids::YOU_DO_NOT_HAVE_ENOUGH_ADENA));
    let refusals = out
        .iter()
        .filter(|p| sysmsg_id(p) == Some(sm_ids::YOU_DO_NOT_HAVE_ENOUGH_ADENA_FOR_THIS_BID))
        .count();
    assert_eq!(refusals, 1);
    assert_eq!(ia_adena(&world, 100), 120_000);
}

/// Java `increaseItemCount` → `Player.addAdena(…, true)`: the refund shows
/// and is announced.
#[test]
fn a_canceled_bid_refund_is_announced() {
    let (mut world, mut rx) = bidding_world_rx(100, 500_000);
    let _rx2 = second_bidder(&mut world, 200, 500_000);
    item_auction::register_bid(&mut world, 31113, 1, 100, 150_000);
    item_auction::register_bid(&mut world, 31113, 2, 200, 200_000);
    drain(&mut rx);
    assert!(item_auction::cancel_bid(&mut world, 1, 1, 100));
    let out = drain(&mut rx);
    assert!(has_sm(&out, sm_ids::YOU_HAVE_EARNED_S1_ADENA));
    assert!(has_sm(&out, sm_ids::YOU_HAVE_CANCELED_YOUR_BID));
    assert_eq!(ia_adena(&world, 100), 500_000);
}

/// Java `onPlayerBid`: a bid equal to the highest is taken but does not lead;
/// the earlier bidder stays in front and is not told they were outbid.
#[test]
fn an_equal_bid_leaves_the_earlier_bidder_in_front() {
    let (mut world, mut rx) = bidding_world_rx(100, 500_000);
    let _rx2 = second_bidder(&mut world, 200, 500_000);
    item_auction::register_bid(&mut world, 31113, 1, 100, 150_000);
    drain(&mut rx);
    item_auction::register_bid(&mut world, 31113, 2, 200, 150_000);
    assert_eq!(ia_adena(&world, 200), 350_000, "the equal bid is escrowed");
    let a = &world.item_auctions.auctions[&1];
    assert_eq!(a.highest_bid().unwrap().player_obj_id, 100);
    assert!(!has_sm(
        &drain(&mut rx),
        sm_ids::YOU_WERE_OUTBID_THE_NEW_HIGHEST_BID_IS_S1_ADENA
    ));
    // A higher bid does take the lead, and says so.
    item_auction::register_bid(&mut world, 31113, 2, 200, 160_000);
    assert_eq!(
        world.item_auctions.auctions[&1]
            .highest_bid()
            .unwrap()
            .player_obj_id,
        200
    );
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::YOU_WERE_OUTBID_THE_NEW_HIGHEST_BID_IS_S1_ADENA
    ));
}

/// Java `onAuctionFinished`: "auction has ended" to every bidder, a canceled
/// one included, and the winner is told where the item went.
#[test]
fn the_end_of_an_auction_is_told_to_bidders_and_the_winner() {
    let (mut world, mut rx) = bidding_world_rx(100, 500_000);
    let mut rx2 = second_bidder(&mut world, 200, 500_000);
    register_reward_template(&mut world);
    item_auction::register_bid(&mut world, 31113, 1, 100, 150_000);
    item_auction::register_bid(&mut world, 31113, 2, 200, 200_000);
    assert!(item_auction::cancel_bid(&mut world, 1, 1, 100));
    drain(&mut rx);
    drain(&mut rx2);

    item_auction::run_state_task(&mut world, 1);

    let loser = drain(&mut rx);
    assert!(has_sm(&loser, sm_ids::S1_S_AUCTION_HAS_ENDED));
    assert!(!has_sm(
        &loser,
        sm_ids::YOU_HAVE_BID_THE_HIGHEST_PRICE_AND_HAVE_WON_THE_ITEM_THE_ITEM_CAN_BE_FOUND_IN_YOUR_PERSONAL_WAREHOUSE
    ));
    let winner = drain(&mut rx2);
    assert!(has_sm(&winner, sm_ids::S1_S_AUCTION_HAS_ENDED));
    assert!(has_sm(
        &winner,
        sm_ids::YOU_HAVE_BID_THE_HIGHEST_PRICE_AND_HAVE_WON_THE_ITEM_THE_ITEM_CAN_BE_FOUND_IN_YOUR_PERSONAL_WAREHOUSE
    ));
    assert_eq!(warehouse_count(&world, 200, 9901), 1);
}

/// `ItemAuctionLink` "show" outside an auction: Java adds when the next one
/// begins. The command word is matched case-insensitively.
#[test]
fn the_auctioneer_names_the_next_auction_outside_the_auction_hour() {
    let mut world = world_with_instance(31113);
    item_auction::on_loaded(&mut world, 1, vec![]);
    let rt = world.item_auctions.instances[&31113];
    assert!(rt.current.is_none() && rt.next.is_some());
    let mut rx = ingame_player(&mut world, 1, 100, 0, 0, 0);
    add_test_npc(&mut world, NPC_OID, 31113, "Folk", 70, 0, 0, 0);
    drain(&mut rx);

    item_auction::link_bypass(&mut world, 1, 100, NPC_OID, "ItemAuction SHOW");

    let out = drain(&mut rx);
    assert!(has_sm(&out, sm_ids::IT_IS_NOT_AN_AUCTION_PERIOD));
    let text = out
        .iter()
        .find_map(|p| sysmsg_text(p))
        .expect("next-auction line");
    assert!(
        text.starts_with("The next auction will begin on the "),
        "{text}"
    );
}

/// Java `ItemAuctionLink` with `AltItemAuctionEnabled` off: any NPC answers
/// that it is not an auction period.
#[test]
fn with_auctions_off_the_link_says_it_is_not_an_auction_period() {
    let (mut world, _tx, _rx, _link) = test_world();
    world.cfg.general.alt_item_auction_enabled = false;
    let mut rx = ingame_player(&mut world, 1, 100, 0, 0, 0);
    add_test_npc(&mut world, NPC_OID, 34328, "Folk", 70, 0, 0, 0);
    drain(&mut rx);
    item_auction::link_bypass(&mut world, 1, 100, NPC_OID, "ItemAuction show");
    assert!(has_sm(&drain(&mut rx), sm_ids::IT_IS_NOT_AN_AUCTION_PERIOD));
}

/// Java `isItemAuctionPolling`: for two seconds after `RequestInfoItemAuction`
/// answered with the window, the "show" link is refused.
#[test]
fn the_show_link_waits_while_the_window_polls() {
    let (mut world, mut rx) = bidding_world_rx(100, 500_000);
    add_test_npc(&mut world, NPC_OID, 31113, "Folk", 70, 0, 0, 0);
    drain(&mut rx);

    item_auction::on_request_info(&mut world, 1, &instance_body(31113));
    assert_eq!(auction_infos(&drain(&mut rx)), 1);
    item_auction::link_bypass(&mut world, 1, 100, NPC_OID, "ItemAuction show");
    assert_eq!(auction_infos(&drain(&mut rx)), 0, "refused while polling");

    world.tick += 20; // 2 s
    item_auction::link_bypass(&mut world, 1, 100, NPC_OID, "ItemAuction show");
    assert_eq!(auction_infos(&drain(&mut rx)), 1);
}

/// `RequestBidItemAuction` drops only bids past `MaxAdena`; one above Java's
/// 100 bn bid cap but under it gets the cap message.
#[test]
fn a_bid_past_the_bid_cap_is_told_so() {
    let (mut world, mut rx) = bidding_world_rx(100, 500_000);
    world.cfg.character.max_adena = 9_999_999_999_999;
    drain(&mut rx);
    item_auction::on_request_bid(&mut world, 1, &bid_body(31113, 200_000_000_000));
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::THE_HIGHEST_BID_IS_OVER_999_9_BILLION_THEREFORE_YOU_CANNOT_PLACE_A_BID
    ));
}

/// `RequestBidItemAuction`'s transaction flood check answers in words.
#[test]
fn bidding_too_fast_is_told() {
    let (mut world, mut rx) = bidding_world_rx(100, 500_000);
    world.cfg.flood_protector = data::config::flood_protector::FloodProtectorsConfig::from_parser(
        &commons::config::PropertiesParser::from_content(
            "FloodProtector.ini",
            "FloodProtectorTransactionInterval = 10\n",
        ),
    );
    drain(&mut rx);
    on_packet(
        &mut world,
        1,
        ex_packet(exop::REQUEST_BID_ITEM_AUCTION, &bid_body(31113, 150_000)),
    );
    on_packet(
        &mut world,
        1,
        ex_packet(exop::REQUEST_BID_ITEM_AUCTION, &bid_body(31113, 160_000)),
    );
    let out = drain(&mut rx);
    assert!(
        out.iter()
            .filter_map(|p| sysmsg_text(p))
            .any(|t| t == "You are bidding too fast.")
    );
    assert_eq!(
        world.item_auctions.auctions[&1]
            .highest_bid()
            .unwrap()
            .last_bid,
        150_000
    );
}

/// Java `loadAuction`: a configured instance's auction whose times are
/// inverted or whose catalogue item is gone is dropped at boot; another
/// instance's auctions are never looked at.
#[test]
fn a_broken_auction_is_dropped_at_boot() {
    let mut world = world_with_instance(31113);
    let no_item = ItemAuction::new(7, 31113, 99, 1_000, 2_000, AuctionState::Created);
    let no_time = ItemAuction::new(8, 31113, 1, 2_000, 2_000, AuctionState::Created);
    let elsewhere = ItemAuction::new(9, 555, 99, 1_000, 2_000, AuctionState::Created);
    item_auction::on_loaded(&mut world, 10, vec![no_item, no_time, elsewhere]);
    assert!(!world.item_auctions.auctions.contains_key(&7));
    assert!(!world.item_auctions.auctions.contains_key(&8));
    assert!(world.item_auctions.auctions.contains_key(&9));
}

/// What was stored for `owner`, who is away, as (loc, item id, count, mana).
fn stored_for(cmds: &[DbCommand], owner: i32) -> Vec<(&'static str, i32, i64, i32)> {
    cmds.iter()
        .filter_map(|c| match c {
            DbCommand::StoreOfflineItems {
                owner_id,
                loc,
                items,
            } if *owner_id == owner => Some((*loc, items)),
            _ => None,
        })
        .flat_map(|(loc, items)| {
            items
                .iter()
                .map(move |r| (loc, r.item_id, r.count, r.mana_left))
        })
        .collect()
}

/// Auction 7 with bids of 150,000 (100), 200,000 (200, the highest) and a
/// canceled one (300), loaded at boot. What the boot then writes.
fn boot_with_bids(state: AuctionState, item: i32, start: i64) -> Vec<DbCommand> {
    let (mut world, mut db_rx) = world_with_instance_db(31113);
    world.id_pool = 0x4000_0000..0x4000_1000;
    insert_adena_template(&mut world);
    world.cfg.general.alt_item_auction_expired_after_days = 14;
    let mut a = ItemAuction::new(7, 31113, item, start, start + HOUR, state);
    for (player_obj_id, last_bid) in [(100, 150_000), (200, 200_000), (300, -1)] {
        a.bids.push(model::item_auction::ItemAuctionBid {
            player_obj_id,
            last_bid,
        });
        a.note_bid(player_obj_id);
    }
    drain_db(&mut db_rx);
    item_auction::on_loaded(&mut world, 8, vec![a]);
    assert!(!world.item_auctions.auctions.contains_key(&7));
    drain_db(&mut db_rx)
}

/// Java deletes the bids with the auction: a loser who had not come back to
/// cancel lost the adena behind the bid. The winner's paid for the item.
#[test]
fn an_auction_dropped_at_boot_pays_its_losers_back() {
    let old = commons::util::now_millis() - 30 * DAY;
    let cmds = boot_with_bids(AuctionState::Finished, 1, old);
    assert_eq!(
        stored_for(&cmds, 100),
        [("INVENTORY", 57, 150_000, -1)],
        "the loser"
    );
    assert!(stored_for(&cmds, 200).is_empty(), "the winner");
    assert!(stored_for(&cmds, 300).is_empty(), "canceled, paid already");
    let place = |f: fn(&DbCommand) -> bool| cmds.iter().position(f);
    assert!(
        place(|c| matches!(c, DbCommand::DeleteItemAuction { auction_id: 7 }))
            < place(|c| matches!(c, DbCommand::StoreOfflineItems { .. })),
        "the bids go before the refund is written"
    );
}

/// An auction whose item is gone before it finished has no winner.
#[test]
fn a_broken_auction_pays_everybody_back() {
    let now = commons::util::now_millis();
    let cmds = boot_with_bids(AuctionState::Started, 99, now);
    assert_eq!(stored_for(&cmds, 100), [("INVENTORY", 57, 150_000, -1)]);
    assert_eq!(stored_for(&cmds, 200), [("INVENTORY", 57, 200_000, -1)]);
    assert!(stored_for(&cmds, 300).is_empty());
}

/// The winner may be away, or on the way in: the prize is stored, with the mana
/// of a shadow item, and handed to the character who is about to enter.
#[test]
fn an_absent_winner_gets_the_prize() {
    let (mut world, mut db_rx) = world_with_instance_db(31113);
    world.id_pool = 0x4000_0000..0x4000_1000;
    let mut t = data::item_data::template::ItemTemplate::for_test();
    t.item_id = 9901;
    t.duration = 600;
    world.data.item_data.insert_for_test(t);
    let now = commons::util::now_millis();
    let mut a = ItemAuction::new(
        1,
        31113,
        1,
        now - HOUR,
        now + 5 * HOUR,
        AuctionState::Started,
    );
    a.bids.push(model::item_auction::ItemAuctionBid {
        player_obj_id: 100,
        last_bid: 150_000,
    });
    a.note_bid(100);
    world.item_auctions.enabled = true;
    world.item_auctions.next_auction_id = 2;
    world.item_auctions.auctions.insert(1, a);
    let _out = entering_player(&mut world, 1, 100, 0, 0, 0);
    drain_db(&mut db_rx);

    item_auction::run_state_task(&mut world, 1);

    let cmds = drain_db(&mut db_rx);
    assert_eq!(stored_for(&cmds, 100), [("WAREHOUSE", 9901, 1, 600)]);
    handle_enter_world(&mut world, 1);
    assert_eq!(warehouse_count(&world, 100, 9901), 1);
}

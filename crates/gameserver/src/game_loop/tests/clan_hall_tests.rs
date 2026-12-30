//! Clan halls (G24) — the residence definitions load, and persisted ownership
//! overlays onto them at boot.

use super::*;
use crate::game_loop::skills::abnormal::has_buff;

use data::clan_hall_data::load_clan_halls;
use data::model::clan_hall::{ClanHallGrade, ClanHallType};

const DIST: &str = data::DIST_GAME;

/// A hall file keeps its auction terms, agents, doors and points, from any
/// folder below `clanHalls`; a hall with no known type is never up for auction.
#[test]
fn a_clan_hall_file_is_read() {
    let halls = with_datapack_files(
        &[
            (
                "data/residences/clanHalls/Town/first.xml",
                r#"<list><clanHall id="1" name="First Hall" grade="GRADE_B" type="AUCTIONABLE">
                    <auction minBid="100" lease="40" deposit="45" />
                    <npcs><npc id="501" /><npc id="500" /></npcs>
                    <doorlist><door id="11" /><door id="12" /></doorlist>
                    <ownerRestartPoint x="1" y="2" z="-3" />
                    <banishPoint x="4" y="5" z="-6" />
                </clanHall></list>"#,
            ),
            (
                "data/residences/clanHalls/second.xml",
                r#"<list><clanHall id="2"></clanHall></list>"#,
            ),
        ],
        load_clan_halls,
    );
    assert_eq!(halls.len(), 2);

    let first = &halls[&1];
    assert_eq!(first.name, "First Hall");
    assert_eq!(first.grade, ClanHallGrade::B);
    assert_eq!(first.hall_type, ClanHallType::Auctionable);
    assert_eq!((first.min_bid, first.lease, first.deposit), (100, 40, 45));
    assert_eq!(first.npcs, [501, 500]);
    assert_eq!(first.doors, [11, 12]);
    assert_eq!(first.owner_restart, (1, 2, -3));
    assert_eq!(first.banish, (4, 5, -6));
    assert_eq!(first.owner_id, 0, "no owner in the file");

    let second = &halls[&2];
    assert_eq!(second.name, "None");
    assert_eq!(second.grade, ClanHallGrade::None);
    assert_eq!(second.hall_type, ClanHallType::Other);
}

/// **Persisted ownership overlays onto the static defs at boot.** The
/// `ClanHallsLoaded` event carries `clanhall` rows; draining it sets the owner
/// and lease on the matching hall. A row for a hall the datapack does not have
/// is dropped.
#[test]
fn ownership_overlays_at_boot() {
    let (mut world, _db, _l) = combat_test_world();
    for id in [1, 2] {
        world.data.clan_halls.insert(id, hall(id, 0, (0, 0, 0)));
    }
    assert!(world.clan_halls.is_empty(), "nothing until the rows arrive");

    let row = |id: i32| db::ClanHallRow {
        id,
        owner_id: 500,
        paid_until: 1_700_000_000_000,
    };
    handle_db_event(
        &mut world,
        DbEvent::ClanHallsLoaded {
            rows: vec![row(1), row(99)],
        },
    );

    assert_eq!(world.clan_halls.len(), 2, "the defs are in the world");
    let owned = &world.clan_halls[&1];
    assert_eq!((owned.owner_id, owned.paid_until), (500, 1_700_000_000_000));
    // A hall with no row stays free.
    assert_eq!(world.clan_halls[&2].owner_id, 0);
}

/// `//clan_info` names the hall the clan owns, or "No".
#[test]
fn the_clan_info_page_names_the_clans_hall() {
    const GM: i32 = 7770;
    let (mut world, ..) = admin_world();
    world.data.root = DIST.to_string();
    world.data.clan_halls = load_clan_halls(DIST).into();
    let mut rx = ingame_player_access(&mut world, 1, GM, 100);
    world.clans.insert(777, test_clan(777, GM));
    world.player_mut(GM).clan_id = 777;
    let mut page = |world: &mut World| {
        drain(&mut rx);
        gm(world, 1, &format!("clan_info {GM}"));
        any_html(&mut rx)
    };
    assert!(!page(&mut world).contains("Onyx Hall"));

    handle_db_event(
        &mut world,
        DbEvent::ClanHallsLoaded {
            rows: vec![db::ClanHallRow {
                id: 27,
                owner_id: 777,
                paid_until: 0,
            }],
        },
    );
    assert!(page(&mut world).contains("Onyx Hall"));
}

// ---------------------------------------------------------------------------
// Auctions (bid / outbid / cancel / finalize)
// ---------------------------------------------------------------------------

use crate::game_loop::clans::hall_auction::{
    BidOutcome, cancel_bid, finalize_auction, highest_bidder, place_bid,
};
use data::item_data::ADENA_ID;
use data::model::clan::Clan;

/// Onyx Hall (id 27) — minimum bid 5,000,000.
const ONYX: i32 = 27;
const OTHER_HALL: i32 = 22;

pub(super) fn mk_clan(id: i32, level: i32) -> Clan {
    Clan {
        level,
        ..test_clan(id, id * 10)
    }
}

fn auction_world() -> World {
    let (mut world, _db, _l) = combat_test_world();
    world.id_pool = 0x3000_0000..0x3000_1000;
    world.clan_halls = load_clan_halls(DIST);
    // Java `ClanHallAuctionManager.onStart`: every free auctionable hall is up.
    crate::game_loop::clans::hall_auction::open_auctions(&mut world);
    world
}

fn fund_clan(world: &mut World, clan_id: i32, adena: i64) {
    let oid = world.alloc_object_id().unwrap();
    let catalog = &world.data.item_data;
    world
        .clans
        .get_mut(&clan_id)
        .unwrap()
        .warehouse
        .0
        .add_item(catalog, oid, ADENA_ID, adena);
}

fn clan_adena(world: &World, clan_id: i32) -> i64 {
    world.clans[&clan_id].warehouse.0.count_of(ADENA_ID)
}

/// A clan of level 4, the least that may bid, places the opening bid; the adena leaves its warehouse.
#[test]
fn a_clan_places_the_first_bid() {
    let mut world = auction_world();
    world.clans.insert(10, mk_clan(10, 4));
    fund_clan(&mut world, 10, 200_000_000);

    assert_eq!(
        place_bid(&mut world, ONYX, 10, 100_000_000, 0),
        BidOutcome::Accepted
    );
    assert_eq!(highest_bidder(&world, ONYX), Some((10, 100_000_000)));
    assert_eq!(clan_adena(&world, 10), 100_000_000, "the bid was escrowed");
}

/// **Outbidding refunds the previous highest bidder**, and its leader is told
/// the new highest bid. Only the current top bid's adena is ever held.
#[test]
fn outbidding_refunds_and_tells_the_previous_highest() {
    use network::server_packets::sm_ids;
    let mut world = auction_world();
    world.clans.insert(
        10,
        Clan {
            leader_id: AUCTION_PLAYER,
            ..mk_clan(10, 5)
        },
    );
    world.clans.insert(20, mk_clan(20, 5));
    let mut rx = ingame_player(&mut world, 1, AUCTION_PLAYER, 0, 0, 0);
    fund_clan(&mut world, 10, 200_000_000);
    fund_clan(&mut world, 20, 400_000_000);
    place_bid(&mut world, ONYX, 10, 100_000_000, 0);
    drain(&mut rx);

    assert_eq!(
        place_bid(&mut world, ONYX, 20, 120_000_000, 1),
        BidOutcome::Accepted
    );

    assert_eq!(highest_bidder(&world, ONYX), Some((20, 120_000_000)));
    assert_eq!(
        clan_adena(&world, 10),
        200_000_000,
        "clan 10 was refunded in full"
    );
    assert_eq!(
        clan_adena(&world, 20),
        280_000_000,
        "clan 20's bid is escrowed"
    );
    assert!(
        has_sm(
            &drain(&mut rx),
            sm_ids::YOU_WERE_OUTBID_THE_NEW_HIGHEST_BID_IS_S1_ADENA
        ),
        "the previous highest bidder's leader hears of it"
    );
}

/// Every refusal of a bid leaves the auction and the clan's adena alone.
#[test]
fn a_refused_bid_changes_nothing() {
    const RICH: i64 = 1_000_000_000;
    const BID: i64 = 100_000_000;
    type Before = fn(&mut World);
    fn nothing(_: &mut World) {}
    let cases: [(&str, i32, i64, Before, i64, BidOutcome); 6] = [
        (
            "below the highest bid",
            5,
            RICH,
            |w| {
                w.clans.insert(20, mk_clan(20, 5));
                fund_clan(w, 20, RICH);
                assert_eq!(
                    place_bid(w, ONYX, 20, BID + 20_000_000, 0),
                    BidOutcome::Accepted
                );
            },
            BID,
            BidOutcome::BidTooLow,
        ),
        (
            "an opening bid below the hall's minimum",
            5,
            RICH,
            nothing,
            4_000_000,
            BidOutcome::BidTooLow,
        ),
        (
            "more than the clan warehouse holds",
            5,
            3_000_000,
            nothing,
            BID,
            BidOutcome::NotEnoughAdena,
        ),
        (
            "a clan with a live bid on another hall",
            5,
            RICH,
            |w| {
                assert_eq!(place_bid(w, OTHER_HALL, 10, BID, 0), BidOutcome::Accepted);
            },
            BID,
            BidOutcome::BiddingElsewhere,
        ),
        (
            "a clan that owns a hall",
            5,
            RICH,
            |w| w.clan_halls.get_mut(&OTHER_HALL).unwrap().owner_id = 10,
            BID,
            BidOutcome::AlreadyOwnsHall,
        ),
        (
            "clan level 3: Java wants 4, not 2",
            3,
            RICH,
            nothing,
            BID,
            BidOutcome::ClanTooLow,
        ),
    ];
    for (label, level, adena, before, bid, expected) in cases {
        let mut world = auction_world();
        world.clans.insert(10, mk_clan(10, level));
        fund_clan(&mut world, 10, adena);
        before(&mut world);
        let held = clan_adena(&world, 10);
        let top = highest_bidder(&world, ONYX);

        assert_eq!(place_bid(&mut world, ONYX, 10, bid, 1), expected, "{label}");
        assert_eq!(clan_adena(&world, 10), held, "{label}: adena taken");
        assert_eq!(highest_bidder(&world, ONYX), top, "{label}: bid recorded");
    }
}

/// **Finalize awards the hall to the highest bidder**, clears the bids and
/// starts the lease clock: the first rent is due in a week and its check is
/// armed.
#[test]
fn finalize_awards_to_the_highest_and_starts_the_lease() {
    use crate::game_loop::scheduler::ScheduledTask;
    let mut world = auction_world();
    world.forced_now_millis = Some(MONDAY_0830);
    world.clans.insert(10, mk_clan(10, 5));
    world.clans.insert(20, mk_clan(20, 5));
    fund_clan(&mut world, 10, 200_000_000);
    fund_clan(&mut world, 20, 400_000_000);
    place_bid(&mut world, ONYX, 10, 100_000_000, 0);
    place_bid(&mut world, ONYX, 20, 120_000_000, 1);

    finalize_auction(&mut world, ONYX);

    let hall = &world.clan_halls[&ONYX];
    assert_eq!(hall.owner_id, 20, "clan 20 won the hall");
    assert_eq!(hall.paid_until, MONDAY_0830 + 7 * DAY_MS, "rent in a week");
    assert!(
        !world.clan_hall_bids.contains_key(&ONYX),
        "the bids are cleared"
    );
    assert!(
        world
            .scheduler
            .pending_tasks_for_test()
            .contains(&ScheduledTask::ClanHallLeaseCheck { hall_id: ONYX }),
        "the lease check is armed"
    );
}

/// Cancelling the top bid hands it back less the 10 % tax the confirmation
/// page names (Java refunds nothing — halls 3.10, not copied).
#[test]
fn cancelling_the_top_bid_refunds_it_less_the_tax() {
    let mut world = auction_world();
    world.clans.insert(10, mk_clan(10, 5));
    fund_clan(&mut world, 10, 200_000_000);
    place_bid(&mut world, ONYX, 10, 100_000_000, 0);
    assert_eq!(clan_adena(&world, 10), 100_000_000);

    assert!(cancel_bid(&mut world, ONYX, 10));
    assert!(highest_bidder(&world, ONYX).is_none(), "bid gone");
    assert_eq!(
        clan_adena(&world, 10),
        190_000_000,
        "90 % of the escrowed bid came back"
    );
}

/// When the top bid is cancelled, the next one down becomes the held bid: its
/// clan pays now, so it cannot win the hall for nothing at the weekly close.
/// A clan that can no longer cover its bid loses it and the one below is
/// tried; a lower bidder cancelling gets nothing back, having been repaid in
/// full when it was outbid.
#[test]
fn the_next_bid_is_escrowed_when_the_top_bid_is_cancelled() {
    let mut world = auction_world();
    for id in [10, 20, 30] {
        world.clans.insert(id, mk_clan(id, 5));
    }
    fund_clan(&mut world, 10, 200_000_000);
    fund_clan(&mut world, 20, 300_000_000);
    fund_clan(&mut world, 30, 400_000_000);
    place_bid(&mut world, ONYX, 10, 100_000_000, 0);
    place_bid(&mut world, ONYX, 20, 110_000_000, 1);
    place_bid(&mut world, ONYX, 30, 120_000_000, 2);
    assert_eq!(
        clan_adena(&world, 10),
        200_000_000,
        "outbid: repaid in full"
    );
    assert_eq!(
        clan_adena(&world, 20),
        300_000_000,
        "outbid: repaid in full"
    );
    // Clan 20 spends its warehouse elsewhere.
    world
        .clans
        .get_mut(&20)
        .unwrap()
        .warehouse
        .0
        .remove_item(data::item_data::ADENA_ID, 250_000_000);

    assert!(cancel_bid(&mut world, ONYX, 30));
    assert_eq!(
        clan_adena(&world, 30),
        400_000_000 - 12_000_000,
        "less the tax"
    );
    assert_eq!(
        highest_bidder(&world, ONYX),
        Some((10, 100_000_000)),
        "clan 20 could not cover its bid and lost it; clan 10's bid is the top"
    );
    assert_eq!(clan_adena(&world, 10), 100_000_000, "and is held now");
    assert_eq!(
        clan_adena(&world, 20),
        50_000_000,
        "clan 20 was charged nothing"
    );

    world.clans.insert(40, mk_clan(40, 5));
    fund_clan(&mut world, 40, 500_000_000);
    place_bid(&mut world, ONYX, 40, 130_000_000, 3);
    assert!(cancel_bid(&mut world, ONYX, 10));
    assert_eq!(
        clan_adena(&world, 10),
        200_000_000,
        "a lower bidder cancelling is neither paid nor charged"
    );
    assert_eq!(highest_bidder(&world, ONYX), Some((40, 130_000_000)));
}

// ---------------------------------------------------------------------------
// Reachability — weekly close, persistence, boot load
// ---------------------------------------------------------------------------

/// Placing a bid persists it (so escrowed adena stays accounted for).
#[test]
fn placing_a_bid_persists_it() {
    let (mut world, mut db, _l) = combat_test_world();
    world.id_pool = 0x3100_0000..0x3100_1000;
    world.clan_halls = load_clan_halls(DIST);
    crate::game_loop::clans::hall_auction::open_auctions(&mut world);
    world.clans.insert(10, mk_clan(10, 5));
    fund_clan(&mut world, 10, 200_000_000);

    place_bid(&mut world, ONYX, 10, 100_000_000, 42);

    let saved = drain_db(&mut db).iter().any(|c| {
        matches!(
            c,
            db::DbCommand::SaveClanHallBid {
                hall_id: 27,
                clan_id: 10,
                bid: 100_000_000,
                ..
            }
        )
    });
    assert!(saved, "the bid row was persisted");
}

/// **Bids are restored at boot** and the weekly close is armed.
#[test]
fn bids_are_restored_at_boot() {
    let (mut world, _db, _l) = combat_test_world();
    world.clan_halls = load_clan_halls(DIST);
    assert!(world.clan_hall_bids.is_empty());

    let before = world.scheduler.len();
    handle_db_event(
        &mut world,
        DbEvent::ClanHallBiddersLoaded {
            rows: vec![db::ClanHallBidRow {
                hall_id: ONYX,
                clan_id: 10,
                bid: 100_000_000,
                bid_time: 7,
            }],
        },
    );

    assert_eq!(
        highest_bidder(&world, ONYX),
        Some((10, 100_000_000)),
        "bid restored"
    );
    assert!(
        world.scheduler.len() > before,
        "the weekly auction close is armed"
    );
}

// ---------------------------------------------------------------------------
// The lease / rental cycle
// ---------------------------------------------------------------------------

const DAY_MS: i64 = 86_400_000;

fn own_hall(world: &mut World, hall_id: i32, clan_id: i32, paid_until: i64) {
    let h = world.clan_halls.get_mut(&hall_id).unwrap();
    h.owner_id = clan_id;
    h.paid_until = paid_until;
}

/// **The weekly rent.** A clan that can pay is charged one lease and its clock
/// moves a week; one that cannot is reminded daily and keeps the hall; more
/// than a week overdue the hall goes back to the free pool. The clan is told
/// both times, as Java broadcasts to its online members, the eviction *before*
/// the hall is taken: without that a hall disappeared with no explanation.
#[test]
fn the_lease_check_charges_reminds_or_evicts() {
    use crate::game_loop::scheduler::ScheduledTask;
    use network::server_packets::sm_ids;
    const REMINDER: i16 = sm_ids::PAYMENT_FOR_YOUR_CLAN_HALL_HAS_NOT_BEEN_MADE_PLEASE_MAKE_PAYMENT_TO_YOUR_CLAN_WAREHOUSE_BY_S1_TOMORROW;
    const EVICTED: i16 = sm_ids::THE_CLAN_HALL_FEE_IS_ONE_WEEK_OVERDUE_THEREFORE_THE_CLAN_HALL_OWNERSHIP_HAS_BEEN_REVOKED;
    const NOW: i64 = MONDAY_0830;
    const TICKS_A_DAY: u64 = 864_000;
    struct Case {
        label: &'static str,
        adena: i64,
        due: i64,
        // After the check:
        owner: i32,
        adena_left: i64,
        paid_until: i64,
        next_check_days: Option<u64>,
        told: Option<i16>,
    }
    let cases = [
        Case {
            label: "due now, and the clan can pay",
            adena: 80_000_000,
            due: NOW,
            owner: 10,
            adena_left: 40_000_000,
            paid_until: NOW + 7 * DAY_MS,
            next_check_days: Some(7),
            told: None,
        },
        Case {
            label: "two days overdue",
            adena: 1_000,
            due: NOW - 2 * DAY_MS,
            owner: 10,
            adena_left: 1_000,
            paid_until: NOW - 2 * DAY_MS,
            next_check_days: Some(1),
            told: Some(REMINDER),
        },
        Case {
            label: "ten days overdue",
            adena: 1_000,
            due: NOW - 10 * DAY_MS,
            owner: 0,
            adena_left: 1_000,
            paid_until: 0,
            next_check_days: None,
            told: Some(EVICTED),
        },
    ];
    for case in cases {
        let label = case.label;
        let mut world = auction_world();
        world.forced_now_millis = Some(NOW);
        let mut rx = ingame_player(&mut world, 1, AUCTION_PLAYER, 0, 0, 0);
        world.player_mut(AUCTION_PLAYER).clan_id = 10;
        let mut clan = mk_clan(10, 5);
        clan.members.push(clan_member_p(AUCTION_PLAYER));
        world.clans.insert(10, clan);
        fund_clan(&mut world, 10, case.adena);
        own_hall(&mut world, ONYX, 10, case.due);
        drain(&mut rx);

        ha::handle_lease_check(&mut world, ONYX);

        let hall = &world.clan_halls[&ONYX];
        assert_eq!(hall.owner_id, case.owner, "{label}: owner");
        assert_eq!(hall.paid_until, case.paid_until, "{label}: lease clock");
        assert_eq!(clan_adena(&world, 10), case.adena_left, "{label}: adena");
        let checks: Vec<u64> = world
            .scheduler
            .pending_for_test()
            .into_iter()
            .filter(|(_, task)| *task == ScheduledTask::ClanHallLeaseCheck { hall_id: ONYX })
            .map(|(at, _)| (at - world.tick) / TICKS_A_DAY)
            .collect();
        assert_eq!(checks, Vec::from_iter(case.next_check_days), "{label}");
        let sent = drain(&mut rx);
        for message in [REMINDER, EVICTED] {
            assert_eq!(
                has_sm(&sent, message),
                case.told == Some(message),
                "{label}: message {message}"
            );
        }
    }
}

// ---------------------------------------------------------------------------
// The Clan Hall Door Manager (owner opens/closes doors)
// ---------------------------------------------------------------------------

use crate::game_loop::clans::hall_auction::{hall_by_npc_id, open_close_hall_doors};

/// An agent NPC resolves to its hall (Java `Npc.getClanHall`), whichever of the
/// hall's agents it is.
#[test]
fn a_managers_hall_is_found_by_its_npc() {
    let (mut world, _db, _l) = combat_test_world();
    for (id, npcs) in [(1, vec![500, 501]), (2, vec![502, 503])] {
        world.clan_halls.insert(
            id,
            model::clan_hall::ClanHall {
                npcs,
                ..hall(id, 0, (0, 0, 0))
            },
        );
    }
    assert_eq!(hall_by_npc_id(&world, 501), Some(1));
    assert_eq!(hall_by_npc_id(&world, 502), Some(2));
    assert_eq!(hall_by_npc_id(&world, 504), None, "not an agent");
}

/// **Opening the hall's doors opens them; closing closes them.**
#[test]
fn opening_a_halls_doors_toggles_them() {
    use data::door_data::DoorOpenMethod;
    let (mut world, _db, _l) = combat_test_world();
    world.clan_halls = load_clan_halls(DIST);
    let door_id = 24190001;
    crate::game_loop::npc::doors::spawn_door_for_test(
        &mut world,
        test_door(door_id, DoorOpenMethod::None),
    );
    // Pretend Onyx Hall's door is this test door.
    world.clan_halls.get_mut(&ONYX).unwrap().doors = vec![door_id];

    open_close_hall_doors(&mut world, ONYX, true);
    assert!(world.geo.doors.is_open(door_id), "the door opened");

    open_close_hall_doors(&mut world, ONYX, false);
    assert!(!world.geo.doors.is_open(door_id), "the door closed");
}

// ---------------------------------------------------------------------------
// Function upgrades (buy / expire / remove)
// ---------------------------------------------------------------------------

use crate::game_loop::clans::hall_function::{
    FunctionOutcome, buy_function, function_level, handle_function_expiry, remove_function,
};
use data::residence_function_data::ResidenceFunctionData;

const HP_REGEN: i32 = 1; // ResidenceFunctions.xml function id
const FUNC_PLAYER: i32 = 8300;

fn function_world() -> (World, db::CmdRx) {
    let (mut world, db, _l) = combat_test_world();
    world.id_pool = 0x3200_0000..0x3200_1000;
    world.clan_halls = load_clan_halls(DIST);
    world.data.residence_functions = ResidenceFunctionData::load_from(DIST).into();
    (world, db)
}

/// The catalogue keeps each function's levels with their own price, rental time
/// and value, and is asked for a function by its type name too: the Clan Hall
/// Manager's `removeFunction` names a type, not an id.
#[test]
fn the_function_catalogue_reads_each_functions_levels() {
    let data = with_datapack_files(
        &[(
            "data/ResidenceFunctions.xml",
            r#"<list>
                <function id="1" type="HP_REGEN">
                    <function level="1" costId="57" costCount="500" duration="1days" value="1.5" />
                    <function level="2" costId="58" costCount="900" duration="2days" value="3" />
                </function>
                <function id="4" type="TELEPORT">
                    <function level="1" costId="57" costCount="70" duration="3days" />
                </function>
            </list>"#,
        )],
        ResidenceFunctionData::load_from,
    );
    let level = |func_id: i32, level: i32| {
        data.level(func_id, level)
            .map(|l| (l.cost_id, l.cost_count, l.duration_ms, l.value))
    };
    const DAY: i64 = 86_400_000;
    assert_eq!(level(1, 1), Some((57, 500, DAY, 1.5)));
    assert_eq!(level(1, 2), Some((58, 900, 2 * DAY, 3.0)));
    assert_eq!(level(1, 3), None);
    assert_eq!(level(4, 1), Some((57, 70, 3 * DAY, 0.0)));
    assert_eq!(level(2, 1), None, "no such function");

    assert_eq!(data.type_of(4), Some("TELEPORT"));
    assert_eq!(data.id_of_type("TELEPORT"), Some(4));
    assert_eq!(data.id_of_type("HP_REGEN"), Some(1));
    assert_eq!(data.id_of_type("NOT_A_TYPE"), None);
}

/// **Buying a function takes the price from the buyer's inventory and arms its
/// expiry.**
#[test]
fn buying_a_function_charges_and_activates() {
    use crate::game_loop::scheduler::ScheduledTask;
    let (mut world, _db) = function_world();
    let tpl = *world.data.residence_functions.level(HP_REGEN, 1).unwrap();
    let _rx = ingame_player(&mut world, 9, FUNC_PLAYER, 0, 0, 0);
    inventory::add_inventory_item(&mut world, FUNC_PLAYER, ADENA_ID, tpl.cost_count + 6_000);
    let now = commons::util::now_millis();

    let outcome = buy_function(&mut world, ONYX, FUNC_PLAYER, HP_REGEN, 1, now);

    assert_eq!(outcome, FunctionOutcome::Bought);
    assert_eq!(
        function_level(&world, ONYX, HP_REGEN),
        1,
        "active at level 1"
    );
    assert_eq!(
        world.clan_hall_functions[&ONYX][&HP_REGEN].expiration,
        now + tpl.duration_ms,
        "for one rental period"
    );
    assert_eq!(adena_of(&world, FUNC_PLAYER), 6_000, "price charged");
    assert!(
        world
            .scheduler
            .pending_tasks_for_test()
            .contains(&ScheduledTask::ClanHallFunctionExpire {
                hall_id: ONYX,
                func_id: HP_REGEN
            }),
        "expiry armed"
    );
}

/// A buyer who can't pay is refused and nothing is charged.
#[test]
fn buying_without_the_price_is_refused() {
    let (mut world, _db) = function_world();
    let _rx = ingame_player(&mut world, 9, FUNC_PLAYER, 0, 0, 0);
    inventory::add_inventory_item(&mut world, FUNC_PLAYER, ADENA_ID, 100);
    let now = commons::util::now_millis();

    assert_eq!(
        buy_function(&mut world, ONYX, FUNC_PLAYER, HP_REGEN, 1, now),
        FunctionOutcome::NotEnough
    );
    assert_eq!(function_level(&world, ONYX, HP_REGEN), 0, "not activated");
    assert_eq!(adena_of(&world, FUNC_PLAYER), 100, "untouched");
}

/// **An expired function renews from the clan warehouse — or is dropped if the
/// warehouse can't pay.** Renewing charges the rent again, moves the end one
/// rental period on, saves it and arms the next check.
#[test]
fn an_expired_function_renews_or_drops() {
    use crate::game_loop::scheduler::ScheduledTask;

    let (mut world, mut db) = function_world();
    let tpl = *world.data.residence_functions.level(HP_REGEN, 1).unwrap();
    let now = commons::util::now_millis();
    world.clan_halls.get_mut(&ONYX).unwrap().owner_id = 10;

    // Money for one more period: the function renews when its timer fires.
    world.clans.insert(10, mk_clan(10, 5));
    fund_clan(&mut world, 10, tpl.cost_count + 1);
    set_function(&mut world, ONYX, HP_REGEN, 1, now - 1000);
    drain_db(&mut db);
    advance_ticks(&mut world, 1);

    assert_eq!(function_level(&world, ONYX, HP_REGEN), 1, "renewed");
    assert_eq!(clan_adena(&world, 10), 1, "the clan warehouse paid");
    let renewed_to = world.clan_hall_functions[&ONYX][&HP_REGEN].expiration;
    let latest = commons::util::now_millis() + tpl.duration_ms;
    assert!(
        (now + tpl.duration_ms..=latest).contains(&renewed_to),
        "one rental period from now"
    );
    assert!(
        drain_db(&mut db).iter().any(|c| matches!(
            c,
            db::DbCommand::SaveResidenceFunction { residence_id: ONYX, func_id: HP_REGEN, level: 1, expiration }
                if *expiration == renewed_to
        )),
        "the new end is saved"
    );
    let armed = world
        .scheduler
        .pending_tasks_for_test()
        .into_iter()
        .filter(|t| {
            matches!(
                t,
                ScheduledTask::ClanHallFunctionExpire {
                    hall_id: ONYX,
                    func_id: HP_REGEN
                }
            )
        })
        .count();
    assert_eq!(armed, 1, "the next check is armed");

    // One adena left → the next expiry drops it.
    world
        .clan_hall_functions
        .get_mut(&ONYX)
        .unwrap()
        .get_mut(&HP_REGEN)
        .unwrap()
        .expiration = now - 1000;
    handle_function_expiry(&mut world, ONYX, HP_REGEN);
    assert_eq!(
        function_level(&world, ONYX, HP_REGEN),
        0,
        "dropped — couldn't pay"
    );
    assert_eq!(clan_adena(&world, 10), 1, "and nothing was taken");
}

/// Removing a function clears it.
#[test]
fn removing_a_function_clears_it() {
    let (mut world, _db) = function_world();
    let now = commons::util::now_millis();
    set_function(&mut world, ONYX, HP_REGEN, 1, now + 1000);
    assert_eq!(function_level(&world, ONYX, HP_REGEN), 1);

    assert!(remove_function(&mut world, ONYX, HP_REGEN));
    assert_eq!(function_level(&world, ONYX, HP_REGEN), 0, "gone");
}

// ---------------------------------------------------------------------------
// ClanHallZone groundwork
// ---------------------------------------------------------------------------

use data::zone_data::ZoneData;

/// **Banish ejects outsiders standing in the hall but leaves the owning clan's
/// members** (Java `banishOthers`, scoped by the ClanHallZone). The outsider
/// lands around the banish point, scattered by `MaxOffsetOnTeleport` (50 here)
/// as `teleToLocation(getBanishSpawnLoc(), true)` does: the two rolls below
/// are x then y, each `Rnd.get(-50, 50)`.
#[test]
fn banish_ejects_outsiders_but_not_members() {
    let (mut world, _db, _l) = combat_test_world();
    world.data.zone_data = ZoneData::load_from(DIST).into();
    world.clan_halls = load_clan_halls(DIST);
    world.clan_halls.get_mut(&23).unwrap().owner_id = 100;
    let inside = (-14943, 125584, -3000);
    let (outsider, member) = (8400, 8401);
    let _r1 = ingame_player(&mut world, 11, outsider, inside.0, inside.1, inside.2);
    let _r2 = ingame_player(&mut world, 12, member, inside.0, inside.1, inside.2);
    world.player_mut(outsider).clan_id = 999;
    world.player_mut(member).clan_id = 100;

    // The test world turns the scatter off; Player.ini ships it on at 50.
    world.cfg.character.offset_on_teleport_enabled = true;
    world.cfg.character.max_offset_on_teleport = 50;
    world.force_rolls([0, 100]);
    crate::game_loop::clans::hall_auction::banish_others(&mut world, 23);

    let op = world.position(outsider);
    assert_eq!(
        (op.x, op.y),
        (-14684 - 50, 125655 + 50),
        "the outsider was banished, scattered around the point"
    );
    let mp = world.position(member);
    assert_eq!((mp.x, mp.y), (inside.0, inside.1), "the member stayed put");
}

// ---------------------------------------------------------------------------
// HP/MP regen benefit
// ---------------------------------------------------------------------------

use crate::game_loop::clans::hall_function::{active_function_value, set_function};
use crate::game_loop::stats::regen::clan_hall_regen_mult;

fn regen_world_with_hall(owner_clan: i32) -> World {
    let (mut world, _db, _l) = combat_test_world();
    world.data.zone_data = ZoneData::load_from(DIST).into();
    world.clan_halls = load_clan_halls(DIST);
    world.data.residence_functions = ResidenceFunctionData::load_from(DIST).into();
    world.clan_halls.get_mut(&23).unwrap().owner_id = owner_clan;
    world
}

/// **A bought regen function boosts a member standing in their own hall**, by
/// its value as a percent (F18), and nobody else. A function not bought boosts
/// nothing.
#[test]
fn a_halls_regen_function_boosts_only_its_own_members() {
    let mut world = regen_world_with_hall(100);
    let now = commons::util::now_millis();
    set_function(&mut world, 23, HP_REGEN, 1, now + 1_000_000);
    assert_eq!(active_function_value(&world, 23, "HP_REGEN"), Some(200.0));
    assert_eq!(
        active_function_value(&world, 23, "MP_REGEN"),
        None,
        "not bought"
    );

    let (x, y, z) = (-14943, 125584, -3000);
    for (client, player, clan, expected) in
        [(13, 8500, 100, (2.0, 1.0)), (14, 8501, 999, (1.0, 1.0))]
    {
        let _rx = ingame_player(&mut world, client, player, x, y, z);
        world.player_mut(player).clan_id = clan;
        assert_eq!(
            clan_hall_regen_mult(&world, player),
            expected,
            "(HP, MP) of a member of clan {clan} in clan 100's hall"
        );
    }
}

// ---------------------------------------------------------------------------
// Teleport function benefit
// ---------------------------------------------------------------------------

/// **A hall teleport moves the player** — the manager sends them to the picked
/// destination of the `tel<n>` list of the hall's TELEPORT level. A button of
/// another level's list does nothing.
#[test]
fn a_hall_teleport_moves_the_player() {
    use data::teleporter_data::{TeleportHolder, TeleportLocation, TeleportType};
    let (mut world, _db, _rx, npc) = manager_world(ONYX_MANAGER);
    let to = |x: i32, y: i32| TeleportLocation {
        x,
        y,
        z: 0,
        name: None,
        npc_string_id: -1,
        fee_id: ADENA_ID,
        fee_count: 0,
        castle_ids: Vec::new(),
    };
    for (name, locations) in [
        ("tel1", vec![to(1000, 1100), to(2000, 2100)]),
        ("tel2", vec![to(3000, 3100), to(4000, 4100)]),
    ] {
        world.data.teleporters.insert_for_test(
            ONYX_MANAGER,
            TeleportHolder {
                name: name.into(),
                teleport_type: TeleportType::Other,
                locations,
            },
        );
    }
    let teleport = world
        .data
        .residence_functions
        .id_of_type("TELEPORT")
        .unwrap();
    let far = commons::util::now_millis() + 30 * DAY_MS;
    set_function(&mut world, ONYX, teleport, 2, far);
    let before = pos(&world, MGR_PLAYER);

    let pick = |world: &mut World, button: &str| {
        event(
            world,
            npc,
            "ClanHallManager",
            &format!("useFunctions teleport {button}"),
        );
    };
    pick(&mut world, "tel1 1");
    assert_eq!(pos(&world, MGR_PLAYER), before, "not the hall's list");

    pick(&mut world, "tel2 1");
    // x/y land exactly; z snaps to ground geometry.
    assert_eq!(pos(&world, MGR_PLAYER), (4000, 4100));
}

// ---------------------------------------------------------------------------
// Support-buff benefit (BUFF function)
// ---------------------------------------------------------------------------

use crate::game_loop::clans::hall_function::{BuffCastOutcome, cast_hall_buff};

/// Build a world with a clan-hall manager NPC and a nearby player, plus a
/// synthetic "Wind Walk" (4342_2) branded onto the Might buff template so it
/// lands in the player's `Buffs`. `mp` is the manager's starting MP.
fn buff_world(
    mp: f64,
) -> (
    World,
    db::CmdRx,
    UnboundedReceiver<LoginLinkCommand>,
    i32,
    i32,
) {
    let (mut world, db, l) = combat_test_world();
    // Re-brand the Might buff (1068 → an ActiveBuff producer) as an allowed
    // hall buff, costing 100 MP with a 5s reuse.
    let mut buff = world.data.skill_data.get(1068, 1).unwrap().clone();
    buff.id = 4342;
    buff.level = 2;
    buff.name = "Wind Walk".into();
    buff.mp_consume = 100;
    buff.mp_initial_consume = 0;
    buff.reuse_delay = 5000;
    buff.abnormal_type = "SPEED_UP".into();
    world.data.skill_data.insert_for_test(buff);

    let npc = NPC_OID + 400;
    add_test_npc(&mut world, npc, 35447, "Merchant", 70, 100, 100, 0);
    world.vitals_mut(npc).cur_mp = mp;
    let player = 8700;
    let _rx = ingame_player(&mut world, 16, player, 120, 100, 0);
    (world, db, l, npc, player)
}

/// **A hall buff is cast and paid for from the manager's MP.** It is a real
/// `doCast`, so it lands once the cast time has run.
#[test]
fn a_hall_buff_is_cast_and_costs_the_managers_mp() {
    let (mut world, _db, _l, npc, player) = buff_world(300.0);

    assert_eq!(
        cast_hall_buff(&mut world, npc, player, "4342_2"),
        BuffCastOutcome::Cast
    );
    let hit_time = world.data.skill_data.get(4342, 2).unwrap().hit_time;
    advance_ticks(&mut world, data::model::ticks::ms_to_ticks(hit_time) + 10);
    assert!(has_buff(&world, player, 4342), "the player got the buff");
    assert_eq!(
        world.vitals(npc).cur_mp,
        200.0,
        "the manager's MP paid the 100 cost"
    );
}

/// **A hall buff is refused** when it is not in `ALLOWED_BUFFS` (a real skill
/// outside the list, or a malformed token), when the manager lacks the MP, and
/// while its reuse runs (Java `npc.isSkillDisabled`).
#[test]
fn a_hall_buff_is_refused() {
    let (mut world, _db, _l, npc, player) = buff_world(1000.0);

    // 1068 (Might) is a real buff but not on the clan-hall list.
    for token in ["1068_1", "not-a-skill"] {
        assert_eq!(
            cast_hall_buff(&mut world, npc, player, token),
            BuffCastOutcome::NotAllowed,
            "{token}"
        );
    }
    assert!(!has_buff(&world, player, 1068));

    world.vitals_mut(npc).cur_mp = 50.0; // < 100 cost
    assert_eq!(
        cast_hall_buff(&mut world, npc, player, "4342_2"),
        BuffCastOutcome::NotEnoughMp
    );
    assert!(!has_buff(&world, player, 4342), "no buff applied");
    assert_eq!(world.vitals(npc).cur_mp, 50.0, "no MP spent on a refusal");

    // Cast, and at once again: the 5 s reuse is still running.
    world.vitals_mut(npc).cur_mp = 1000.0;
    assert_eq!(
        cast_hall_buff(&mut world, npc, player, "4342_2"),
        BuffCastOutcome::Cast
    );
    assert_eq!(
        cast_hall_buff(&mut world, npc, player, "4342_2"),
        BuffCastOutcome::OnReuse
    );
}

// ---------------------------------------------------------------------------
// Item-creation benefit (ITEM function)
// ---------------------------------------------------------------------------

/// **The manager's item benefit opens the buy list of the function's level**
/// (`npcId * 100 + level - 1`), and a page saying so without the function.
#[test]
fn a_manager_serves_its_item_buylist() {
    let (mut world, _db, mut rx, npc) = manager_world(ONYX_MANAGER);
    add_quest_items(&mut world, &[(6902, "Hall Ware", false)]);
    for list_id in [ONYX_MANAGER * 100, ONYX_MANAGER * 100 + 1] {
        world
            .data
            .buy_lists
            .insert_for_test(data::buy_list_data::BuyList {
                list_id,
                npcs: vec![ONYX_MANAGER],
                products: vec![data::buy_list_data::Product::unlimited(6902, 1000, 0)],
            });
    }
    // The list id of the buy window: after the sub-opcode, type and adena.
    let list_shown = |pkts: &[Vec<u8>]| {
        pkts.iter()
            .find(|p| is_ex(p, network::trade::EX_BUY_SELL_LIST))
            .map(|p| i32::from_le_bytes(p[15..19].try_into().unwrap()))
    };
    drain(&mut rx);

    event(&mut world, npc, "ClanHallManager", "useFunctions items");
    let out = drain(&mut rx);
    assert_eq!(list_shown(&out), None, "no item function yet");
    assert!(
        out.iter().any(|p| decode_any_html(p).is_some()),
        "the no-function page"
    );

    let item_func = world.data.residence_functions.id_of_type("ITEM").unwrap();
    let far = commons::util::now_millis() + 30 * DAY_MS;
    set_function(&mut world, ONYX, item_func, 2, far);
    event(&mut world, npc, "ClanHallManager", "useFunctions items");
    assert_eq!(
        list_shown(&drain(&mut rx)),
        Some(ONYX_MANAGER * 100 + 1),
        "the level 2 list"
    );
}

// ---------------------------------------------------------------------------
// EXP_RESTORE benefit (respawn at the clan hall)
// ---------------------------------------------------------------------------

/// Set up a dead player (clan 42) whose clan owns Onyx Hall, respawn them "to
/// clanhall", and return their exp/lost-exp/position afterward. `restore_level`
/// = the EXP_RESTORE function level to buy (0 = none).
fn respawn_at_hall(restore_level: i32, exp: i64, lost: i64) -> (i64, i64, (i32, i32, i32)) {
    let (mut world, _db, _l) = combat_test_world();
    world.clan_halls = load_clan_halls(DIST);
    world.data.residence_functions = ResidenceFunctionData::load_from(DIST).into();
    world.clan_halls.get_mut(&ONYX).unwrap().owner_id = 42;
    if restore_level > 0 {
        let exp_func = world
            .data
            .residence_functions
            .id_of_type("EXP_RESTORE")
            .unwrap();
        set_function(&mut world, ONYX, exp_func, restore_level, i64::MAX);
    }

    let player = 8900;
    let _rx = ingame_player(&mut world, 18, player, 100, 100, 0);
    {
        let p = world.player_mut(player);
        p.clan_id = 42;
        p.exp = exp;
        p.lost_exp_on_death = lost;
    }
    world.vitals_mut(player).dead = true;

    handle_request_restart_point(&mut world, 18, &1i32.to_le_bytes());

    let p = world.player(player);
    let pos = world.position(player);
    (p.exp, p.lost_exp_on_death, (pos.x, pos.y, pos.z))
}

/// **Respawning at the hall restores lost exp** via the EXP_RESTORE function
/// (level 1 = 35%); without it the exp stays lost. Either way the player lands
/// at the hall's owner-restart point.
#[test]
fn respawning_at_the_hall_restores_exp() {
    let restart = load_clan_halls(DIST)[&ONYX].owner_restart;
    for (level, expected) in [(1, (1140, 0)), (0, (1000, 400))] {
        let (exp, lost, pos) = respawn_at_hall(level, 1000, 400);
        assert_eq!((exp, lost), expected, "function level {level}");
        // x/y land exactly; z snaps to ground geometry.
        assert_eq!(
            (pos.0, pos.1),
            (restart.0, restart.1),
            "at the hall, function level {level}"
        );
    }
}

// ---------------------------------------------------------------------------
// Auctioneer dynamic-page templating
// ---------------------------------------------------------------------------

use crate::scripts::ai::others::clan_hall_auctioneer::{
    render_bid_form, render_bidder_list, render_hall_info, render_hall_list,
};
use data::model::clan_hall::ClanHallBid;

fn put_bid(world: &mut World, hall: i32, clan: i32, amount: i64, bid_time: i64) {
    world
        .clan_hall_bids
        .entry(hall)
        .or_default()
        .insert(clan, ClanHallBid { amount, bid_time });
}

/// An auction world whose `root` points at the dist tree so the auctioneer's
/// html templates load.
fn auctioneer_world() -> World {
    let mut world = auction_world();
    world.data.root = DIST.to_string();
    world
}

/// **The hall list templates every free hall with its highest bid**, and omits
/// owned halls (Java `getFreeAuctionableHall`).
#[test]
fn the_hall_list_lists_free_halls_with_bids() {
    let mut world = auctioneer_world();
    put_bid(&mut world, ONYX, 10, 120_000_000, 100);
    world.clan_halls.get_mut(&OTHER_HALL).unwrap().owner_id = 99; // owned → excluded

    let html = render_hall_list(&world, 0, 0).expect("a hall is free");
    assert!(!html.contains("%agitList%"), "the row template is filled");
    assert!(!html.contains("%pages%"), "the pager placeholder is filled");
    assert!(
        html.contains("auctionList id=27\""),
        "Onyx (free) is listed"
    );
    assert!(html.contains("120000000"), "with its highest bid");
    assert!(
        !html.contains("auctionList id=22\""),
        "the owned hall is not listed"
    );
}

/// **A hall's info page fills in its auction fields** — rent, grade, current
/// minimum bid, and the bid count.
#[test]
fn the_info_page_fills_the_auction_fields() {
    let mut world = auctioneer_world();
    world.clans.insert(10, mk_clan(10, 5));
    world.clans.insert(20, mk_clan(20, 5));
    put_bid(&mut world, ONYX, 10, 100_000_000, 100);
    put_bid(&mut world, ONYX, 20, 120_000_000, 200);

    let html = render_hall_info(&world, ONYX, 0).expect("info page");
    for ph in [
        "%id%",
        "%owner%",
        "%rent%",
        "%grade%",
        "%minBid%",
        "%bidNumber%",
    ] {
        assert!(!html.contains(ph), "placeholder {ph} was filled");
    }
    assert!(html.contains("120000000"), "the highest bid is the minimum");
    assert!(html.contains("40000000"), "Onyx's rent (lease)");
    assert!(html.contains("30 square feet"), "grade B = 30");
    assert!(html.contains(">2<"), "two bids counted");
}

/// **The bidder list shows every bidding clan, newest first.**
#[test]
fn the_bidder_list_orders_by_most_recent() {
    let mut world = auctioneer_world();
    world.clans.insert(10, mk_clan(10, 5));
    world.clans.insert(20, mk_clan(20, 5));
    put_bid(&mut world, ONYX, 10, 100_000_000, 100); // older
    put_bid(&mut world, ONYX, 20, 120_000_000, 200); // newer

    let html = render_bidder_list(&world, ONYX, 0, 0).expect("bidder list");
    assert!(!html.contains("%bidderList%"), "the rows are filled");
    let i20 = html.find("Clan20").expect("clan 20 listed");
    let i10 = html.find("Clan10").expect("clan 10 listed");
    assert!(i20 < i10, "the most recent bidder is listed first");
    assert!(html.contains("120000000") && html.contains("100000000"));
}

/// **The bid form shows the clan's warehouse adena and the current minimum.**
#[test]
fn the_bid_form_shows_clan_adena() {
    let mut world = auctioneer_world();
    world.clans.insert(10, mk_clan(10, 5));
    fund_clan(&mut world, 10, 12_345_678);
    put_bid(&mut world, ONYX, 20, 120_000_000, 100);

    let html = render_bid_form(&world, 10, ONYX, 0).expect("bid form");
    assert!(!html.contains("%clanAdena%") && !html.contains("%minBid%"));
    assert!(html.contains("12345678"), "the clan's adena");
    assert!(html.contains("120000000"), "the current minimum bid");
    assert!(
        html.contains("id=27"),
        "the hall id is baked into the bypass"
    );
}

// ---------------------------------------------------------------------------
// The Clan Hall Manager console and the Door Manager pages
// ---------------------------------------------------------------------------

/// The leader of the clan that owns Onyx Hall (`mk_clan` makes `id * 10` the
/// leader), and the hall's two agents.
const MGR_CLAN: i32 = 890;
const MGR_PLAYER: i32 = 8900;
const ONYX_MANAGER: i32 = 35394;
const ONYX_DOORMAN: i32 = 35395;

/// Onyx Hall owned by `MGR_CLAN` with the rent paid for three more days, its
/// leader in game as client 1, and the agent `npc_id` standing next to them.
fn manager_world(npc_id: i32) -> (World, db::CmdRx, UnboundedReceiver<bytes::Bytes>, i32) {
    let (mut world, db) = function_world();
    world.data.root = DIST.to_string();
    let mut clan = mk_clan(MGR_CLAN, 5);
    clan.members.push(clan_member_p(MGR_PLAYER));
    world.clans.insert(MGR_CLAN, clan);
    let rx = ingame_player(&mut world, 1, MGR_PLAYER, 120, 100, 0);
    world.player_mut(MGR_PLAYER).clan_id = MGR_CLAN;
    let now = commons::util::now_millis();
    own_hall(&mut world, ONYX, MGR_CLAN, now + 3 * DAY_MS);
    let npc = NPC_OID + 600;
    add_test_npc(&mut world, npc, npc_id, "Merchant", 70, 100, 100, 0);
    (world, db, rx, npc)
}

/// The twelve decoration bytes of the first `AgitDecoInfo` in `pkts`, after
/// checking it names `hall_id`.
fn deco_bytes(pkts: &[Vec<u8>], hall_id: i32) -> Option<Vec<u8>> {
    pkts.iter()
        .find(|p| p[0] == server_packets::opcodes::AGIT_DECO_INFO)
        .map(|p| {
            assert_eq!(i32::from_le_bytes(p[1..5].try_into().unwrap()), hall_id);
            p[5..].to_vec()
        })
}

/// **`AgitDecoInfo` is opcode 0xFD, the hall id and twelve stage bytes in
/// Java's order**, with the stage-1/stage-2 thresholds of a B-grade hall.
#[test]
fn agit_deco_info_writes_the_function_stages() {
    let (mut world, _db) = function_world();
    let far = commons::util::now_millis() + 30 * DAY_MS;
    set_function(&mut world, ONYX, 1, 4, far); // HP_REGEN 4 of B: below 5, stage 1
    set_function(&mut world, ONYX, 2, 4, far); // MP_REGEN 4 of B: not below 4, stage 2
    set_function(&mut world, ONYX, 4, 1, far); // TELEPORT 1: stage 1
    set_function(&mut world, ONYX, 6, 3, far); // ITEM 3: not below 3, stage 2
    set_function(&mut world, ONYX, 8, 2, far); // PLATFORM 2: stage 2

    let pkt = crate::game_loop::clans::hall_function::agit_deco_info(&world, ONYX);

    assert_eq!(pkt[0], 0xFD);
    assert_eq!(i32::from_le_bytes(pkt[1..5].try_into().unwrap()), ONYX);
    assert_eq!(
        &pkt[5..],
        // fireplace, carpet, statue, chandelier, mirror, crystal, curtain,
        // magic curtain, support, flag, platform, item create
        &[1, 2, 2, 0, 1, 0, 0, 2, 0, 0, 2, 2]
    );
}

/// **An owner whose rent is overdue gets the notice page** with the days left
/// (`8 - failDays`), and `index` opens nothing until the rent is paid.
#[test]
fn an_overdue_owner_sees_the_payment_notice() {
    let (mut world, _db, mut rx, npc) = manager_world(ONYX_MANAGER);
    let now = commons::util::now_millis();
    own_hall(&mut world, ONYX, MGR_CLAN, now - 2 * DAY_MS - DAY_MS / 2);
    drain(&mut rx);

    first_talk(&mut world, MGR_PLAYER, npc);
    let html = served_html(&mut rx).expect("the overdue notice");
    assert!(html.contains("Overdue Clan Hall Payment Notice"));
    assert!(
        html.contains("<font color=\"FF9999\">6</font> days"),
        "two whole days overdue leaves six: {html}"
    );

    event(&mut world, npc, "ClanHallManager", "index");
    assert!(served_html(&mut rx).is_none(), "no console while overdue");
}

/// **The three main-menu buttons open their own pages**: the function summary
/// with the recovery figures, the warehouse page with the rent, and the
/// function shop menu.
#[test]
fn the_main_menu_buttons_open_their_pages() {
    let (mut world, _db, mut rx, npc) = manager_world(ONYX_MANAGER);
    let far = commons::util::now_millis() + 30 * DAY_MS;
    set_function(&mut world, ONYX, 1, 1, far); // HP_REGEN 1: value 200
    set_function(&mut world, ONYX, 3, 1, far); // EXP_RESTORE 1: value 35
    drain(&mut rx);

    event(&mut world, npc, "ClanHallManager", "useFunctions");
    let html = served_html(&mut rx).expect("the function summary");
    for ph in ["%hpFunction%", "%mpFunction%", "%resFunction%"] {
        assert!(!html.contains(ph), "placeholder {ph} was filled");
    }
    assert!(html.contains("100%"), "HP regen is doubled: {html}");
    assert!(html.contains("35%"), "the EXP restore percent: {html}");

    event(&mut world, npc, "ClanHallManager", "warehouse");
    let html = served_html(&mut rx).expect("the warehouse page");
    assert!(!html.contains("%lease%") && !html.contains("%payDate%"));
    assert!(html.contains("40000000"), "Onyx's weekly rent: {html}");
    let paid_until = world.clan_halls[&ONYX].paid_until;
    assert!(
        html.contains(&commons::util::format_datetime(paid_until)),
        "the next payment is the paid-until date: {html}"
    );

    event(&mut world, npc, "ClanHallManager", "manageFunctions");
    let html = served_html(&mut rx).expect("the function shop");
    assert!(html.contains("[Manage Clan Hall]"), "{html}");
}

/// **A function is bought and removed through the dialog**: the confirm page
/// carries the function id, level and price; the purchase updates the buyer's
/// inventory window, tells them the adena is gone and shows the decoration;
/// the category page then offers Deactivate, which removes it again.
#[test]
fn a_function_is_bought_and_removed_through_the_dialog() {
    use network::server_packets::sm_ids;
    let (mut world, _db, mut rx, npc) = manager_world(ONYX_MANAGER);
    inventory::add_inventory_item(&mut world, MGR_PLAYER, ADENA_ID, 20_000);
    drain(&mut rx);

    event(
        &mut world,
        npc,
        "ClanHallManager",
        "manageFunctions selectFunction 1 1",
    );
    let html = served_html(&mut rx).expect("the confirm page");
    assert!(html.contains("setFunction 1 1"), "the OK button: {html}");
    assert!(
        html.contains("<fstring p1=\"14000\" p2=\"1\">6</fstring>"),
        "the price line: {html}"
    );

    event(
        &mut world,
        npc,
        "ClanHallManager",
        "manageFunctions setFunction 1 1",
    );
    let out = drain(&mut rx);
    assert_eq!(function_level(&world, ONYX, HP_REGEN), 1, "bought");
    assert_eq!(adena_of(&world, MGR_PLAYER), 6_000, "price charged");
    assert!(
        has_opcode(&out, 0x21), // InventoryUpdate
        "the inventory window is updated"
    );
    assert!(
        ids_after_opcode(&out, server_packets::opcodes::SYSTEM_MESSAGE)
            .contains(&sm_ids::S1_ADENA_DISAPPEARED),
        "and the adena is reported gone"
    );
    assert_eq!(
        deco_bytes(&out, ONYX).expect("AgitDecoInfo to the players around"),
        vec![1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        "the fireplace is lit"
    );
    assert!(
        out.iter().any(|p| decode_npc_html(p).is_some()),
        "done page"
    );

    // The same level again: "already set", with its effect.
    event(
        &mut world,
        npc,
        "ClanHallManager",
        "manageFunctions selectFunction 1 1",
    );
    let html = served_html(&mut rx).expect("the already-set page");
    assert!(
        html.contains("<fstring p1=\"200\">10</fstring>"),
        "the active effect: {html}"
    );

    // The recovery page lists it with a Deactivate link, and "none" for the rest.
    event(
        &mut world,
        npc,
        "ClanHallManager",
        "manageFunctions recovery",
    );
    let html = served_html(&mut rx).expect("the recovery page");
    for ph in [
        "%HPrecovery%",
        "%HPprice%",
        "%HPexpire%",
        "%HPdeactive%",
        "%MPrecovery%",
        "%XPdeactive%",
    ] {
        assert!(!html.contains(ph), "placeholder {ph} was filled");
    }
    assert!(html.contains("removeFunction confirm HP_REGEN"), "{html}");
    assert!(
        html.contains("<fstring p1=\"\" p2=\"\">4</fstring>"),
        "{html}"
    );
    let expiration = world.clan_hall_functions[&ONYX][&HP_REGEN].expiration;
    assert!(
        html.contains(&format!(
            "Withdraw the fee for the next time at {}",
            commons::util::format_datetime(expiration)
        )),
        "{html}"
    );

    event(
        &mut world,
        npc,
        "ClanHallManager",
        "manageFunctions removeFunction confirm HP_REGEN",
    );
    let html = served_html(&mut rx).expect("the removal confirm page");
    assert!(html.contains("removeFunction remove HP_REGEN"), "{html}");

    event(
        &mut world,
        npc,
        "ClanHallManager",
        "manageFunctions removeFunction remove HP_REGEN",
    );
    let out = drain(&mut rx);
    assert_eq!(function_level(&world, ONYX, HP_REGEN), 0, "removed");
    assert_eq!(
        deco_bytes(&out, ONYX).expect("AgitDecoInfo after the removal"),
        vec![0; 12],
        "the fireplace is out"
    );
}

/// **An S-grade hall gets the S-grade recovery page** — the only one that
/// sells HP recovery level 2.
#[test]
fn an_s_grade_hall_gets_its_own_recovery_page() {
    let (mut world, _db, mut rx, npc) = manager_world(ONYX_MANAGER);
    drain(&mut rx);

    event(
        &mut world,
        npc,
        "ClanHallManager",
        "manageFunctions recovery",
    );
    let html = served_html(&mut rx).expect("the B-grade page");
    assert!(!html.contains("selectFunction 1 2\""), "{html}");

    world.clan_halls.get_mut(&ONYX).unwrap().grade = ClanHallGrade::S;
    event(
        &mut world,
        npc,
        "ClanHallManager",
        "manageFunctions recovery",
    );
    let html = served_html(&mut rx).expect("the S-grade page");
    assert!(html.contains("selectFunction 1 2\""), "{html}");
}

/// **Java's refusal order for `setFunction`**: not enough adena is answered
/// before "this level is already active".
#[test]
fn a_poor_buyer_of_an_active_level_is_told_about_the_adena() {
    let (mut world, _db) = function_world();
    let _rx = ingame_player(&mut world, 9, FUNC_PLAYER, 0, 0, 0);
    let now = commons::util::now_millis();
    set_function(&mut world, ONYX, HP_REGEN, 1, now + DAY_MS);

    assert_eq!(
        buy_function(&mut world, ONYX, FUNC_PLAYER, HP_REGEN, 1, now),
        FunctionOutcome::NotEnough
    );
    inventory::add_inventory_item(&mut world, FUNC_PLAYER, ADENA_ID, 20_000);
    assert_eq!(
        buy_function(&mut world, ONYX, FUNC_PLAYER, HP_REGEN, 1, now),
        FunctionOutcome::AlreadyActive
    );
    assert_eq!(adena_of(&world, FUNC_PLAYER), 20_000, "nothing charged");
}

/// **The Melody and Harmony buffs are on the allowed list** — a listed id gets
/// as far as the MP test instead of being refused outright.
#[test]
fn the_melody_buffs_are_castable() {
    let (mut world, _db, _l, npc, player) = buff_world(1000.0);
    for id in [15374, 15375, 15376, 15377, 15380, 15381, 15382] {
        let mut buff = world.data.skill_data.get(4342, 2).unwrap().clone();
        buff.id = id;
        buff.level = 1;
        buff.mp_consume = 5000; // more than the manager has
        world.data.skill_data.insert_for_test(buff);
        assert_eq!(
            cast_hall_buff(&mut world, npc, player, &format!("{id}_1")),
            BuffCastOutcome::NotEnoughMp,
            "skill {id} is allowed"
        );
    }
}

/// **A function the clan cannot renew is removed and the clan sees the
/// decoration go** (`AgitDecoInfo` to its online members).
#[test]
fn a_lapsed_function_updates_the_clans_decorations() {
    let (mut world, _db, mut rx, _npc) = manager_world(ONYX_MANAGER);
    let now = commons::util::now_millis();
    set_function(&mut world, ONYX, HP_REGEN, 1, now - 1000); // lapsed, empty warehouse
    drain(&mut rx);

    handle_function_expiry(&mut world, ONYX, HP_REGEN);

    assert_eq!(function_level(&world, ONYX, HP_REGEN), 0, "dropped");
    assert_eq!(
        deco_bytes(&drain(&mut rx), ONYX).expect("AgitDecoInfo to the clan"),
        vec![0; 12]
    );
}

/// **A player coming into a manager's sight is sent the hall's decorations.**
#[test]
fn a_manager_shows_the_decorations_to_a_newcomer() {
    let (mut world, _db, mut rx, _npc) = manager_world(ONYX_MANAGER);
    let far = commons::util::now_millis() + 30 * DAY_MS;
    set_function(&mut world, ONYX, 7, 2, far); // CURTAIN 2
    drain(&mut rx);

    crate::game_loop::quests::dispatch::handle_creature_see_sweep(&mut world);

    assert_eq!(
        deco_bytes(&drain(&mut rx), ONYX).expect("AgitDecoInfo on sight"),
        vec![0, 0, 0, 0, 0, 0, 2, 0, 0, 0, 0, 0]
    );
}

/// **The door manager's pages name the owner**: the owning clan's own page
/// its clan, a stranger's page the clan and its leader.
#[test]
fn the_door_manager_names_the_owner() {
    let (mut world, _db, mut rx, npc) = manager_world(ONYX_DOORMAN);
    drain(&mut rx);

    first_talk(&mut world, MGR_PLAYER, npc);
    let html = served_html(&mut rx).expect("the owner's page");
    assert!(!html.contains("%ownerClanName%"));
    assert!(html.contains(&format!("Clan{MGR_CLAN}")), "{html}");

    // The same player as a stranger to the hall.
    world
        .objects
        .get_component_mut::<Player>(&MGR_PLAYER)
        .unwrap()
        .clan_id = 0;
    first_talk(&mut world, MGR_PLAYER, npc);
    let html = served_html(&mut rx).expect("the stranger's page");
    assert!(!html.contains("%ownerClanName%") && !html.contains("%ownerName%"));
    assert!(html.contains(&format!("Clan{MGR_CLAN}")), "{html}");
    assert!(
        html.contains(&format!("P{MGR_PLAYER}")),
        "the leader: {html}"
    );
}

/// **A bare `manageDoors` at the door manager touches no door** — Java wants
/// the open/close token before it acts, and answers with page 04 without it.
#[test]
fn a_bare_door_request_closes_nothing() {
    use data::door_data::DoorOpenMethod;
    let (mut world, _db, mut rx, npc) = manager_world(ONYX_DOORMAN);
    let door_id = 24190001;
    crate::game_loop::npc::doors::spawn_door_for_test(
        &mut world,
        test_door(door_id, DoorOpenMethod::None),
    );
    world.clan_halls.get_mut(&ONYX).unwrap().doors = vec![door_id];
    open_close_hall_doors(&mut world, ONYX, true);
    drain(&mut rx);

    event(&mut world, npc, "ClanHallDoorManager", "manageDoors");
    assert!(world.geo.doors.is_open(door_id), "still open");
    let html = served_html(&mut rx).expect("page 04");
    assert!(html.contains("You aren't authorized to do that."), "{html}");

    event(&mut world, npc, "ClanHallDoorManager", "manageDoors 2");
    assert!(!world.geo.doors.is_open(door_id), "closed on request");
}

// ---------------------------------------------------------------------------
// Auction parity: gates, the Wednesday schedule, system messages, arrears
// ---------------------------------------------------------------------------

use crate::game_loop::clans::hall_auction as ha;

/// Monday 2026-12-21 08:30 UTC. The next close (Wednesday 11:00) is 50 h 30 min
/// on, the next start (Wednesday 19:00) 58 h 30 min.
const MONDAY_0830: i64 = 1_797_841_800_000;
/// Wednesday 2026-12-23 12:00 UTC — after that day's close, before its start.
const WEDNESDAY_1200: i64 = 1_798_027_200_000;
const AUCTION_PLAYER: i32 = 3001;

/// Put the online test player in clan 10, as its leader or a plain member.
fn join_clan_10(world: &mut World, level: i32, leader: bool) {
    let mut clan = mk_clan(10, level);
    if leader {
        clan.leader_id = AUCTION_PLAYER;
    }
    world.clans.insert(10, clan);
    let p = world.player_mut(AUCTION_PLAYER);
    p.clan_id = 10;
    p.clan_leader = leader;
}

/// Send the auctioneer one bypass event from the test player.
fn ask_auctioneer(world: &mut World, event: &str) -> Option<String> {
    use crate::game_loop::quests::QuestScript as _;
    let script =
        std::sync::Arc::new(crate::scripts::ai::others::clan_hall_auctioneer::ClanHallAuctioneer);
    let mut ctx =
        crate::game_loop::quests::QuestCtx::outside_event(world, 1, AUCTION_PLAYER, script.clone());
    script.on_event(&mut ctx, event)
}

/// **The auctions close Wednesday 11:00 and start Wednesday 19:00**, counted
/// from the wall clock and not from boot; booting opens them at once over the
/// free halls only.
#[test]
fn the_auction_closes_wednesday_morning_and_restarts_that_evening() {
    use crate::game_loop::scheduler::ScheduledTask;
    let (mut world, _db, _l) = combat_test_world();
    world.clan_halls = load_clan_halls(DIST);
    world.clan_halls.get_mut(&OTHER_HALL).unwrap().owner_id = 99;
    world.forced_now_millis = Some(MONDAY_0830);
    let tick = world.tick;

    ha::schedule_weekly_close(&mut world);

    let pending = world.scheduler.pending_for_test();
    assert!(
        pending.contains(&(tick + 1_818_000, ScheduledTask::ClanHallAuctionEnd)),
        "the close is 50 h 30 min away: {pending:?}"
    );
    assert!(
        pending.contains(&(tick + 2_106_000, ScheduledTask::ClanHallAuctionStart)),
        "the start is 58 h 30 min away: {pending:?}"
    );
    assert_eq!(world.auction_end_tick, tick + 1_818_000);
    assert!(ha::has_auction(&world, ONYX), "a free hall is up at boot");
    assert!(!ha::has_auction(&world, OTHER_HALL), "an owned one is not");
}

/// **No auction stands between the close and the evening start**; the start
/// opens the halls that are free by then.
#[test]
fn no_auction_stands_between_the_close_and_the_start() {
    use crate::game_loop::scheduler::ScheduledTask;
    let mut world = auction_world();
    world.forced_now_millis = Some(WEDNESDAY_1200);
    world.clans.insert(10, mk_clan(10, 5));
    world.clans.insert(20, mk_clan(20, 5));
    fund_clan(&mut world, 10, 200_000_000);
    fund_clan(&mut world, 20, 200_000_000);
    place_bid(&mut world, ONYX, 10, 100_000_000, 0);
    let tick = world.tick;

    ha::handle_auction_end(&mut world);

    assert_eq!(world.clan_halls[&ONYX].owner_id, 10, "the bidder won");
    assert!(world.clan_hall_bids.is_empty(), "every auction is gone");
    assert_eq!(
        place_bid(&mut world, OTHER_HALL, 20, 100_000_000, 0),
        BidOutcome::HallUnavailable,
        "nothing to bid on until the start"
    );
    assert_eq!(clan_adena(&world, 20), 200_000_000, "and nothing is taken");
    assert!(
        world
            .scheduler
            .pending_for_test()
            .contains(&(tick + 6_012_000, ScheduledTask::ClanHallAuctionEnd)),
        "the next close is next Wednesday 11:00"
    );

    ha::handle_auction_start(&mut world);

    assert!(
        ha::has_auction(&world, OTHER_HALL),
        "free halls are up again"
    );
    assert!(!ha::has_auction(&world, ONYX), "the hall just won is not");
    assert!(
        world
            .scheduler
            .pending_for_test()
            .contains(&(tick + 252_000, ScheduledTask::ClanHallAuctionStart)),
        "the next start is the coming Wednesday 19:00"
    );
}

/// **An owner in arrears keeps its daily check across a restart** (Java
/// `ClanHall.setOwner`): the next whole day after `paidUntil`, or at once when
/// more than eight days late.
#[test]
fn an_owner_in_arrears_keeps_its_daily_check_across_a_restart() {
    use crate::game_loop::scheduler::ScheduledTask;
    let mut world = auction_world();
    world.forced_now_millis = Some(MONDAY_0830);
    let tick = world.tick;
    // Two days and an hour late: the third daily check is 23 hours away.
    own_hall(&mut world, ONYX, 10, MONDAY_0830 - 2 * DAY_MS - 3_600_000);
    own_hall(&mut world, OTHER_HALL, 20, MONDAY_0830 - 10 * DAY_MS);

    ha::arm_lease_check(&mut world, ONYX);
    ha::arm_lease_check(&mut world, OTHER_HALL);

    let pending = world.scheduler.pending_for_test();
    assert!(
        pending.contains(&(
            tick + 23 * 36_000,
            ScheduledTask::ClanHallLeaseCheck { hall_id: ONYX }
        )),
        "not charged again at boot: {pending:?}"
    );
    assert!(
        pending.contains(&(
            tick,
            ScheduledTask::ClanHallLeaseCheck {
                hall_id: OTHER_HALL
            }
        )),
        "past the limit the check runs at once"
    );
}

/// **A dissolved clan gives its hall back** (Java `ClanTable.destroyClan`).
#[test]
fn a_dissolved_clan_gives_its_hall_back() {
    let mut world = auction_world();
    world.clans.insert(10, mk_clan(10, 5));
    let now = commons::util::now_millis();
    own_hall(&mut world, ONYX, 10, now + DAY_MS);

    crate::game_loop::clans::destroy_clan(&mut world, 10);

    assert!(!world.clans.contains_key(&10));
    assert_eq!(world.clan_halls[&ONYX].owner_id, 0, "the hall is free");
    assert_eq!(world.clan_halls[&ONYX].paid_until, 0, "its lease clock off");
}

/// **A member logging in is reminded of overdue rent** — once it is a whole
/// day late (Java `getCostFailDay() > 0`).
#[test]
fn a_member_logging_in_is_reminded_of_overdue_rent() {
    use network::server_packets::sm_ids;
    const REMINDER: i16 = sm_ids::PAYMENT_FOR_YOUR_CLAN_HALL_HAS_NOT_BEEN_MADE_PLEASE_MAKE_PAYMENT_TO_YOUR_CLAN_WAREHOUSE_BY_S1_TOMORROW;
    let mut world = auction_world();
    world.forced_now_millis = Some(MONDAY_0830);
    world.clans.insert(10, mk_clan(10, 5));
    let mut rx = ingame_player(&mut world, 1, AUCTION_PLAYER, 0, 0, 0);
    drain(&mut rx);

    own_hall(&mut world, ONYX, 10, MONDAY_0830 - DAY_MS / 2);
    ha::send_overdue_reminder(&world, 10, AUCTION_PLAYER);
    assert!(
        !has_sm(&drain(&mut rx), REMINDER),
        "half a day late is not yet a failed day"
    );

    own_hall(&mut world, ONYX, 10, MONDAY_0830 - 2 * DAY_MS);
    ha::send_overdue_reminder(&world, 10, AUCTION_PLAYER);
    assert!(has_sm(&drain(&mut rx), REMINDER));
}

/// **Only the leader of a level-4 clan cancels the clan's bid**, and the
/// answers are system messages with no window.
#[test]
fn only_the_leader_cancels_the_clans_bid() {
    use network::server_packets::sm_ids;
    let mut world = auctioneer_world();
    let mut rx = ingame_player(&mut world, 1, AUCTION_PLAYER, 0, 0, 0);
    join_clan_10(&mut world, 5, false);
    put_bid(&mut world, ONYX, 10, 100_000_000, 1);
    drain(&mut rx);

    // A plain member: refused, the bid stands.
    assert!(ask_auctioneer(&mut world, "cancel").is_none());
    assert!(has_sm(&drain(&mut rx), sm_ids::YOU_CAN_PARTICIPATE_IN_THE_CLAN_HALL_AUCTION_IF_YOUR_CLAN_LEVEL_IS_4_OR_ABOVE_AND_YOU_ARE_THE_CLAN_LEADER_OR_HAVE_THE_AUCTION_RIGHT));
    assert!(world.clan_hall_bids[&ONYX].contains_key(&10));

    // The leader of a level-3 clan: refused as well.
    join_clan_10(&mut world, 3, true);
    assert!(ask_auctioneer(&mut world, "cancelBid").is_none());
    assert!(world.clan_hall_bids[&ONYX].contains_key(&10));
    drain(&mut rx);

    // The leader of a level-5 clan: cancelled, told so, no window.
    join_clan_10(&mut world, 5, true);
    assert!(ask_auctioneer(&mut world, "cancel").is_none());
    assert!(has_sm(&drain(&mut rx), sm_ids::YOU_HAVE_CANCELED_YOUR_BID));
    assert!(!world.clan_hall_bids[&ONYX].contains_key(&10));

    // Nothing left to cancel.
    assert!(ask_auctioneer(&mut world, "cancelBid").is_none());
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::THERE_ARE_NO_OFFERINGS_I_OWN_OR_I_MADE_A_BID_FOR
    ));
}

/// **A bid is answered with Java's system messages**, in its order of checks:
/// no clan, then the form, then "registered" ahead of the verdict on the
/// amount; a clan that owns a hall never sees the form.
#[test]
fn a_bid_is_answered_with_system_messages() {
    use network::server_packets::sm_ids;
    let mut world = auctioneer_world();
    let mut rx = ingame_player(&mut world, 1, AUCTION_PLAYER, 0, 0, 0);
    drain(&mut rx);

    assert!(ask_auctioneer(&mut world, "bid id=27").is_none());
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::YOU_DO_NOT_MEET_THE_REQUIREMENTS_TO_PARTICIPATE_IN_AN_AUCTION
    ));

    join_clan_10(&mut world, 5, true);
    fund_clan(&mut world, 10, 200_000_000);
    let form = ask_auctioneer(&mut world, "bid id=27").expect("the bid form");
    assert!(form.contains("100000000"), "Onyx's minimum bid");
    drain(&mut rx);

    // Too low: "registered" first, then the refusal; no window.
    assert!(ask_auctioneer(&mut world, "bid id=27 bid=' 5 '").is_none());
    let ids = ids_after_opcode(&drain(&mut rx), server_packets::opcodes::SYSTEM_MESSAGE);
    let at = |id: i16| ids.iter().position(|x| *x == id);
    let registered = at(sm_ids::YOU_HAVE_REGISTERED_FOR_A_CLAN_HALL_AUCTION);
    let too_low =
        at(sm_ids::YOUR_BID_PRICE_MUST_BE_HIGHER_THAN_THE_MINIMUM_PRICE_CURRENTLY_BEING_BID);
    assert!(registered.is_some() && too_low.is_some(), "{ids:?}");
    assert!(registered < too_low, "{ids:?}");

    // Accepted.
    assert!(ask_auctioneer(&mut world, "bid id=27 bid=' 100000000 '").is_none());
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::YOUR_BID_HAS_BEEN_SUCCESSFULLY_PLACED
    ));
    assert_eq!(highest_bidder(&world, ONYX), Some((10, 100_000_000)));

    // A clan that owns a hall is refused before the form.
    world.clan_halls.get_mut(&OTHER_HALL).unwrap().owner_id = 10;
    assert!(ask_auctioneer(&mut world, "bid id=27").is_none());
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::YOU_ALREADY_HAVE_A_CLAN_HALL_SO_YOU_CANNOT_BID
    ));
}

/// **"My Auction", "Bid Again" and the map show Java's pages**, with the end
/// time as `dd/MM/yyyy HH hour mm minutes`; an unknown event shows nothing.
#[test]
fn my_auction_rebid_and_map_show_their_pages() {
    let mut world = auctioneer_world();
    world.forced_now_millis = Some(MONDAY_0830);
    let _rx = ingame_player(&mut world, 1, AUCTION_PLAYER, 0, 0, 0);
    join_clan_10(&mut world, 5, true);
    ha::schedule_weekly_close(&mut world);
    put_bid(&mut world, ONYX, 10, 120_000_000, 1);

    let info = ask_auctioneer(&mut world, "my_auction").expect("the bid info page");
    assert!(
        !info.contains("%myBid%") && !info.contains("%id%"),
        "{info}"
    );
    assert!(info.contains("120000000"), "the clan's own bid");
    assert!(info.contains("23/12/2026 11 hour 00 minutes"), "{info}");
    assert!(info.contains("50 hour(s) 30 minutes"), "{info}");

    let rebid = ask_auctioneer(&mut world, "rebid").expect("the raise page");
    assert!(rebid.contains("bid id=27"), "{rebid}");
    assert!(rebid.contains("23/12/2026 11 hour 00 minutes"), "{rebid}");

    let map = ask_auctioneer(&mut world, "map").expect("the map page");
    assert!(map.contains("MAP_AGIT_gludio"), "{map}");
    assert!(map.contains("[The Town of Gludio]"), "{map}");

    assert!(ask_auctioneer(&mut world, "nonsense").is_none());
}

/// **The hall list shows eight halls a page** with a pager and a bare end
/// date; with no hall free there is no page at all.
#[test]
fn the_hall_list_pages_eight_at_a_time() {
    let mut world = auctioneer_world();
    world.forced_now_millis = Some(MONDAY_0830);
    ha::schedule_weekly_close(&mut world);

    let first = render_hall_list(&world, 0, 0).expect("page one");
    assert_eq!(first.matches("auctionList id=").count(), 8);
    assert!(first.contains("auctionList id=22\""), "{first}");
    assert!(!first.contains("auctionList id=30\""), "{first}");
    assert!(first.contains("auctionList page=1"), "the pager: {first}");
    assert!(first.contains("<td width=50>23/12/2026</td>"), "{first}");

    let second = render_hall_list(&world, 0, 1).expect("page two");
    assert!(second.contains("auctionList id=30\""), "{second}");

    for hall in world.clan_halls.values_mut() {
        hall.owner_id = 99;
    }
    assert!(render_hall_list(&world, 0, 0).is_none());
}

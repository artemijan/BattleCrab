use super::*;

use crate::config::resurrect_by_payment::{ResurrectPrice, ResurrectPrices};
use crate::game_loop::combat::death::payment::{RESURRECT_BY_PAYMENT_COUNT, reset};
use crate::game_loop::helpers::{player_var_int, set_player_var_int};
use crate::network::server_packets::{DiePayment, opcodes};

const OID: i32 = 9881;
const ADENA_OID: i32 = 0x4200_0000;
const LCOIN_OID: i32 = 0x4200_0001;
const LCOIN: i32 = 91663;
/// The fixture town's respawn point, lifted by 5 on arrival.
const TOWN: (i32, i32, i32) = (5000, 6000, -25);

/// Levels 60 and 75, the counts 3 and 4: `amount` scaled by the level.
fn prices(amount: i32) -> ResurrectPrices {
    [60, 75]
        .into_iter()
        .map(|level| {
            let rows = [(3, 70.0), (4, 90.0)]
                .into_iter()
                .map(|(t, percent)| {
                    (
                        t,
                        ResurrectPrice {
                            amount: amount * level / 60 * (t - 2),
                            percent,
                        },
                    )
                })
                .collect();
            (level, rows)
        })
        .collect()
}

/// Two free resurrections a day; adena 1000 and L2 coins 10 a count at
/// level 60, then 1250 and 12 at 75.
fn payment_world() -> (World, UnboundedReceiver<bytes::Bytes>, db::CmdRx) {
    let (mut world, _db_tx, mut db_rx, _link) = test_world();
    world.data.item_data = crate::data::dist::items_owned();
    world.cfg.character.random_respawn_in_town = false;
    world.cfg.character.offset_on_teleport_enabled = false;
    let c = &mut world.cfg.resurrect_by_payment;
    c.enabled = true;
    c.max_free_times = 2;
    c.first_item = LCOIN;
    c.first_values = prices(10);
    c.second_item = 57;
    c.second_values = prices(1000);
    with_town(&mut world);
    let mut rx = ingame_player_access(&mut world, 1, OID, 0);
    give_item(&mut world, OID, ADENA_OID, 57, 100_000);
    give_item(&mut world, OID, LCOIN_OID, LCOIN, 50);
    {
        let p = world.objects.get_component_mut::<Player>(&OID).unwrap();
        p.level = 40;
        p.exp = 1000;
        p.lost_exp_on_death = 200;
    }
    kill(&mut world);
    drain(&mut rx);
    drain_db(&mut db_rx);
    (world, rx, db_rx)
}

fn kill(world: &mut World) {
    let v = world.objects.get_component_mut::<Vitals>(&OID).unwrap();
    v.dead = true;
    v.cur_hp = 0.0;
}

fn restart(world: &mut World, point_type: i32, item: Option<i32>) {
    let mut w = PacketWriter::new();
    w.write_i32(point_type);
    if let Some(item) = item {
        w.write_i32(item);
        w.write_i32(1);
    }
    handle_request_restart_point(world, 1, &w.into_bytes());
}

fn count(world: &World) -> i32 {
    player_var_int(world, OID, RESURRECT_BY_PAYMENT_COUNT, 0)
}

fn held(world: &World, item_oid: i32) -> i64 {
    world
        .objects
        .get_component::<Inventory>(&OID)
        .unwrap()
        .by_object_id(item_oid)
        .map_or(0, |i| i.count)
}

fn pos(world: &World) -> (i32, i32, i32) {
    let p = world.objects.get_component::<Position>(&OID).unwrap();
    (p.x, p.y, p.z)
}

fn payment(world: &World) -> DiePayment {
    crate::game_loop::combat::death::die_options(world, OID).payment
}

fn block(values: &[i32]) -> DiePayment {
    let mut out = DiePayment {
        values: [0; 5],
        len: values.len(),
    };
    out.values[..values.len()].copy_from_slice(values);
    out
}

#[test]
fn the_die_block_counts_the_free_ones_then_prices_by_the_next_bracket() {
    let (mut world, _rx, _db) = payment_world();
    assert_eq!(payment(&world), block(&[2, 0, 0, 0, 0]));
    set_player_var_int(&mut world, OID, RESURRECT_BY_PAYMENT_COUNT, 1);
    assert_eq!(payment(&world), block(&[1, 0, 0, 0, 0]));
    // The third of the day: adena first, then L2 coins.
    set_player_var_int(&mut world, OID, RESURRECT_BY_PAYMENT_COUNT, 2);
    assert_eq!(payment(&world), block(&[0, 1000, 70, 10, 70]));
    // Level 60 has reached the 60 bracket, so 75's prices; held to count 4.
    world
        .objects
        .get_component_mut::<Player>(&OID)
        .unwrap()
        .level = 60;
    set_player_var_int(&mut world, OID, RESURRECT_BY_PAYMENT_COUNT, 9);
    assert_eq!(payment(&world), block(&[0, 2500, 90, 24, 90]));
    // No row for the count: zero and -1.
    set_player_var_int(&mut world, OID, RESURRECT_BY_PAYMENT_COUNT, 1);
    world.cfg.resurrect_by_payment.max_free_times = 0;
    assert_eq!(payment(&world), block(&[0, 0, -1, 0, -1]));
    // An empty list writes nothing for its pair.
    world.cfg.resurrect_by_payment.second_values.clear();
    set_player_var_int(&mut world, OID, RESURRECT_BY_PAYMENT_COUNT, 2);
    assert_eq!(payment(&world), block(&[0, 12, 70]));
    world.cfg.resurrect_by_payment.enabled = false;
    assert_eq!(payment(&world), DiePayment::default());

    // On the wire, between the hidden animation's int and the closing zero.
    set_player_var_int(&mut world, OID, RESURRECT_BY_PAYMENT_COUNT, 0);
    world.cfg.resurrect_by_payment.enabled = true;
    world.cfg.resurrect_by_payment.max_free_times = 2;
    let die = server_packets::die(
        OID,
        crate::game_loop::combat::death::die_options(&world, OID),
    );
    let ints: Vec<i32> = die[22..]
        .chunks(4)
        .map(|c| i32::from_le_bytes(c.try_into().unwrap()))
        .collect();
    assert_eq!(ints, [0, 2, 0, 0, 0, 0, 0]);
}

#[test]
fn a_free_one_revives_on_the_spot_and_teleports_to_town_twice() {
    let (mut world, mut rx, _db) = payment_world();
    restart(&mut world, 9, None);
    assert_eq!(count(&world), 1);
    let v = pvit(&world, OID);
    assert!(!v.dead, "revived before the teleport");
    let p = world.objects.get_component::<Player>(&OID).unwrap();
    assert_eq!(p.exp, 1200, "all the lost exp back");
    assert!(
        p.teleporting && p.pending_revive,
        "the tail marks one anyway"
    );
    assert_eq!(pos(&world), TOWN);
    let out = drain(&mut rx);
    let n = |op| out.iter().filter(|p| p[0] == op).count();
    assert_eq!(n(opcodes::REVIVE), 1);
    assert_eq!(n(opcodes::TELEPORT_TO_LOCATION), 2);

    // Arriving revives no one again, and the pending revive stays set.
    on_packet(&mut world, 1, vec![cp::opcodes::APPEARING]);
    assert!(
        world
            .objects
            .get_component::<Player>(&OID)
            .unwrap()
            .pending_revive
    );
    assert!(!drain(&mut rx).iter().any(|p| p[0] == opcodes::REVIVE));
}

#[test]
fn a_paid_one_takes_the_fee_and_gives_back_its_share() {
    let (mut world, mut rx, _db) = payment_world();
    set_player_var_int(&mut world, OID, RESURRECT_BY_PAYMENT_COUNT, 2);
    restart(&mut world, 9, Some(57));
    assert_eq!(count(&world), 3);
    assert_eq!(held(&world, ADENA_OID), 99_000);
    assert_eq!(held(&world, LCOIN_OID), 50);
    assert!(!pvit(&world, OID).dead);
    let p = world.objects.get_component::<Player>(&OID).unwrap();
    assert_eq!(p.exp, 1140, "70% of 200");
    assert!(p.pending_revive);
    assert_eq!(pos(&world), TOWN);
    let out = drain(&mut rx);
    assert_eq!(
        out.iter()
            .filter(|p| p[0] == opcodes::TELEPORT_TO_LOCATION)
            .count(),
        2
    );

    // The next one, in L2 coins at count 4.
    kill(&mut world);
    restart(&mut world, 9, Some(LCOIN));
    assert_eq!(count(&world), 4);
    assert_eq!(held(&world, LCOIN_OID), 30);
}

#[test]
fn a_paid_one_stops_short() {
    let (mut world, mut rx, _db) = payment_world();
    set_player_var_int(&mut world, OID, RESURRECT_BY_PAYMENT_COUNT, 2);
    let still_dead = |world: &World| pvit(world, OID).dead && count(world) == 2;
    // Neither of the two items; and the default 0 when the client sends none.
    restart(&mut world, 9, Some(1060));
    restart(&mut world, 9, None);
    assert!(still_dead(&world));
    // Too few coins.
    world.cfg.resurrect_by_payment.first_values = prices(100);
    restart(&mut world, 9, Some(LCOIN));
    assert!(still_dead(&world));
    assert_eq!(held(&world, LCOIN_OID), 50);
    // No row for the count.
    set_player_var_int(&mut world, OID, RESURRECT_BY_PAYMENT_COUNT, 0);
    world.cfg.resurrect_by_payment.max_free_times = 0;
    restart(&mut world, 9, Some(57));
    assert!(pvit(&world, OID).dead && count(&world) == 0);
    assert!(drain(&mut rx).is_empty());
    // A bracket with no rows: "Not enough items."
    world
        .cfg
        .resurrect_by_payment
        .second_values
        .values_mut()
        .for_each(|m| m.clear());
    restart(&mut world, 9, Some(57));
    let out = drain(&mut rx);
    assert_eq!(out.len(), 1);
    assert_eq!(sm_id(&out[0]), server_packets::sm_ids::NOT_ENOUGH_ITEMS);
    assert!(pvit(&world, OID).dead);
}

#[test]
fn with_no_prices_or_the_payment_off_type_9_goes_to_town() {
    for enabled in [true, false] {
        let (mut world, _rx, _db) = payment_world();
        set_player_var_int(&mut world, OID, RESURRECT_BY_PAYMENT_COUNT, 2);
        world.cfg.resurrect_by_payment.second_values.clear();
        world.cfg.resurrect_by_payment.enabled = enabled;
        restart(&mut world, 9, Some(57));
        // An empty list falls through to case 25 having charged nothing.
        assert_eq!(count(&world), 2);
        assert_eq!(held(&world, ADENA_OID), 100_000);
        let p = world.objects.get_component::<Player>(&OID).unwrap();
        assert!(p.pending_revive && pvit(&world, OID).dead);
        assert_eq!(pos(&world), TOWN);
    }
}

#[test]
fn the_daily_reset_clears_the_count() {
    let (mut world, _rx, mut db_rx) = payment_world();
    set_player_var_int(&mut world, OID, RESURRECT_BY_PAYMENT_COUNT, 3);
    drain_db(&mut db_rx);
    reset(&mut world);
    assert_eq!(count(&world), 0);
    assert!(drain_db(&mut db_rx).iter().any(|c| matches!(
        c,
        db::DbCommand::DeleteCharVarForAll { var } if var == RESURRECT_BY_PAYMENT_COUNT
    )));
}

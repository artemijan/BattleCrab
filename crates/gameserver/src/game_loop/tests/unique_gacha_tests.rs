//! The unique gacha (`UniqueGachaManager`, the `gacha` packets).

use super::*;
use crate::data::item_data::ADENA_ID;
use crate::game_loop::character::inventory;
use crate::game_loop::events::unique_gacha::{self, RANK_SR, RANK_UR, ROLL_COUNT_VAR};
use crate::model::components::player::PlayerVariables;
use crate::model::inventory::{Inventory, ItemInstance};
use crate::network::client_packets::ex_opcodes as exop;
use crate::network::server_packets::opcodes;

const ME: i32 = 6201;
/// Sealed Tallum Helmet, the first SR reward: not stackable.
const HELMET: i32 = 5294;
/// The dist's UR chances: 90 + 4 × 20, in millionths.
const UR_TOTAL: i32 = 170_000_000;
/// All 15 rewards.
const TOTAL: i32 = 370_000_000;

struct Setup {
    world: World,
    db_rx: db::CmdRx,
    rx: UnboundedReceiver<bytes::Bytes>,
}

fn rewards_xml() -> String {
    std::fs::read_to_string(format!(
        "{}{}",
        crate::data::DIST_GAME,
        unique_gacha::REWARDS_FILE
    ))
    .unwrap()
}

/// A player with 50 000 adena; the gacha optionally loaded and in period,
/// with an empty warehouse.
fn setup(active: bool) -> Setup {
    let (mut world, _db_tx, db_rx, _link_rx) = test_world();
    world.data = dist::game_data_owned();
    world.id_pool = 0x4400_0000..0x4400_0400;
    let rx = ingame_player(&mut world, 1, ME, 0, 0, 0);
    inventory::add_inventory_item(&mut world, ME, ADENA_ID, 50_000).unwrap();
    if active {
        unique_gacha::load_rewards(&mut world, &rewards_xml(), true, 0);
        unique_gacha::on_warehouse_loaded(&mut world, ME, Vec::new());
    }
    Setup { world, db_rx, rx }
}

fn i32_at(p: &[u8], at: usize) -> i32 {
    i32::from_le_bytes(p[at..at + 4].try_into().unwrap())
}

fn i64_at(p: &[u8], at: usize) -> i64 {
    i64::from_le_bytes(p[at..at + 8].try_into().unwrap())
}

fn find(out: &[Vec<u8>], op: i16) -> Option<&Vec<u8>> {
    out.iter().find(|p| is_ex(p, op))
}

fn play(world: &mut World, games: i32, rolls: &[i32]) {
    world
        .forced_rolls
        .borrow_mut()
        .extend(rolls.iter().copied());
    on_packet(
        world,
        1,
        ex_packet(exop::EX_UNIQUE_GACHA_GAME, &games.to_le_bytes()),
    );
}

fn progress(world: &World) -> i32 {
    world
        .objects
        .get_component::<PlayerVariables>(&ME)
        .unwrap()
        .get_int(ROLL_COUNT_VAR, 0)
}

fn warehouse(world: &World) -> Vec<(i32, i64)> {
    world.unique_gacha.warehouses[&ME]
        .iter()
        .map(|i| (i.item_id, i.count))
        .collect()
}

#[test]
fn the_dist_rewards_read_with_their_chances_and_costs() {
    let Setup { world, .. } = setup(true);
    let g = &world.unique_gacha;
    assert!(g.started && g.active);
    assert_eq!((g.guarantee_roll, g.currency_item_id), (200, ADENA_ID));
    assert!(!g.show_probability);
    let mut out = Vec::new();
    let mut world = world;
    let mut rx = ingame_player(&mut world, 2, 6202, 0, 0, 0);
    drain(&mut rx);
    on_packet(
        &mut world,
        2,
        ex_packet(exop::EX_UNIQUE_GACHA_OPEN, &[1, 1]),
    );
    out.extend(drain(&mut rx));
    let p = find(&out, opcodes::EX_UNIQUE_GACHA_OPEN).expect("the open window");
    // Mode, result, currency, steps, remaining time, full info, probability.
    assert_eq!((p[3], p[4], i64_at(p, 5), i32_at(p, 13)), (1, 0, 0, 200));
    assert_eq!((p[21], p[22]), (1, 0));
    // Five visible URs, by chance: the four at 20 first, then the adena.
    assert_eq!(i32_at(p, 23), 5);
    let visible: Vec<i32> = (0..5).map(|i| i32_at(p, 27 + 2 + 1 + i * 23)).collect();
    assert_eq!(visible, vec![2389, 2385, 641, 2382, ADENA_ID]);
    let at = 27 + 5 * 23;
    assert_eq!(i32_at(p, at), 15, "every reward");
    // UR first, in file order; probabilities hidden.
    assert_eq!(
        (p[at + 4 + 2], i32_at(p, at + 4 + 3)),
        (RANK_UR as u8, ADENA_ID)
    );
    let costs_at = at + 4 + 15 * 23;
    assert_eq!((p[costs_at], i32_at(p, costs_at + 1)), (1, ADENA_ID));
    assert_eq!(i32_at(p, costs_at + 5), 2);
    assert_eq!(
        (i32_at(p, costs_at + 9), i64_at(p, costs_at + 13)),
        (1, 1000)
    );
    assert_eq!(
        (i32_at(p, costs_at + 21), i64_at(p, costs_at + 25)),
        (11, 10_000)
    );
}

#[test]
fn chances_are_millionths_truncated_to_32_bits() {
    use unique_gacha::parse_chance;
    assert_eq!(parse_chance(Some("90")), 90_000_000);
    assert_eq!(parse_chance(Some("0.000001")), 1, "the minimum");
    assert_eq!(parse_chance(Some("0.0000019")), 1, "truncated");
    assert_eq!(parse_chance(Some("1.5")), 1_500_000);
    assert_eq!(parse_chance(Some("2e-3")), 2_000);
    assert_eq!(parse_chance(Some("3000")), -1_294_967_296, "wrapped");
    assert_eq!(parse_chance(Some("bad")), 0);
    assert_eq!(parse_chance(None), 0);
    // Out of period, with no configuration: the defaults.
    let (mut world, _db_tx, _db_rx, _link_rx) = test_world();
    let xml = r#"<list><rewards><reward rank="RANK_R"><item id="57" count="1_000" chance="1" /></reward></rewards></list>"#;
    unique_gacha::load_rewards(&mut world, xml, false, 0);
    let g = &world.unique_gacha;
    assert!(g.started && !g.active);
    assert_eq!((g.guarantee_roll, g.currency_item_id), (200, ADENA_ID));
}

#[test]
fn an_inactive_gacha_starts_on_its_first_packet_and_fails_every_roll() {
    let Setup {
        mut world,
        mut db_rx,
        mut rx,
    } = setup(false);
    assert!(!world.unique_gacha.started);
    drain(&mut rx);
    drain_db(&mut db_rx);
    play(&mut world, 1, &[]);
    assert!(world.unique_gacha.started);
    assert!(
        drain_db(&mut db_rx)
            .iter()
            .any(|c| matches!(c, db::DbCommand::LoadGachaHistory)),
        "the history restore"
    );
    let out = drain(&mut rx);
    let p = find(&out, opcodes::EX_UNIQUE_GACHA_GAME).expect("the result");
    assert_eq!(p[3], 0, "FAILURE: no game costs");
    assert_eq!(i32_at(p, 17), 0);
    let add = find(&out, opcodes::EX_UNIQUE_GACHA_INVEN_ADD_ITEM).expect("an empty add");
    assert_eq!(i32_at(add, 3), 0);
    assert_eq!(inventory::adena(&world, ME), 50_000);
    // From now on a login shows the sidebar, off.
    unique_gacha::on_enter_world(&mut world, ME);
    let out = drain(&mut rx);
    let side = find(&out, opcodes::EX_UNIQUE_GACHA_SIDEBAR_INFO).expect("the sidebar");
    assert_eq!(side[3], 0);
    assert!(drain_db(&mut db_rx).is_empty(), "no warehouse while off");
}

#[test]
fn a_roll_takes_the_cost_and_fills_the_warehouse() {
    let Setup {
        mut world,
        mut db_rx,
        mut rx,
    } = setup(true);
    drain(&mut rx);
    drain_db(&mut db_rx);
    // Rank roll 0 → UR; reward roll 0 → the adena.
    play(&mut world, 1, &[0, 0]);
    let out = drain(&mut rx);
    let p = find(&out, opcodes::EX_UNIQUE_GACHA_GAME).expect("the result");
    // Success, currency left, steps, rare, one reward.
    assert_eq!(
        (p[3], i64_at(p, 4), i32_at(p, 12), p[16], i32_at(p, 17)),
        (1, 49_000, 199, 1, 1)
    );
    assert_eq!((p[21], i32_at(p, 22), i64_at(p, 26)), (1, ADENA_ID, 1));
    let add = find(&out, opcodes::EX_UNIQUE_GACHA_INVEN_ADD_ITEM).expect("the add");
    assert_eq!((i32_at(add, 3), i32_at(add, 7)), (1, ADENA_ID));
    assert_eq!(inventory::adena(&world, ME), 49_000);
    assert_eq!(warehouse(&world), vec![(ADENA_ID, 1)]);
    assert_eq!(progress(&world), 1);
    let h = &world.unique_gacha.history[&ME];
    assert_eq!(h.len(), 1);
    assert_eq!(h[0].0.receive_time % 1000, 0, "roll index 0");
    assert!(!h[0].1, "not stored yet");
    assert!(
        drain_db(&mut db_rx)
            .iter()
            .any(|c| matches!(c, db::DbCommand::StoreGachaWarehouse { owner_id: ME, items } if items.len() == 1)),
        "the warehouse written"
    );
    // A second adena stacks.
    play(&mut world, 1, &[0, 0]);
    assert_eq!(warehouse(&world), vec![(ADENA_ID, 2)]);
    drain(&mut rx);
    // An R roll: past UR + SR (170M + 100M).
    play(&mut world, 1, &[TOTAL, 0]);
    let out = drain(&mut rx);
    let p = find(&out, opcodes::EX_UNIQUE_GACHA_GAME).unwrap();
    assert_eq!((p[16], p[21], i32_at(p, 22)), (0, 3, 5295), "not rare");
}

#[test]
fn the_guaranteed_roll_is_sr_or_better_and_resets_the_count() {
    let Setup {
        mut world, mut rx, ..
    } = setup(true);
    world
        .objects
        .get_component_mut::<PlayerVariables>(&ME)
        .unwrap()
        .set_int(ROLL_COUNT_VAR, 199);
    drain(&mut rx);
    // An R rank roll, the 10% UR roll missed → SR; the first SR reward.
    play(&mut world, 1, &[TOTAL, 50, 0]);
    let out = drain(&mut rx);
    let p = find(&out, opcodes::EX_UNIQUE_GACHA_GAME).unwrap();
    assert_eq!((p[16], p[21], i32_at(p, 22)), (1, RANK_SR as u8, HELMET));
    assert_eq!(i32_at(p, 12), 200, "back to a full count");
    assert_eq!(progress(&world), 0);
    let helmets = warehouse(&world)
        .iter()
        .filter(|(id, _)| *id == HELMET)
        .count();
    assert_eq!(helmets, 1);
    // The 10% roll hit: UR whatever the rank roll.
    world
        .objects
        .get_component_mut::<PlayerVariables>(&ME)
        .unwrap()
        .set_int(ROLL_COUNT_VAR, 199);
    play(&mut world, 1, &[TOTAL, 10, 0]);
    let out = drain(&mut rx);
    let p = find(&out, opcodes::EX_UNIQUE_GACHA_GAME).unwrap();
    assert_eq!((p[21], i32_at(p, 22)), (RANK_UR as u8, ADENA_ID));
}

#[test]
fn eleven_games_cost_the_bundle_and_index_the_history() {
    let Setup {
        mut world, mut rx, ..
    } = setup(true);
    drain(&mut rx);
    let rolls: Vec<i32> = (0..11).flat_map(|_| [0, 0]).collect();
    play(&mut world, 11, &rolls);
    assert_eq!(inventory::adena(&world, ME), 40_000);
    let idx: Vec<i64> = world.unique_gacha.history[&ME]
        .iter()
        .map(|(r, _)| r.receive_time % 1000)
        .collect();
    assert_eq!(idx, (0..11).collect::<Vec<_>>());
    assert_eq!(progress(&world), 11);
    // A count with no cost fails.
    play(&mut world, 2, &[]);
    let out = drain(&mut rx);
    let p = out
        .iter()
        .rev()
        .find(|p| is_ex(p, opcodes::EX_UNIQUE_GACHA_GAME))
        .unwrap();
    assert_eq!(p[3], 0);
}

#[test]
fn a_roll_past_the_top_of_its_range_aborts_like_java() {
    let Setup {
        mut world, mut rx, ..
    } = setup(true);
    drain(&mut rx);
    // UR, then a reward roll equal to the UR sum: no reward.
    play(&mut world, 1, &[0, UR_TOTAL]);
    let out = drain(&mut rx);
    assert!(
        find(&out, opcodes::EX_UNIQUE_GACHA_GAME).is_none()
            && find(&out, opcodes::EX_UNIQUE_GACHA_INVEN_ADD_ITEM).is_none(),
        "Java throws: no result sent"
    );
    assert_eq!(inventory::adena(&world, ME), 49_000, "the cost is gone");
    assert_eq!(progress(&world), 0, "the progress is not saved");
    assert!(warehouse(&world).is_empty());
}

#[test]
fn a_full_warehouse_or_no_warehouse_refuses() {
    let Setup {
        mut world, mut rx, ..
    } = setup(true);
    world.unique_gacha.warehouses.get_mut(&ME).unwrap().extend(
        (0..unique_gacha::MAX_WAREHOUSE as i32)
            .map(|i| ItemInstance::detached(0x4500_0000 + i, HELMET, 1, 0)),
    );
    drain(&mut rx);
    play(&mut world, 1, &[0, 0]);
    let out = drain(&mut rx);
    assert_eq!(find(&out, opcodes::EX_UNIQUE_GACHA_GAME).unwrap()[3], 0);
    world.unique_gacha.warehouses.remove(&ME);
    play(&mut world, 1, &[0, 0]);
    let out = drain(&mut rx);
    assert_eq!(find(&out, opcodes::EX_UNIQUE_GACHA_GAME).unwrap()[3], 0);
    assert_eq!(inventory::adena(&world, ME), 50_000);
}

fn get_items(world: &mut World, items: &[(i32, i64)]) {
    let mut body = (items.len() as i32).to_le_bytes().to_vec();
    for &(id, count) in items {
        body.extend(id.to_le_bytes());
        body.extend(count.to_le_bytes());
    }
    on_packet(
        world,
        1,
        ex_packet(exop::EX_UNIQUE_GACHA_INVEN_GET_ITEM, &body),
    );
}

#[test]
fn withdrawing_moves_items_into_the_inventory() {
    let Setup {
        mut world,
        mut db_rx,
        mut rx,
    } = setup(true);
    world.unique_gacha.warehouses.insert(
        ME,
        vec![
            ItemInstance::detached(0x4500_0001, ADENA_ID, 5, 0),
            ItemInstance::detached(0x4500_0002, HELMET, 1, 0),
            ItemInstance::detached(0x4500_0003, HELMET, 1, 0),
        ],
    );
    drain(&mut rx);
    drain_db(&mut db_rx);
    // Three adena, and one helmet asked: both helmets move.
    get_items(&mut world, &[(ADENA_ID, 3), (HELMET, 1)]);
    let out = drain(&mut rx);
    let p = find(&out, opcodes::EX_UNIQUE_GACHA_INVEN_GET_ITEM).expect("the result");
    assert_eq!(p[3], 1);
    assert_eq!(warehouse(&world), vec![(ADENA_ID, 2)]);
    assert_eq!(inventory::adena(&world, ME), 50_003);
    let inv = world.objects.get_component::<Inventory>(&ME).unwrap();
    assert_eq!(inv.count_of(HELMET), 2);
    assert!(inv.by_object_id(0x4500_0002).is_some(), "the same object");
    assert!(drain_db(&mut db_rx).iter().any(
        |c| matches!(c, db::DbCommand::StoreGachaWarehouse { items, .. } if items.len() == 1)
    ));
    // Too many, or a helmet no longer there: refused, nothing moves.
    get_items(&mut world, &[(ADENA_ID, 3)]);
    get_items(&mut world, &[(HELMET, 1)]);
    let out = drain(&mut rx);
    let results: Vec<u8> = out
        .iter()
        .filter(|p| is_ex(p, opcodes::EX_UNIQUE_GACHA_INVEN_GET_ITEM))
        .map(|p| p[3])
        .collect();
    assert_eq!(results, vec![0, 0]);
    // A stackable item the warehouse lacks: Java throws, nothing is sent.
    world.unique_gacha.warehouses.get_mut(&ME).unwrap().clear();
    get_items(&mut world, &[(ADENA_ID, 1)]);
    assert!(drain(&mut rx).is_empty());
}

#[test]
fn the_item_list_goes_150_to_a_page() {
    let Setup {
        mut world, mut rx, ..
    } = setup(true);
    drain(&mut rx);
    on_packet(
        &mut world,
        1,
        ex_packet(exop::EX_UNIQUE_GACHA_INVEN_ITEM_LIST, &[0]),
    );
    let out = drain(&mut rx);
    let pages: Vec<_> = out
        .iter()
        .filter(|p| is_ex(p, opcodes::EX_UNIQUE_GACHA_INVEN_ITEM_LIST))
        .map(|p| (p[3], p[4], i32_at(p, 5)))
        .collect();
    assert_eq!(pages, vec![(1, 1, 0)], "an empty page");
    world
        .unique_gacha
        .warehouses
        .get_mut(&ME)
        .unwrap()
        .extend((0..151).map(|i| ItemInstance::detached(0x4500_0000 + i, HELMET, 1, 0)));
    on_packet(
        &mut world,
        1,
        ex_packet(exop::EX_UNIQUE_GACHA_INVEN_ITEM_LIST, &[0]),
    );
    let out = drain(&mut rx);
    let pages: Vec<_> = out
        .iter()
        .filter(|p| is_ex(p, opcodes::EX_UNIQUE_GACHA_INVEN_ITEM_LIST))
        .map(|p| (p[3], p[4], i32_at(p, 5)))
        .collect();
    assert_eq!(pages, vec![(1, 2, 150), (2, 2, 1)]);
}

#[test]
fn the_history_is_stored_once_and_restored_rows_go_first() {
    let Setup {
        mut world,
        mut db_rx,
        mut rx,
    } = setup(true);
    play(&mut world, 1, &[0, 0]);
    drain_db(&mut db_rx);
    unique_gacha::store_history(&mut world);
    let stored: Vec<_> = drain_db(&mut db_rx)
        .into_iter()
        .filter_map(|c| match c {
            db::DbCommand::StoreGachaHistory { rows } => Some(rows),
            _ => None,
        })
        .collect();
    assert_eq!(stored.len(), 1);
    assert_eq!(
        (
            stored[0][0].char_id,
            stored[0][0].item_id,
            stored[0][0].rank
        ),
        (ME, ADENA_ID, RANK_UR)
    );
    unique_gacha::store_history(&mut world);
    assert!(
        !drain_db(&mut db_rx)
            .iter()
            .any(|c| matches!(c, db::DbCommand::StoreGachaHistory { .. })),
        "nothing new"
    );
    let old = db::GachaHistoryRow {
        char_id: ME,
        item_id: HELMET,
        count: 1,
        enchant: 0,
        rank: RANK_SR,
        receive_time: 1_000_000,
    };
    unique_gacha::on_history_loaded(&mut world, vec![old]);
    drain(&mut rx);
    on_packet(
        &mut world,
        1,
        ex_packet(exop::EX_UNIQUE_GACHA_HISTORY, &[0]),
    );
    let out = drain(&mut rx);
    let p = find(&out, opcodes::EX_UNIQUE_GACHA_HISTORY).expect("the history");
    assert_eq!(i32_at(p, 3), 2);
    // The restored row first: size, rank, item, count, seconds ago.
    assert_eq!(
        (p[7], p[9], i32_at(p, 10), i64_at(p, 14)),
        (15, RANK_SR as u8, HELMET, 1)
    );
    assert!(i32_at(p, 22) > 1_000_000, "long ago");
    assert_eq!(i32_at(p, 7 + 19 + 3), ADENA_ID);
}

#[test]
fn login_loads_the_warehouse_and_logout_writes_it() {
    let Setup {
        mut world,
        mut db_rx,
        mut rx,
    } = setup(true);
    world.unique_gacha.warehouses.clear();
    drain(&mut rx);
    drain_db(&mut db_rx);
    unique_gacha::on_enter_world(&mut world, ME);
    assert!(
        drain_db(&mut db_rx)
            .iter()
            .any(|c| matches!(c, db::DbCommand::LoadGachaWarehouse { owner_id: ME }))
    );
    let out = drain(&mut rx);
    assert_eq!(
        find(&out, opcodes::EX_UNIQUE_GACHA_SIDEBAR_INFO).unwrap()[3],
        1
    );
    let row = ItemInstance::detached(0x4500_0009, HELMET, 1, 0).to_row("GACHA".into(), 0);
    unique_gacha::on_warehouse_loaded(&mut world, ME, vec![row]);
    assert_eq!(warehouse(&world), vec![(HELMET, 1)]);
    unique_gacha::on_logout(&mut world, ME);
    assert!(!world.unique_gacha.warehouses.contains_key(&ME));
    assert!(
        drain_db(&mut db_rx)
            .iter()
            .any(|c| matches!(c, db::DbCommand::StoreGachaWarehouse { owner_id: ME, items } if items.len() == 1))
    );
}

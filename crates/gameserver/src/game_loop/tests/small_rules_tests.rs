//! Small rules of the server with no larger file to belong to: config parsing,
//! rows cleaned at restore, an item's grid slot, dualbox search, the walk block after
//! a talk.

use super::*;

use commons::network::PacketReader;
use data::model::SubClass;
use data::model::inventory::OpenSlots;

const ME: i32 = 41_101;
const ITEM_LIST: u8 = 0x11;
const SWORD: i32 = 2551;

/// `PathFindBuffers` keeps file order, and one bad entry leaves no buffer.
#[test]
fn path_buffers_keep_file_order_and_a_bad_entry_drops_them_all() {
    assert_eq!(
        data::config::geoengine::parse_buffer_sizes("256x4;100x6;128x6;"),
        vec![256, 100, 128]
    );
    assert!(data::config::geoengine::parse_buffer_sizes("100x6;oops;128x6").is_empty());
}

/// The drop search prints amounts as Java's `Double.toString`.
#[test]
fn drop_search_amounts_print_like_java_doubles() {
    use crate::game_loop::community_board::drop_search::fmt_amount;
    assert_eq!(fmt_amount(1.0), "1.0");
    assert_eq!(fmt_amount(2.5), "2.5");
    assert_eq!(fmt_amount(10_000_000.0), "1.0E7");
    assert_eq!(fmt_amount(12_500_000.0), "1.25E7");
}

/// The decay timers' tokens come from one world-wide counter: the ten-minute
/// soul decay armed before a relog finds the new session's timer, not its own,
/// and leaves the new souls alone.
#[test]
fn a_decay_timer_from_before_a_relog_does_not_touch_the_new_session() {
    use crate::game_loop::skills::effects::souls::increase_souls;
    let souls = |world: &World| world.player(3001).souls;
    let (mut world, ..) = test_world();
    let _old = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    increase_souls(&mut world, 3001, 3);

    advance_ticks(&mut world, 3000);
    let _new = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    assert_eq!(souls(&world), 0, "a fresh session");
    increase_souls(&mut world, 3001, 2);

    advance_ticks(&mut world, 3001);
    assert_eq!(souls(&world), 2, "the old session's timer came and went");
    advance_ticks(&mut world, 3000);
    assert_eq!(souls(&world), 0, "its own ten minutes are up");
}

/// A Broadcasting Tower spectator has its actions blocked
/// (`setObserving(true)` → `setBlockActions(true)`).
#[test]
fn an_observer_is_blocked_from_actions() {
    let (mut world, ..) = test_world();
    let _rx = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    assert!(!crate::game_loop::skills::abnormal::is_blocked_from_actions(&world, 3001));
    world.objects.add_components(
        &3001,
        data::model::components::player::Observing {
            return_pos: (0, 0, 0),
        },
    );
    assert!(crate::game_loop::skills::abnormal::is_blocked_from_actions(
        &world, 3001
    ));
}

/// `Clan.restore`: an ally penalty already past and a character penalty
/// more than `DaysBeforeJoinAClan` past its stamp are zeroed; live ones stay.
#[test]
fn expired_clan_penalties_are_zeroed_at_restore() {
    let (mut world, ..) = test_world();
    world.cfg.character.alt_clan_join_days = 1;
    let now = 10_000_000_000;
    let mut old = test_clan(1, 3001);
    old.ally_penalty_expiry_time = now - 1;
    old.ally_penalty_type = 2;
    old.char_penalty_expiry_time = now - 86_400_000 - 1;
    let mut live = test_clan(2, 3002);
    live.ally_penalty_expiry_time = now + 1;
    live.ally_penalty_type = 2;
    live.char_penalty_expiry_time = now - 1000;
    world.clans.insert(1, old);
    world.clans.insert(2, live);
    crate::game_loop::clans::clear_expired_penalties(&mut world, now);
    let (o, l) = (&world.clans[&1], &world.clans[&2]);
    assert_eq!((o.ally_penalty_expiry_time, o.ally_penalty_type), (0, 0));
    assert_eq!(o.char_penalty_expiry_time, 0);
    assert_eq!(l.ally_penalty_expiry_time, now + 1);
    assert_eq!(l.char_penalty_expiry_time, now - 1000);
}

/// `SubClassHolder.setLevel`/`setExp` at restore: a stored row outside
/// `[BaseSubclassLevel, MaxSubclassLevel]` is pulled back; a dual class is
/// only raised to the floor.
#[test]
fn restored_subclass_rows_are_clamped() {
    let (mut world, ..) = test_world();
    world.cfg.character.base_subclass_level = 40;
    world.cfg.character.max_subclass_level = 80;
    world.data.experience =
        data::ExperienceData::from_table((0..=112).map(|l| l * 1000).collect(), 111).into();
    let slot = |level: i32, exp: i64, dual: bool| SubClass {
        class_id: 1,
        class_index: 1,
        level,
        exp,
        sp: 0,
        vitality_points: 0,
        dual,
    };
    let mut subs = vec![
        slot(95, i64::MAX / 2, false),
        slot(20, 0, false),
        slot(95, i64::MAX / 2, true),
    ];
    crate::game_loop::character::subclass::clamp_restored(&world, &mut subs);
    assert_eq!((subs[0].level, subs[0].exp), (80, 80_999));
    assert_eq!(subs[1].level, 40);
    assert_eq!((subs[2].level, subs[2].exp), (95, i64::MAX / 2));
}

/// `NpcTalkBlockingTime`: after a talk, a non-GM's walk is refused with the
/// "one moment" message until the block runs out; with the key at 0 nothing
/// is refused, and a GM never is.
#[test]
fn a_talk_blocks_the_next_walk_while_the_key_is_set() {
    use data::model::components::player::NotMoveUntil;
    const TALKER: i32 = 3001;
    const GM: i32 = 3002;
    let (mut world, ..) = admin_world();
    let mut rx = ingame_player_access(&mut world, 1, TALKER, 0);
    let mut gm_rx = ingame_player_access(&mut world, 2, GM, 100);
    // Asks to walk; whether the "one moment" line came back.
    let mut refused = |world: &mut World, client: u32| {
        let rx = if client == 1 { &mut rx } else { &mut gm_rx };
        drain(rx);
        handle_move_to_location(world, client, &move_body((100, 0, 0), (0, 0, 0), 1));
        ids_after_opcode(&drain(rx), server_packets::opcodes::SYSTEM_MESSAGE).contains(
            &server_packets::sm_ids::YOU_CANNOT_MOVE_WHILE_SPEAKING_TO_AN_NPC_ONE_MOMENT_PLEASE,
        )
    };
    update_not_move_until(&mut world, TALKER);
    assert!(!refused(&mut world, 1), "key 0: no block");

    world.cfg.character.player_movement_block_time_ms = 60_000;
    update_not_move_until(&mut world, TALKER);
    update_not_move_until(&mut world, GM);
    world.objects.remove_component::<Movement>(&TALKER);
    assert!(refused(&mut world, 1));
    assert!(
        !world.objects.has_component::<Movement>(&TALKER),
        "the walk did not start"
    );
    assert!(!refused(&mut world, 2), "a GM walks on");

    // The minute is over.
    world
        .objects
        .add_components(&TALKER, NotMoveUntil(commons::util::now_millis() - 1));
    assert!(!refused(&mut world, 1), "the block ran out");
}

/// `//strict_find_dualbox` counts two characters together only when their
/// route traces match as well as their IP.
#[test]
fn strict_dualbox_splits_by_route_trace() {
    let (mut world, ..) = test_world();
    let _a = ingame_player(&mut world, 1, 3001, 0, 0, 0);
    let _b = ingame_player(&mut world, 2, 3002, 0, 0, 0);
    use crate::game_loop::admin::moderation::dualbox_ips;
    world.client_tracerts.insert(1, [[1, 2, 3, 4]; 5]);
    world.client_tracerts.insert(2, [[5, 6, 7, 8]; 5]);
    assert_eq!(dualbox_ips(&world, 2, false).len(), 1);
    assert!(dualbox_ips(&world, 2, true).is_empty());
    world.client_tracerts.insert(2, [[1, 2, 3, 4]; 5]);
    assert_eq!(
        dualbox_ips(&world, 2, true),
        vec![("127.0.0.1".to_string(), 2)]
    );
}

/// The T1 byte of each `ItemList` phase-2 row, in row order.
fn item_list_t1s(world: &mut World, rx: &mut UnboundedReceiver<bytes::Bytes>) -> Vec<u8> {
    crate::game_loop::items::handle_request_item_list(world, 1);
    let out = drain(rx);
    let list = out
        .iter()
        .filter(|p| p[0] == ITEM_LIST)
        .nth(1)
        .expect("ItemList phase 2");
    let mut r = PacketReader::new(&list[1..]);
    r.read_bytes(1 + 4);
    let n = r.read_i32().unwrap();
    (0..n)
        .map(|_| {
            r.read_bytes(1 + 4 + 4);
            let t1 = r.read_u8().unwrap();
            r.read_bytes(43 - 10);
            t1
        })
        .collect()
}

/// `RequestSaveInventoryOrder` sets each bag item's `_locData`, which every
/// later item row carries as T1 and the flush stores in `loc_data`; a worn
/// item is skipped. Equipping makes it the paperdoll slot, and taking the
/// item off resets it to 0 (`setItemLocation(getBaseLocation())`).
#[test]
fn the_saved_grid_slot_is_the_rows_t1() {
    let (mut world, ..) = admin_world();
    world.data.item_data = dist::items_owned();
    world.id_pool = 0x4000_0000..0x4000_0200;
    let mut rx = ingame_player_access(&mut world, 1, ME, 0);
    inventory::add_inventory_item(&mut world, ME, 57, 1000).unwrap();
    inventory::add_inventory_item(&mut world, ME, SWORD, 1).unwrap();
    drain(&mut rx);
    let adena = item_oid(&world, ME, 57);
    let sword = item_oid(&world, ME, SWORD);
    assert_eq!(item_list_t1s(&mut world, &mut rx), vec![0, 0]);

    let mut w = PacketWriter::new();
    w.write_i32(2);
    for (oid, slot) in [(adena, 12), (sword, 7)] {
        w.write_i32(oid);
        w.write_i32(slot);
    }
    crate::game_loop::items::handle_request_save_inventory_order(&mut world, 1, &w.into_bytes());
    assert_eq!(
        item_list_t1s(&mut world, &mut rx),
        vec![12, 7],
        "the list keeps its order"
    );
    let rows = world.bag(ME).to_rows();
    let stored = |oid: i32| rows.iter().find(|r| r.object_id == oid).unwrap().loc_data;
    assert_eq!((stored(adena), stored(sword)), (12, 7));

    let catalog = world.data.item_data.clone();
    let inv = world.bag_mut(ME);
    inv.equip_item(&catalog, sword, OpenSlots::BEFORE_ENTER_WORLD);
    let worn = inv.paperdoll_slot_of(sword).expect("worn") as i32;
    assert_eq!(inv.by_object_id(sword).unwrap().loc_data, worn);
    // A worn item is not the grid's: the order packet leaves it alone.
    inv.unequip_item(sword);
    assert_eq!(inv.by_object_id(sword).unwrap().loc_data, 0, "back at 0");
}

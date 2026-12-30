//! An item that moves between two owners never ends up with both, wherever a
//! crash cuts the queue of database writes.
//!
//! The database thread runs commands in order, so a crash keeps some number of
//! them from the front. [`Disk`] plays each of those prefixes and counts what
//! the server would find at its next start.

use super::*;
use crate::game_loop::character::inventory;
use crate::game_loop::items::{ground_items, item_auction};
use crate::game_loop::net::{save_all_players, store_player_now};
use data::model::components::commerce::{GroundItem, PrivateStore, StoreItem};
use data::model::components::player::LastFolkNpc;
use db::DbCommand;
use network::client_packets::{ex_opcodes as exop, opcodes as cop};
use std::collections::BTreeMap;

const A: i32 = 9700;
const B: i32 = 9701;
const C: i32 = 9702;
const CLAN: i32 = 0x7000_0123;
const ADENA: i32 = 57;
/// Crystal: D-Grade, tradeable and stackable.
const CRYSTAL: i32 = 1458;

/// Where a stored item is.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Place {
    Character(i32),
    Clan(i32),
    Letter(i32),
    Listing,
    Parked,
}

/// What the database holds of the items under test.
#[derive(Default)]
struct Disk {
    /// `items`, by object id: where, item id, count.
    items: BTreeMap<i32, (Place, i32, i64)>,
    /// `itemsonground`, by row id.
    ground: BTreeMap<i32, (i32, i64)>,
    /// `item_auction_bid`: adena a bidder can still claim back.
    bids: BTreeMap<i32, i64>,
}

impl Disk {
    fn replace(&mut self, place: Place, rows: &[data::model::char_data::ItemRow]) {
        self.items.retain(|_, (p, ..)| *p != place);
        self.add(place, rows);
    }

    fn add(&mut self, place: Place, rows: &[data::model::char_data::ItemRow]) {
        for r in rows {
            self.items.insert(r.object_id, (place, r.item_id, r.count));
        }
    }

    fn apply(&mut self, cmd: &DbCommand) {
        match cmd {
            DbCommand::StorePlayer { save } => {
                self.replace(Place::Character(save.base.object_id), &save.items);
            }
            DbCommand::StorePlayers { saves } => {
                for save in saves {
                    self.replace(Place::Character(save.base.object_id), &save.items);
                }
            }
            DbCommand::StoreClanWarehouse { clan_id, items } => {
                self.replace(Place::Clan(*clan_id), items);
            }
            DbCommand::StoreMailItems {
                message_id, items, ..
            } => self.replace(Place::Letter(*message_id), items),
            DbCommand::DeleteMail { message_id } => self.replace(Place::Letter(*message_id), &[]),
            DbCommand::InsertCommissionItem { row } => {
                self.add(Place::Listing, std::slice::from_ref(&row.item));
            }
            DbCommand::DeleteCommissionItem { object_id, .. } => {
                if matches!(self.items.get(object_id), Some((Place::Listing, ..))) {
                    self.items.remove(object_id);
                }
            }
            DbCommand::AddFreightItems { items, .. }
            | DbCommand::StoreOfflineItems { items, .. } => self.add(Place::Parked, items),
            DbCommand::StoreItemAuctionBid {
                player_obj_id, bid, ..
            } => {
                self.bids.insert(*player_obj_id, (*bid).max(0));
            }
            DbCommand::DeleteItemAuctionBid { player_obj_id, .. } => {
                self.bids.remove(player_obj_id);
            }
            DbCommand::StoreGroundItems { items } => {
                self.ground = items
                    .iter()
                    .map(|r| (r.object_id, (r.item_id, r.count)))
                    .collect();
            }
            DbCommand::DeleteGroundItem { object_id } => {
                self.ground.remove(object_id);
            }
            _ => {}
        }
    }

    fn count(&self, item_id: i32) -> i64 {
        let stored = self.items.values().filter(|(_, id, _)| *id == item_id);
        let ground = self.ground.values().filter(|(id, _)| *id == item_id);
        let bids: i64 = if item_id == ADENA {
            self.bids.values().sum()
        } else {
            0
        };
        stored.map(|(.., n)| n).sum::<i64>() + ground.map(|(_, n)| n).sum::<i64>() + bids
    }

    fn held_by(&self, player: i32, item_id: i32) -> i64 {
        self.items
            .values()
            .filter(|(p, id, _)| *p == Place::Character(player) && *id == item_id)
            .map(|(.., n)| n)
            .sum()
    }

    /// Run the queue one command at a time. After each of them there must be
    /// no more of the crystals and the adena than there were before.
    fn survive(&mut self, db_rx: &mut db::CmdRx) -> Vec<DbCommand> {
        let before = [CRYSTAL, ADENA].map(|id| self.count(id));
        let cmds = drain_db(db_rx);
        for (done, cmd) in cmds.iter().enumerate() {
            self.apply(cmd);
            let now = [CRYSTAL, ADENA].map(|id| self.count(id));
            assert!(
                now[0] <= before[0] && now[1] <= before[1],
                "a crash after write {} leaves {now:?} of {before:?} [crystals, adena]",
                done + 1,
            );
        }
        cmds
    }
}

/// A, B and C stand together in a peace zone. A holds 10 crystals and 50,000
/// adena, B 50,000 adena, and all of it is saved.
fn three_players() -> (World, db::CmdRx, Disk, Vec<UnboundedReceiver<bytes::Bytes>>) {
    let (mut world, _tx, mut db_rx, _link) = admin_world();
    world.data.item_data = dist::items_owned();
    world.id_pool = 0x4000_0000..0x4000_0400;
    let mut rxs = Vec::new();
    for (client, oid) in [(1, A), (2, B), (3, C)] {
        rxs.push(ingame_player_access(&mut world, client, oid, 0));
        crate::game_loop::mail::on_character_created(&mut world, &format!("P{oid}"), oid);
        world
            .objects
            .get_component_mut::<model::components::space::ZoneFlags>(&oid)
            .unwrap()
            .mask = data::zone_data::ZoneKind::Peace.bit();
    }
    inventory::add_inventory_item(&mut world, A, CRYSTAL, 10).unwrap();
    inventory::add_inventory_item(&mut world, A, ADENA, 50_000).unwrap();
    inventory::add_inventory_item(&mut world, B, ADENA, 50_000).unwrap();
    for oid in [A, B, C] {
        store_player_now(&mut world, oid);
    }
    let mut disk = Disk::default();
    for cmd in drain_db(&mut db_rx) {
        disk.apply(&cmd);
    }
    assert_eq!((disk.count(CRYSTAL), disk.count(ADENA)), (10, 100_000));
    (world, db_rx, disk, rxs)
}

fn one_int(op: u8, v: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_u8(op);
    w.write_i32(v);
    w.into_bytes()
}

/// A gives B 4 crystals through the trade window.
fn trade(world: &mut World) {
    let crystal = item_oid(world, A, CRYSTAL);
    on_packet(world, 1, one_int(cop::TRADE_REQUEST, B));
    on_packet(world, 2, one_int(cop::ANSWER_TRADE_REQUEST, 1));
    let mut w = PacketWriter::new();
    w.write_u8(cop::ADD_TRADE_ITEM);
    w.write_i32(0);
    w.write_i32(crystal);
    w.write_i64(4);
    on_packet(world, 1, w.into_bytes());
    on_packet(world, 1, one_int(cop::TRADE_DONE, 1));
    on_packet(world, 2, one_int(cop::TRADE_DONE, 1));
    assert_eq!(item_count(world, B, CRYSTAL), 4, "traded");
}

/// A drops all its crystals; returns the ground item.
fn drop_crystals(world: &mut World) -> i32 {
    let crystal = item_oid(world, A, CRYSTAL);
    inventory::remove_inventory_item_change(world, A, crystal, 10).unwrap();
    ground_items::drop_item_from_player(
        world,
        A,
        CRYSTAL,
        10,
        0,
        ground_items::DropSource::Player,
        None,
    )
    .unwrap()
}

/// How many characters the queue's only save command writes.
fn saved_together(cmds: &[DbCommand]) -> usize {
    let sizes: Vec<usize> = cmds
        .iter()
        .filter_map(|c| match c {
            DbCommand::StorePlayer { .. } => Some(1),
            DbCommand::StorePlayers { saves } => Some(saves.len()),
            _ => None,
        })
        .collect();
    assert_eq!(sizes.len(), 1, "one save");
    sizes[0]
}

#[test]
fn traders_are_saved_together_once() {
    let (mut world, mut db_rx, mut disk, _rxs) = three_players();
    trade(&mut world);
    store_player_now(&mut world, B);
    let cmds = disk.survive(&mut db_rx);
    assert_eq!(saved_together(&cmds), 2);
    assert_eq!((disk.held_by(A, CRYSTAL), disk.held_by(B, CRYSTAL)), (6, 4));

    // Nothing moved since: each is on their own again.
    store_player_now(&mut world, A);
    assert_eq!(saved_together(&disk.survive(&mut db_rx)), 1);
}

/// The receiver logs out: their final save takes the giver along.
#[test]
fn a_leaving_receiver_takes_the_giver_along() {
    let (mut world, mut db_rx, mut disk, _rxs) = three_players();
    trade(&mut world);
    crate::game_loop::net::store_and_remove_player(&mut world, B);
    let cmds = disk.survive(&mut db_rx);
    let online: Vec<(i32, i32)> = cmds
        .iter()
        .find_map(|c| match c {
            DbCommand::StorePlayers { saves } => Some(
                saves
                    .iter()
                    .map(|s| (s.base.object_id, s.base.online))
                    .collect(),
            ),
            _ => None,
        })
        .expect("saved together");
    assert_eq!(online.len(), 2);
    assert!(online.contains(&(B, 0)), "the leaver is offline");
    assert!(
        online.iter().any(|&(oid, state)| oid == A && state != 0),
        "the giver plays on"
    );
    assert_eq!(disk.held_by(B, CRYSTAL), 4);
}

/// The last save of a shutdown keeps the sides together as well.
#[test]
fn a_shutdown_saves_traders_together() {
    let (mut world, mut db_rx, mut disk, _rxs) = three_players();
    trade(&mut world);
    save_all_players(&mut world);
    let cmds = disk.survive(&mut db_rx);
    let mut sizes: Vec<usize> = cmds
        .iter()
        .filter_map(|c| match c {
            DbCommand::StorePlayer { .. } => Some(1),
            DbCommand::StorePlayers { saves } => Some(saves.len()),
            _ => None,
        })
        .collect();
    sizes.sort_unstable();
    assert_eq!(sizes, [1, 2], "C alone, A and B together");
}

#[test]
fn a_private_store_sale_is_saved_on_both_sides() {
    let (mut world, mut db_rx, mut disk, _rxs) = three_players();
    let crystal = item_oid(&world, A, CRYSTAL);
    world.objects.add_components(
        &A,
        PrivateStore {
            items: vec![StoreItem {
                object_id: crystal,
                item_id: CRYSTAL,
                count: 10,
                price: 100,
                enchant: 0,
            }],
            title: String::new(),
            packaged: false,
            locked: false,
        },
    );
    world
        .objects
        .get_component_mut::<Player>(&A)
        .unwrap()
        .store_type = 1;
    let mut w = PacketWriter::new();
    w.write_u8(cop::REQUEST_PRIVATE_STORE_BUY);
    w.write_i32(A);
    w.write_i32(1);
    w.write_i32(crystal);
    w.write_i64(4);
    w.write_i64(100);
    on_packet(&mut world, 2, w.into_bytes());
    assert_eq!(item_count(&world, B, CRYSTAL), 4, "sold");

    // The buyer first shows the crystals, the seller first the adena.
    for first in [B, A] {
        store_player_now(&mut world, first);
    }
    disk.survive(&mut db_rx);
    assert_eq!((disk.count(CRYSTAL), disk.count(ADENA)), (10, 100_000));
}

/// An item on the ground still ties its dropper to whoever takes it.
#[test]
fn a_pickup_is_saved_with_the_drop() {
    let (mut world, mut db_rx, mut disk, _rxs) = three_players();
    let ground = drop_crystals(&mut world);
    ground_items::pickup_ground_item(&mut world, 2, B, ground);
    assert_eq!(item_count(&world, B, CRYSTAL), 10);
    store_player_now(&mut world, B);
    assert_eq!(saved_together(&disk.survive(&mut db_rx)), 2);
    assert_eq!(disk.held_by(B, CRYSTAL), 10);

    // Dropped, and the dropper saved before the pickup: nothing to tie.
    let (mut world, mut db_rx, mut disk, _rxs) = three_players();
    let ground = drop_crystals(&mut world);
    store_player_now(&mut world, A);
    disk.survive(&mut db_rx);
    assert_eq!(disk.count(CRYSTAL), 0, "only on the ground");
    ground_items::pickup_ground_item(&mut world, 2, B, ground);
    store_player_now(&mut world, B);
    assert_eq!(saved_together(&drain_db(&mut db_rx)), 1);
}

/// A party shares picked up adena out: every member is tied to the dropper.
#[test]
fn a_shared_pickup_is_saved_with_the_drop() {
    let (mut world, mut db_rx, mut disk, _rxs) = three_players();
    make_party(&mut world, &[B, C], LootRule::FindersKeepers);
    let adena = item_oid(&world, A, ADENA);
    inventory::remove_inventory_item_change(&mut world, A, adena, 1000).unwrap();
    let ground = ground_items::drop_item_from_player(
        &mut world,
        A,
        ADENA,
        1000,
        0,
        ground_items::DropSource::Player,
        None,
    )
    .unwrap();
    ground_items::pickup_ground_item(&mut world, 2, B, ground);
    assert_eq!(item_count(&world, C, ADENA), 500, "shared");
    store_player_now(&mut world, C);
    disk.survive(&mut db_rx);
    assert_eq!(disk.count(ADENA), 100_000);
}

/// `SaveDroppedItem`: what lies on the ground is stored after its dropper, and
/// its row goes when it is picked up, also when it came back at boot under a
/// new object id.
#[test]
fn a_stored_ground_item_is_not_also_in_a_bag() {
    let (mut world, mut db_rx, mut disk, _rxs) = three_players();
    world.cfg.general.save_dropped_item = true;
    let ground = drop_crystals(&mut world);
    ground_items::store_all(&mut world);
    disk.survive(&mut db_rx);
    assert_eq!(disk.ground.len(), 1);
    ground_items::pickup_ground_item(&mut world, 2, B, ground);
    store_player_now(&mut world, B);
    disk.survive(&mut db_rx);
    assert_eq!((disk.ground.len(), disk.held_by(B, CRYSTAL)), (0, 10));

    let row = db::GroundItemRow {
        object_id: 90_005,
        item_id: CRYSTAL,
        count: 3,
        enchant_level: 0,
        x: 0,
        y: 0,
        z: 0,
        drop_time_ms: -1,
        equipable: false,
    };
    ground_items::restore_from_db(&mut world, &[row]);
    let mut restored = Vec::new();
    world
        .objects
        .for_each_mut::<&GroundItem>(|g| restored.push(g.object_id));
    ground_items::pickup_ground_item(&mut world, 2, B, restored[0]);
    assert!(
        drain_db(&mut db_rx)
            .iter()
            .any(|c| matches!(c, DbCommand::DeleteGroundItem { object_id: 90_005 })),
        "the row it was restored from"
    );
}

fn letter(to: &str, items: &[(i32, i64)], price: i64) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_string(to);
    w.write_i32(i32::from(price > 0));
    w.write_string("s");
    w.write_string("t");
    w.write_i32(items.len() as i32);
    for &(oid, count) in items {
        w.write_i32(oid);
        w.write_i64(count);
    }
    w.write_i64(price);
    ex_packet(exop::REQUEST_SEND_POST, &w.into_bytes())
}

/// A letter with crystals, sent, then paid for and emptied by the receiver.
/// The sender is online, and then not.
#[test]
fn mailed_items_and_their_payment_are_in_one_place() {
    for sender_online in [true, false] {
        let (mut world, mut db_rx, mut disk, _rxs) = three_players();
        let crystal = item_oid(&world, A, CRYSTAL);
        let body = letter(&format!("P{B}"), &[(crystal, 4)], 700);
        on_packet(&mut world, 1, body);
        disk.survive(&mut db_rx);
        let id = world.mail.inbox(B)[0].id;
        assert_eq!((disk.held_by(A, CRYSTAL), disk.count(CRYSTAL)), (6, 10));

        if !sender_online {
            crate::game_loop::net::store_and_remove_player(&mut world, A);
        }
        on_packet(
            &mut world,
            2,
            ex_packet(exop::REQUEST_POST_ATTACHMENT, &id.to_le_bytes()),
        );
        assert_eq!(item_count(&world, B, CRYSTAL), 4, "received");
        disk.survive(&mut db_rx);
        assert_eq!(disk.held_by(B, CRYSTAL), 4, "saved at once");
        for oid in [A, B] {
            store_player_now(&mut world, oid);
        }
        disk.survive(&mut db_rx);
        // The sender's fee, 100 and 1000 for the one attachment, is all that
        // is gone.
        assert_eq!(disk.count(ADENA), 100_000 - 1_100);
    }
}

#[test]
fn a_cancelled_letter_gives_the_items_back_once() {
    let (mut world, mut db_rx, mut disk, _rxs) = three_players();
    let crystal = item_oid(&world, A, CRYSTAL);
    let body = letter(&format!("P{B}"), &[(crystal, 4)], 0);
    on_packet(&mut world, 1, body);
    let id = world.mail.inbox(B)[0].id;
    on_packet(
        &mut world,
        1,
        ex_packet(exop::REQUEST_CANCEL_POST_ATTACHMENT, &id.to_le_bytes()),
    );
    assert_eq!(item_count(&world, A, CRYSTAL), 10, "taken back");
    disk.survive(&mut db_rx);
    assert_eq!(disk.held_by(A, CRYSTAL), 10);
}

#[test]
fn clan_warehouse_moves_are_saved_on_both_sides() {
    use crate::game_loop::commerce::warehouse;
    let (mut world, mut db_rx, mut disk, _rxs) = three_players();
    super::clans_tests::install_clan(&mut world, CLAN, &[A, B]);
    stand_at_warehouse_keeper(&mut world, A, NPC_OID);
    let request = |op: u8, oid: i32, count: i64| {
        let mut w = PacketWriter::new();
        w.write_u8(op);
        w.write_i32(1);
        w.write_i32(oid);
        w.write_i64(count);
        w.into_bytes()
    };

    warehouse::open_clan(&mut world, 1, A, false);
    let crystal = item_oid(&world, A, CRYSTAL);
    on_packet(
        &mut world,
        1,
        request(cop::SEND_WARE_HOUSE_DEPOSIT_LIST, crystal, 6),
    );
    disk.survive(&mut db_rx);
    assert_eq!((disk.held_by(A, CRYSTAL), disk.count(CRYSTAL)), (4, 10));

    warehouse::open_clan(&mut world, 1, A, true);
    let stored = world.clans[&CLAN].warehouse.0.items()[0].object_id;
    on_packet(
        &mut world,
        1,
        request(cop::SEND_WARE_HOUSE_WITH_DRAW_LIST, stored, 6),
    );
    disk.survive(&mut db_rx);
    assert_eq!((disk.held_by(A, CRYSTAL), disk.count(CRYSTAL)), (10, 10));
}

/// The auction house: listed, taken down, listed again and bought. The seller
/// is paid by letter.
#[test]
fn an_auctioned_item_and_its_price_are_in_one_place() {
    const MANAGER: i32 = NPC_OID + 50;
    let (mut world, mut db_rx, mut disk, _rxs) = three_players();
    add_test_npc(
        &mut world,
        MANAGER,
        33417,
        "CommissionManager",
        85,
        40,
        0,
        0,
    );
    for oid in [A, B] {
        world.objects.add_components(&oid, LastFolkNpc(MANAGER));
    }
    let list = |world: &mut World| {
        let mut w = PacketWriter::new();
        w.write_i32(item_oid(world, A, CRYSTAL));
        w.write_string("ignored");
        w.write_i64(1000);
        w.write_i64(4);
        w.write_i32(1);
        for _ in 0..2 {
            w.write_i16(0);
        }
        w.write_i32(0);
        w.write_i32(0);
        on_packet(
            world,
            1,
            ex_packet(exop::REQUEST_COMMISSION_REGISTER, &w.into_bytes()),
        );
        *world.commission.items.keys().next().expect("listed")
    };
    let by_id = |op: u16, id: i64| {
        let mut w = PacketWriter::new();
        w.write_i64(id);
        w.write_i32(0);
        ex_packet(op, &w.into_bytes())
    };

    let id = list(&mut world);
    disk.survive(&mut db_rx);
    assert_eq!((disk.held_by(A, CRYSTAL), disk.count(CRYSTAL)), (6, 10));
    on_packet(&mut world, 1, by_id(exop::REQUEST_COMMISSION_DELETE, id));
    disk.survive(&mut db_rx);
    assert_eq!(disk.held_by(A, CRYSTAL), 10, "taken down");

    let id = list(&mut world);
    on_packet(&mut world, 2, by_id(exop::REQUEST_COMMISSION_BUY_ITEM, id));
    assert_eq!(item_count(&world, B, CRYSTAL), 4, "bought");
    disk.survive(&mut db_rx);
    assert_eq!(disk.held_by(B, CRYSTAL), 4);
    assert_eq!(disk.held_by(B, ADENA), 46_000);
}

/// An item auction's bid holds adena that the bidder can claim back.
#[test]
fn a_bid_and_the_adena_behind_it_are_in_one_place() {
    use data::model::item_auction::{AuctionState, InstanceRuntime, ItemAuction};
    const AUCTIONEER: i32 = 31113;
    let (mut world, mut db_rx, mut disk, _rxs) = three_players();
    let now = commons::util::now_millis();
    world
        .data
        .item_auctions
        .insert_for_test(data::item_auction_data::AuctionInstanceCfg {
            instance_id: AUCTIONEER,
            schedule: data::item_auction_data::AuctionSchedule {
                interval_days: Some(1),
                weekday: None,
                hour: 12,
                minute: 0,
            },
            items: vec![data::item_auction_data::AuctionItem {
                auction_item_id: 1,
                auction_length_min: 300,
                auction_init_bid: 10_000,
                item_id: CRYSTAL,
                item_count: 1,
                enchant_level: 0,
            }],
        });
    let auction = ItemAuction::new(
        1,
        AUCTIONEER,
        1,
        now - 3_600_000,
        now + 5 * 3_600_000,
        AuctionState::Started,
    );
    world.item_auctions.enabled = true;
    world.item_auctions.next_auction_id = 2;
    world.item_auctions.auctions.insert(1, auction);
    world.item_auctions.instances.insert(
        AUCTIONEER,
        InstanceRuntime {
            current: Some(1),
            next: None,
        },
    );

    item_auction::register_bid(&mut world, AUCTIONEER, 1, A, 20_000);
    assert_eq!(item_count(&world, A, ADENA), 30_000, "the bid is taken");
    disk.survive(&mut db_rx);
    assert_eq!(disk.held_by(A, ADENA), 30_000);

    // B goes over it, so A may have the bid back.
    item_auction::register_bid(&mut world, AUCTIONEER, 2, B, 25_000);
    assert!(item_auction::cancel_bid(&mut world, 1, 1, A));
    disk.survive(&mut db_rx);
    assert_eq!(disk.held_by(A, ADENA), 50_000);
}

/// A letter nobody opened goes back to its sender's warehouse. The sender in the
/// world was not saved with it, though the letter's rows were gone at once.
#[test]
fn an_expired_letter_is_back_with_its_sender_at_once() {
    for sender_online in [true, false] {
        let (mut world, mut db_rx, mut disk, _rxs) = three_players();
        let crystal = item_oid(&world, A, CRYSTAL);
        let body = letter(&format!("P{B}"), &[(crystal, 4)], 0);
        on_packet(&mut world, 1, body);
        let id = world.mail.inbox(B)[0].id;
        if !sender_online {
            crate::game_loop::net::store_and_remove_player(&mut world, A);
        }
        disk.survive(&mut db_rx);
        world.mail.get_mut(id).unwrap().expiration = commons::util::now_millis() - 1;

        crate::game_loop::mail::handle_expiry(&mut world, id);

        disk.survive(&mut db_rx);
        assert_eq!(disk.count(CRYSTAL), 10, "online: {sender_online}");
    }
}

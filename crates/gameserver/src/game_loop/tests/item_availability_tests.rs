//! `Item.isAvailable()` — the "available" byte of the item rows, red for an
//! item whose conditions fail — and the condition classes' `isPlayer()` gates.

use super::*;
use commons::network::PacketReader;
use data::item_cond::{Cond, CondMessage, ItemCondition};
use data::item_data::kinds::ItemKind;
use data::item_data::template::ItemTemplate;

const ITEM_LIST: u8 = 0x11;
const INVENTORY_UPDATE: u8 = 0x21;
const PLAYER: i32 = 9900;
/// "Kamaelic Circlet": one `<cond>` block, `races="KAMAEL"`.
const KAMAELIC_CIRCLET: i32 = 9396;
const SWORD: i32 = 2551;
/// A plain (mask 0) item row: mask through the two protocol-140 bytes.
const ROW: usize = 43;
/// The "available" byte's offset inside a row.
const AVAILABLE_AT: usize = 40;

/// A Human holding a sword and the Kamaelic Circlet, on the real item data.
fn circlet_world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = admin_world();
    world.data.item_data = dist::items_owned();
    world.id_pool = 0x4000_0000..0x4000_0200;
    let mut rx = ingame_player_access(&mut world, 1, PLAYER, 0);
    inventory::add_inventory_item(&mut world, PLAYER, SWORD, 1).unwrap();
    inventory::add_inventory_item(&mut world, PLAYER, KAMAELIC_CIRCLET, 1).unwrap();
    drain(&mut rx);
    (world, rx)
}

/// `(object id, available)` of `n` mask-0 rows, each behind `prefix` bytes.
fn rows(r: &mut PacketReader, n: usize, prefix: usize) -> Vec<(i32, u8)> {
    (0..n)
        .map(|_| {
            r.read_bytes(prefix);
            let row = r.read_bytes(ROW).expect("a whole row").to_vec();
            assert_eq!(row[0], 0, "a plain row, no mask blocks");
            let oid = i32::from_le_bytes(row[1..5].try_into().unwrap());
            (oid, row[AVAILABLE_AT])
        })
        .collect()
}

fn item_list_rows(out: &[Vec<u8>]) -> Vec<(i32, u8)> {
    let list = out
        .iter()
        .filter(|p| p[0] == ITEM_LIST)
        .nth(1)
        .expect("ItemList phase 2");
    let mut r = PacketReader::new(&list[1..]);
    assert_eq!(r.read_u8(), Some(2));
    let n = r.read_i32().unwrap() as usize;
    r.read_i32();
    rows(&mut r, n, 0)
}

fn inventory_update_rows(pkt: &[u8]) -> Vec<(i32, u8)> {
    let mut r = PacketReader::new(&pkt[1..]);
    r.read_bytes(1 + 4);
    let n = r.read_i32().unwrap() as usize;
    rows(&mut r, n, 2)
}

/// `AbstractItemPacket` writes `Item.isAvailable()`: the circlet's race gate
/// fails for a Human, so its row is red (0) and the sword's is not; for a
/// Kamael the same row is available. `InventoryUpdate` rows are
/// `ItemInfo(Item)` too, so they carry the flag.
#[test]
fn an_item_whose_conditions_fail_is_written_unavailable() {
    let (mut world, mut rx) = circlet_world();
    let (sword, circlet) = (
        item_oid(&world, PLAYER, SWORD),
        item_oid(&world, PLAYER, KAMAELIC_CIRCLET),
    );
    crate::game_loop::items::handle_request_item_list(&mut world, 1);
    let shown = item_list_rows(&drain(&mut rx));
    assert!(shown.contains(&(sword, 1)), "no conditions: available");
    assert!(shown.contains(&(circlet, 0)), "race gate fails: red");
    let changes = inventory::modified_changes(&world, PLAYER, &[circlet]);
    inventory::send_inventory_update(&world, PLAYER, changes);
    let out = drain(&mut rx);
    let iu = out
        .iter()
        .find(|p| p[0] == INVENTORY_UPDATE)
        .expect("InventoryUpdate");
    assert_eq!(inventory_update_rows(iu), vec![(circlet, 0)]);

    world.player_mut(PLAYER).race = data::enums::Race::Kamael.ordinal();
    crate::game_loop::items::handle_request_item_list(&mut world, 1);
    let shown = item_list_rows(&drain(&mut rx));
    assert!(shown.contains(&(circlet, 1)), "a Kamael may wear it");
}

/// The enter-world lists go out before the player is in the world store, so
/// the red rows follow once spawned — and nothing follows when none is red.
#[test]
fn entering_the_world_resends_the_red_rows() {
    let (mut world, mut rx) = circlet_world();
    let circlet = item_oid(&world, PLAYER, KAMAELIC_CIRCLET);
    crate::game_loop::items::conditions::on_enter_world(&world, PLAYER);
    let out = drain(&mut rx);
    let iu = out
        .iter()
        .find(|p| p[0] == INVENTORY_UPDATE)
        .expect("the red row is re-sent");
    assert_eq!(inventory_update_rows(iu), vec![(circlet, 0)]);

    world.player_mut(PLAYER).race = data::enums::Race::Kamael.ordinal();
    crate::game_loop::items::conditions::on_enter_world(&world, PLAYER);
    assert!(drain(&mut rx).is_empty(), "nothing red, nothing sent");
}

fn gated(world: &mut World, item_id: i32, node: Cond) -> ItemTemplate {
    let t = ItemTemplate {
        item_id,
        name: format!("Gated {item_id}"),
        kind: ItemKind::Armor,
        body_part: data::item_data::SLOT_HEAD,
        pre_conditions: vec![ItemCondition {
            node,
            message: CondMessage::Silent,
        }],
        ..ItemTemplate::for_test()
    };
    world.data.item_data.insert_for_test(t.clone());
    t
}

/// A summon of `PLAYER`'s, enough for `getActingPlayer()`/`isSummon()`.
fn summon(world: &mut World) -> i32 {
    const SUMMON: i32 = 7_700_001;
    add_test_npc(world, SUMMON, 12077, "Servitor", 5, 100, 0, 0);
    world.set_summon_owner(SUMMON, servitor_of(PLAYER));
    SUMMON
}

/// `Player.isFlyingMounted()` is a flying transform; a wyvern rider
/// (`isFlying()`) passes `flyMounted="false"`.
#[test]
fn a_wyvern_rider_is_not_fly_mounted() {
    let (mut world, _rx) = circlet_world();
    let t = gated(&mut world, 8201, Cond::FlyMounted(false));
    world.player_mut(PLAYER).mount_type = 2;
    assert!(items::check_condition(&world, PLAYER, &t, false), "wyvern");
    let p = world.player_mut(PLAYER);
    p.mount_type = 0;
    p.transform_flying = true;
    assert!(
        !items::check_condition(&world, PLAYER, &t, false),
        "a flying transform is fly-mounted"
    );
}

/// The residence and class conditions open with `effector.isPlayer()`, so a
/// pet fails them whatever its owner holds; `flyMounted` passes any
/// non-player.
#[test]
fn a_summon_does_not_borrow_its_owner_for_the_is_player_conditions() {
    let (mut world, _rx) = circlet_world();
    let pet = summon(&mut world);
    let class = world.player(PLAYER).class_id;
    let clanless = gated(&mut world, 8202, Cond::HasClanHall(vec![0]));
    let no_castle = gated(&mut world, 8203, Cond::HasCastle(0));
    let classed = gated(&mut world, 8204, Cond::ClassIdRestriction(vec![class]));
    let grounded = gated(&mut world, 8205, Cond::FlyMounted(false));
    for t in [&clanless, &no_castle, &classed] {
        assert!(
            items::check_condition(&world, PLAYER, t, false),
            "the clanless owner of class {class} passes {}",
            t.item_id
        );
        assert!(
            !items::check_condition(&world, pet, t, false),
            "the pet fails {}",
            t.item_id
        );
    }
    world.player_mut(PLAYER).transform_flying = true;
    assert!(
        items::check_condition(&world, pet, &grounded, false),
        "`!effector.isPlayer()` passes the pet"
    );
}

/// `checkCondition`'s Olympiad gate sits inside `if (creature.isPlayer())`:
/// the owner's match does not bar a pet from a hero item.
#[test]
fn a_pet_is_not_held_to_its_owner_s_olympiad_match() {
    let (mut world, _rx) = circlet_world();
    let pet = summon(&mut world);
    world.olympiad.in_mode.insert(PLAYER);
    // The hero id range, without the weapon's own `isHero` block: only the
    // Olympiad gate is under test.
    let mut hero = world.data.item_data.get(6611).expect("hero weapon").clone();
    hero.pre_conditions.clear();
    assert!(!items::check_condition(&world, PLAYER, &hero, false));
    assert!(items::check_condition(&world, pet, &hero, false));
}

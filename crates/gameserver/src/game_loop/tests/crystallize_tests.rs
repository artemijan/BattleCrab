//! Crystallization (R12): the estimate opens the window, the crystallize
//! needs it, rolls each extra and closes it, cancel closes it, and the grade
//! gate and enchant bonus follow Java.

use super::*;
use data::item_data::kinds::{CrystalType, ItemKind};
use data::model::components::player::InCrystallize;
use network::client_packets::ex_opcodes as exop;
use network::server_packets::sm_ids;

const PLAYER: i32 = 7701;

fn crystal_world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = admin_world();
    world.data.item_data = dist::items_owned();
    world.data.item_crystallization = dist::game_data().item_crystallization.clone();
    world.id_pool = 0x4000_0000..0x4000_0100;
    let mut rx = ingame_player_access(&mut world, 1, PLAYER, 0);
    drain(&mut rx);
    (world, rx)
}

fn set_skill(world: &mut World, level: i32) {
    world
        .objects
        .get_component_mut::<SkillBook>(&PLAYER)
        .unwrap()
        .0
        .insert(248, level);
}

fn give(world: &mut World, item_id: i32) -> i32 {
    inventory::add_inventory_item(world, PLAYER, item_id, 1).expect("item");
    item_oid(world, PLAYER, item_id)
}

fn body(oid: i32) -> Vec<u8> {
    let mut b = oid.to_le_bytes().to_vec();
    b.extend_from_slice(&1i64.to_le_bytes());
    b
}

fn estimate(world: &mut World, oid: i32) {
    on_packet(
        world,
        1,
        ex_packet(exop::REQUEST_CRYSTALLIZE_ESTIMATE, &body(oid)),
    );
}

fn crystallize(world: &mut World, oid: i32) {
    let mut p = vec![network::client_packets::opcodes::REQUEST_CRYSTALLIZE_ITEM];
    p.extend_from_slice(&body(oid));
    on_packet(world, 1, p);
}

/// An A-grade weapon the file does not list, so it gets the A template.
fn a_weapon(world: &World) -> i32 {
    let listed =
        std::fs::read_to_string(format!("{}data/CrystallizableItems.xml", data::DIST_GAME))
            .unwrap();
    world
        .data
        .item_data
        .all()
        .find(|t| {
            t.kind == ItemKind::Weapon
                && t.crystal_type == CrystalType::A
                && t.is_crystallizable()
                && !listed.contains(&format!("crystallizable_item id=\"{}\"", t.item_id))
        })
        .expect("an unlisted A-grade weapon")
        .item_id
}

#[test]
fn the_estimate_opens_and_lists_the_rewards() {
    let (mut world, mut rx) = crystal_world();
    set_skill(&mut world, 4);
    let weapon = a_weapon(&world);
    let oid = give(&mut world, weapon);
    drain(&mut rx);
    estimate(&mut world, oid);
    let out = drain(&mut rx);
    let pkt = out
        .iter()
        .find(|p| is_ex(p, server_packets::opcodes::EX_GET_CRYSTALIZING_ESTIMATION))
        .expect("estimation");
    // Crystals plus the A weapon template's four extras.
    assert_eq!(i32::from_le_bytes(pkt[3..7].try_into().unwrap()), 5);
    assert_eq!(i32::from_le_bytes(pkt[7..11].try_into().unwrap()), 1461);
    assert!(world.objects.has_component::<InCrystallize>(&PLAYER));
}

#[test]
fn cancel_closes_the_estimate() {
    let (mut world, _rx) = crystal_world();
    set_skill(&mut world, 4);
    let weapon = a_weapon(&world);
    let oid = give(&mut world, weapon);
    estimate(&mut world, oid);
    on_packet(
        &mut world,
        1,
        ex_packet(exop::REQUEST_CRYSTALLIZE_ITEM_CANCEL, &[]),
    );
    assert!(!world.objects.has_component::<InCrystallize>(&PLAYER));
    crystallize(&mut world, oid);
    assert_eq!(
        item_count(&world, PLAYER, weapon),
        1,
        "no estimate, no crystallize"
    );
}

#[test]
fn crystallizing_rolls_each_extra() {
    let (mut world, mut rx) = crystal_world();
    set_skill(&mut world, 4);
    let weapon = a_weapon(&world);
    let crystals = i64::from(world.data.item_data.get(weapon).unwrap().crystal_count);
    let oid = give(&mut world, weapon);
    estimate(&mut world, oid);
    drain(&mut rx);
    // Crystals always land; the first extra (Scroll: Enchant Weapon (A),
    // 729) hits on a 0 roll; the other three miss.
    world
        .forced_rolls
        .borrow_mut()
        .extend([0, 0, 999_999, 999_999, 999_999]);
    crystallize(&mut world, oid);
    assert_eq!(item_count(&world, PLAYER, weapon), 0);
    assert_eq!(item_count(&world, PLAYER, 1461), crystals);
    assert!(item_count(&world, PLAYER, 729) > 0, "the hit extra");
    assert!(!world.objects.has_component::<InCrystallize>(&PLAYER));
    let out = drain(&mut rx);
    assert!(has_sm(&out, sm_ids::S1_HAS_BEEN_CRYSTALLIZED));
}

#[test]
fn enchant_past_three_adds_crystals() {
    let (world, _rx) = crystal_world();
    let weapon = a_weapon(&world);
    let t = world.data.item_data.get(weapon).unwrap();
    // From +1 to +3 each step adds the bonus once.
    assert_eq!(t.crystal_count_at(3), t.crystal_count + 145 * 3);
    // A weapon: 145 per step, 2e − 3 at +5.
    assert_eq!(t.crystal_count_at(5), t.crystal_count + 145 * 7);
}

/// The per-grade skill gate, one level short and just enough, and the crystal
/// each grade melts into.
#[test]
fn each_grade_asks_its_own_skill_level() {
    const ITEM: i32 = 90_500;
    let (mut world, mut rx) = crystal_world();
    for (grade, level, crystal) in [
        (CrystalType::D, 1, 1458),
        (CrystalType::A, 4, 1461),
        (CrystalType::S84, 5, 1462),
        (CrystalType::R, 6, 17371),
        (CrystalType::R99, 6, 17371),
    ] {
        world
            .data
            .item_data
            .insert_for_test(data::item_data::template::ItemTemplate {
                item_id: ITEM,
                name: format!("{grade:?} blade"),
                kind: ItemKind::Weapon,
                crystal_type: grade,
                crystal_count: 10,
                ..data::item_data::template::ItemTemplate::for_test()
            });
        let oid = give(&mut world, ITEM);

        set_skill(&mut world, level - 1);
        drain(&mut rx);
        estimate(&mut world, oid);
        assert!(
            has_sm(
                &drain(&mut rx),
                sm_ids::YOU_MAY_NOT_CRYSTALLIZE_THIS_ITEM_YOUR_CRYSTALLIZATION_SKILL_LEVEL_IS_TOO_LOW
            ),
            "{grade:?} at {}",
            level - 1
        );
        assert!(!world.objects.has_component::<InCrystallize>(&PLAYER));

        set_skill(&mut world, level);
        estimate(&mut world, oid);
        let pkt = find_ex_opcode(
            &mut rx,
            server_packets::opcodes::EX_GET_CRYSTALIZING_ESTIMATION,
        )
        .unwrap_or_else(|| panic!("{grade:?} at {level}"));
        assert_eq!(
            i32::from_le_bytes(pkt[7..11].try_into().unwrap()),
            crystal,
            "{grade:?}"
        );
        // Ready for the next grade.
        world.objects.remove_component::<InCrystallize>(&PLAYER);
        world
            .objects
            .get_component_mut::<Inventory>(&PLAYER)
            .unwrap()
            .remove_item(ITEM, 1);
    }
}

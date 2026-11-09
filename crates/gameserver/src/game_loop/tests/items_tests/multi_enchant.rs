//! The multi-enchant window (`ExRequestStartMultiEnchantScroll` through
//! `ExRequestMultiEnchantItemList`), on the dist's D-grade scroll and swords.

use super::*;
use crate::model::components::commerce::{EnchantRequest, MultiEnchant};

const PLAYER: i32 = 9850;
const SCROLL: i32 = 955; // Scroll: Enchant Weapon (D-grade)
const BLESSED: i32 = 6575;
const SWORD: i32 = 69; // Bastard Sword

fn world_with(scrolls: i64) -> (World, UnboundedReceiver<bytes::Bytes>, i32, [i32; 2]) {
    let (mut world, ..) = admin_world();
    world.data.item_data = dist::items_owned();
    world.data.enchant = crate::data::EnchantData::load_from(crate::data::DIST_GAME);
    world.id_pool = 0x4200_0000..0x4200_0200;
    let mut rx = ingame_player_access(&mut world, 1, PLAYER, 0);
    inventory::add_inventory_item(&mut world, PLAYER, SCROLL, scrolls).unwrap();
    inventory::add_inventory_item(&mut world, PLAYER, BLESSED, 1).unwrap();
    inventory::add_inventory_item(&mut world, PLAYER, SWORD, 1).unwrap();
    inventory::add_inventory_item(&mut world, PLAYER, SWORD, 1).unwrap();
    drain(&mut rx);
    let scroll = item_oid(&world, PLAYER, SCROLL);
    let swords: Vec<i32> = world
        .objects
        .get_component::<crate::model::inventory::Inventory>(&PLAYER)
        .unwrap()
        .items()
        .iter()
        .filter(|i| i.item_id == SWORD)
        .map(|i| i.object_id)
        .collect();
    (world, rx, scroll, [swords[0], swords[1]])
}

fn ints(values: &[i32]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_le_bytes()).collect()
}

fn start(world: &mut World, scroll: i32) {
    on_packet(
        world,
        1,
        ex_packet(
            cp::ex_opcodes::EX_REQ_START_MULTI_ENCHANT_SCROLL,
            &ints(&[scroll]),
        ),
    );
}

fn set_list(world: &mut World, slot: i32, ids: &[i32]) {
    let mut body = ints(&[slot]);
    body.extend(ints(ids));
    on_packet(
        world,
        1,
        ex_packet(cp::ex_opcodes::EX_REQ_SET_MULTI_ENCHANT_ITEM_LIST, &body),
    );
}

fn enchant(world: &mut World, late: u8, slot: i32, ids: &[i32]) {
    let mut body = vec![late];
    body.extend(ints(&[slot]));
    body.extend(ints(ids));
    on_packet(
        world,
        1,
        ex_packet(cp::ex_opcodes::EX_REQ_MULTI_ENCHANT_ITEM_LIST, &body),
    );
}

fn ex_ints_of(out: &[Vec<u8>], sub: i16, skip: usize) -> Option<Vec<i32>> {
    out.iter().find(|p| is_ex(p, sub)).map(|p| {
        p[3 + skip..]
            .as_chunks::<4>()
            .0
            .iter()
            .map(|&c| i32::from_le_bytes(c))
            .collect()
    })
}

fn armed(
    world: &mut World,
    rx: &mut UnboundedReceiver<bytes::Bytes>,
    scroll: i32,
    swords: [i32; 2],
) {
    start(world, scroll);
    set_list(world, 1, &[swords[0]]);
    set_list(world, 2, &[swords[0], swords[1]]);
    drain(rx);
}

/// A plain scroll is taken (0); a blessed one is refused (1) yet stays the
/// request's scroll.
#[test]
fn the_start_takes_a_plain_scroll_and_refuses_a_blessed_one() {
    let (mut world, mut rx, scroll, _) = world_with(5);
    start(&mut world, scroll);
    assert_eq!(ex_ints_of(&drain(&mut rx), 0x2EA, 0), Some(vec![scroll, 0]));
    on_packet(
        &mut world,
        1,
        ex_packet(cp::ex_opcodes::EX_REQ_FINISH_MULTI_ENCHANT_SCROLL, &[]),
    );
    assert!(!world.objects.has_component::<EnchantRequest>(&PLAYER));
    let blessed = item_oid(&world, PLAYER, BLESSED);
    start(&mut world, blessed);
    assert_eq!(
        ex_ints_of(&drain(&mut rx), 0x2EA, 0),
        Some(vec![blessed, 1])
    );
    assert_eq!(
        world
            .objects
            .get_component::<EnchantRequest>(&PLAYER)
            .unwrap()
            .scroll_oid,
        blessed
    );
}

/// Setting the slots answers 0 and the per-slot rates.
#[test]
fn setting_the_slots_sends_their_rates() {
    let (mut world, mut rx, scroll, swords) = world_with(5);
    start(&mut world, scroll);
    drain(&mut rx);
    set_list(&mut world, 1, &[swords[0]]);
    set_list(&mut world, 2, &[swords[0], swords[1]]);
    let out = drain(&mut rx);
    assert_eq!(ex_ints_of(&out, 0x2EB, 0), Some(vec![0]));
    let rates: Vec<Vec<i32>> = out
        .iter()
        .filter(|p| is_ex(p, 0x2E6))
        .map(|p| {
            p[3..]
                .as_chunks::<4>()
                .0
                .iter()
                .map(|&c| i32::from_le_bytes(c))
                .collect()
        })
        .collect();
    let last = rates.last().unwrap();
    assert_eq!(last[0], 2);
    assert_eq!((last[1], last[2], last[3]), (swords[0], 10000, 10000));
    assert_eq!(last[7], swords[1]);
    let m = world
        .objects
        .get_component::<MultiEnchant>(&PLAYER)
        .unwrap();
    assert_eq!(
        m.items.values().copied().collect::<Vec<_>>(),
        swords.to_vec()
    );
}

/// Two +0 swords: both succeed, two scrolls go, and the result lists both
/// (and an empty failure list writes its extra 0).
#[test]
fn two_successes_are_listed() {
    let (mut world, mut rx, scroll, swords) = world_with(5);
    armed(&mut world, &mut rx, scroll, swords);
    world.force_rolls([0, 0]);
    enchant(&mut world, 0, 2, &swords);
    assert_eq!(enchant_level(&world, PLAYER, swords[0]), Some(1));
    assert_eq!(enchant_level(&world, PLAYER, swords[1]), Some(1));
    assert_eq!(item_count(&world, PLAYER, SCROLL), 3);
    let out = drain(&mut rx);
    let pkt = out.iter().find(|p| is_ex(p, 0x2EC)).unwrap();
    assert_eq!(pkt[3], 1);
    let rest: Vec<i32> = pkt[4..]
        .as_chunks::<4>()
        .0
        .iter()
        .map(|&c| i32::from_le_bytes(c))
        .collect();
    assert_eq!(rest, vec![2, swords[0], 1, swords[1], 1, 0, 0, 0, 0]);
}

/// Two +4 swords fail: both break for crystals, each storing its crystals
/// and a (0, 0), and their slots go to 0.
#[test]
fn failures_break_the_items_and_list_the_rewards() {
    let (mut world, mut rx, scroll, swords) = world_with(5);
    for s in swords {
        world
            .objects
            .get_component_mut::<crate::model::inventory::Inventory>(&PLAYER)
            .unwrap()
            .set_item_enchant(s, 4);
    }
    armed(&mut world, &mut rx, scroll, swords);
    world.force_rolls([900_000, 900_000]);
    enchant(&mut world, 0, 2, &swords);
    assert_eq!(item_count(&world, PLAYER, SWORD), 0);
    let crystal = world
        .data
        .item_data
        .get(SWORD)
        .unwrap()
        .crystal_type
        .crystal_item_id()
        .unwrap();
    let pkt = drain(&mut rx)
        .into_iter()
        .find(|p| is_ex(p, 0x2EC))
        .unwrap();
    let rest: Vec<i32> = pkt[4..]
        .as_chunks::<4>()
        .0
        .iter()
        .map(|&c| i32::from_le_bytes(c))
        .collect();
    assert_eq!(&rest[..6], &[0, 2, swords[0], 0, swords[1], 0]);
    assert_eq!(&rest[6..15], &[4, crystal, 1035, 0, 0, crystal, 1035, 0, 0]);
    let m = world
        .objects
        .get_component::<MultiEnchant>(&PLAYER)
        .unwrap();
    assert_eq!(m.items.values().copied().collect::<Vec<_>>(), vec![0, 0]);
    assert!(m.fail_rewards.is_empty(), "sent and cleared");
}

/// Fewer scrolls than slots: the request goes and nothing is answered.
#[test]
fn too_few_scrolls_drop_the_request() {
    let (mut world, mut rx, scroll, swords) = world_with(1);
    armed(&mut world, &mut rx, scroll, swords);
    enchant(&mut world, 0, 2, &swords);
    assert!(!world.objects.has_component::<EnchantRequest>(&PLAYER));
    assert!(drain(&mut rx).iter().all(|p| !is_ex(p, 0x2EC)));
    assert_eq!(enchant_level(&world, PLAYER, swords[0]), Some(0));
}

/// A late announce keeps the successes for the view request.
#[test]
fn a_late_announce_can_be_viewed_again() {
    let (mut world, mut rx, scroll, swords) = world_with(5);
    armed(&mut world, &mut rx, scroll, swords);
    world.force_rolls([0, 0]);
    enchant(&mut world, 1, 2, &swords);
    drain(&mut rx);
    on_packet(
        &mut world,
        1,
        ex_packet(cp::ex_opcodes::EX_REQ_VIEW_MULTI_ENCHANT_RESULT, &[]),
    );
    let pkt = drain(&mut rx)
        .into_iter()
        .find(|p| is_ex(p, 0x2EC))
        .unwrap();
    assert_eq!(i32::from_le_bytes(pkt[4..8].try_into().unwrap()), 2);
}

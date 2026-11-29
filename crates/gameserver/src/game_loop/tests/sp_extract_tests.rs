//! The SP pouch extract (`RequestExSpExtractInfo`, `RequestExSpExtractItem`).

use super::*;

const PLAYER: i32 = 9853;
const POUCH: i32 = 98232;

fn extract_world(sp: i64, adena: i64) -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = admin_world();
    world.data.item_data = dist::items_owned();
    world.id_pool = 0x4500_0000..0x4500_0100;
    let mut rx = ingame_player_access(&mut world, 1, PLAYER, 0);
    world.objects.add_components(
        &PLAYER,
        crate::model::components::player::PlayerVariables::default(),
    );
    world
        .objects
        .get_component_mut::<Player>(&PLAYER)
        .unwrap()
        .sp = sp;
    if adena > 0 {
        inventory::add_inventory_item(&mut world, PLAYER, 57, adena).unwrap();
    }
    drain(&mut rx);
    (world, rx)
}

fn extract(world: &mut World) {
    on_packet(world, 1, ex_packet(cp::ex_opcodes::EX_SP_EXTRACT_ITEM, &[]));
}

/// The info packet carries the pouch and the day's 5.
#[test]
fn the_info_shows_five_a_day() {
    let (mut world, mut rx) = extract_world(0, 0);
    on_packet(
        &mut world,
        1,
        ex_packet(cp::ex_opcodes::EX_SP_EXTRACT_INFO, &[]),
    );
    let out = drain(&mut rx);
    let p = out.iter().find(|p| is_ex(p, 0x337)).unwrap();
    assert_eq!(i32::from_le_bytes(p[3..7].try_into().unwrap()), POUCH);
    let n = p.len();
    assert_eq!(i32::from_le_bytes(p[n - 8..n - 4].try_into().unwrap()), 5);
    assert_eq!(i32::from_le_bytes(p[n - 4..].try_into().unwrap()), 5);
}

/// An extract takes the SP and adena, gives a pouch and counts down.
#[test]
fn an_extract_pays_and_counts_down() {
    let (mut world, mut rx) = extract_world(60_000_000, 4_000_000);
    extract(&mut world);
    assert_eq!(
        world.objects.get_component::<Player>(&PLAYER).unwrap().sp,
        10_000_000
    );
    assert_eq!(item_count(&world, PLAYER, 57), 1_000_000);
    assert_eq!(item_count(&world, PLAYER, POUCH), 1);
    assert!(drain(&mut rx).iter().any(|p| is_ex(p, 0x338)));
    assert_eq!(
        crate::game_loop::helpers::player_var_int(&world, PLAYER, "DAILY_EXTRACT_ITEM98232", 5),
        4
    );
}

/// Short SP, short adena or no extracts left: nothing happens.
#[test]
fn a_short_extract_answers_nothing() {
    let (mut world, mut rx) = extract_world(40_000_000, 4_000_000);
    extract(&mut world);
    assert_eq!(item_count(&world, PLAYER, POUCH), 0);
    assert!(drain(&mut rx).iter().all(|p| !is_ex(p, 0x338)));

    let (mut world, _rx) = extract_world(60_000_000, 1_000_000);
    extract(&mut world);
    assert_eq!(item_count(&world, PLAYER, POUCH), 0);

    let (mut world, _rx) = extract_world(60_000_000, 4_000_000);
    crate::game_loop::helpers::set_player_var_int(&mut world, PLAYER, "DAILY_EXTRACT_ITEM98232", 0);
    extract(&mut world);
    assert_eq!(item_count(&world, PLAYER, POUCH), 0);
    crate::game_loop::character::sp_extract::reset_daily(&mut world);
    extract(&mut world);
    assert_eq!(
        item_count(&world, PLAYER, POUCH),
        1,
        "the reset gives the day back"
    );
}

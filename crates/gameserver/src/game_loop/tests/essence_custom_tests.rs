//! Essence milestone 6: the `custom/` scripts on the real dist.

use super::*;
use crate::data::item_data::ADENA_ID;
use crate::game_loop::character::inventory;
use crate::game_loop::quests;

const ME: i32 = 6601;
const GIRAN: (i32, i32, i32) = (83400, 148600, -3400);

fn setup() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = test_world();
    world.data = dist::game_data_owned();
    world.quests = std::sync::Arc::new(crate::scripts::build_registry());
    world.id_pool = 0x4800_0000..0x4800_1000;
    let rx = ingame_player(&mut world, 1, ME, GIRAN.0, GIRAN.1, GIRAN.2);
    (world, rx)
}

fn my_count(world: &World, item_id: i32) -> i64 {
    inventory::count_of(world, ME, item_id)
}

fn texts(sent: &[Vec<u8>]) -> Vec<String> {
    sent.iter().filter_map(|p| system_message_text(p)).collect()
}

const GOLD_BAR: i32 = 3470;

/// Off, adena piles up untouched; on, the arrival that takes the bag over
/// the limit pays one deposit's worth for the bars.
#[test]
fn adena_over_the_limit_turns_into_gold_bars() {
    let (mut world, mut rx) = setup();
    world.cfg.banking.adena = 1_000;
    world.cfg.banking.goldbars = 2;
    world.cfg.banking.auto_convert_adena_limit = 5_000;

    inventory::add_inventory_item(&mut world, ME, ADENA_ID, 6_000);
    assert_eq!(my_count(&world, ADENA_ID), 6_000, "off on this dist");
    assert_eq!(my_count(&world, GOLD_BAR), 0);

    world.cfg.banking.auto_convert = true;
    drain(&mut rx);
    inventory::add_inventory_item(&mut world, ME, ADENA_ID, 4_000);
    assert_eq!(
        my_count(&world, ADENA_ID),
        9_000,
        "one exchange per arrival"
    );
    assert_eq!(my_count(&world, GOLD_BAR), 2);
    assert!(
        texts(&drain(&mut rx))
            .contains(&"Automatically converted 1000 Adena to 2 Gold Bars.".to_string())
    );

    // At the limit, not over it, nothing changes.
    world.cfg.banking.auto_convert_adena_limit = 9_100;
    inventory::add_inventory_item(&mut world, ME, ADENA_ID, 100);
    assert_eq!(my_count(&world, GOLD_BAR), 2);

    // A bag that can't pay still gets the bar (Java leaves `reduceAdena`
    // unchecked).
    world.cfg.banking.adena = 1_000_000;
    world.cfg.banking.goldbars = 1;
    inventory::add_inventory_item(&mut world, ME, ADENA_ID, 1);
    assert_eq!(my_count(&world, ADENA_ID), 9_101);
    assert_eq!(my_count(&world, GOLD_BAR), 3);
    assert!(
        texts(&drain(&mut rx))
            .contains(&"Automatically converted 1000000 Adena to 1 Gold Bar.".to_string())
    );
}

const JEADIN: i32 = 1002000;
const GOLD_EINHASAD: i32 = 4356;

fn put_at_level(world: &mut World, level: i32, extra: i64) {
    let exp = world.data.experience.exp_for_level(level) + extra;
    let p = world.objects.get_component_mut::<Player>(&ME).unwrap();
    p.level = level;
    p.exp = exp;
}

fn delevel(world: &mut World, jeadin: i32) {
    world
        .objects
        .add_components(&ME, crate::model::components::player::LastFolkNpc(jeadin));
    handle_request_bypass_to_server(world, 1, &bypass_body("Script DelevelManager delevel"));
}

/// Jeadin greets with his page; switched on, he takes two Gold Einhasad for
/// a level, landing the player at the bottom of the level under, and turns
/// away a player without the fee or at the minimum.
#[test]
fn jeadin_takes_a_level_for_two_gold_einhasad() {
    let (mut world, mut rx) = setup();
    let jeadin =
        game_loop::npc::spawn_npc_at(&mut world, JEADIN, GIRAN.0 + 50, GIRAN.1, GIRAN.2, 0)
            .expect("Jeadin's template ships in stats/npcs/custom");
    quests::dispatch::notify_first_talk(&mut world, 1, ME, jeadin, JEADIN);
    let page: String = drain(&mut rx)
        .iter()
        .filter_map(|p| decode_npc_html(p))
        .collect();
    assert!(page.contains("Script DelevelManager delevel"));

    put_at_level(&mut world, 30, 500);
    inventory::add_inventory_item(&mut world, ME, GOLD_EINHASAD, 3);
    delevel(&mut world, jeadin);
    assert_eq!(my_count(&world, GOLD_EINHASAD), 3, "off on this dist");
    drain(&mut rx);

    // `DelevelMinimum` is 9 on the dist; the test world carries Java's
    // default 85, under which `removeExp` stops at the level's threshold.
    world.cfg.character.delevel_minimum = 85;
    world.cfg.custom_npc.delevel_manager_enabled = true;
    delevel(&mut world, jeadin);
    assert_eq!(
        world.objects.get_component::<Player>(&ME).unwrap().level,
        30
    );
    assert_eq!(
        my_count(&world, GOLD_EINHASAD),
        1,
        "the fee goes all the same"
    );
    inventory::add_inventory_item(&mut world, ME, GOLD_EINHASAD, 2);
    drain(&mut rx);

    world.cfg.character.delevel_minimum = 9;
    delevel(&mut world, jeadin);
    let p = world.objects.get_component::<Player>(&ME).unwrap();
    assert_eq!(p.level, 29);
    assert_eq!(p.exp, world.data.experience.exp_for_level(29));
    assert_eq!(my_count(&world, GOLD_EINHASAD), 1);
    let sent = drain(&mut rx);
    assert!(has_system_message(
        &sent,
        server_packets::sm_ids::YOUR_XP_HAS_DECREASED_BY_S1
    ));
    assert!(has_system_message(
        &sent,
        server_packets::sm_ids::YOUR_SP_HAS_DECREASED_BY_S1
    ));
    let page: String = sent.iter().filter_map(|p| decode_npc_html(p)).collect();
    assert!(page.contains("You want to De-level?"));

    delevel(&mut world, jeadin);
    let page: String = drain(&mut rx)
        .iter()
        .filter_map(|p| decode_npc_html(p))
        .collect();
    assert!(page.contains("You do not have enough"));
    assert_eq!(
        world.objects.get_component::<Player>(&ME).unwrap().level,
        29
    );

    put_at_level(&mut world, 20, 0);
    delevel(&mut world, jeadin);
    let page: String = drain(&mut rx)
        .iter()
        .filter_map(|p| decode_npc_html(p))
        .collect();
    assert!(page.contains("You are too young"));
}

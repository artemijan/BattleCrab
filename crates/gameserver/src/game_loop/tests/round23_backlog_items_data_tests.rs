//! Round 23 backlog: items and data.

use super::*;

use data::model::components::player::FishingSession;
use network::server_packets::sm_ids;

const PLAYER: i32 = 9100;

fn items_world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = admin_world();
    world.data.item_data = dist::items_owned();
    world.id_pool = 0x4000_0000..0x4000_0100;
    let mut rx = ingame_player_access(&mut world, 1, PLAYER, 0);
    drain(&mut rx);
    (world, rx)
}

/// `Player.addAdena`: a gain past `MaxAdena` earns what fits and then says
/// the purse is full; a gain with no room says "failed to earn".
#[test]
fn adena_past_the_cap_earns_what_fits_then_fails() {
    let (mut world, mut rx) = items_world();
    world.cfg.character.max_adena = 1_000;
    inventory::add_inventory_item(&mut world, PLAYER, 57, 900).expect("adena");
    drain(&mut rx);

    inventory::give_item_with_earned_message(&mut world, 1, PLAYER, 57, 500);
    let out = drain(&mut rx);
    assert!(has_sm(&out, sm_ids::YOU_HAVE_EARNED_S1_ADENA));
    assert!(has_sm(
        &out,
        sm_ids::YOU_HAVE_EXCEEDED_YOUR_OUT_OF_POCKET_ADENA_LIMIT
    ));
    let held = |w: &World| {
        w.objects
            .get_component::<Inventory>(&PLAYER)
            .unwrap()
            .adena()
    };
    assert_eq!(held(&world), 1_000);

    inventory::give_item_with_earned_message(&mut world, 1, PLAYER, 57, 10);
    let out = drain(&mut rx);
    assert!(has_sm(&out, sm_ids::YOU_HAVE_FAILED_TO_EARN_S1_ADENA));
    assert!(!has_sm(&out, sm_ids::YOU_HAVE_EARNED_S1_ADENA));
    assert_eq!(held(&world), 1_000);
}

/// `destroyItemByItemId` of two of a non-stackable item with one unworn copy
/// destroys nothing (`INCORRECT_ITEM_COUNT_2`); the port used to take the one.
#[test]
fn a_short_non_stackable_destroy_takes_nothing() {
    let (mut world, mut rx) = items_world();
    give_item(&mut world, PLAYER, 0x3000_0001, 1, 1);
    assert!(!inventory::destroy_item_by_item_id(
        &mut world, PLAYER, 1, 2
    ));
    assert_eq!(
        world
            .objects
            .get_component::<Inventory>(&PLAYER)
            .unwrap()
            .count_of(1),
        1
    );
    assert!(has_sm(&drain(&mut rx), sm_ids::INCORRECT_ITEM_COUNT_2));
}

/// CharInfo's fishing block: the last bob after the line is in, flag 0;
/// zeros once a cast found no water.
#[test]
fn char_info_keeps_the_last_bob() {
    let (mut world, _rx) = items_world();
    world.objects.add_components(
        &PLAYER,
        FishingSession {
            is_fishing: false,
            bait_x: 10,
            bait_y: 20,
            bait_z: -30,
            ..Default::default()
        },
    );
    let state = crate::game_loop::character::player_info::char_info_state(&world, PLAYER);
    assert!(!state.is_fishing);
    assert_eq!(state.fishing_bait, (10, 20, -30));

    let state = {
        world.objects.remove_component::<FishingSession>(&PLAYER);
        crate::game_loop::character::player_info::char_info_state(&world, PLAYER)
    };
    assert_eq!(state.fishing_bait, (0, 0, 0), "never fished");
}

/// The recipe book is Java's sorted map: ids in order, no repeats.
#[test]
fn the_recipe_book_stays_sorted() {
    let mut book = data::model::components::commerce::RecipeBook::default();
    for id in [30, 5, 17, 5] {
        book.register(id, true);
    }
    book.register(2, false);
    assert_eq!(book.dwarven, vec![5, 17, 30]);
    assert_eq!(book.common, vec![2]);
}

/// `ItemsAutoDestroyTaskManager` (5 s) and `BuyListTaskManager` (1 s first,
/// then 60 s): a deadline is met at the first sweep after it.
#[test]
fn sweeps_meet_a_deadline_on_their_beat() {
    use crate::game_loop::scheduler::next_sweep_tick;
    assert_eq!(next_sweep_tick(0, 50, 50), 50);
    assert_eq!(next_sweep_tick(49, 50, 50), 50);
    assert_eq!(next_sweep_tick(50, 50, 50), 100);
    assert_eq!(next_sweep_tick(5, 10, 600), 10);
    assert_eq!(next_sweep_tick(11, 10, 600), 610);
}

/// An NPC's drop keeps its real drop time even with no decay armed
/// (`setProtected(false)`); only a protected player drop stores -1.
#[test]
fn an_npc_drop_keeps_its_stamp() {
    let (mut world, _rx) = items_world();
    world.cfg.general.autodestroy_item_after = 0;
    world.cfg.general.herb_auto_destroy_time = 0;
    let oid = crate::game_loop::items::ground_items::spawn_ground_item(
        &mut world,
        57,
        1,
        0,
        0,
        0,
        0,
        0,
        crate::game_loop::items::ground_items::DropSource::Npc,
    );
    let stamp = world
        .objects
        .get_component::<data::model::components::commerce::GroundItem>(&oid)
        .unwrap()
        .drop_time_ms;
    assert!(stamp > 0, "a real stamp, not -1");

    world.cfg.general.destroy_dropped_player_item = false;
    let oid = crate::game_loop::items::ground_items::spawn_ground_item(
        &mut world,
        57,
        1,
        0,
        0,
        0,
        0,
        0,
        crate::game_loop::items::ground_items::DropSource::Player,
    );
    let stamp = world
        .objects
        .get_component::<data::model::components::commerce::GroundItem>(&oid)
        .unwrap()
        .drop_time_ms;
    assert_eq!(stamp, -1, "a protected player drop");
}

/// Arrows and bolts are worn by use, so double-clicking them equips.
#[test]
fn arrows_are_worn_by_use() {
    let items = dist::items();
    assert!(items.get(17).unwrap().is_worn_by_use(), "Wooden Arrow");
}

/// `WeaponType.ETC` is its own type with its own trait, not FIST's.
#[test]
fn etc_weapons_keep_their_type() {
    use data::item_data::kinds::WeaponType;
    assert_eq!(WeaponType::from_name("ETC"), WeaponType::Etc);
    assert_eq!(dist::items().weapon_type(11817), WeaponType::Etc);
}

/// `Inventory.restore`: a non-hero's worn hero item comes back in the bag;
/// other items stay worn, and so does a hero's.
#[test]
fn a_non_hero_s_hero_item_is_unworn_at_login() {
    let (mut world, _rx) = items_world();
    assert!(world.data.item_data.get(6611).unwrap().is_hero_item());
    let locations_after_restore = |world: &World| -> Vec<String> {
        let mut chr = dummy_char(PLAYER, "P");
        chr.items = vec![
            paperdoll_row(0x3000_0002, 6611, 5),
            paperdoll_row(0x3000_0003, 1, 7), // Short Sword
        ];
        crate::game_loop::items::unwear_hero_items_at_restore(world, &mut chr);
        chr.items.into_iter().map(|row| row.loc).collect()
    };
    assert_eq!(locations_after_restore(&world), ["INVENTORY", "PAPERDOLL"]);

    world.olympiad.heroes.push((PLAYER, 88));
    world.olympiad.claimed_heroes.insert(PLAYER);
    assert_eq!(locations_after_restore(&world), ["PAPERDOLL", "PAPERDOLL"]);
}

/// Item 48133 is defined twice; the agathion of `48100-48199.xml` is kept,
/// not the bracelet copy of `48100-48999.xml`.
#[test]
fn the_duplicate_item_is_the_agathion() {
    let t = dist::items().get(48133).unwrap();
    assert_eq!(t.body_part, data::item_data::SLOT_AGATHION);
}

/// Every clan-hall door names a door DoorData has.
#[test]
fn clan_hall_doors_exist() {
    let data = dist::game_data();
    for hall in data.clan_halls.values() {
        for door in &hall.doors {
            assert!(
                data.door_data.get(*door).is_some(),
                "hall {} door {door}",
                hall.id
            );
        }
    }
}

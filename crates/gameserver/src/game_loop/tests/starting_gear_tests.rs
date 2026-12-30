//! `initialEquipment.xml` as a new character gets it: not the original's
//! squire's rags but the best no-grade gear of each playable class.

use super::*;
use crate::game_loop::client::lobby::create::resolve_initial_items;
use data::model::inventory::PaperdollSlot as Slot;

const DIST: &str = data::DIST_GAME;
const FIGHTERS: [i32; 5] = [0, 18, 31, 44, 53];
const MYSTICS: [i32; 4] = [10, 25, 38, 49];

fn world() -> World {
    let (mut world, ..) = test_world();
    world.data = dist::game_data_owned();
    world.data.initial_equipment =
        data::initial_equipment::InitialEquipmentData::load_from(DIST).into();
    world
}

/// What a new character of `class` wears, as `(slot, item id)`.
fn worn(world: &World, class: i32) -> Vec<(i32, i32)> {
    let mut worn: Vec<(i32, i32)> = resolve_initial_items(world, class)
        .into_iter()
        .filter_map(|i| i.paperdoll_index.map(|slot| (slot as i32, i.item_id)))
        .collect();
    worn.sort_unstable();
    worn
}

#[test]
fn a_new_character_wears_the_best_no_grade_gear() {
    let world = world();
    for class in FIGHTERS.into_iter().chain(MYSTICS) {
        let (weapon, shield) = match class {
            44 => (5284, None),             // Orc: Zweihander
            53 => (87, Some(625)),          // Dwarf: Iron Hammer, Bone Shield
            0 | 18 | 31 => (68, Some(625)), // Falchion, Bone Shield
            _ => (177, None),               // Mage Staff
        };
        let (chest, legs) = if MYSTICS.contains(&class) {
            (1102, 1105) // of Magic
        } else {
            (26, 34) // Bronze
        };
        let mut want = vec![
            (Slot::RHand, weapon),
            (Slot::Chest, chest),
            (Slot::Legs, legs),
            (Slot::Head, 1148),
            (Slot::Gloves, 51),
            (Slot::Feet, 39),
            (Slot::Under, 676),
            (Slot::Neck, 909),
            (Slot::REar, 846),
            (Slot::LEar, 846),
            (Slot::RFinger, 878),
            (Slot::LFinger, 878),
        ];
        want.extend(shield.map(|s| (Slot::LHand, s)));
        let mut want: Vec<(i32, i32)> = want.into_iter().map(|(s, i)| (s as i32, i)).collect();
        want.sort_unstable();
        assert_eq!(worn(&world, class), want, "class {class}");
    }
}

/// In the bag: a weapon of each other kind the class has skills for before its
/// first profession, and the shots of its calling.
#[test]
fn a_new_character_carries_other_weapons_and_shots() {
    const GUIDEBOOK: (i32, i64) = (33801, 1);
    const SOULSHOTS: (i32, i64) = (1835, 4000);
    const BLESSED_SPIRITSHOTS: (i32, i64) = (3947, 2000);
    let world = world();
    for class in FIGHTERS.into_iter().chain(MYSTICS) {
        let mut want = match class {
            0 | 18 | 31 => vec![(219, 1), (273, 1), (17, 1000), SOULSHOTS],
            44 => vec![(257, 1), SOULSHOTS],
            53 => vec![(219, 1), SOULSHOTS],
            _ => vec![BLESSED_SPIRITSHOTS],
        };
        want.push(GUIDEBOOK);
        let carried: Vec<(i32, i64)> = resolve_initial_items(&world, class)
            .into_iter()
            .filter(|i| i.paperdoll_index.is_none())
            .map(|i| (i.item_id, i.count))
            .collect();
        assert_eq!(carried, want, "class {class}");
    }
}

//! Essence Combat Power: the worn items' counters, `ExItemScore`, and the
//! ensoul drift Java's add/remove bookkeeping leaves behind.

use super::*;
use crate::model::components::stats::CombatPower;
use crate::model::inventory::Inventory;

const OID: i32 = 3001;
const SWORD: i32 = 9301;
const SHIRT: i32 = 9302;

fn cp(world: &World) -> (i32, i32, i32) {
    let cp = world.objects.get_component::<CombatPower>(&OID).unwrap();
    (cp.total(), cp.item, cp.ensoul)
}

/// Pump the delayed recompute, as every stat refold does.
fn settle(world: &mut World) {
    crate::game_loop::stats::stat_pump::request(world, OID);
    advance_ticks(world, crate::scheduler::ms_to_ticks(50));
}

fn worn_world() -> (World, UnboundedReceiver<bytes::Bytes>) {
    let (mut world, ..) = cast_test_world();
    world.data.item_data = dist::items_owned();
    let rx = ingame_caster(&mut world, 1, OID, 0, 0);
    {
        let World { objects, data, .. } = &mut world;
        let inv = objects.get_component_mut::<Inventory>(&OID).unwrap();
        inv.add_item(&data.item_data, SWORD, 1, 1);
        inv.add_item(&data.item_data, SHIRT, 22, 1);
    }
    items::handle_use_item(&mut world, 1, &use_item_body(SWORD));
    items::handle_use_item(&mut world, 1, &use_item_body(SHIRT));
    settle(&mut world);
    (world, rx)
}

fn item_scores(pkts: &[Vec<u8>]) -> Vec<Vec<i32>> {
    pkts.iter()
        .filter(|p| {
            p[0] == 0xFE
                && i16::from_le_bytes([p[1], p[2]]) == server_packets::opcodes::EX_ITEM_SCORE
        })
        .map(|p| {
            p[3..]
                .chunks(4)
                .map(|c| i32::from_le_bytes(c.try_into().unwrap()))
                .collect()
        })
        .collect()
}

/// Each worn item adds `gearScore + (int) 1.2^enchant` — no dist item sets a
/// gear score, so a +0 piece is worth 1 — and one `ExItemScore` follows a
/// second after the first change.
#[test]
fn worn_items_add_up_and_the_score_follows_a_second_later() {
    let (mut world, mut rx) = worn_world();
    assert_eq!(cp(&world), (2, 2, 0));
    assert!(item_scores(&drain(&mut rx)).is_empty(), "not yet");

    advance_ticks(&mut world, crate::scheduler::ms_to_ticks(1000));
    assert_eq!(
        item_scores(&drain(&mut rx)),
        vec![vec![2, 2, 0, 0, 0, 0, 0]]
    );

    // +10: 1.2^10 = 6.19.
    world
        .objects
        .get_component_mut::<Inventory>(&OID)
        .unwrap()
        .set_enchant_level(SWORD, 10);
    settle(&mut world);
    assert_eq!(cp(&world), (7, 7, 0));

    items::handle_use_item(&mut world, 1, &use_item_body(SWORD));
    settle(&mut world);
    assert_eq!(cp(&world), (1, 1, 0));
}

/// An item with a soul crystal option counts as ensoul; one ensouled while
/// worn came into the item counter and leaves from the ensoul one, as Java's
/// remove reads the item as it stands then.
#[test]
fn an_item_ensouled_while_worn_leaves_from_the_ensoul_counter() {
    let (mut world, _rx) = worn_world();
    world
        .objects
        .get_component_mut::<Inventory>(&OID)
        .unwrap()
        .set_ensoul_options(SWORD, [1, 0], 0);
    settle(&mut world);
    assert_eq!(cp(&world), (2, 2, 0), "an ensoul alone moves nothing");

    items::handle_use_item(&mut world, 1, &use_item_body(SWORD));
    settle(&mut world);
    assert_eq!(cp(&world), (1, 2, -1));

    items::handle_use_item(&mut world, 1, &use_item_body(SWORD));
    settle(&mut world);
    assert_eq!(cp(&world), (2, 2, 0));
}

/// A blessed item counts as bless, ahead of its soul crystals; one blessed
/// while worn leaves from the bless counter, the ensoul drift's twin.
#[test]
fn a_blessed_item_counts_in_the_bless_counter() {
    let (mut world, _rx) = worn_world();
    let bless = |world: &World| {
        world
            .objects
            .get_component::<CombatPower>(&OID)
            .unwrap()
            .bless
    };
    {
        let inv = world.objects.get_component_mut::<Inventory>(&OID).unwrap();
        inv.set_blessed(SWORD, true);
        inv.set_ensoul_options(SWORD, [1, 0], 0);
    }
    settle(&mut world);
    assert_eq!((cp(&world), bless(&world)), ((2, 2, 0), 0), "moves nothing");

    items::handle_use_item(&mut world, 1, &use_item_body(SWORD));
    settle(&mut world);
    assert_eq!((cp(&world), bless(&world)), ((1, 2, 0), -1));

    items::handle_use_item(&mut world, 1, &use_item_body(SWORD));
    settle(&mut world);
    assert_eq!((cp(&world), bless(&world)), ((2, 2, 0), 0));
}

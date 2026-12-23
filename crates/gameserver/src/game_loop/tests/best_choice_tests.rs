//! Best Choice (10566) and its five missions (10575–10579), each by the
//! game's own way of doing what it teaches.

use super::ensoul_tests::ensoul_body;
use super::penny_missions_tests::page;
use super::premium_rates_tests::grant_premium;
use super::talking_island_tests::{PLAYER, complete, npc_here, ti_world};
use super::*;
use crate::game_loop::items::{attributes, augment, enchant, ensoul};
use crate::game_loop::quests;
use crate::model::components::commerce::{EnchantItemAttributeRequest, EnchantRequest};

const Q10566: &str = "Q10566_BestChoice";
const Q10575: &str = "Q10575_LetsGoFishing";
const Q10576: &str = "Q10576_GlitteringWeapons";
const Q10577: &str = "Q10577_TemperARustingBlade";
const Q10578: &str = "Q10578_TheSoulOfASword";
const Q10579: &str = "Q10579_ContainingTheAttributePower";

fn oid_of(world: &World, item: i32) -> i32 {
    world
        .objects
        .get_component::<Inventory>(&PLAYER)
        .and_then(|inv| inv.first_of_item(item))
        .unwrap()
        .object_id
}

/// A premium player of 95 with Best Choice begun, and the teacher of `npc`.
fn begun(npc: i32) -> (World, UnboundedReceiver<bytes::Bytes>, i32) {
    let (mut world, rx) = ti_world(95);
    grant_premium(&mut world, PLAYER);
    let herphah = npc_here(&mut world, 34362);
    talk(&mut world, herphah, Q10566);
    event(&mut world, herphah, Q10566, "34362-04.htm");
    let teacher = npc_here(&mut world, npc);
    (world, rx, teacher)
}

/// Premium alone begins it, and giving it up loses no mission done (F224).
#[test]
fn q10566_best_choice() {
    let (mut world, mut rx) = ti_world(95);
    let herphah = npc_here(&mut world, 34362);
    assert!(page(&mut world, &mut rx, herphah, Q10566).contains("Only Premium"));
    event(&mut world, herphah, Q10566, "34362-04.htm");
    assert_ne!(quest_cond(&world, PLAYER, Q10566), Some(1));
    grant_premium(&mut world, PLAYER);
    talk(&mut world, herphah, Q10566);
    drain(&mut rx);
    event(&mut world, herphah, Q10566, "34362-04.htm");
    assert!(any_html(&mut rx).contains("Alright. Complete the missions"));
    event(&mut world, herphah, Q10566, "34362-07.html");
    assert_eq!(item_count(&world, PLAYER, 48250), 0, "F224");

    for quest in [Q10575, Q10576, Q10577, Q10578] {
        complete(&mut world, quest);
    }
    assert!(page(&mut world, &mut rx, herphah, Q10566).contains("tell you again"));
    quests::handle_request_quest_abort(&mut world, 1, &10566i32.to_le_bytes());
    talk(&mut world, herphah, Q10566);
    event(&mut world, herphah, Q10566, "34362-04.htm");
    complete(&mut world, Q10579);
    for _ in 0..2 {
        assert!(page(&mut world, &mut rx, herphah, Q10566).contains("Five certificates"));
    }
    event(&mut world, herphah, Q10566, "34362-07.html");
    assert!(quest_completed(&world, PLAYER, Q10566));
    assert_eq!(
        (
            item_count(&world, PLAYER, 48250),
            item_count(&world, PLAYER, 48172)
        ),
        (1, 0)
    );
}

/// The practice rod and bait in hand on a shore, and one cast that lands.
fn cast_until_caught(world: &mut World) {
    use crate::data::zone_data::ZoneKind;
    for item in [46738, 46737] {
        let oid = oid_of(world, item);
        items::handle_use_item(world, 1, &use_item_body(oid));
    }
    let stood = game_loop::space::position::pos_of(world, PLAYER).unwrap();
    game_loop::space::position::set_position(world, PLAYER, (100, 200, 0));
    insert_zone(world, ZoneKind::Fishing, 0, 160, 0, 1000);
    insert_zone(world, ZoneKind::Water, 160, 1000, 0, 1000);
    let fish = item_count(world, PLAYER, 46736);
    game_loop::activities::fishing::request_auto_fish(world, PLAYER, true);
    world.force_rolls([0; 8]);
    advance_world(world, 1100);
    world.clear_forced_rolls();
    assert_eq!(
        item_count(world, PLAYER, 46736),
        fish + 1,
        "a practice fish"
    );
    game_loop::activities::fishing::request_auto_fish(world, PLAYER, false);
    game_loop::space::position::set_position(world, PLAYER, stood);
    // The rod taken off takes the bait with it.
    let rod = oid_of(world, 46738);
    items::handle_use_item(world, 1, &use_item_body(rod));
    let inv = world.objects.get_component::<Inventory>(&PLAYER).unwrap();
    assert_eq!(
        inv.paperdoll_item_id(crate::model::inventory::PaperdollSlot::LHand),
        0
    );
}

/// The practice bait and rod, and five catches.
#[test]
fn q10575_lets_go_fishing() {
    let (mut world, mut rx) = ti_world(95);
    let santiago = npc_here(&mut world, 34138);
    assert!(page(&mut world, &mut rx, santiago, Q10575).contains("Best Choice"));
    let (mut world, mut rx, santiago) = begun(34138);
    talk(&mut world, santiago, Q10575);
    event(&mut world, santiago, Q10575, "34138-02.htm");
    assert!(page(&mut world, &mut rx, santiago, Q10575).contains("34138-03.html"));
    event(&mut world, santiago, Q10575, "34138-05.html");
    event(&mut world, santiago, Q10575, "34138-05.html");
    assert_eq!(
        (
            item_count(&world, PLAYER, 46737),
            item_count(&world, PLAYER, 46738)
        ),
        (50, 1),
        "once"
    );
    for _ in 0..4 {
        quests::notify_fishing(&mut world, PLAYER, true);
        quests::notify_fishing(&mut world, PLAYER, false);
    }
    event(&mut world, santiago, Q10575, "34138-07.html");
    assert_eq!(quest_cond(&world, PLAYER, Q10575), Some(2));
    cast_until_caught(&mut world);
    assert_eq!(quest_cond(&world, PLAYER, Q10575), Some(3));
    event(&mut world, santiago, Q10575, "34138-07.html");
    assert!(quest_completed(&world, PLAYER, Q10575));
    assert_eq!(
        (
            item_count(&world, PLAYER, 48173),
            item_count(&world, PLAYER, 46737)
        ),
        (1, 0)
    );
    assert_eq!(item_count(&world, PLAYER, 46739), 1);
}

/// One practice scroll on the practice sword, as the window sends it.
fn scroll(world: &mut World, lands: bool) {
    let (sword, scroll) = (oid_of(world, 48170), oid_of(world, 48171));
    let tick = world.tick;
    world.objects.add_components(
        &PLAYER,
        EnchantRequest {
            scroll_oid: scroll,
            item_oid: sword,
            support_oid: 0,
            processing: false,
            stamped_tick: Some(tick),
        },
    );
    world.tick += 30;
    world.force_rolls([if lands { 0 } else { 99 }; 4]);
    let mut body = sword.to_le_bytes().to_vec();
    body.extend_from_slice(&0i32.to_le_bytes());
    enchant::handle_enchant(world, 1, &body);
    world.clear_forced_rolls();
}

#[test]
fn q10576_seven_scrolls_or_three() {
    for breaks in [false, true] {
        let (mut world, mut rx, rupio) = begun(30471);
        talk(&mut world, rupio, Q10576);
        event(&mut world, rupio, Q10576, "30471-03.htm");
        assert!(page(&mut world, &mut rx, rupio, Q10576).contains("30471-04.html"));
        event(&mut world, rupio, Q10576, "30471-06.html");
        assert_eq!(
            (
                item_count(&world, PLAYER, 48170),
                item_count(&world, PLAYER, 48171)
            ),
            (1, 7)
        );
        event(&mut world, rupio, Q10576, "30471-08.html");
        assert_eq!(
            quest_cond(&world, PLAYER, Q10576),
            Some(2),
            "nothing is broken yet"
        );
        for _ in 0..6 {
            scroll(&mut world, true);
        }
        assert_eq!(quest_cond(&world, PLAYER, Q10576), Some(2));
        if breaks {
            // The practice scroll's own bonus makes every one land, so take
            // the sword away as a failure would.
            let sword = oid_of(&world, 48170);
            inventory::remove_inventory_item_change(&mut world, PLAYER, sword, 1);
            event(&mut world, rupio, Q10576, "30471-08.html");
            assert_eq!(quest_cond(&world, PLAYER, Q10576), Some(3));
            assert_eq!(
                (
                    item_count(&world, PLAYER, 48170),
                    item_count(&world, PLAYER, 48171)
                ),
                (1, 3)
            );
            scroll(&mut world, true);
            scroll(&mut world, true);
            event(&mut world, rupio, Q10576, "30471-10.html");
            assert_eq!(quest_cond(&world, PLAYER, Q10576), Some(3), "F224");
        }
        scroll(&mut world, true);
        assert_eq!(quest_cond(&world, PLAYER, Q10576), Some(4));
        event(&mut world, rupio, Q10576, "30471-10.html");
        assert!(quest_completed(&world, PLAYER, Q10576));
        assert_eq!(
            (
                item_count(&world, PLAYER, 48174),
                item_count(&world, PLAYER, 48170)
            ),
            (1, 0)
        );
    }
}

#[test]
fn q10577_the_practice_weapon_augmented() {
    let (mut world, mut rx, flutter) = begun(30677);
    talk(&mut world, flutter, Q10577);
    event(&mut world, flutter, Q10577, "30677-03.htm");
    assert!(page(&mut world, &mut rx, flutter, Q10577).contains("30677-04.html"));
    event(&mut world, flutter, Q10577, "30677-06.html");
    event(&mut world, flutter, Q10577, "30677-08.html");
    assert_eq!(quest_cond(&world, PLAYER, Q10577), Some(2), "F224");
    let mut body = Vec::new();
    for item in [36717, 36718, 36719] {
        body.extend_from_slice(&oid_of(&world, item).to_le_bytes());
    }
    body.extend_from_slice(&20i64.to_le_bytes());
    augment::handle_refine(&mut world, 1, &body);
    assert_eq!(quest_cond(&world, PLAYER, Q10577), Some(3));
    event(&mut world, flutter, Q10577, "30677-08.html");
    assert!(quest_completed(&world, PLAYER, Q10577));
    assert_eq!(
        (
            item_count(&world, PLAYER, 48175),
            item_count(&world, PLAYER, 36717)
        ),
        (1, 0)
    );
}

#[test]
fn q10578_the_practice_soul_crystal() {
    let (mut world, _rx, vincenz) = begun(31316);
    talk(&mut world, vincenz, Q10578);
    event(&mut world, vincenz, Q10578, "31316-03.htm");
    event(&mut world, vincenz, Q10578, "31316-06.html");
    event(&mut world, vincenz, Q10578, "31316-06.html");
    event(&mut world, vincenz, Q10578, "31316-08.html");
    assert_eq!(quest_cond(&world, PLAYER, Q10578), Some(2), "F224");
    assert_eq!(
        (
            item_count(&world, PLAYER, 46526),
            item_count(&world, PLAYER, 36722)
        ),
        (1, 10)
    );
    let crystal = oid_of(&world, 46526);
    let body = ensoul_body(oid_of(&world, 46629), &[(1, 1, crystal, 666)]);
    ensoul::handle_request_item_ensoul(&mut world, 1, &body);
    assert_eq!(quest_cond(&world, PLAYER, Q10578), Some(3));
    event(&mut world, vincenz, Q10578, "31316-06.html");
    event(&mut world, vincenz, Q10578, "31316-08.html");
    assert!(quest_completed(&world, PLAYER, Q10578));
    assert_eq!(
        (
            item_count(&world, PLAYER, 48176),
            item_count(&world, PLAYER, 46629)
        ),
        (1, 0)
    );
}

/// Every stone may fail; Ferris has more (F224).
#[test]
fn q10579_the_practice_stones() {
    let (mut world, mut rx, ferris) = begun(30847);
    talk(&mut world, ferris, Q10579);
    event(&mut world, ferris, Q10579, "30847-03.htm");
    event(&mut world, ferris, Q10579, "30847-fire.html");
    assert_eq!(quest_cond(&world, PLAYER, Q10579), Some(1), "F224");
    event(&mut world, ferris, Q10579, "30847-08.html");
    event(&mut world, ferris, Q10579, "30847-dark.html");
    event(&mut world, ferris, Q10579, "30847-dark.html");
    assert_eq!(
        (
            item_count(&world, PLAYER, 48168),
            item_count(&world, PLAYER, 48169)
        ),
        (1, 3)
    );
    let stones = |world: &mut World, count: i64, roll: i32| {
        let stone_oid = oid_of(world, 48169);
        world.objects.add_components(
            &PLAYER,
            EnchantItemAttributeRequest {
                stone_oid,
                processing: false,
            },
        );
        let mut body = oid_of(world, 48168).to_le_bytes().to_vec();
        body.extend_from_slice(&count.to_le_bytes());
        world.force_rolls([roll; 4]);
        attributes::handle_enchant_item_attribute(world, 1, &body);
        world.clear_forced_rolls();
    };
    stones(&mut world, 3, 99);
    assert_eq!(
        (
            item_count(&world, PLAYER, 48169),
            quest_cond(&world, PLAYER, Q10579)
        ),
        (0, Some(3))
    );
    assert!(page(&mut world, &mut rx, ferris, Q10579).contains("attribute practice again"));
    assert_eq!(item_count(&world, PLAYER, 48169), 3);
    stones(&mut world, 1, 0);
    assert_eq!(quest_cond(&world, PLAYER, Q10579), Some(4));
    event(&mut world, ferris, Q10579, "30847-10.html");
    assert!(quest_completed(&world, PLAYER, Q10579));
    assert_eq!(
        (
            item_count(&world, PLAYER, 48177),
            item_count(&world, PLAYER, 48168)
        ),
        (1, 0)
    );
}

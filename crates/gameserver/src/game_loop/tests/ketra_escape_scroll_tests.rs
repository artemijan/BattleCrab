//! Scroll of Escape: Ketra Orc Outpost (37035) and the four scrolls from the
//! same pack that, like it, list a `Teleport` skill but no `handler`. Java's
//! `UseItem` finds no handler for them and does nothing (J, fixed).

use super::*;
use crate::data::item_data::kinds::{ActionType, ItemHandler};
use crate::game_loop::space::position;

const PLAYER: i32 = 7701;
/// Town of Goddard, where the scroll pack's buyer stands.
const GODDARD: (i32, i32, i32) = (147491, -56633, -2776);
const KETRA_SCROLL: i32 = 37035;
const SCROLL_OID: i32 = 990_301;
/// Skill 9976's `Teleport`.
const KETRA: (i32, i32) = (146718, -67185);

fn count(world: &World, item_id: i32) -> i64 {
    world
        .objects
        .get_component::<Inventory>(&PLAYER)
        .map_or(0, |i| i.count_of(item_id))
}

/// The handler-less scrolls whose skill teleports get `ItemSkills` and
/// `SKILL_REDUCE`; the two whose skill carries no effect (37033 Wall of Argos,
/// 37038 Plains of the Lizardmen) stay as the datapack has them.
#[test]
fn the_handlerless_escape_scrolls_get_item_skills() {
    let items = &dist::game_data().item_data;
    for id in [37035, 37036, 37037, 37039, 37040] {
        let t = items.get(id).unwrap();
        assert_eq!(t.handler, ItemHandler::ItemSkills, "{id}");
        assert_eq!(t.default_action, ActionType::SkillReduce, "{id}");
    }
    for id in [37033, 37038] {
        assert_eq!(items.get(id).unwrap().handler, ItemHandler::None, "{id}");
    }
}

/// Used from the bag, the scroll casts and lands at the Ketra Orc Outpost,
/// spending one scroll, not a second as a reagent.
#[test]
fn the_ketra_scroll_takes_you_to_the_outpost() {
    let (mut world, ..) = quest_test_world();
    world.data = dist::game_data_owned();
    // `teleToLocation(loc, true)`'s scatter, pinned off.
    world.cfg.character.offset_on_teleport_enabled = false;
    let mut rx = ingame_player(&mut world, 1, PLAYER, GODDARD.0, GODDARD.1, GODDARD.2);
    give_item(&mut world, PLAYER, SCROLL_OID, KETRA_SCROLL, 2);
    drain(&mut rx);

    items::handle_use_item(&mut world, 1, &use_item_body(SCROLL_OID));
    assert!(
        world
            .objects
            .has_component::<crate::model::components::combat::Casting>(&PLAYER),
        "the scroll casts its skill"
    );
    assert_eq!(count(&world, KETRA_SCROLL), 1, "one scroll spent");

    advance_ticks(&mut world, 40);
    let (x, y, _) = position::pos_of(&world, PLAYER).unwrap();
    assert_eq!((x, y), KETRA, "landed at the outpost");
    assert_eq!(count(&world, KETRA_SCROLL), 1, "and no second one");
}

//! Scroll of Escape: Ketra Orc Outpost (37035) and the four scrolls from the
//! same pack that, like it, list a `Teleport` skill but no `handler`. Java's
//! `UseItem` finds no handler for them and does nothing (J, fixed).

use super::*;
use crate::game_loop::space::position;
use data::item_data::kinds::{ActionType, ItemHandler, ItemKind};
use data::item_data::template::ItemTemplate;
use data::model::skill::effects::SkillEffect;

const PLAYER: i32 = 7701;
/// Town of Goddard, where the scroll pack's buyer stands.
const GODDARD: (i32, i32, i32) = (147_491, -56633, -2776);
const KETRA_SCROLL: i32 = 37035;
const SCROLL_OID: i32 = 990_301;
/// Skill 9976's `Teleport`.
const KETRA: (i32, i32) = (146_718, -67185);

/// J, fixed: an etc item with skills but no handler and no default action gets
/// `ItemSkills` and `SKILL_REDUCE` when every one of its skills teleports.
/// Anything else stays as the datapack has it.
#[test]
fn a_handlerless_teleport_item_gets_item_skills() {
    const TELEPORTS: (i32, i32) = (9771, 1);
    const INERT: (i32, i32) = (9772, 1);
    const UNKNOWN: (i32, i32) = (9773, 1);
    let mut skills = data::SkillData::empty();
    let teleport = SkillEffect::Teleport { x: 1, y: 2, z: 3 };
    for ((id, level), effects) in [(TELEPORTS, vec![teleport]), (INERT, Vec::new())] {
        skills.insert_for_test(Skill {
            id,
            level,
            effects,
            ..Default::default()
        });
    }
    let scroll = |item_skills: &[(i32, i32)]| ItemTemplate {
        item_id: 1,
        kind: ItemKind::Etc,
        item_skills: item_skills.to_vec(),
        ..ItemTemplate::for_test()
    };
    let fixed = (ItemHandler::ItemSkills, ActionType::SkillReduce);
    let untouched = (ItemHandler::None, ActionType::None);
    let rows = [
        ("teleports", scroll(&[TELEPORTS]), fixed),
        ("no effect", scroll(&[INERT]), untouched),
        ("one of the two", scroll(&[TELEPORTS, INERT]), untouched),
        ("not a skill", scroll(&[UNKNOWN]), untouched),
        ("no skill", scroll(&[]), untouched),
        (
            "an action of its own",
            ItemTemplate {
                default_action: ActionType::Capsule,
                ..scroll(&[TELEPORTS])
            },
            (ItemHandler::None, ActionType::Capsule),
        ),
        (
            "a handler of its own",
            ItemTemplate {
                handler: ItemHandler::ExtractableItems,
                ..scroll(&[TELEPORTS])
            },
            (ItemHandler::ExtractableItems, ActionType::None),
        ),
        (
            "a weapon",
            ItemTemplate {
                kind: ItemKind::Weapon,
                ..scroll(&[TELEPORTS])
            },
            untouched,
        ),
    ];
    for (what, template, want) in rows {
        let mut items = data::item_data::ItemData::from_templates(vec![template]);
        items.fix_item_skill_actions(&skills);
        let t = items.get(1).unwrap();
        assert_eq!((t.handler, t.default_action), want, "{what}");
    }
}

/// `reader` uses one of their two escape scrolls and lands: one is spent, not a
/// second as a reagent.
#[track_caller]
pub(super) fn read_escape_scroll(world: &mut World, reader: i32, scroll_oid: i32) {
    let (scroll, _) = world.bag(reader).item_by_object_id(scroll_oid).unwrap();
    let left = |world: &World| item_count(world, reader, scroll);
    assert_eq!(left(world), 2);
    use_item(world, scroll_oid);
    assert!(
        world
            .objects
            .has_component::<data::model::components::combat::Casting>(&reader),
        "the scroll casts its skill"
    );
    assert_eq!(left(world), 1, "one scroll spent");

    advance_ticks(world, 40);
    assert_eq!(left(world), 1, "and no second one");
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

    read_escape_scroll(&mut world, PLAYER, SCROLL_OID);
    let (x, y, _) = position::pos_of(&world, PLAYER).unwrap();
    assert_eq!((x, y), KETRA, "landed at the outpost");
}

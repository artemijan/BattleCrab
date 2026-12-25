//! `Hide` and `Detection`, from the Essence branch.
//!
//! Hide (922) makes a player invisible while its `HIDE` buff is up and shakes
//! off whoever had them targeted; Detection (933) strips `HIDE` off a hidden
//! player outside the caster's party, clan and alliance.

use super::*;
use crate::model::components::combat::TargetRef;
use crate::model::skill::effects::SkillEffect;

const PLAYER: i32 = 3001;
const OTHER: i32 = 3002;
const MOB: i32 = NPC_OID;

fn world() -> World {
    let (mut world, ..) = cast_test_world();
    let skills = dist::skills();
    for id in [922, 933] {
        world
            .data
            .skill_data
            .insert_for_test(skills.get(id, 1).unwrap().clone());
    }
    let _ = ingame_caster(&mut world, 1, PLAYER, 0, 0);
    let _ = ingame_caster(&mut world, 2, OTHER, 50, 0);
    world
}

fn hidden(world: &World, oid: i32) -> bool {
    world
        .objects
        .get_component::<crate::model::components::player::AdminFlags>(&oid)
        .is_some_and(|f| f.hidden)
}

/// Hide: invisible while it is up; a player targeting the hider loses the
/// selection and a monster hating them forgets. Visible again at the end.
#[test]
fn hide_makes_the_player_invisible_and_shakes_off_watchers() {
    let mut world = world();
    add_test_npc(&mut world, MOB, 20001, "Monster", 5, 50, 0, 0);
    world
        .objects
        .add_components(&OTHER, TargetRef(Some(PLAYER)));
    world
        .objects
        .get_component_mut::<crate::model::npc::AggroList>(&MOB)
        .unwrap()
        .0
        .insert(
            PLAYER,
            crate::model::npc::AggroInfo {
                hate: 100.0,
                damage: 0.0,
            },
        );
    // …and has turned on them: its AI target is what `Hide` looks for.
    world
        .objects
        .get_component_mut::<crate::model::npc::NpcAi>(&MOB)
        .unwrap()
        .target = PLAYER;
    assert!(
        skill_by_id(&world, 922, 1)
            .unwrap()
            .effects
            .iter()
            .any(|e| matches!(e, SkillEffect::Hide))
    );

    land(&mut world, PLAYER, PLAYER, 922);
    assert!(hidden(&world, PLAYER));
    assert_eq!(
        world
            .objects
            .get_component::<TargetRef>(&OTHER)
            .and_then(|t| t.0),
        None
    );
    assert!(
        world
            .objects
            .get_component::<crate::model::npc::AggroList>(&MOB)
            .unwrap()
            .0
            .is_empty()
    );

    effects::handle_buff_expire(&mut world, PLAYER, 922);
    assert!(!hidden(&world, PLAYER));
}

/// Detection strips `HIDE` off a hidden stranger, not off a clanmate.
#[test]
fn detection_reveals_a_hidden_stranger_only() {
    let mut world = world();
    assert!(matches!(
        skill_by_id(&world, 933, 1).unwrap().effects.as_slice(),
        [SkillEffect::Detection]
    ));
    land(&mut world, OTHER, OTHER, 922);
    assert!(hidden(&world, OTHER));

    for oid in [PLAYER, OTHER] {
        world
            .objects
            .get_component_mut::<crate::model::Player>(&oid)
            .unwrap()
            .clan_id = 7;
    }
    land(&mut world, PLAYER, OTHER, 933);
    assert!(hidden(&world, OTHER));

    world
        .objects
        .get_component_mut::<crate::model::Player>(&OTHER)
        .unwrap()
        .clan_id = 8;
    land(&mut world, PLAYER, OTHER, 933);
    assert!(!hidden(&world, OTHER));
    assert!(!crate::game_loop::skills::abnormal::has_buff(
        &world, OTHER, 922
    ));
}

/// Hide carries `<removedOnAnyActionExceptMove>`: `Creature.doAutoAttack`'s
/// `stopEffectsOnAction` drops it the moment the hider swings, and the hider
/// is visible again.
#[test]
fn a_swing_breaks_hide() {
    let mut world = world();
    assert!(
        skill_by_id(&world, 922, 1)
            .unwrap()
            .removed_on_any_action_except_move,
        "the tag is parsed"
    );
    add_test_npc(&mut world, MOB, 20001, "Monster", 5, 30, 0, 0);
    land(&mut world, PLAYER, PLAYER, 922);
    assert!(hidden(&world, PLAYER));
    // The miss roll (999 misses), so nothing else needs pinning.
    world.force_rolls([999]);
    crate::game_loop::combat::do_auto_attack(&mut world, PLAYER, MOB);
    world.clear_forced_rolls();
    assert!(!crate::game_loop::skills::abnormal::has_buff(
        &world, PLAYER, 922
    ));
    assert!(!hidden(&world, PLAYER));
}

/// `SkillCaster.startCasting` calls `stopEffectsOnAction` only when the skill
/// is not `isWithoutAction`.
#[test]
fn starting_a_cast_breaks_hide() {
    let mut world = world();
    land(&mut world, PLAYER, PLAYER, 922);
    assert!(hidden(&world, PLAYER));
    set_target(&mut world, 1, PLAYER, Some(OTHER));
    handle_request_magic_skill_use(&mut world, 1, &magic_skill_use_body(1015, false));
    assert!(
        world
            .objects
            .has_component::<crate::model::components::combat::Casting>(&PLAYER),
        "the heal started"
    );
    assert!(!crate::game_loop::skills::abnormal::has_buff(
        &world, PLAYER, 922
    ));
}

//! `Action` on NPCs and summons: `NpcClick`, `NpcShiftClick`, the instance
//! classes' own `onAction`, `PetClick`, `SummonClick` and `SummonShiftClick`.

use super::*;
use crate::model::PlayerIntent;
use crate::model::components::combat::{Intent, LockedTarget};
use crate::model::components::player::NotMoveUntil;
use crate::model::components::summons::{PetOf, ServitorOf};
use crate::network::server_packets::sm_ids;

const ME: i32 = 3101;
const OTHER: i32 = 3102;
const SUMMON: i32 = NPC_OID + 50;

fn click(world: &mut World, target: i32) {
    handle_action(world, 1, &action_body(target, 0));
}

fn shift_click(world: &mut World, target: i32) {
    handle_action(world, 1, &action_body(target, 1));
}

fn target_of(world: &World) -> Option<i32> {
    world.objects.get_component::<TargetRef>(&ME).unwrap().0
}

fn intent(world: &World) -> Option<PlayerIntent> {
    world.objects.get_component::<Intent>(&ME).map(|i| i.0)
}

fn count(pkts: &[Vec<u8>], opcode: u8) -> usize {
    pkts.iter().filter(|p| p[0] == opcode).count()
}

fn servitor_of(owner: i32) -> ServitorOf {
    ServitorOf {
        owner_object_id: owner,
        reference_skill: 0,
        expires_at_tick: u64::MAX,
        life_time_secs: 0,
        life_remaining_ms: 0,
        following: true,
        defending: false,
        consume_item_id: 0,
        consume_item_count: 0,
        next_consume_tick: u64::MAX,
    }
}

/// A summon of `owner` standing at `x`; a pet when `pet` is set.
fn add_summon(world: &mut World, owner: i32, x: i32, pet: bool) {
    add_test_npc(
        world,
        SUMMON,
        12077,
        if pet { "Pet" } else { "Servitor" },
        20,
        x,
        0,
        0,
    );
    world.objects.add_components(&SUMMON, servitor_of(owner));
    if pet {
        world.objects.add_components(
            &SUMMON,
            PetOf {
                collar_object_id: 0,
                fed: 0,
                max_fed: 0,
                level: 20,
                exp: 0,
                sp: 0,
                exp_before_death: 0,
            },
        );
    }
}

/// `Npc.canTarget` refuses a taunted player's click on another NPC, GM or
/// not; `NpcShiftClick` has no such check, so a GM's shift-click still
/// selects.
#[test]
fn a_taunted_player_cannot_click_another_npc() {
    let (mut world, ..) = admin_world();
    add_test_npc(&mut world, NPC_OID, 30001, "Folk", 5, 100, 0, 0);
    let mut rx = ingame_player_access(&mut world, 1, ME, 100);
    world.objects.add_components(&ME, LockedTarget(9999));
    drain(&mut rx);
    click(&mut world, NPC_OID);
    let pkts = drain(&mut rx);
    assert!(has_sm(&pkts, sm_ids::FAILED_TO_CHANGE_ENMITY));
    assert_eq!(count(&pkts, server_packets::opcodes::ACTION_FAIL), 2);
    assert_eq!(target_of(&world), None);

    shift_click(&mut world, NPC_OID);
    assert_eq!(target_of(&world), Some(NPC_OID));
}

/// A template marked `targetable="false"` is refused by the `Action` packet
/// itself, except to a GM.
#[test]
fn an_untargetable_template_is_refused_except_to_a_gm() {
    let (mut world, ..) = admin_world();
    let mut t = crate::data::npc_data::default_template(30001);
    t.type_name = "Folk".into();
    t.targetable = false;
    world.data.npc_data.insert_for_test(t);
    add_test_npc(&mut world, NPC_OID, 30001, "Folk", 5, 100, 0, 0);
    let _rx = ingame_player_access(&mut world, 1, ME, 0);
    click(&mut world, NPC_OID);
    assert_eq!(target_of(&world), None);

    let (mut world, ..) = admin_world();
    let mut t = crate::data::npc_data::default_template(30001);
    t.type_name = "Folk".into();
    t.targetable = false;
    world.data.npc_data.insert_for_test(t);
    add_test_npc(&mut world, NPC_OID, 30001, "Folk", 5, 100, 0, 0);
    let _rx = ingame_player_access(&mut world, 1, ME, 100);
    click(&mut world, NPC_OID);
    assert_eq!(target_of(&world), Some(NPC_OID));
}

/// The second click on a monster attacks it, but not its corpse.
#[test]
fn a_dead_monster_is_not_attacked() {
    let (mut world, ..) = test_world();
    add_test_npc(&mut world, NPC_OID, 30001, "Monster", 5, 100, 0, 0);
    let _rx = ingame_player(&mut world, 1, ME, 0, 0, 0);
    click(&mut world, NPC_OID);
    world
        .objects
        .get_component_mut::<Vitals>(&NPC_OID)
        .unwrap()
        .dead = true;
    click(&mut world, NPC_OID);
    assert_eq!(intent(&world), None);

    world
        .objects
        .get_component_mut::<Vitals>(&NPC_OID)
        .unwrap()
        .dead = false;
    click(&mut world, NPC_OID);
    assert_eq!(
        intent(&world),
        Some(PlayerIntent::Attack {
            target_object_id: NPC_OID
        })
    );
}

/// With `NpcTalkBlockingTime`, a talk pins a non-GM in place: the next
/// `MoveToLocation` is refused until the time passes.
#[test]
fn a_talk_pins_the_player_while_npc_talk_blocking_time_runs() {
    let (mut world, ..) = test_world();
    world.cfg.character.player_movement_block_time_ms = 3000;
    add_test_npc(&mut world, NPC_OID, 30001, "Folk", 5, 100, 0, 0);
    let mut rx = ingame_player(&mut world, 1, ME, 0, 0, 0);
    click(&mut world, NPC_OID);
    click(&mut world, NPC_OID);
    assert!(world.objects.has_component::<NotMoveUntil>(&ME));
    drain(&mut rx);

    handle_move_to_location(&mut world, 1, &move_body((500, 0, 0), (0, 0, 0), 1));
    assert!(has_sm(
        &drain(&mut rx),
        sm_ids::YOU_CANNOT_MOVE_WHILE_SPEAKING_TO_AN_NPC_ONE_MOMENT_PLEASE
    ));
    assert!(
        !world
            .objects
            .has_component::<crate::model::components::space::Movement>(&ME)
    );

    advance_ticks(&mut world, 31);
    handle_move_to_location(&mut world, 1, &move_body((500, 0, 0), (0, 0, 0), 1));
    assert!(
        !has_sm(
            &drain(&mut rx),
            sm_ids::YOU_CANNOT_MOVE_WHILE_SPEAKING_TO_AN_NPC_ONE_MOMENT_PLEASE
        ),
        "free to go once it passes"
    );
}

/// A defender at peace is selected and walked to, never talked to.
#[test]
fn a_peaceful_defender_is_never_talked_to() {
    let (mut world, ..) = test_world();
    add_test_npc(&mut world, NPC_OID, 35001, "Defender", 40, 100, 0, 0);
    let mut rx = ingame_player(&mut world, 1, ME, 0, 0, 0);
    click(&mut world, NPC_OID);
    click(&mut world, NPC_OID);
    assert_eq!(target_of(&world), Some(NPC_OID));
    assert_eq!(
        count(&drain(&mut rx), server_packets::opcodes::NPC_HTML_MESSAGE),
        0
    );
    assert_eq!(intent(&world), None);
}

/// A guard attacks back whoever is on its aggro list; anyone else talks.
#[test]
fn a_guard_is_attacked_by_whoever_it_hates() {
    let (mut world, ..) = test_world();
    add_test_npc(&mut world, NPC_OID, 39001, "Guard", 40, 100, 0, 0);
    let mut rx = ingame_player(&mut world, 1, ME, 0, 0, 0);
    click(&mut world, NPC_OID);
    drain(&mut rx);
    click(&mut world, NPC_OID);
    assert_eq!(
        count(&drain(&mut rx), server_packets::opcodes::NPC_HTML_MESSAGE),
        1
    );
    assert!(
        world
            .objects
            .has_component::<crate::model::components::player::LastFolkNpc>(&ME)
    );

    let mut aggro = crate::model::npc::AggroList::default();
    aggro.0.insert(ME, Default::default());
    world.objects.add_components(&NPC_OID, aggro);
    click(&mut world, NPC_OID);
    assert_eq!(
        intent(&world),
        Some(PlayerIntent::Attack {
            target_object_id: NPC_OID
        })
    );
}

/// Terrain objects and effect points answer every click with a bare
/// `ActionFailed`; a siege flag's select answers nothing at all.
#[test]
fn the_classes_that_override_on_action() {
    let (mut world, ..) = test_world();
    add_test_npc(&mut world, NPC_OID, 30001, "EffectPoint", 5, 100, 0, 0);
    add_test_npc(&mut world, NPC_OID + 1, 30002, "SiegeFlag", 5, 100, 0, 0);
    let mut rx = ingame_player(&mut world, 1, ME, 0, 0, 0);
    drain(&mut rx);
    click(&mut world, NPC_OID);
    assert_eq!(target_of(&world), None);
    assert_eq!(
        count(&drain(&mut rx), server_packets::opcodes::ACTION_FAIL),
        1
    );

    click(&mut world, NPC_OID + 1);
    assert_eq!(target_of(&world), Some(NPC_OID + 1));
    assert_eq!(
        count(&drain(&mut rx), server_packets::opcodes::ACTION_FAIL),
        0
    );
}

/// The owner's second click on a pet within 150 opens its status window
/// (summon type 2) and stamps `updateNotMoveUntil`.
#[test]
fn the_owner_opens_the_pet_status_window() {
    let (mut world, ..) = test_world();
    let mut rx = ingame_player(&mut world, 1, ME, 0, 0, 0);
    add_summon(&mut world, ME, 100, true);
    click(&mut world, SUMMON);
    drain(&mut rx);
    click(&mut world, SUMMON);
    let pkts = drain(&mut rx);
    let show = pkts
        .iter()
        .find(|p| p[0] == server_packets::opcodes::PET_STATUS_SHOW)
        .expect("PetStatusShow");
    assert_eq!(i32::from_le_bytes(show[1..5].try_into().unwrap()), 2);
    assert_eq!(i32::from_le_bytes(show[5..9].try_into().unwrap()), SUMMON);
    assert!(world.objects.has_component::<NotMoveUntil>(&ME));
    assert_eq!(intent(&world), None);
}

/// Beyond 150 the owner walks over first.
#[test]
fn a_far_pet_is_walked_to() {
    let (mut world, ..) = test_world();
    let _rx = ingame_player(&mut world, 1, ME, 0, 0, 0);
    add_summon(&mut world, ME, 400, true);
    click(&mut world, SUMMON);
    click(&mut world, SUMMON);
    assert_eq!(
        intent(&world),
        Some(PlayerIntent::Interact {
            target_object_id: SUMMON
        })
    );
}

/// The owner clicking a selected servitor opens its status window (summon
/// type 1), with `SummonClick`'s own `ActionFailed` before the terminator.
#[test]
fn the_owner_opens_the_servitor_status_window() {
    let (mut world, ..) = test_world();
    let mut rx = ingame_player(&mut world, 1, ME, 0, 0, 0);
    add_summon(&mut world, ME, 100, false);
    click(&mut world, SUMMON);
    drain(&mut rx);
    click(&mut world, SUMMON);
    let pkts = drain(&mut rx);
    let show = pkts
        .iter()
        .find(|p| p[0] == server_packets::opcodes::PET_STATUS_SHOW)
        .expect("PetStatusShow");
    assert_eq!(i32::from_le_bytes(show[1..5].try_into().unwrap()), 1);
    assert_eq!(count(&pkts, server_packets::opcodes::ACTION_FAIL), 2);
}

/// A stranger's second click follows a peaceful servitor, and attacks a
/// chaotic player's pet (a summon is as auto-attackable as its owner).
#[test]
fn a_stranger_follows_a_servitor_and_attacks_a_chaotic_pet() {
    let (mut world, ..) = test_world();
    let _rx = ingame_player(&mut world, 1, ME, 0, 0, 0);
    let _other = ingame_player(&mut world, 2, OTHER, 0, 0, 0);
    add_summon(&mut world, OTHER, 100, false);
    click(&mut world, SUMMON);
    click(&mut world, SUMMON);
    assert!(matches!(
        intent(&world),
        Some(PlayerIntent::Follow {
            target_object_id: SUMMON,
            ..
        })
    ));

    let (mut world, ..) = test_world();
    let _rx = ingame_player(&mut world, 1, ME, 0, 0, 0);
    let _other = ingame_player(&mut world, 2, OTHER, 0, 0, 0);
    add_summon(&mut world, OTHER, 100, true);
    world
        .objects
        .get_component_mut::<Player>(&OTHER)
        .unwrap()
        .reputation = -100;
    click(&mut world, SUMMON);
    click(&mut world, SUMMON);
    assert_eq!(
        intent(&world),
        Some(PlayerIntent::Attack {
            target_object_id: SUMMON
        })
    );
}

/// A GM's shift-click on a summon runs `//summon_info`; anyone else's only
/// selects, and never gets the `AltGameViewNpc` view (a summon is no `Npc`).
#[test]
fn a_shift_click_on_a_summon() {
    let (mut world, ..) = admin_world();
    let mut rx = ingame_player_access(&mut world, 1, ME, 100);
    add_summon(&mut world, ME, 100, false);
    drain(&mut rx);
    shift_click(&mut world, SUMMON);
    assert_eq!(target_of(&world), Some(SUMMON));
    assert_eq!(
        count(&drain(&mut rx), server_packets::opcodes::NPC_HTML_MESSAGE),
        1
    );

    let (mut world, ..) = test_world();
    world.cfg.npc.alt_game_view_npc = true;
    let mut rx = ingame_player(&mut world, 1, ME, 0, 0, 0);
    add_summon(&mut world, OTHER, 100, false);
    shift_click(&mut world, SUMMON);
    shift_click(&mut world, SUMMON);
    assert_eq!(target_of(&world), Some(SUMMON));
    assert_eq!(intent(&world), None);
    assert_eq!(
        count(&drain(&mut rx), server_packets::opcodes::NPC_HTML_MESSAGE),
        0
    );
}

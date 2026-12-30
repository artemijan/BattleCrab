//! Round 10's click handlers and user actions: the clan-hall door confirm,
//! the throne `ChairSit`, the artefact click and the alike-dead NPC click.

use super::*;
use data::door_data::DoorOpenMethod;

const PLAYER: i32 = 3001;

fn click(world: &mut World, oid: i32) {
    handle_action(world, 1, &action_body(oid, 0));
}

/// `DoorClick`: a member of the clan that owns the door's clan hall is asked
/// whether to open the (closed) gate on the second click, and a yes opens it.
#[test]
fn a_clan_hall_owner_is_asked_to_open_the_gate_and_a_yes_opens_it() {
    let (mut world, ..) = test_world();
    let mut rx = ingame_player(&mut world, 1, PLAYER, 0, 0, -100);
    if let Some(p) = world.objects.get_component_mut::<model::Player>(&PLAYER) {
        p.clan_id = 77;
    }
    let door = crate::game_loop::npc::doors::spawn_door_for_test(
        &mut world,
        test_door(9001, DoorOpenMethod::None),
    );
    let mut h = hall(36, 77, (0, 0, 0));
    h.doors = vec![9001];
    world.clan_halls.insert(36, h);

    click(&mut world, door);
    drain(&mut rx);
    click(&mut world, door);

    let dlg = drain(&mut rx)
        .into_iter()
        .find(|p| p[0] == server_packets::opcodes::CONFIRM_DLG)
        .expect("the owner is asked");
    assert_eq!(
        i32::from_le_bytes(dlg[1..5].try_into().unwrap()),
        i32::from(server_packets::sm_ids::WOULD_YOU_LIKE_TO_OPEN_THE_GATE),
        "a closed gate asks to open"
    );

    on_packet(
        &mut world,
        1,
        [
            vec![cop::DLG_ANSWER],
            dlg_answer_body(
                i32::from(server_packets::sm_ids::WOULD_YOU_LIKE_TO_OPEN_THE_GATE),
                1,
                0,
            ),
        ]
        .concat(),
    );
    assert!(world.geo.doors.is_open(9001), "the yes opens the door");
}

/// The same door clicked by someone outside the owning clan: no question.
#[test]
fn an_outsider_gets_no_gate_question() {
    let (mut world, ..) = test_world();
    let mut rx = ingame_player(&mut world, 1, PLAYER, 0, 0, -100);
    if let Some(p) = world.objects.get_component_mut::<model::Player>(&PLAYER) {
        p.clan_id = 78;
    }
    let door = crate::game_loop::npc::doors::spawn_door_for_test(
        &mut world,
        test_door(9001, DoorOpenMethod::None),
    );
    let mut h = hall(36, 77, (0, 0, 0));
    h.doors = vec![9001];
    world.clan_halls.insert(36, h);

    click(&mut world, door);
    click(&mut world, door);

    assert!(
        drain(&mut rx)
            .iter()
            .all(|p| p[0] != server_packets::opcodes::CONFIRM_DLG)
    );
}

/// `ArtefactClick`: the second click on a near artefact opens no chat window.
#[test]
fn an_artefact_click_opens_no_window() {
    let (mut world, ..) = test_world();
    world.data.root = data::DIST_GAME.to_string();
    add_test_npc(&mut world, NPC_OID, 35322, "Artefact", 80, 50, 0, 0);
    let mut rx = ingame_player(&mut world, 1, PLAYER, 0, 0, 0);

    click(&mut world, NPC_OID);
    drain(&mut rx);
    click(&mut world, NPC_OID);

    assert!(
        drain(&mut rx)
            .iter()
            .all(|p| p[0] != server_packets::opcodes::NPC_HTML_MESSAGE)
    );
}

/// `NpcClick`: an auto-attackable corpse is neither attacked nor talked to
/// (a talk turns the player to the NPC first, `MoveToPawn`). Alive, the same
/// click attacks.
#[test]
fn a_dead_monster_is_not_attacked_on_click() {
    let (mut world, ..) = test_world();
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 5, 50, 0, 0);
    let mut rx = ingame_player(&mut world, 1, PLAYER, 0, 0, 0);
    click(&mut world, NPC_OID);
    let set_dead = |world: &mut World, dead: bool| {
        let v = world.objects.get_component_mut::<Vitals>(&NPC_OID).unwrap();
        v.cur_hp = if dead { 0.0 } else { f64::from(v.max_hp) };
        v.dead = dead;
    };
    set_dead(&mut world, true);
    drain(&mut rx);

    click(&mut world, NPC_OID);

    assert!(
        world.objects.get_component::<Intent>(&PLAYER).is_none(),
        "no attack order on a corpse"
    );
    let out = drain(&mut rx);
    assert!(!has_opcode(&out, server_packets::opcodes::MOVE_TO_PAWN));
    assert!(!has_opcode(&out, server_packets::opcodes::NPC_HTML_MESSAGE));

    set_dead(&mut world, false);
    click(&mut world, NPC_OID);
    assert!(
        matches!(
            world.objects.get_component::<Intent>(&PLAYER),
            Some(Intent(model::PlayerIntent::Attack {
                target_object_id: NPC_OID
            }))
        ),
        "a living one is attacked"
    );
}

/// `PlayerClick`: a taunted player cannot click away onto another player.
#[test]
fn a_locked_target_cannot_click_a_player() {
    let (mut world, ..) = test_world();
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 5, 100, 0, 0);
    let mut rx = ingame_player(&mut world, 1, PLAYER, 0, 0, 0);
    let _other = ingame_player(&mut world, 2, 3002, 50, 0, 0);
    world
        .objects
        .add_components(&PLAYER, model::components::combat::LockedTarget(NPC_OID));
    drain(&mut rx);

    click(&mut world, 3002);

    assert!(has_sm(
        &drain(&mut rx),
        server_packets::sm_ids::FAILED_TO_CHANGE_ENMITY
    ));
    assert_ne!(
        world
            .objects
            .get_component::<TargetRef>(&PLAYER)
            .and_then(|t| t.0),
        Some(3002)
    );
}

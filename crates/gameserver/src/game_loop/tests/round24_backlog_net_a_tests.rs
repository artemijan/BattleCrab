//! Round 24 backlog, first half of "Network/packets". Deterministic: no
//! roll, no wall clock.

use super::*;
use network::server_packets::opcodes;

const ME: i32 = 24_101;
const OTHER: i32 = 24_102;
const MOB: i32 = 24_201;
const PET: i32 = 24_301;

fn ints(pkt: &[u8]) -> Vec<i32> {
    pkt[1..]
        .as_chunks::<4>()
        .0
        .iter()
        .map(|c| i32::from_le_bytes(*c))
        .collect()
}

// --- §1: onActionBlocked ----------------------------------------------------

/// `startParalyze` → `onActionBlocked`: `AutoAttackStop` and the stance task
/// gone, for a player and for an NPC alike.
#[test]
fn a_paralysis_drops_the_attack_stance() {
    let (mut world, ..) = test_world();
    let mut rx = ingame_player(&mut world, 1, ME, 1000, 1000, 0);
    add_test_npc(&mut world, MOB, 24_901, "Monster", 10, 1100, 1000, 0);
    crate::game_loop::combat::refresh_attack_stance(&mut world, ME);
    crate::game_loop::combat::npc_client_start_auto_attack(&mut world, MOB);
    assert!(crate::game_loop::combat::has_attack_stance(&world, ME));
    assert!(crate::game_loop::combat::has_attack_stance(&world, MOB));
    drain(&mut rx);

    crate::game_loop::skills::effects::control::start_paralyze(&mut world, ME);
    crate::game_loop::skills::effects::control::start_paralyze(&mut world, MOB);
    let stops: Vec<i32> = drain(&mut rx)
        .iter()
        .filter(|p| p.first() == Some(&opcodes::AUTO_ATTACK_STOP))
        .map(|p| ints(p)[0])
        .collect();
    assert_eq!(stops, vec![ME, MOB]);
    assert!(!crate::game_loop::combat::has_attack_stance(&world, ME));
    assert!(!crate::game_loop::combat::has_attack_stance(&world, MOB));
}

// --- §4: SummonInfo transformation -------------------------------------------

/// A transform on a summon is the display id alone (`getTemplate` is null for
/// a summon): no z lift, and `SummonInfo` grows by the 4-byte block.
#[test]
fn a_transformed_summon_shows_its_form_and_nothing_else_changes() {
    use data::model::components::summons::{ServitorOf, SummonTransform};
    let (mut world, ..) = test_world();
    world.data.transforms = data::TransformData::load_from(data::DIST_GAME).into();
    let _rx = ingame_player(&mut world, 1, ME, 1000, 1000, 0);
    add_test_npc(&mut world, PET, 12077, "Servitor", 5, 1050, 1000, 0);
    world.set_summon_owner(
        PET,
        ServitorOf {
            owner_object_id: ME,
            reference_skill: 0,
            expires_at_tick: u64::MAX,
            life_time_secs: 0,
            following: true,
            defending: false,
            consume_item_id: 0,
            consume_item_count: 0,
            next_consume_tick: u64::MAX,
            summon_points: 0,
        },
    );
    let tf = world.data.transforms.get(111).expect("transform 111");
    let display = if tf.visual { tf.display_id } else { 0 };
    assert!(display > 0, "111 is a visual form");
    let before = crate::game_loop::servitor::summon_info_packet(&world, PET, OTHER, 0, false)
        .expect("SummonInfo");

    crate::game_loop::admin::transforms::apply_transform_state(&mut world, PET, 111, true);
    let st = world
        .objects
        .get_component::<SummonTransform>(&PET)
        .copied()
        .expect("transformed");
    assert_eq!((st.transform_id, st.display_id), (111, display));
    assert_eq!(
        world.objects.get_component::<Position>(&PET).unwrap().z,
        0,
        "no template, no lift"
    );
    let after = crate::game_loop::servitor::summon_info_packet(&world, PET, OTHER, 0, false)
        .expect("SummonInfo");
    assert_eq!(after.len(), before.len() + 4, "the TRANSFORMATION block");

    crate::game_loop::admin::transforms::remove_transform_state(&mut world, PET);
    assert!(!world.objects.has_component::<SummonTransform>(&PET));
}

// --- §6: CharacterCreate check order ------------------------------------------

/// A race out of range is refused only after the account count and the name:
/// the game thread sends the refusal to the DB thread instead of answering.
#[test]
fn a_bad_race_waits_for_the_count_and_name_checks() {
    let (mut world, mut db, _link) = combat_test_world();
    let (out, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let s = lobby_session(9, out, "acct", vec![]);
    world.clients.insert(9, ClientSession::InLobby(s));
    while db.try_recv().is_ok() {}
    let mut body = character_create_body("Forged", 0);
    let at = ("Forged".len() + 1) * 2;
    body[at..at + 4].copy_from_slice(&7i32.to_le_bytes());
    crate::game_loop::client::lobby::create::handle_character_create(&mut world, 9, &body);
    assert!(drain(&mut rx).is_empty(), "no answer from the game thread");
    let refusal = std::iter::from_fn(|| db.try_recv().ok()).find_map(|cmd| match cmd {
        db::DbCommand::RefuseCharacterCreate { account, name, .. } => Some((account, name)),
        _ => None,
    });
    assert_eq!(refusal, Some(("acct".to_string(), "Forged".to_string())));
}

// --- §2, §8: MoveToLocation z and the arrival broadcast -------------------------

/// The click's z is taken as sent (no collision-height lift), and arrival
/// re-announces the mover where it stopped.
#[test]
fn a_walk_keeps_the_clicked_z_and_announces_its_arrival() {
    let (mut world, ..) = test_world();
    let _me = ingame_player(&mut world, 1, ME, 1000, 1000, 0);
    let mut other = ingame_player(&mut world, 2, OTHER, 1200, 1000, 0);
    drain(&mut other);
    crate::game_loop::space::position::requests::handle_move_to_location(
        &mut world,
        1,
        &move_body((1100, 1000, 0), (1000, 1000, 0), 1),
    );
    let dest_z = world
        .objects
        .get_component::<Movement>(&ME)
        .map(|m| m.0.dest_z)
        .expect("walking");
    assert_eq!(dest_z, 0, "no head-level lift");
    advance_world(&mut world, 100);
    assert!(!world.objects.has_component::<Movement>(&ME), "arrived");
    let moves: Vec<Vec<i32>> = drain(&mut other)
        .iter()
        .filter(|p| p.first() == Some(&opcodes::MOVE_TO_LOCATION))
        .map(|p| ints(p))
        .filter(|i| i[0] == ME)
        .collect();
    assert_eq!(moves.len(), 2, "the start and the arrival");
    let last = &moves[1];
    assert_eq!(&last[1..4], &[1100, 1000, 0]);
    assert_eq!(&last[1..4], &last[4..7], "standing at the destination");
}

// --- §9: ValidatePosition zone revalidation ------------------------------------

/// A report that snaps the server within the same zone-grid cell leaves the
/// zones alone (Java's `setXYZ` revalidates only on a zone-region change).
#[test]
fn a_snap_inside_one_zone_cell_does_not_revalidate_zones() {
    use data::model::components::space::ZoneFlags;
    let (mut world, ..) = test_world();
    let _rx = ingame_player(&mut world, 1, ME, 1000, 1000, 0);
    // The fixture's template has no speed, and nobody drifts at speed 0.
    {
        let speeds = world.objects.get_component_mut::<Speeds>(&ME).unwrap();
        speeds.run_spd = 120.0;
        speeds.running = true;
    }
    let before = world
        .objects
        .get_component::<ZoneFlags>(&ME)
        .map(|f| f.last_validate);
    crate::game_loop::space::position::requests::handle_validate_position(
        &mut world,
        1,
        &validate_position_body(1400, 1000, 0, 0),
    );
    assert_eq!(
        world.objects.get_component::<Position>(&ME).unwrap().x,
        1400,
        "out of sync: the server takes the report"
    );
    assert_eq!(
        world
            .objects
            .get_component::<ZoneFlags>(&ME)
            .map(|f| f.last_validate),
        before,
        "no zone pass"
    );
}

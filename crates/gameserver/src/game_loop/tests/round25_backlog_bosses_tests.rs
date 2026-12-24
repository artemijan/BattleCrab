//! Round 25 (bosses/instances): the field-raid missions' NPC log after each
//! kill, Kegor's blessing timer, the Maguen's distance guard, Kelbim's quake
//! only by his timer, the `spawnAnimation` attribute, the mercenary ticket
//! clicked twice, the airship helm click and the captain drawn after his
//! ship.

use super::clan_airship_tests::{
    LEADER, SHIP_INFO, captain, fixture, ship_state, summoned_and_docked,
};
use super::freya_line_tests::{feed_kegor, to_the_mine};
use super::talking_island_tests::{PLAYER, kill, npc_here, ti_world};
use super::tauti_tests::give_quest;
use super::*;
use crate::game_loop::space::position::set_position;

fn timer_armed(world: &World, script: &str, event: &str, npc: i32) -> bool {
    world.script_timers.has_on_npc(script, event, npc)
}

/// 571–573: a kill below the count sends the NPC log list
/// (`sendNpcLogList(killer)`).
#[test]
fn a_field_raid_kill_below_the_count_sends_the_npc_log() {
    const Q571: &str = "Q00571_SpecialMissionProofOfUnityFieldRaid";
    let (mut world, mut rx) = ti_world(86);
    give_quest(&mut world, PLAYER, Q571, "1");
    drain(&mut rx);
    kill(&mut world, 25944);
    let window = server_packets::opcodes::EX_QUEST_NPC_LOG_LIST;
    assert!(drain(&mut rx).iter().any(|p| is_ex(p, window)));
}

/// `MithrilMine` "BUFF": re-armed whatever Kegor's script value.
#[test]
fn kegors_blessing_timer_keeps_running_out_of_the_fight() {
    let (mut world, _rx) = ti_world(82);
    to_the_mine(&mut world);
    let kegor = feed_kegor(&mut world);
    world
        .objects
        .get_component_mut::<model::npc::Npc>(&kegor)
        .unwrap()
        .script_value = 0;
    advance_ticks(&mut world, 40);
    assert!(timer_armed(&world, "MithrilMine", "BUFF", kegor));
}

/// Maguen `DIST_CHECK_TIMER`: once `IS_NEAR_PLAYER` is set, the check only
/// re-arms; the colours do not start again.
#[test]
fn a_maguen_already_near_does_not_start_its_colours_again() {
    let (mut world, _rx) = ti_world(85);
    *world.rng.borrow_mut() = rand::SeedableRng::seed_from_u64(7);
    let nemo = npc_here(&mut world, 32735);
    event(&mut world, nemo, "Nemo", "giveCollector");
    event(&mut world, nemo, "Nemo", "summonMaguen");
    let maguen = world.npcs_with_id(18839)[0];
    world
        .objects
        .get_component_mut::<model::npc::Npc>(&maguen)
        .unwrap()
        .vars
        .insert("IS_NEAR_PLAYER".to_string(), 1);
    let (x, y, z) = crate::game_loop::space::position::pos_of(&world, PLAYER).unwrap();
    crate::game_loop::npc::relocate_npc(&mut world, maguen, x + 20, y, z, 0);
    advance_ticks(&mut world, 15);
    assert!(timer_armed(&world, "Maguen", "DISTANCE", maguen));
    assert!(!timer_armed(&world, "Maguen", "COLOUR 1", maguen));
}

/// Kelbim's way opens at boot without the earthquake; his `unlock_kelbim`
/// timer brings it.
#[test]
fn kelbim_quakes_only_by_his_timer() {
    let (mut world, _db, _l) = combat_test_world();
    let mut rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    drain(&mut rx);
    crate::scripts::kelbim::reset(&mut world, false);
    assert!(
        !drain(&mut rx).iter().any(|p| p[0] == 0xD3),
        "boot: no quake"
    );
    crate::scripts::kelbim::reset(&mut world, true);
    assert!(
        drain(&mut rx).iter().any(|p| p[0] == 0xD3),
        "timer: the quake"
    );
}

/// `spawnAnimation="true"` is read: Baylor's twelve prison guards and the
/// Chamber of Prophecies' Makkum.
#[test]
fn the_spawn_animation_attribute_is_read() {
    let data = crate::data::instance_data::InstanceData::load_from(crate::data::DIST_GAME);
    let animated = |id: i32, npc: i32| {
        data.get(id)
            .expect("template")
            .groups
            .iter()
            .flat_map(|g| g.npcs.iter())
            .filter(|n| n.npc_id == npc && n.spawn_animation)
            .count()
    };
    assert_eq!(animated(166, 29104), 12);
    assert_eq!(animated(255, 19571), 1);
    let plain = data
        .get(166)
        .unwrap()
        .groups
        .iter()
        .flat_map(|g| g.npcs.iter())
        .any(|n| n.npc_id != 29104 && n.spawn_animation);
    assert!(!plain, "only the lines that say so");
}

/// A refused mercenary ticket clicked again is "no target change":
/// `ValidateLocation(item)`, and only then.
#[test]
fn a_refused_ticket_clicked_again_validates_its_place() {
    use crate::game_loop::items::ground_items::{DropSource, spawn_ground_item};
    const OID: i32 = 9400;
    let field = (116_400, 145_600, -2_564);
    let (mut world, ..) = admin_world();
    world.data.item_data = dist::items_owned();
    world.data.zone_data =
        crate::data::zone_data::ZoneData::load_from(crate::data::DIST_GAME).into();
    world.data.castle_siege_guards.insert_for_test(57, 3);
    world.id_pool = 0x4000_0000..0x4000_0100;
    let mut rx = ingame_player_access(&mut world, 1, OID, 0);
    set_position(&mut world, OID, field);
    let (x, y, z) = (field.0 + 50, field.1, field.2);
    let item = spawn_ground_item(&mut world, 57, 1, 0, x, y, z, 0, DropSource::Npc);
    assert_eq!(world.data.zone_data.siege_castle_at(x, y, z), Some(3));
    let at = *world
        .objects
        .get_component::<model::components::space::Position>(&item)
        .unwrap();
    let validate = server_packets::validate_location(item, at.x, at.y, at.z, at.heading);
    drain(&mut rx);

    handle_action(&mut world, 1, &action_body(item, 0));
    let first = drain(&mut rx);
    assert!(has_sm(
        &first,
        server_packets::sm_ids::YOU_DO_NOT_HAVE_THE_AUTHORITY_TO_CANCEL_MERCENARY_POSITIONING
    ));
    assert!(!first.contains(&validate), "a new target says nothing");

    handle_action(&mut world, 1, &action_body(item, 0));
    assert!(drain(&mut rx).contains(&validate), "the same one again");
}

/// `Action` on the helm stands for the ship: `onActionRequest` runs (the
/// spawn protection ends) and the click is answered with `ActionFailed`.
#[test]
fn clicking_the_helm_is_an_action_request() {
    let mut f = fixture();
    let ship = summoned_and_docked(&mut f);
    captain(&mut f, ship);
    let helm = ship_state(&f.world, ship).helm_id;
    let until = f.world.tick + 1000;
    f.world
        .objects
        .get_component_mut::<Player>(&LEADER)
        .unwrap()
        .spawn_protect_end_tick = until;
    drain(&mut f.rx);
    handle_action(&mut f.world, 1, &action_body(helm, 0));
    assert!(!crate::game_loop::combat::spawn_protection::is_protected(
        &f.world, LEADER
    ));
    let failed = server_packets::action_failed();
    assert!(drain(&mut f.rx).contains(&failed), "ActionFailed");
}

/// `ControllableAirShip.sendInfo`: whoever comes to see a steered ship gets
/// its captain drawn aboard after the ship itself.
#[test]
fn the_captain_is_drawn_after_his_ship() {
    let mut f = fixture();
    let ship = summoned_and_docked(&mut f);
    captain(&mut f, ship);
    let (x, y, _) = crate::game_loop::space::position::pos_of(&f.world, ship).unwrap();
    let mut viewer = ingame_caster(&mut f.world, 2, 3002, x, y);
    drain(&mut viewer);
    crate::game_loop::space::visibility::on_enter_world(&f.world, 2, 3002);
    let out = drain(&mut viewer);
    let aboard = crate::game_loop::space::airships::rider_packet(&f.world, LEADER).unwrap();
    let info = out
        .iter()
        .position(|p| is_ex(p, SHIP_INFO))
        .expect("ExAirShipInfo");
    assert!(
        out.iter().skip(info + 1).any(|p| *p == aboard),
        "the captain's sendInfo follows the ship's"
    );
}

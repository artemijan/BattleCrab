//! `NoPvPZone` (`ZoneId.NO_PVP`), the compass codes of
//! `Player.revalidateZone`'s tail, and an instance's `<misc isPvP>`
//! override of `isInsideZone(PVP/PEACE)`.

use super::*;
use crate::data::instance_data::{ExitType, InstanceTemplate};
use crate::data::zone_data::ZoneKind;
use crate::game_loop::combat::{duel, pvp};
use crate::game_loop::space::{instances, zones};
use crate::model::components::space::ZoneFlags;
use server_packets::compass_zone;

const A: i32 = 3101;
const B: i32 = 3102;

fn flags(world: &World, oid: i32) -> ZoneFlags {
    *world.objects.get_component::<ZoneFlags>(&oid).unwrap()
}

fn compass_codes(pkts: &[Vec<u8>]) -> Vec<i32> {
    pkts.iter().filter_map(|p| compass_code(p)).collect()
}

fn heal(world: &mut World, oid: i32) {
    let v = world.objects.get_component_mut::<Vitals>(&oid).unwrap();
    v.cur_hp = v.max_hp as f64;
    v.cur_mp = v.max_mp as f64;
}

/// Inside, two players are in a "peace zone" for each other, neither is
/// auto-attackable, no duel may start, and the compass says no-PvP.
#[test]
fn a_no_pvp_zone_shields_players_and_refuses_duels() {
    let (mut world, ..) = test_world();
    insert_zone(&mut world, ZoneKind::NoPvp, -500, 500, -500, 500);
    let mut rx = ingame_caster(&mut world, 1, A, 0, 0);
    let _rx_b = ingame_caster(&mut world, 2, B, 100, 0);
    heal(&mut world, A);
    zones::revalidate_zone(&mut world, A, true);
    zones::revalidate_zone(&mut world, B, true);

    let f = flags(&world, A);
    assert!(f.no_pvp_zone && f.no_pvp);
    assert_eq!(compass_codes(&drain(&mut rx)), vec![compass_zone::NO_PVP]);
    assert!(zones::is_inside_peace_zone(&world, A, B));
    assert!(!pvp::is_player_auto_attackable(&world, A, B));
    assert_eq!(
        duel::can_duel(&world, A),
        Err(server_packets::sm_ids::C1_IS_IN_AN_AREA_WHERE_DUEL_IS_NOT_ALLOWED_AND_YOU_CANNOT_APPLY_FOR_A_DUEL)
    );

    // Out again: the flag drops and the compass goes back to general.
    world
        .objects
        .get_component_mut::<crate::model::components::space::Position>(&A)
        .unwrap()
        .x = 2000;
    zones::revalidate_zone(&mut world, A, true);
    let f = flags(&world, A);
    assert!(!f.no_pvp_zone && !f.no_pvp);
    assert_eq!(compass_codes(&drain(&mut rx)), vec![compass_zone::GENERAL]);
    assert!(duel::can_duel(&world, A).is_ok());
}

/// `PeaceZoneMode` 2 never sets the flag; the player is listed but unshielded.
#[test]
fn peace_zone_mode_two_lists_the_player_without_the_flag() {
    let (mut world, ..) = test_world();
    world.cfg.general.peace_zone_mode = 2;
    insert_zone(&mut world, ZoneKind::NoPvp, -500, 500, -500, 500);
    let _rx = ingame_caster(&mut world, 1, A, 0, 0);
    zones::revalidate_zone(&mut world, A, true);
    let f = flags(&world, A);
    assert!(f.no_pvp_zone && !f.no_pvp);
}

/// Inside a no-PvP zone that is also an arena, PVP is off: `isInsideZone(PVP)`
/// needs neither PEACE nor NO_PVP.
#[test]
fn an_arena_under_a_no_pvp_zone_is_no_pvp_zone() {
    let (mut world, ..) = test_world();
    insert_zone(&mut world, ZoneKind::Pvp, -500, 500, -500, 500);
    let mut rx = ingame_caster(&mut world, 1, A, 0, 0);
    zones::revalidate_zone(&mut world, A, true);
    assert!(pvp::in_pvp_zone(&world, A));
    assert_eq!(compass_codes(&drain(&mut rx)), vec![compass_zone::PVP]);

    insert_zone(&mut world, ZoneKind::NoPvp, -500, 500, -500, 500);
    zones::revalidate_zone(&mut world, A, true);
    assert!(!pvp::in_pvp_zone(&world, A));
    assert_eq!(compass_codes(&drain(&mut rx)), vec![compass_zone::NO_PVP]);
}

/// Any `EffectZone` shows the altered code, ahead of everything else.
#[test]
fn an_effect_zone_shows_the_altered_compass_code() {
    let (mut world, ..) = test_world();
    insert_zone(&mut world, ZoneKind::Effect, -500, 500, -500, 500);
    insert_zone(&mut world, ZoneKind::Peace, -500, 500, -500, 500);
    let mut rx = ingame_caster(&mut world, 1, A, 0, 0);
    zones::revalidate_zone(&mut world, A, true);
    assert_eq!(compass_codes(&drain(&mut rx)), vec![compass_zone::ALTERED]);
}

const PVP_TEMPLATE: i32 = 921;

/// `<misc isPvP="true">`: inside the world a peace zone is no peace zone and
/// every spot is PvP.
#[test]
fn a_pvp_instance_turns_peace_into_pvp() {
    let (mut world, ..) = test_world();
    world
        .data
        .instance_templates
        .insert_for_test(InstanceTemplate {
            id: PVP_TEMPLATE,
            name: None,
            max_worlds: -1,
            duration_min: -1,
            empty_destroy_min: -1,
            eject_min: None,
            remove_buff: Default::default(),
            enter_type: crate::data::instance_data::EnterType::Fixed,
            enter_locations: vec![(0, 0, 0)],
            conditions: Vec::new(),
            reenter: Default::default(),
            rates: Default::default(),
            allow_player_summon: false,
            is_pvp: true,
            exit: ExitType::Origin,
            doors: vec![],
            groups: vec![],
        });
    insert_zone(&mut world, ZoneKind::Peace, -500, 500, -500, 500);
    let _rx = ingame_caster(&mut world, 1, A, 0, 0);
    let _rx_b = ingame_caster(&mut world, 2, B, 100, 0);
    zones::revalidate_zone(&mut world, A, true);
    zones::revalidate_zone(&mut world, B, true);
    assert!(zones::is_inside_peace_zone(&world, A, B));

    let iid = instances::create_from_template(&mut world, PVP_TEMPLATE, 0).expect("instance");
    instances::enter(&mut world, A, iid);
    instances::enter(&mut world, B, iid);
    zones::revalidate_zone(&mut world, A, true);
    assert!(!zones::has_zone_flag(&world, A, ZoneKind::Peace));
    assert!(pvp::in_pvp_zone(&world, A));
    assert!(!zones::is_inside_peace_zone(&world, A, B));

    // Nor may a player be summoned into it (`allowPlayerSummon` is false).
    assert_eq!(
        crate::game_loop::skills::effects::summoning::check_summon_target_status(&world, B, A)
            .map(|(sm, _)| sm),
        Some(server_packets::sm_ids::CANNOT_BE_SUMMONED_IN_THIS_LOCATION)
    );
}

/// The dist's three PvP templates load as such.
#[test]
fn the_dist_pvp_instances_are_flagged() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../dist/game/");
    let data = crate::data::instance_data::InstanceData::load_from(root);
    let pvp: Vec<i32> = data.iter().filter(|t| t.is_pvp).map(|t| t.id).collect();
    assert_eq!(pvp.len(), 3, "coliseum, CTF and the Pagan Temple: {pvp:?}");
    assert!(data.iter().all(|t| !t.allow_player_summon));
}

/// `canDuel`'s gates past combat, HP/MP and an existing duel, in Java's order.
#[test]
fn can_duel_refuses_each_busy_state_with_its_reason() {
    use server_packets::sm_ids;
    let (mut world, ..) = test_world();
    let _rx = ingame_caster(&mut world, 1, A, 0, 0);
    heal(&mut world, A);
    assert!(duel::can_duel(&world, A).is_ok());

    let set = |world: &mut World, f: &dyn Fn(&mut Player)| {
        f(world.objects.get_component_mut::<Player>(&A).unwrap());
    };
    let cases: Vec<(&dyn Fn(&mut Player), &dyn Fn(&mut Player), i16)> = vec![
        (
            &|p| p.jailed = true,
            &|p| p.jailed = false,
            sm_ids::C1_CANNOT_DUEL_BECAUSE_C1_IS_CURRENTLY_ENGAGED_IN_BATTLE,
        ),
        (
            &|p| p.on_event = true,
            &|p| p.on_event = false,
            sm_ids::C1_CANNOT_DUEL_BECAUSE_C1_IS_CURRENTLY_ENGAGED_IN_BATTLE,
        ),
        (
            &|p| p.cursed_weapon_equipped_id = 8190,
            &|p| p.cursed_weapon_equipped_id = 0,
            sm_ids::C1_IS_IN_A_CHAOTIC_OR_PURPLE_STATE_AND_CANNOT_PARTICIPATE_IN_A_DUEL,
        ),
        (
            &|p| p.store_type = 1,
            &|p| p.store_type = 0,
            sm_ids::C1_CANNOT_DUEL_AS_THEY_ARE_CURRENTLY_IN_A_PRIVATE_STORE_OR_MANUFACTURE,
        ),
        (
            &|p| p.mount_type = 1,
            &|p| p.mount_type = 0,
            sm_ids::C1_IS_RIDING_A_BOAT_FENRIR_OR_STRIDER_AND_THEREFORE_CANNOT_DUEL,
        ),
    ];
    for (on, off, sm) in cases {
        set(&mut world, on);
        assert_eq!(duel::can_duel(&world, A), Err(sm));
        set(&mut world, off);
    }

    world.objects.add_components(
        &A,
        crate::model::components::player::FishingSession {
            is_fishing: true,
            ..Default::default()
        },
    );
    assert_eq!(
        duel::can_duel(&world, A),
        Err(sm_ids::C1_CANNOT_DUEL_AS_THEY_ARE_CURRENTLY_FISHING)
    );
}

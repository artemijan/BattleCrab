//! Round 14 parity audit: zones and the world grid
//! (`docs/salvation/parity-audit-2026-12-24-round14-zones-world.md`).

use super::*;

use crate::data::zone_data::{
    DamageZoneParams, MotherTreeParams, Zone, ZoneData, ZoneKind, ZoneRules,
};
use crate::model::components::space::{Position, ZoneFlags};
use crate::network::server_packets::{opcodes, sm_ids};

const PLAYER: i32 = 9801;
const CID: u32 = 1;

/// A cuboid zone of `kind` over x/y −1000..1000, z −1000..1000.
fn zone(kind: ZoneKind) -> Zone {
    Zone {
        id: 0,
        name: format!("r14_{kind:?}"),
        kind,
        territory: Territory {
            form: crate::data::spawn_data::ZoneForm::Cuboid {
                x1: -1000,
                x2: 1000,
                y1: -1000,
                y2: 1000,
            },
            min_z: -1000,
            max_z: 1000,
        },
        castle_id: 0,
        clan_hall_id: 0,
        effect: None,
        damage: None,
        swamp: None,
        condition: None,
        mother_tree: None,
        sayune_map_id: -1,
        sayune_shut: false,
        teleport: None,
        rules: Default::default(),
    }
}

fn move_to(world: &mut World, oid: i32, x: i32, y: i32) {
    let pos = world.objects.get_component_mut::<Position>(&oid).unwrap();
    pos.x = x;
    pos.y = y;
    zones::revalidate_zone(world, oid, true);
}

fn at(world: &World, oid: i32) -> Option<Position> {
    world.objects.get_component::<Position>(&oid).copied()
}

fn sms(rx: &mut UnboundedReceiver<bytes::Bytes>) -> Vec<i16> {
    ids_after_opcode(&drain(rx), opcodes::SYSTEM_MESSAGE)
}

fn running_siege(world: &mut World, castle_id: i32) {
    world.sieges.insert(castle_id, {
        let mut s = model::siege::Siege::new(castle_id);
        s.in_progress = true;
        s
    });
}

// §2.1 — `DamageZone.setParameter` reads `dmgHPSec`; the port read
// `damageHPPerSec`, so the two zones that set it hit for the default 200.
#[test]
fn a_damage_zone_reads_its_dmg_hp_sec() {
    let data = ZoneData::load_from(crate::data::DIST_GAME);
    let hp = |name: &str| {
        data.zones
            .iter()
            .find(|z| z.name == name)
            .and_then(|z| z.damage.as_ref())
            .map(|d| d.hp_per_tick)
    };
    assert_eq!(hp("cruma_boss_damage_zone"), Some(18));
    assert_eq!(hp("19_26_tolles_destruction1"), Some(2000));
    assert_eq!(hp("devil_damage_001"), Some(200), "the default");
}

// §2.2 — every castle keeps a `Siege` record all the time; a trap waits for
// `isInProgress`.
#[test]
fn a_castle_trap_waits_for_its_siege_to_start() {
    let (mut world, _db, _l) = combat_test_world();
    let _rx = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    let mut trap = zone(ZoneKind::Damage);
    trap.castle_id = 5;
    trap.damage = Some(DamageZoneParams {
        hp_per_tick: 200,
        mp_per_tick: 0,
        initial_delay: 1000,
        reuse: 5000,
        enabled: true,
        castle_id: 5,
    });
    world.data.zone_data.insert(trap);
    world.sieges.insert(5, model::siege::Siege::new(5));
    refresh_zone_masks(&mut world);
    let before = hp_of(&world, PLAYER);
    for _ in 0..20 {
        world.tick += crate::game_loop::space::effect_zones::SWEEP_PERIOD;
        crate::game_loop::space::effect_zones::damage_zone_tick(&mut world);
    }
    assert_eq!(hp_of(&world, PLAYER), before, "the siege is not running");
}

// §3.1 — `ArenaZone.onEnter/onExit`: the combat-zone messages.
#[test]
fn an_arena_tells_who_walks_in_and_out() {
    let (mut world, ..) = test_world();
    let mut rx = ingame_player(&mut world, CID, PLAYER, 5000, 5000, 0);
    world.data.zone_data.insert(zone(ZoneKind::Pvp));
    zones::revalidate_zone(&mut world, PLAYER, true);
    drain(&mut rx);

    move_to(&mut world, PLAYER, 0, 0);
    assert!(sms(&mut rx).contains(&sm_ids::YOU_HAVE_ENTERED_A_COMBAT_ZONE));
    move_to(&mut world, PLAYER, 5000, 5000);
    assert!(sms(&mut rx).contains(&sm_ids::YOU_HAVE_LEFT_A_COMBAT_ZONE));
}

// §3.2 — `MotherTreeZone`: its messages, and `affectedRace` keeps the Elven
// Village trees for elves.
#[test]
fn a_mother_tree_greets_and_heals_only_the_race_it_lists() {
    let (mut world, ..) = test_world();
    let mut rx = ingame_player(&mut world, CID, PLAYER, 5000, 5000, 0);
    let mut tree = zone(ZoneKind::MotherTree);
    tree.mother_tree = Some(MotherTreeParams {
        hp_regen_bonus: 2,
        mp_regen_bonus: 1,
        enter_msg_id: 1054,
        leave_msg_id: 1055,
    });
    tree.rules = ZoneRules {
        check_affected: true,
        races: vec![1],
        max_level: 255,
        ..Default::default()
    };
    world.data.zone_data.insert(tree);
    zones::revalidate_zone(&mut world, PLAYER, true);
    drain(&mut rx);

    // A human: nothing.
    move_to(&mut world, PLAYER, 0, 0);
    assert!(!sms(&mut rx).contains(&1054));
    assert_eq!(
        crate::game_loop::stats::regen::mother_tree_regen_bonus(&world, PLAYER),
        (0.0, 0.0)
    );

    // An elf: the greeting, the bonus, the farewell.
    move_to(&mut world, PLAYER, 5000, 5000);
    world
        .objects
        .get_component_mut::<Player>(&PLAYER)
        .unwrap()
        .race = 1;
    move_to(&mut world, PLAYER, 0, 0);
    assert!(sms(&mut rx).contains(&1054));
    assert_eq!(
        crate::game_loop::stats::regen::mother_tree_regen_bonus(&world, PLAYER),
        (2.0, 1.0)
    );
    move_to(&mut world, PLAYER, 5000, 5000);
    assert!(sms(&mut rx).contains(&1055));
}

// §4.1 — `NoRestartZone.onPlayerLoginInside`: away longer than `restartTime`,
// the login lands in town.
#[test]
fn a_long_absence_from_a_no_restart_zone_ends_in_town() {
    let (mut world, ..) = test_world();
    with_town(&mut world);
    let _rx = ingame_player(&mut world, CID, PLAYER, 0, 0, 0);
    let mut lair = zone(ZoneKind::NoRestart);
    lair.rules.restart_time_ms = 1_800_000;
    world.data.zone_data.insert(lair);
    world.cfg.character.random_respawn_in_town = false;
    world.tick = 100;
    world.forced_now_millis = Some(10_000_000);

    // Back after 1000 s: stays.
    zones::on_player_login_inside(&mut world, PLAYER, 9_000_000);
    assert_eq!(at(&world, PLAYER).map(|p| (p.x, p.y)), Some((0, 0)));

    // Back after 10 000 s: town.
    zones::on_player_login_inside(&mut world, PLAYER, 0);
    let p = at(&world, PLAYER).unwrap();
    assert!(
        (p.x - 5000).abs() <= 200 && (p.y - 6000).abs() <= 200,
        "sent to the town at (5000, 6000), got ({}, {})",
        p.x,
        p.y
    );
}

// §5.2 — `SiegeZone.onPlayerLogoutInside` (J, fixed): a stranger logging out
// on a running siege's field is stored in town; the owner's clan stays.
#[test]
fn a_stranger_logging_out_on_a_running_siege_field_is_stored_in_town() {
    let (mut world, ..) = test_world();
    with_town(&mut world);
    world.cfg.character.random_respawn_in_town = false;
    let _rx = ingame_player(&mut world, CID, 100, 0, 0, 0);
    insert_siege_zone(&mut world, 3, -1000, 1000, -1000, 1000);

    // No siege: stays.
    zones::on_player_logout_inside(&mut world, 100);
    assert_eq!(at(&world, 100).map(|p| (p.x, p.y)), Some((0, 0)));

    // The owner's clan, siege running: stays.
    running_siege(&mut world, 3);
    own_castle(&mut world, 3);
    zones::on_player_logout_inside(&mut world, 100);
    assert_eq!(at(&world, 100).map(|p| (p.x, p.y)), Some((0, 0)));

    // Anyone else: town.
    world
        .objects
        .get_component_mut::<Player>(&100)
        .unwrap()
        .clan_id = 0;
    zones::on_player_logout_inside(&mut world, 100);
    assert_eq!(
        at(&world, 100).map(|p| (p.x, p.y, p.z)),
        Some((5000, 6000, -30))
    );
}

// §5.1 — `SiegeZone.onEnter`: a wyvern rider is warned and dismounted 5 s
// later (`enteredNoLanding`), not at once; the castle's lord flies on.
#[test]
fn a_wyvern_rider_entering_a_running_siege_is_warned_not_dropped() {
    let (mut world, ..) = test_world();
    let mut rx = ingame_player(&mut world, CID, 100, 5000, 5000, 0);
    insert_siege_zone(&mut world, 3, -1000, 1000, -1000, 1000);
    running_siege(&mut world, 3);
    world.cfg.feature.allow_ride_mounts_during_siege = false;
    world
        .objects
        .get_component_mut::<Player>(&100)
        .unwrap()
        .mount_type = 2;
    zones::revalidate_zone(&mut world, 100, true);
    drain(&mut rx);

    move_to(&mut world, 100, 0, 0);
    assert!(
        sms(&mut rx).contains(
            &sm_ids::THIS_AREA_CANNOT_BE_ENTERED_WHILE_MOUNTED_ATOP_OF_A_WYVERN_YOU_WILL_BE_DISMOUNTED_FROM_YOUR_WYVERN_IF_YOU_DO_NOT_LEAVE
        )
    );
    assert_eq!(
        world
            .objects
            .get_component::<Player>(&100)
            .unwrap()
            .mount_type,
        2,
        "still mounted"
    );
    let due = world
        .objects
        .get_component::<ZoneFlags>(&100)
        .unwrap()
        .no_landing_dismount_due;
    assert!(due > 0, "the dismount task is armed");

    // Leaving cancels it.
    move_to(&mut world, 100, 5000, 5000);
    assert_eq!(
        world
            .objects
            .get_component::<ZoneFlags>(&100)
            .unwrap()
            .no_landing_dismount_due,
        0
    );

    // The castle's lord is let through.
    own_castle(&mut world, 3);
    world
        .objects
        .get_component_mut::<Player>(&100)
        .unwrap()
        .clan_leader = true;
    move_to(&mut world, 100, 0, 0);
    assert_eq!(
        world
            .objects
            .get_component::<ZoneFlags>(&100)
            .unwrap()
            .no_landing_dismount_due,
        0
    );
}

// §6.1 — `CallPc.checkSummonTargetStatus`: a target standing in a
// no-summon zone (here a castle's owner-restart patch, which sets the flag
// too) cannot be summoned.
#[test]
fn a_target_in_a_no_summon_zone_cannot_be_summoned() {
    let (mut world, ..) = test_world();
    let _rx = ingame_player(&mut world, CID, PLAYER, 0, 0, 0);
    assert!(
        crate::game_loop::skills::effects::summoning::check_summon_target_status(&world, PLAYER)
            .is_none()
    );
    world
        .data
        .zone_data
        .insert(zone(ZoneKind::ResidenceTeleport));
    let refusal =
        crate::game_loop::skills::effects::summoning::check_summon_target_status(&world, PLAYER);
    assert_eq!(
        refusal.map(|r| r.0),
        Some(sm_ids::C1_IS_IN_AN_AREA_WHICH_BLOCKS_SUMMONING_OR_TELEPORTING)
    );
}

// §6.2 — `PeaceZone`'s `allowStore = false` hands out NO_STORE.
#[test]
fn a_peace_zone_without_stores_refuses_a_shop() {
    let (mut world, ..) = test_world();
    let _rx = ingame_player(&mut world, CID, PLAYER, 0, 0, 0);
    let mut peace = zone(ZoneKind::Peace);
    peace.rules.no_store = true;
    world.data.zone_data.insert(peace);
    assert!(crate::game_loop::commerce::private_store::in_no_store_zone(
        &world, PLAYER
    ));
}

// §2.3 — `isAffected`: an effect zone (which names no instance) lists nobody
// standing in an instance, so no danger icon there.
#[test]
fn an_effect_zone_does_not_reach_into_an_instance() {
    let (mut world, ..) = test_world();
    let _rx = ingame_player(&mut world, CID, PLAYER, 0, 0, 0);
    let mut fire = zone(ZoneKind::Effect);
    fire.rules.check_affected = true;
    fire.rules.max_level = 255;
    fire.effect = Some(crate::data::zone_data::EffectZoneParams {
        skills: vec![(4150, 1)],
        chance: 100,
        initial_delay: 0,
        reuse: 30000,
        enabled: true,
        casts_on_players: true,
        remove_effects_on_exit: false,
        show_danger_icon: true,
    });
    world.data.zone_data.insert(fire);
    let pos = (0, 0, 0);
    assert_eq!(
        crate::game_loop::space::effect_zones::altered_and_danger_at(&world, PLAYER, pos),
        (true, true)
    );
    let instance = world.instances.create(44);
    world.objects.add_components(
        &PLAYER,
        crate::model::components::space::InstanceId(instance),
    );
    assert_eq!(
        crate::game_loop::space::effect_zones::altered_and_danger_at(&world, PLAYER, pos),
        (false, false)
    );
}

// §7.1 — `ZoneRegion.revalidateZones` does nothing mid-teleport.
#[test]
fn no_zone_changes_mid_teleport() {
    let (mut world, ..) = test_world();
    let mut rx = ingame_player(&mut world, CID, PLAYER, 5000, 5000, 0);
    world.data.zone_data.insert(zone(ZoneKind::Pvp));
    zones::revalidate_zone(&mut world, PLAYER, true);
    drain(&mut rx);
    world
        .objects
        .get_component_mut::<Player>(&PLAYER)
        .unwrap()
        .teleporting = true;
    move_to(&mut world, PLAYER, 0, 0);
    assert!(!sms(&mut rx).contains(&sm_ids::YOU_HAVE_ENTERED_A_COMBAT_ZONE));
    assert_eq!(
        world
            .objects
            .get_component::<ZoneFlags>(&PLAYER)
            .unwrap()
            .mask
            & ZoneKind::Pvp.bit(),
        0
    );
}

// §8.1 — `java.awt.Rectangle.contains`: a cuboid's far edges are outside.
#[test]
fn a_cuboids_far_edges_are_outside() {
    let t = zone(ZoneKind::Peace).territory;
    assert!(t.contains_2d(-1000, -1000));
    assert!(t.contains_2d(999, 999));
    assert!(!t.contains_2d(1000, 0));
    assert!(!t.contains_2d(0, 1000));
}

// §9.1 — `WorldRegion.switchAI(false)`: a region going dark sends its
// monsters home and clears their hate.
#[test]
fn a_region_going_dark_sends_its_monsters_home() {
    let (mut world, ..) = combat_test_world();
    world.cfg.general.grids_always_on = false;
    let _rx = ingame_player(&mut world, CID, PLAYER, 200_000, 200_000, 0);
    add_test_npc(&mut world, NPC_OID, 20001, "Monster", 10, 30000, 30000, 0);
    add_hate(&mut world, NPC_OID, PLAYER, 100.0, 10.0);
    world
        .objects
        .get_component_mut::<Position>(&NPC_OID)
        .unwrap()
        .x = 31000;
    let cell = crate::model::region::region_of(30000, 30000, 0);
    world.tick = 1000;
    world.region_activation.insert(
        cell,
        crate::world::RegionActivation {
            activate_at: 0,
            active_until: 999,
        },
    );
    crate::game_loop::npc::ai::refresh_active_regions(&mut world);
    assert_eq!(
        at(&world, NPC_OID).map(|p| (p.x, p.y)),
        Some((30000, 30000))
    );
    assert_eq!(hate_on(&world, NPC_OID, PLAYER), 0.0);
}

//! What each kind of zone does to those who walk in, log in or log out there,
//! and where its edges are.

use super::*;

use data::model::components::combat::PvpState;
use data::model::components::space::ZoneFlags;
use data::zone_data::{DamageZoneParams, MotherTreeParams, Zone, ZoneKind, ZoneRules};
use network::server_packets::{opcodes, sm_ids};

const PLAYER: i32 = 9801;
const OTHER: i32 = 9802;
const CID: u32 = 1;

/// A cuboid zone of `kind` over x/y −1000..1000, z −1000..1000.
fn zone(kind: ZoneKind) -> Zone {
    Zone {
        id: 0,
        name: format!("r14_{kind:?}"),
        sayune_map_id: -1,
        ..test_zone(
            kind,
            Territory {
                form: data::spawn_data::ZoneForm::Cuboid {
                    x1: -1000,
                    x2: 1000,
                    y1: -1000,
                    y2: 1000,
                },
                min_z: -1000,
                max_z: 1000,
            },
        )
    }
}

fn move_to(world: &mut World, oid: i32, x: i32, y: i32) {
    let pos = world.position_mut(oid);
    pos.x = x;
    pos.y = y;
    zones::revalidate_zone(world, oid, true);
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
    world.player_mut(PLAYER).race = 1;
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
    assert_eq!(pos(&world, PLAYER), (0, 0));

    // Back after 10 000 s: town.
    zones::on_player_login_inside(&mut world, PLAYER, 0);
    let (x, y) = pos(&world, PLAYER);
    assert!(
        (x - 5000).abs() <= 200 && (y - 6000).abs() <= 200,
        "sent to the town at (5000, 6000), got ({x}, {y})"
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
    assert_eq!(pos(&world, 100), (0, 0));

    // The owner's clan, siege running: stays.
    running_siege(&mut world, 3);
    own_castle(&mut world, 3);
    zones::on_player_logout_inside(&mut world, 100);
    assert_eq!(pos(&world, 100), (0, 0));

    // Anyone else: town.
    world.player_mut(100).clan_id = 0;
    zones::on_player_logout_inside(&mut world, 100);
    assert_eq!(at(&world, 100), (5000, 6000, -30));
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
    world.player_mut(100).mount_type = 2;
    zones::revalidate_zone(&mut world, 100, true);
    drain(&mut rx);

    move_to(&mut world, 100, 0, 0);
    assert!(
        sms(&mut rx).contains(
            &sm_ids::THIS_AREA_CANNOT_BE_ENTERED_WHILE_MOUNTED_ATOP_OF_A_WYVERN_YOU_WILL_BE_DISMOUNTED_FROM_YOUR_WYVERN_IF_YOU_DO_NOT_LEAVE
        )
    );
    assert_eq!(world.player(100).mount_type, 2, "still mounted");
    let due = world.comp::<ZoneFlags>(100).no_landing_dismount_due;
    assert!(due > 0, "the dismount task is armed");

    // Leaving cancels it.
    move_to(&mut world, 100, 5000, 5000);
    assert_eq!(world.comp::<ZoneFlags>(100).no_landing_dismount_due, 0);

    // The castle's lord is let through.
    own_castle(&mut world, 3);
    world.player_mut(100).clan_leader = true;
    move_to(&mut world, 100, 0, 0);
    assert_eq!(world.comp::<ZoneFlags>(100).no_landing_dismount_due, 0);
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
    fire.effect = Some(data::zone_data::EffectZoneParams {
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
        data::model::components::space::InstanceId(instance),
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
    world.player_mut(PLAYER).teleporting = true;
    move_to(&mut world, PLAYER, 0, 0);
    assert!(!sms(&mut rx).contains(&sm_ids::YOU_HAVE_ENTERED_A_COMBAT_ZONE));
    assert_eq!(
        world.comp::<ZoneFlags>(PLAYER).mask & ZoneKind::Pvp.bit(),
        0
    );
}

// §8.1 — `java.awt.Rectangle.contains` and `Polygon.contains`: the left and
// top edges are inside, the right and bottom ones outside, and so are the
// vertices on them.
#[test]
fn a_territorys_right_and_bottom_edges_are_outside() {
    use data::spawn_data::ZoneForm;
    let cuboid = ZoneForm::Cuboid {
        x1: 0,
        x2: 10,
        y1: 0,
        y2: 10,
    };
    let polygon = ZoneForm::NPoly {
        xs: vec![0, 10, 10, 0],
        ys: vec![0, 0, 10, 10],
    };
    for (label, form) in [("cuboid", cuboid), ("polygon", polygon)] {
        let square = Territory {
            form,
            min_z: -100,
            max_z: 100,
        };
        for (point, x, y, inside) in [
            ("middle", 5, 5, true),
            ("left edge", 0, 5, true),
            ("top edge", 5, 0, true),
            ("top-left corner", 0, 0, true),
            ("last point before the far corner", 9, 9, true),
            ("right edge", 10, 5, false),
            ("bottom edge", 5, 10, false),
            ("bottom-right corner", 10, 10, false),
            ("beyond the left edge", -1, 5, false),
        ] {
            assert_eq!(square.contains_2d(x, y), inside, "{label}: {point}");
        }
    }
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
    world.position_mut(NPC_OID).x = 31000;
    let cell = data::model::region::region_of(30000, 30000, 0);
    world.tick = 1000;
    world.region_activation.insert(
        cell,
        crate::game_loop::world::RegionActivation {
            activate_at: 0,
            active_until: 999,
        },
    );
    crate::game_loop::npc::ai::refresh_active_regions(&mut world);
    assert_eq!(pos(&world, NPC_OID), (30000, 30000));
    assert_eq!(hate_on(&world, NPC_OID, PLAYER), 0.0);
}

/// `PolygonTerritory.getRandomPoint`: inside the polygon, the height rolled
/// in the zone's band.
#[test]
fn a_polygon_territory_point_is_inside_and_in_the_band() {
    use rand::SeedableRng;
    let mut rng = rand::rngs::StdRng::seed_from_u64(15);
    // A right triangle: half its bounding box is outside.
    let (xs, ys) = (vec![0, 1000, 0], vec![0, 0, 1000]);
    for _ in 0..50 {
        let (x, y, z) =
            crate::game_loop::npc::spawn::polygon_territory_point(&mut rng, &xs, &ys, -500, -400)
                .unwrap();
        assert!(x + y <= 1000, "({x}, {y}) is inside");
        assert!((-500..=-400).contains(&z));
    }
}

/// A `NoPvPZone` (`ZoneId.NO_PVP`): either side inside it is in Java's
/// `isInsidePeaceZone`, it turns an overlapping arena's `PVP` off, and
/// `PeaceZoneMode` 2 switches it off like a peace zone.
#[test]
fn a_no_pvp_zone_refuses_fighting_between_players() {
    let (mut world, ..) = combat_test_world();
    let _a = ingame_caster(&mut world, 1, PLAYER, 100, 100);
    let _b = ingame_caster(&mut world, 2, OTHER, 5_000, 100);
    assert!(!zones::is_inside_peace_zone(&world, OTHER, PLAYER));

    insert_zone(&mut world, ZoneKind::Pvp, 0, 1_000, 0, 1_000);
    refresh_zone_masks(&mut world);
    assert!(crate::game_loop::combat::pvp::in_pvp_zone(&world, PLAYER));

    insert_zone(&mut world, ZoneKind::NoPvp, 0, 1_000, 0, 1_000);
    refresh_zone_masks(&mut world);
    assert!(zones::in_no_pvp(&world, PLAYER));
    assert!(
        zones::is_inside_peace_zone(&world, OTHER, PLAYER),
        "target inside"
    );
    assert!(
        zones::is_inside_peace_zone(&world, PLAYER, OTHER),
        "attacker inside"
    );
    assert!(
        !crate::game_loop::combat::pvp::in_pvp_zone(&world, PLAYER),
        "PVP > 0 && NO_PVP == 0"
    );

    world.cfg.general.peace_zone_mode = 2;
    refresh_zone_masks(&mut world);
    assert!(!zones::in_no_pvp(&world, PLAYER));
    assert!(!zones::is_inside_peace_zone(&world, OTHER, PLAYER));
}

/// `Player.isAutoAttackable`'s playable leg: `isInsideZone(PEACE) ||
/// isInsideZone(NO_PVP)` refuses — a flagged player inside a `NoPvPZone` is
/// no longer open to another player.
#[test]
fn a_no_pvp_zone_shields_a_flagged_player() {
    let (mut world, ..) = combat_test_world();
    let _a = ingame_caster(&mut world, 1, PLAYER, 100, 100);
    let _b = ingame_caster(&mut world, 2, OTHER, 5_000, 100);
    world.objects.add_components(
        &PLAYER,
        PvpState {
            flag: 1,
            expires_tick: u64::MAX,
        },
    );
    assert!(
        combat::pvp::is_player_auto_attackable(&world, OTHER, PLAYER),
        "flagged"
    );

    insert_zone(&mut world, ZoneKind::NoPvp, 0, 1_000, 0, 1_000);
    refresh_zone_masks(&mut world);
    assert!(
        !combat::pvp::is_player_auto_attackable(&world, OTHER, PLAYER),
        "inside a NoPvPZone"
    );
}

/// `isInsideZone(PVP)` is `PVP > 0 && PEACE == 0 && NO_PVP == 0` for a running
/// siege zone as much as for an arena.
#[test]
fn a_no_pvp_zone_turns_a_running_siege_zone_off() {
    let (mut world, ..) = combat_test_world();
    let _a = ingame_caster(&mut world, 1, PLAYER, 100, 100);
    let _b = ingame_caster(&mut world, 2, OTHER, 5_000, 100);
    insert_siege_zone(&mut world, 5, 0, 10_000, -1_000, 1_000);
    running_siege(&mut world, 5);
    refresh_zone_masks(&mut world);
    assert!(
        combat::pvp::inside_pvp_zone(&world, PLAYER),
        "the running siege"
    );

    insert_zone(&mut world, ZoneKind::NoPvp, 0, 1_000, 0, 1_000);
    refresh_zone_masks(&mut world);
    assert!(
        !combat::pvp::inside_pvp_zone(&world, PLAYER),
        "NO_PVP on top of it"
    );
    assert!(
        combat::pvp::inside_pvp_zone(&world, OTHER),
        "outside the NoPvPZone"
    );

    insert_zone(&mut world, ZoneKind::Peace, 4_000, 6_000, 0, 1_000);
    refresh_zone_masks(&mut world);
    assert!(
        !combat::pvp::inside_pvp_zone(&world, OTHER),
        "PEACE on top of it"
    );
}

/// `NoPvPZone.onEnter` / `onExit`: "Send player info to nearby players" — an
/// onlooker gets the player's `CharInfo` on each crossing, and on entry with
/// `PeaceZoneMode` 2 too (which sets no `NO_PVP`).
#[test]
fn crossing_a_no_pvp_zone_redraws_the_player() {
    for mode in [0, 2] {
        let (mut world, ..) = combat_test_world();
        world.cfg.general.peace_zone_mode = mode;
        let _a = ingame_caster(&mut world, 1, PLAYER, 100, 100);
        let mut near = ingame_caster(&mut world, 2, OTHER, 100, 400);
        insert_zone(&mut world, ZoneKind::NoPvp, 500, 1_000, 0, 300);
        refresh_zone_masks(&mut world);
        drain(&mut near);

        move_to(&mut world, PLAYER, 300, 100);
        assert_eq!(
            drain_count(&mut near, opcodes::CHAR_INFO),
            0,
            "mode {mode}: no crossing"
        );
        move_to(&mut world, PLAYER, 700, 100);
        assert_eq!(
            drain_count(&mut near, opcodes::CHAR_INFO),
            1,
            "mode {mode}: entering"
        );
        assert_eq!(zones::in_no_pvp(&world, PLAYER), mode != 2);
        move_to(&mut world, PLAYER, 800, 100);
        assert_eq!(
            drain_count(&mut near, opcodes::CHAR_INFO),
            0,
            "mode {mode}: still inside"
        );
        move_to(&mut world, PLAYER, 200, 100);
        assert_eq!(
            drain_count(&mut near, opcodes::CHAR_INFO),
            1,
            "mode {mode}: leaving"
        );
    }
}

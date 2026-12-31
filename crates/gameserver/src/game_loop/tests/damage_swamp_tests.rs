use super::*;

use crate::game_loop::space::effect_zones;
use data::model::components::stats::{Speeds, Vitals};
use data::zone_data::{DamageZoneParams, SwampZoneParams, Zone, ZoneKind};

const PLAYER: i32 = 2001;
const CID: u32 = 1;
const CASTLE: i32 = 5;

fn damage_params(castle_id: i32) -> DamageZoneParams {
    DamageZoneParams {
        hp_per_tick: 200,
        mp_per_tick: 0,
        initial_delay: 1000,
        reuse: 5000,
        enabled: true,
        castle_id,
    }
}

fn swamp_params(castle_id: i32) -> SwampZoneParams {
    SwampZoneParams {
        move_bonus: 0.2,
        enabled: true,
        castle_id,
        event_id: 0,
    }
}

fn insert_damage_zone(world: &mut World, p: DamageZoneParams) {
    let mut zone = cuboid_zone(ZoneKind::Damage, (-500, 500), (-500, 500));
    (zone.castle_id, zone.damage) = (p.castle_id, Some(p));
    world.data.zone_data.insert(zone);
    refresh_zone_masks(world);
}

/// The zone is not in the players' masks until they next move.
fn insert_swamp_zone(world: &mut World, p: SwampZoneParams) {
    world.data.zone_data.insert(Zone {
        castle_id: p.castle_id,
        swamp: Some(p),
        ..cuboid_zone(ZoneKind::Swamp, (-500, 500), (-500, 500))
    });
}

fn sweep(world: &mut World, n: usize) {
    zone_sweeps(world, n, effect_zones::damage_zone_tick);
}

fn run_speed(world: &World) -> f64 {
    world.comp::<Speeds>(PLAYER).run_spd
}

#[test]
fn only_an_enabled_damage_zone_hurts_and_only_inside() {
    for (at, enabled, hurts, why) in [
        (0, true, true, "lava burns"),
        (5000, true, false, "outside the zone"),
        (0, false, false, "a disabled zone"),
    ] {
        let (mut world, _db, _l) = combat_test_world();
        let _out = ingame_caster(&mut world, CID, PLAYER, at, at);
        insert_damage_zone(
            &mut world,
            DamageZoneParams {
                enabled,
                ..damage_params(0)
            },
        );
        let before = hp(&world, PLAYER);

        sweep(&mut world, 20);

        let after = hp(&world, PLAYER);
        assert_eq!(after < before, hurts, "{why} ({before} → {after})");
        assert!(after <= before, "{why} ({before} → {after})");
    }
}

#[test]
fn a_castle_trap_bites_attackers_during_a_siege_only() {
    let (mut world, _db, _l) = combat_test_world();
    let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    insert_damage_zone(&mut world, damage_params(CASTLE));
    let v = world.vitals_mut(PLAYER);
    (v.max_hp, v.cur_hp) = (1_000_000, 1_000_000.0);
    let burn = |world: &mut World| {
        let before = hp(world, PLAYER);
        sweep(world, 20);
        before - hp(world, PLAYER)
    };

    assert_eq!(burn(&mut world), 0.0, "no siege, no trap");

    // Every castle keeps a `Siege` record all the time, so a record does not
    // mean a running siege.
    world
        .sieges
        .insert(CASTLE, model::siege::Siege::new(CASTLE));
    assert_eq!(burn(&mut world), 0.0, "the siege is not running");
    world.sieges.get_mut(&CASTLE).unwrap().in_progress = true;
    assert!(burn(&mut world) > 0.0, "armed while the siege runs");

    world.player_mut(PLAYER).clan_id = 700;
    world.clans.insert(
        700,
        Clan {
            castle_id: CASTLE,
            ..test_clan(700, PLAYER)
        },
    );
    assert_eq!(burn(&mut world), 0.0, "the castle's own defenders");
}

#[test]
fn a_swamp_slows_the_player_until_they_leave() {
    let (mut world, _db, _l) = combat_test_world();
    let _out = ingame_caster(&mut world, CID, PLAYER, 5000, 5000);
    let normal = run_speed(&world);
    insert_swamp_zone(&mut world, swamp_params(0));

    step(&mut world, PLAYER, (0, 0, 0));
    let slowed = run_speed(&world);
    assert!(
        slowed < normal && (slowed - normal * 0.2).abs() < 1.0,
        "slowed by the declared 0.2 ({normal} → {slowed})"
    );

    step(&mut world, PLAYER, (5000, 5000, 0));
    assert_eq!(run_speed(&world), normal, "speed comes back on exit");
}

#[test]
fn a_castle_swamp_is_inert_outside_a_siege() {
    let (mut world, _db, _l) = combat_test_world();
    let _out = ingame_caster(&mut world, CID, PLAYER, 5000, 5000);
    let normal = run_speed(&world);
    insert_swamp_zone(&mut world, swamp_params(CASTLE));
    step(&mut world, PLAYER, (0, 0, 0));

    assert_eq!(
        run_speed(&world),
        normal,
        "18 of the 20 swamps are siege-gated castle traps"
    );
}

/// `DAMAGE_ZONE_VULN` scales zone damage by `1 + value / 100`; Iron Body's -40
/// is mitigation.
#[test]
fn the_area_damage_stat_scales_zone_ticks() {
    use data::model::stats::Stat;

    let burn_with = |vuln: Option<f64>| -> f64 {
        let (mut world, _db, _l) = combat_test_world();
        let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
        insert_damage_zone(&mut world, damage_params(0));
        // A deep HP pool: with less than the burn every variant floors at the
        // same value and the test proves nothing.
        if let Some(v) = world.objects.get_component_mut::<Vitals>(&PLAYER) {
            v.max_hp = 1_000_000;
            v.cur_hp = 1_000_000.0;
        }
        if let Some(v) = vuln {
            let mut mods = world
                .objects
                .get_component::<model::components::stats::StatModifiers>(&PLAYER)
                .cloned()
                .unwrap_or_default();
            mods.add.insert(Stat::DamageZoneVuln, v);
            world.objects.add_components(&PLAYER, mods);
        }
        let before = hp(&world, PLAYER);
        sweep(&mut world, 20);
        before - hp(&world, PLAYER)
    };

    let plain = burn_with(None);
    assert!(plain > 0.0, "the zone burns at all: {plain}");

    let mitigated = burn_with(Some(-40.0));
    assert!(
        (mitigated - plain * 0.6).abs() < 1.0,
        "Iron Body's −40 cuts the burn to 60 % ({plain} → {mitigated})"
    );

    let worsened = burn_with(Some(100.0));
    assert!(
        (worsened - plain * 2.0).abs() < 1.0,
        "+100 doubles it ({plain} → {worsened})"
    );
}

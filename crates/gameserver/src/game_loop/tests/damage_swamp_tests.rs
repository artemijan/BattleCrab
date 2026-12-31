//! `DamageZone` and `SwampZone` (G21 slice 9) — the last two zone types with
//! live content on this dist.

use super::*;

use data::model::components::stats::{Speeds, Vitals};
use data::zone_data::{DamageZoneParams, SwampZoneParams, Zone, ZoneKind};

const PLAYER: i32 = 2001;
const CID: u32 = 1;
const CASTLE: i32 = 5;

fn damage_params(castle_id: i32) -> DamageZoneParams {
    DamageZoneParams {
        // Java's default (`dmgHPSec` unset).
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
    world.data.zone_data.insert(Zone {
        id: 0,
        name: "test_damage".into(),
        castle_id: p.castle_id,
        damage: Some(p),
        sayune_map_id: -1,
        ..test_zone(ZoneKind::Damage, test_territory())
    });
    refresh_zone_masks(world);
}

fn insert_swamp_zone(world: &mut World, p: SwampZoneParams) {
    world.data.zone_data.insert(Zone {
        id: 0,
        name: "test_swamp".into(),
        castle_id: p.castle_id,
        swamp: Some(p),
        sayune_map_id: -1,
        ..test_zone(ZoneKind::Swamp, test_territory())
    });
}

fn sweep(world: &mut World, n: u64) {
    for _ in 0..n {
        world.tick += crate::game_loop::space::effect_zones::SWEEP_PERIOD;
        crate::game_loop::space::effect_zones::damage_zone_tick(world);
    }
}

fn run_speed(world: &World) -> f64 {
    world.comp::<Speeds>(PLAYER).run_spd
}

// ---------------------------------------------------------------------------
// DamageZone.

#[test]
fn only_an_enabled_damage_zone_hurts_and_only_inside() {
    for (at, enabled, hurts, why) in [
        (0, true, true, "lava burns"),
        (5000, true, false, "outside the zone"),
        // 22 of the dist's 35 ship like this.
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

/// A castle trap is armed only while the siege runs, and it spares the castle's
/// own defenders: otherwise the garrison would cook itself on its own defences.
#[test]
fn a_castle_trap_bites_attackers_during_a_siege_only() {
    let (mut world, _db, _l) = combat_test_world();
    let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    insert_damage_zone(&mut world, damage_params(CASTLE));
    // Deep enough that three rounds of burning cannot empty it.
    let v = world.vitals_mut(PLAYER);
    (v.max_hp, v.cur_hp) = (1_000_000, 1_000_000.0);
    let burn = |world: &mut World| {
        let before = hp(world, PLAYER);
        sweep(world, 20);
        before - hp(world, PLAYER)
    };

    assert_eq!(burn(&mut world), 0.0, "no siege, no trap");

    // Every castle keeps a `Siege` record all the time (§2.2).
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

// ---------------------------------------------------------------------------
// SwampZone.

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

/// G34 S4 sub-slice 4 — `AreaDamage` → `Stat.DAMAGE_ZONE_VULN`, which Java's
/// `DamageZone` folds in as `1 + (value / 100)`.
///
/// The stat's name is misleading and the datapack settles it: Iron Body (295)
/// grants **−40** and Dance of Protection (311) **−30**, so both learnable
/// sources are *mitigation*. Driven through the real zone tick rather than
/// asserting the multiplier arithmetic in the test — the point is that the
/// tick reads the stat at all.
#[test]
fn the_area_damage_stat_scales_zone_ticks() {
    use data::model::stats::Stat;

    let burn_with = |vuln: Option<f64>| -> f64 {
        let (mut world, _db, _l) = combat_test_world();
        let _out = ingame_caster(&mut world, CID, PLAYER, 0, 0);
        insert_damage_zone(&mut world, damage_params(0));
        // A deep pool: the fixture's default HP is smaller than the burn, so
        // every variant would floor at "everything they had" and read as
        // identical — the same clamp that made an earlier damage-multiplier
        // test pass under sabotage.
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

    // Positive values really are vulnerability — the name is right, this
    // dist's sources just happen to be negative.
    let worsened = burn_with(Some(100.0));
    assert!(
        (worsened - plain * 2.0).abs() < 1.0,
        "+100 doubles it ({plain} → {worsened})"
    );
}

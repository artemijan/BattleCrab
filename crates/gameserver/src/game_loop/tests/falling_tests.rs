//! Tests drive the real `ValidatePosition` handler: it returns early on a fall,
//! which calling `falling::*` directly would not show.

use super::*;
use crate::game_loop::space::falling::{self, SAFE_FALL_HEIGHT};
use crate::game_loop::space::position::requests::handle_validate_position;
use data::model::components::player::AdminFlags;
use data::model::components::space::FallingDamage;
use data::model::components::stats::StatModifiers;
use data::model::stats::Stat;

const DROP: i32 = 1333;

fn faller(world: &mut World, max_hp: i32) -> UnboundedReceiver<bytes::Bytes> {
    install_wall_region(world);
    let rx = ingame_player(world, 1, 4001, 1000, 1000, 0);
    let v = world.vitals_mut(4001);
    v.max_hp = max_hp;
    v.cur_hp = f64::from(max_hp);
    rx
}

fn report(world: &mut World, x: i32, z: i32) {
    handle_validate_position(world, 1, &validate_position_body(x, 1000, z, 0));
}

fn landed(world: &mut World, max_hp: i32) -> UnboundedReceiver<bytes::Bytes> {
    let mut rx = faller(world, max_hp);
    zones::revalidate_zone(world, 4001, true);
    drain(&mut rx);
    rx
}

fn fall_pending(world: &World) -> bool {
    world.objects.has_component::<FallingDamage>(&4001)
}

fn advance(world: &mut World, ticks: u64) {
    each_tick(world, ticks, falling::falling_damage_tick);
}

/// The HP is taken 1.5 s (15 ticks) after the report, not on it.
#[test]
fn a_fall_beyond_the_safe_height_costs_hp_after_the_delay() {
    let (mut world, ..) = test_world();
    let mut rx = landed(&mut world, 1000);

    report(&mut world, 1000, -DROP);

    let pkt = rx.try_recv().expect("ValidateLocation sent");
    assert_eq!(pkt[0], server_packets::opcodes::VALIDATE_LOCATION);

    // Fall damage is `fallHeight * maxHp / 1000`.
    let armed = world.comp::<FallingDamage>(4001);
    assert_eq!(armed.damage, 1333);
    assert_eq!(
        world.vitals(4001).cur_hp,
        1000.0,
        "no HP comes off on the report itself"
    );

    advance(&mut world, 14);
    assert_eq!(world.vitals(4001).cur_hp, 1000.0, "still airborne at 1.4 s");

    advance(&mut world, 1);
    // Damage is clamped to current HP - 1, so a fall leaves 1 HP.
    assert_eq!(
        world.vitals(4001).cur_hp,
        1.0,
        "a fall never kills — `min(damage, currentHp - 1)`"
    );
    assert!(!fall_pending(&world), "the task clears itself");

    // The message reports the unclamped damage although the clamped amount is
    // applied.
    let sm = drain(&mut rx)
        .into_iter()
        .find(|p| {
            p[0] == server_packets::opcodes::SYSTEM_MESSAGE
                && sm_id(p) == server_packets::sm_ids::YOU_RECEIVED_S1_FALLING_DAMAGE
        })
        .expect("falling-damage system message");
    assert_eq!(
        i32::from_le_bytes(sm[5..9].try_into().unwrap()),
        1333,
        "the message carries the full damage, not the clamped 999"
    );
}

/// A drop of exactly the class's `baseSafeFall` is not a fall (Dwarven Fighter:
/// 180); one unit more is.
#[test]
fn a_fall_starts_one_unit_past_the_class_safe_height() {
    for (of_the_class, safe) in [(None, SAFE_FALL_HEIGHT), (Some(180), 180)] {
        let (mut world, ..) = test_world();
        let mut rx = faller(&mut world, 1000);
        if let Some(base_safe_fall) = of_the_class {
            world.data.player_templates =
                data::PlayerTemplateData::from_vec(vec![data::player_template::PlayerTemplate {
                    class_id: 0,
                    base_safe_fall,
                    ..Default::default()
                }])
                .into();
        }
        zones::revalidate_zone(&mut world, 4001, true);
        drain(&mut rx);

        report(&mut world, 1000, -safe);
        assert!(
            !fall_pending(&world),
            "a drop of exactly {safe} is not a fall"
        );

        // The first report reconciled and adopted the client's z, so put the
        // server back on top.
        world.position_mut(4001).z = 0;
        report(&mut world, 1000, -safe - 1);
        assert!(fall_pending(&world), "one unit past {safe} is");
    }
}

#[test]
fn position_reports_are_swallowed_while_a_fall_is_in_progress() {
    let (mut world, ..) = test_world();
    let mut rx = faller(&mut world, 1000);
    set_running(&mut world, 4001, 120.0);
    zones::revalidate_zone(&mut world, 4001, true);
    drain(&mut rx);

    report(&mut world, 1000, -DROP);
    drain(&mut rx);

    world.tick += 1;
    report(&mut world, 1400, -DROP);
    let pos = *world.position(4001);
    assert_eq!(
        (pos.x, pos.y),
        (1000, 1000),
        "the report is swallowed, not reconciled"
    );
    assert!(
        world
            .objects
            .get_component::<ClientPos>(&4001)
            .is_some_and(|c| c.x != 1400),
        "and it does not even update the client-position mirror"
    );

    // Past the 1 s validation window the same report reconciles normally.
    world.tick += 10;
    report(&mut world, 1400, -DROP);
    assert_eq!(
        world.position(4001).x,
        1400,
        "the latch expires after FALLING_VALIDATION_DELAY"
    );
}

/// The fall stat is `mul * base + add`: the flat term lands after the multiply.
#[test]
fn the_fall_stat_reduces_the_damage_and_the_add_lands_after_the_multiply() {
    let (mut world, ..) = test_world();
    let _rx = faller(&mut world, 1000);

    assert_eq!(
        falling::calc_fall_dam(&world, 4001, 1000),
        1000.0,
        "unmodified: fallHeight × maxHp / 1000"
    );

    // Acrobatics level 1 is `DIFF -60`, a flat 60 off the damage although the
    // effect is named for the safe height.
    let mut mods = world
        .objects
        .get_component::<StatModifiers>(&4001)
        .cloned()
        .expect("stat modifiers");
    mods.add.insert(Stat::Fall, -60.0);
    world.objects.add_components(&4001, mods.clone());
    assert_eq!(falling::calc_fall_dam(&world, 4001, 1000), 940.0);

    mods.mul.insert(Stat::Fall, 2.0);
    world.objects.add_components(&4001, mods);
    assert_eq!(
        falling::calc_fall_dam(&world, 4001, 1000),
        2.0 * 1000.0 - 60.0,
        "mul * base + add — not (base + add) * mul, which would give 1880"
    );
}

#[test]
fn disabling_the_config_stops_the_damage_but_not_the_position_handling() {
    let (mut world, ..) = test_world();
    world.cfg.general.enable_falling_damage = false;
    let mut rx = landed(&mut world, 1000);

    report(&mut world, 1000, -DROP);

    assert!(
        drain(&mut rx)
            .iter()
            .any(|p| p[0] == server_packets::opcodes::VALIDATE_LOCATION),
        "the client is still pushed back above ground"
    );
    assert_eq!(
        world.comp::<FallingDamage>(4001).damage,
        0,
        "…with nothing to apply"
    );

    world.tick += 1;
    report(&mut world, 3000, -DROP);
    assert_eq!(world.position(4001).x, 1000);

    advance(&mut world, 20);
    assert_eq!(world.vitals(4001).cur_hp, 1000.0);
}

/// The damage is priced once, on the report that opens the fall; later reports
/// only push the clock out.
#[test]
fn a_continuing_fall_reprices_nothing_and_only_defers_the_clock() {
    let (mut world, ..) = test_world();
    let _rx = landed(&mut world, 10_000);

    report(&mut world, 1000, -400);
    let first = *world.comp::<FallingDamage>(4001);
    assert_eq!(first.damage, 4000, "400 × 10000 / 1000");

    world.tick += 11;
    world.position_mut(4001).z = 0;
    report(&mut world, 1000, -5000);
    let second = *world.comp::<FallingDamage>(4001);
    assert_eq!(second.damage, 4000, "the price is not recomputed");
    assert_eq!(
        second.due_tick,
        world.tick + 15,
        "but the 1.5 s clock restarts from this report"
    );
}

#[test]
fn death_flight_and_water_are_not_falls() {
    use data::model::components::space::ZoneFlags;
    use data::zone_data::ZoneKind;

    for case in ["dead", "flying", "water"] {
        let (mut world, ..) = test_world();
        let _rx = faller(&mut world, 1000);
        match case {
            "dead" => world.vitals_mut(4001).dead = true,
            "flying" => {
                // Only the wyvern mount makes `is_flying` true.
                world
                    .objects
                    .get_component_mut::<Player>(&4001)
                    .unwrap()
                    .mount_type = 2;
            }
            _ => world.objects.add_components(
                &4001,
                ZoneFlags {
                    mask: ZoneKind::Water.bit(),
                    ..Default::default()
                },
            ),
        }

        assert!(
            !falling::is_falling(&mut world, 4001, -DROP),
            "{case}: not a fall"
        );
        assert!(!fall_pending(&world), "{case}: nothing armed");
    }
}

/// An invulnerable player (teleport protection included) discards the pending
/// fall instead of deferring it.
#[test]
fn an_invulnerable_player_discards_the_pending_fall() {
    for why in ["GM invulnerability", "teleport protection"] {
        let (mut world, ..) = test_world();
        let _rx = landed(&mut world, 1000);
        report(&mut world, 1000, -DROP);
        assert!(fall_pending(&world), "{why}: the fall is armed");
        if why == "GM invulnerability" {
            let flags = AdminFlags {
                invul: true,
                ..Default::default()
            };
            world.objects.add_components(&4001, flags);
        } else {
            let until = world.tick + 1000;
            world.player_mut(4001).teleport_protect_end_tick = until;
        }

        advance(&mut world, 15);
        assert_eq!(world.vitals(4001).cur_hp, 1000.0, "{why} takes nothing");
        assert!(!fall_pending(&world), "{why}: dropped, not held for later");
    }
}

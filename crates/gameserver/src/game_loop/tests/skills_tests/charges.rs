//! Force charges: building them with Focus Momentum, the ten-minute decay,
//! and spending them on an energy attack.

use super::*;
use data::model::skill::effects::SkillEffect;

/// Sonic Focus (8) level 1 plus Sonic Mastery (992) level 1 — the
/// `FocusEnergy` passive that raises `MAX_MOMENTUM` (base 0) to 1 while a
/// sword is equipped — with Long Sword (2) in hand.
fn learn_sonic_focus(world: &mut World, oid: i32) {
    let book = &mut world
        .objects
        .get_component_mut::<SkillBook>(&oid)
        .unwrap()
        .0;
    book.insert(8, 1);
    book.insert(992, 1);
    // `EquipWeapon` DUAL/DUALBLUNT/SWORD/BLUNT on both skills.
    arm(world, oid, 2);
    passive_skills::refresh_conditioned_passives(world, oid);
}

/// G19 `FocusMomentum` effect: Sonic Focus (8, real dist data, level 1 grants
/// max 1 charge) builds "Force" — previously silently dropped, so the
/// warrior Force-builder skills did nothing. First cast lands (0 → 1, the
/// `min(maxCharges 1, MAX_MOMENTUM 1)` cap) with SM 324 ("reached maximum
/// capacity"); recasting at the cap is refused outright (no further gain,
/// same SM).
#[test]
fn focus_momentum_builds_force_and_refuses_past_the_cap() {
    let (mut world, ..) = test_world();
    world.data = dist::game_data_owned();

    let mut rx = ingame_player_access(&mut world, 1, 5501, 0);
    drain(&mut rx);
    learn_sonic_focus(&mut world, 5501);

    handle_request_magic_skill_use(&mut world, 1, &magic_skill_use_body(8, false));
    advance_world(&mut world, 20); // hitTime 900 ms
    assert_eq!(
        world
            .objects
            .get_component::<Player>(&5501)
            .unwrap()
            .charges,
        1,
        "0 -> 1, the level-1 cap"
    );
    let packets = drain(&mut rx);
    assert!(
        has_system_message(
            &packets,
            server_packets::sm_ids::YOUR_FORCE_HAS_REACHED_MAXIMUM_CAPACITY
        ),
        "reached-cap SystemMessage on the capping cast"
    );

    // Off cooldown or not, the skill is castable again; already at the cap,
    // it refuses outright (no charge change, same SM, no further gain).
    handle_request_magic_skill_use(&mut world, 1, &magic_skill_use_body(8, false));
    advance_world(&mut world, 20);
    assert_eq!(
        world
            .objects
            .get_component::<Player>(&5501)
            .unwrap()
            .charges,
        1,
        "still capped at 1"
    );
}

/// Java's ten-minute Force decay (`ResetChargesTask`): charges clear on their
/// own, the clock restarts on every gain, and it stops when the pool empties.
///
/// The port cannot cancel a scheduled task, so "restart" is a generation
/// counter — a stale task fires and does nothing. Each leg below fails
/// differently, so they are asserted separately.
#[test]
fn force_charges_decay_after_ten_minutes_and_the_clock_restarts_on_a_gain() {
    /// 600 000 ms at 100 ms a tick.
    const DECAY: u64 = 6_000;

    let charges = |w: &World| w.objects.get_component::<Player>(&5541).unwrap().charges;
    let gain = |w: &mut World| {
        handle_request_magic_skill_use(w, 1, &magic_skill_use_body(8, false));
        advance_world(w, 20);
    };
    let build = || {
        let (mut world, ..) = test_world();
        world.data = dist::game_data_owned();
        let rx = ingame_player_access(&mut world, 1, 5541, 0);
        learn_sonic_focus(&mut world, 5541);
        (world, rx)
    };

    // A charge sitting untouched for ten minutes clears itself.
    let (mut world, _rx) = build();
    gain(&mut world);
    assert_eq!(charges(&world), 1, "sanity: Sonic Focus charged");
    advance_world(&mut world, DECAY - 100);
    assert_eq!(charges(&world), 1, "still there just before the deadline");
    advance_world(&mut world, 200);
    assert_eq!(charges(&world), 0, "and gone just after it");

    // A second gain restarts the clock: the *first* task still fires at its
    // original deadline and must do nothing, or the pool empties early.
    let (mut world, _rx) = build();
    gain(&mut world);
    advance_world(&mut world, DECAY / 2);
    world
        .objects
        .get_component_mut::<Player>(&5541)
        .unwrap()
        .charges = 0; // clear the cap so the next cast really charges
    gain(&mut world);
    assert_eq!(charges(&world), 1, "recharged");
    advance_world(&mut world, DECAY / 2 + 100);
    assert_eq!(
        charges(&world),
        1,
        "the first task's deadline passed, but it was superseded"
    );
    advance_world(&mut world, DECAY / 2);
    assert_eq!(charges(&world), 0, "the second one still expires on time");
}

/// `EnergyDamage.instant`: `charge = min(chargeConsume, player.getCharges())`
/// Force is spent and each one adds 10 % to
/// `77 * ((pAtk * levelMod) + power) / pDef`. A caster short of Force still
/// hits, for what it has.
#[test]
fn energy_attack_spends_charges_for_bonus_damage() {
    const CASTER: i32 = 5511;
    let npc = NPC_OID + 2;
    // (damage, charges left) of one uncritical hit, cast with `charges` Force.
    let hit = |charges: i32| -> (f64, i32) {
        let (mut world, ..) = combat_test_world();
        let _rx = ingame_caster(&mut world, 1, CASTER, 0, 0);
        add_test_npc(&mut world, npc, 40001, "Monster", 5, 20, 0, 0);
        {
            let p = world.objects.get_component_mut::<Player>(&CASTER).unwrap();
            p.level = 11; // levelMod (11 + 89) / 100 = 1
            p.charges = charges;
        }
        world
            .objects
            .get_component_mut::<model::components::stats::CombatStats>(&CASTER)
            .unwrap()
            .p_atk = 200.0;
        world
            .objects
            .get_component_mut::<model::components::stats::CombatStats>(&npc)
            .unwrap()
            .p_def = 100.0;
        {
            let v = world.objects.get_component_mut::<Vitals>(&npc).unwrap();
            v.max_hp = 1_000_000;
            v.cur_hp = 1_000_000.0;
        }
        let skill = Skill {
            id: 9_206,
            level: 1,
            effects: vec![SkillEffect::EnergyDamage {
                power: 300.0,
                critical_chance: 0.0,
                p_def_mod: 1.0,
                charge_consume: 2,
                ignore_shield_defence: true,
            }],
            ..Default::default()
        };
        world.clear_forced_rolls();
        world.force_rolls([50; 12]);
        effects::apply_skill_effects(&mut world, CASTER, npc, &skill);
        (
            1_000_000.0 - hp_of(&world, npc),
            world
                .objects
                .get_component::<Player>(&CASTER)
                .unwrap()
                .charges,
        )
    };

    // 77 * (200 + 300) / 100 = 385, plus 10 % a charge.
    for (charges, damage, left) in [(5, 462.0, 3), (1, 423.5, 0), (0, 385.0, 0)] {
        let (dealt, remaining) = hit(charges);
        assert!(
            (dealt - damage).abs() < 1e-6,
            "{charges} charges: {dealt}, expected {damage}"
        );
        assert_eq!(remaining, left, "charges left of {charges}");
    }
}

use super::*;
use data::model::skill::effects::SkillEffect;

fn learn_sonic_focus(world: &mut World, oid: i32) {
    let book = &mut world.comp_mut::<SkillBook>(oid).0;
    book.insert(8, 1);
    book.insert(992, 1);
    arm(world, oid, 2);
    passive_skills::refresh_conditioned_passives(world, oid);
}

#[test]
fn focus_momentum_builds_force_and_refuses_past_the_cap() {
    let (mut world, ..) = test_world();
    world.data = dist::game_data_owned();

    let mut rx = ingame_player_access(&mut world, 1, 5501, 0);
    drain(&mut rx);
    learn_sonic_focus(&mut world, 5501);

    handle_request_magic_skill_use(&mut world, 1, &magic_skill_use_body(8, false));
    advance_world(&mut world, 20);
    assert_eq!(world.player(5501).charges, 1, "0 -> 1, the level-1 cap");
    let packets = drain(&mut rx);
    assert!(
        has_system_message(
            &packets,
            server_packets::sm_ids::YOUR_FORCE_HAS_REACHED_MAXIMUM_CAPACITY
        ),
        "reached-cap SystemMessage on the capping cast"
    );

    handle_request_magic_skill_use(&mut world, 1, &magic_skill_use_body(8, false));
    advance_world(&mut world, 20);
    assert_eq!(world.player(5501).charges, 1, "still capped at 1");
}

#[test]
fn force_charges_decay_after_ten_minutes_and_the_clock_restarts_on_a_gain() {
    const DECAY: u64 = 6_000;

    let charges = |w: &World| w.player(5541).charges;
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

    let (mut world, _rx) = build();
    gain(&mut world);
    assert_eq!(charges(&world), 1, "sanity: Sonic Focus charged");
    advance_world(&mut world, DECAY - 100);
    assert_eq!(charges(&world), 1, "still there just before the deadline");
    advance_world(&mut world, 200);
    assert_eq!(charges(&world), 0, "and gone just after it");

    let (mut world, _rx) = build();
    gain(&mut world);
    advance_world(&mut world, DECAY / 2);
    world.player_mut(5541).charges = 0;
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

#[test]
fn energy_attack_spends_charges_for_bonus_damage() {
    const CASTER: i32 = 5511;
    let npc = NPC_OID + 2;
    let hit = |charges: i32| -> (f64, i32) {
        let (mut world, ..) = combat_test_world();
        let _rx = ingame_caster(&mut world, 1, CASTER, 0, 0);
        add_test_npc(&mut world, npc, 40001, "Monster", 5, 20, 0, 0);
        {
            let p = world.player_mut(CASTER);
            p.level = 11;
            p.charges = charges;
        }
        world
            .comp_mut::<model::components::stats::CombatStats>(CASTER)
            .p_atk = 200.0;
        world
            .comp_mut::<model::components::stats::CombatStats>(npc)
            .p_def = 100.0;
        {
            let v = world.vitals_mut(npc);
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
            world.player(CASTER).charges,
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

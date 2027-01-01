use super::*;
use crate::game_loop::tests::npc_tests::select;

#[test]
fn a_single_target_debuff_lands_or_is_resisted_and_reports_it() {
    use model::components::stats::Speeds;
    let landed = server_packets::sm_ids::S1_LANDED_ON_C2_CHANCE_WAS_S3;
    let resisted = server_packets::sm_ids::C1_HAS_RESISTED_S2_CHANCE_WAS_S3;

    for (roll, run_speed, said) in [(0, 96.0, landed), (90, 120.0, resisted)] {
        let (mut world, _db_rx, _link_rx) = combat_test_world();
        let mut a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
        let npc_oid = spawn_debuff_target(&mut world, &mut a_rx);
        let skill = skill_by_id(&world, 1160, 1).expect("Decrease Speed");
        assert!(skill.is_bad() && skill.affect_scope == AffectScope::Single);

        world.force_rolls([roll]);
        effects::apply_skill_effects(&mut world, 3001, npc_oid, &skill);

        let speed = world.comp::<Speeds>(npc_oid).run_spd;
        assert!(
            (speed - run_speed).abs() < 1e-6,
            "roll {roll}: run speed {speed}, expected {run_speed}"
        );
        let outcome: Vec<i16> = drain(&mut a_rx)
            .iter()
            .filter_map(|p| sysmsg_id(p))
            .filter(|id| [landed, resisted].contains(id))
            .collect();
        assert_eq!(outcome, [said], "roll {roll}: what the caster is told");
    }
}

fn chances_resisted(
    world: &mut World,
    a_rx: &mut UnboundedReceiver<bytes::Bytes>,
    target: i32,
    skill: &Skill,
) -> Vec<i32> {
    world.force_rolls([95]);
    effects::apply_skill_effects(world, 3001, target, skill);
    let resisted = |p: &&Vec<u8>| {
        sysmsg_id(p) == Some(server_packets::sm_ids::C1_HAS_RESISTED_S2_CHANCE_WAS_S3)
    };
    let sent = drain(a_rx);
    let chances = sent.iter().filter(resisted);
    chances.filter_map(|p| sysmsg_int(p)).collect()
}

#[test]
fn a_shock_debuff_is_scaled_by_the_targets_shock_defence() {
    use crate::game_loop::skills::effects::merge_defence_traits;
    use model::skill::traits::TraitType;

    let (mut world, _db_rx, _link_rx) = combat_test_world();
    let mut a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
    let npc_oid = spawn_debuff_target(&mut world, &mut a_rx);

    let mut skill = world
        .data
        .skill_data
        .get(1160, 1)
        .expect("Decrease Speed")
        .clone();
    skill.trait_type = TraitType::Shock;

    // (35 - 5 + 3) * 30 + 80 + 30, clamped to the 90 cap.
    assert!(
        chances_resisted(&mut world, &mut a_rx, npc_oid, &skill).contains(&90),
        "unprotected, the stun is offered at the 90 cap",
    );

    merge_defence_traits(&mut world, npc_oid, &[(TraitType::Shock, 1.0)]);
    assert!(
        chances_resisted(&mut world, &mut a_rx, npc_oid, &skill).contains(&0),
        "SHOCK invulnerability refuses the debuff outright",
    );
}

#[test]
fn a_magic_crit_dot_bursts_only_when_the_debuff_lands() {
    let dot_skill = |world: &World| {
        let mut s = world.data.skill_data.get(1160, 1).expect("fixture").clone();
        s.id = 9610;
        s.name = "Test Poison".into();
        s.magic_type = 1;
        s.effects = vec![model::skill::effects::SkillEffect::DamOverTime {
            power: 5.0,
            ticks: 5,
            can_kill: false,
        }];
        s
    };

    let cases: [(&str, &[i32], f64); 3] = [
        ("resisted", &[90], 0.0),
        ("landed, crit", &[0, 0], 50.0),
        ("landed, no crit", &[0, 999], 0.0),
    ];
    for (label, rolls, burst) in cases {
        let (mut world, _db_rx, _link_rx) = combat_test_world();
        let mut a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
        let npc_oid = spawn_debuff_target(&mut world, &mut a_rx);
        let skill = dot_skill(&world);
        world.comp_mut::<CombatStats>(3001).m_crit_hit = 200.0;
        world.vitals_mut(npc_oid).cur_hp = 100.0;

        world.force_rolls(rolls.iter().copied());
        effects::apply_skill_effects(&mut world, 3001, npc_oid, &skill);
        assert_eq!(100.0 - world.vitals(npc_oid).cur_hp, burst, "{label}");
    }
}

#[test]
fn an_attack_trait_buff_installs_and_removes_its_trait() {
    use data::model::components::stats::AttackTraits;
    use data::model::skill::effects::SkillEffect;
    use data::model::skill::traits::{TraitType, WeaknessTrait};
    const CASTER: i32 = 5701;
    const BUFF: i32 = 9_480;

    let beast = TraitType::Weakness(WeaknessTrait::Beast);
    let trait_of = |world: &World| {
        let traits = world.comp_opt::<AttackTraits>(CASTER)?;
        traits.values.get(&beast).copied()
    };
    let (mut world, ..) = cast_test_world();
    let _rx = ingame_caster(&mut world, 1, CASTER, 0, 0);
    let mut buff = synthetic_buff(BUFF, 1, "DETECT_WEAKNESS", 1, 0);
    buff.is_continuous = true;
    buff.effects = vec![SkillEffect::AttackTrait {
        traits: vec![(beast, 0.30)],
    }];
    world.data.skill_data.insert_for_test(buff);
    assert_eq!(trait_of(&world), None);

    land_skill_on_target(&mut world, BUFF, CASTER);
    assert!(has_buff(&world, CASTER, BUFF));
    let up = trait_of(&world).expect("the trait stands");
    assert!((up - 1.30).abs() < 1e-9, "{up}");

    effects::handle_buff_expire(&mut world, CASTER, BUFF);
    assert!(!has_buff(&world, CASTER, BUFF));
    assert_eq!(trait_of(&world), None, "gone with the buff");
}

#[test]
fn damage_block_refuses_incoming_hp_damage_except_a_dot() {
    let (mut world, mut rx) = mystic_knowing(5801, 1418);
    select(&mut world, &mut rx, 5801);
    handle_request_magic_skill_use(&mut world, 1, &magic_skill_use_body(1418, false));
    advance_world(&mut world, 60);

    assert_eq!(
        pbuffs(&world, 5801),
        1,
        "Celestial Shield lands as one buff"
    );
    assert_eq!(
        world.comp::<Buffs>(5801).0[0].effect_flags
            & (model::skill::effect_flag::HP_BLOCK | model::skill::effect_flag::MP_BLOCK),
        model::skill::effect_flag::HP_BLOCK | model::skill::effect_flag::MP_BLOCK,
        "both HP_BLOCK and MP_BLOCK set"
    );

    world.comp_mut::<PlayerVitals>(5801).cur_cp = 0.0;
    let hp_before = pvit(&world, 5801).cur_hp;
    combat::apply_physical_damage(
        &mut world,
        90001,
        5801,
        999_999.0,
        combat::DamageHit::default(),
    );
    assert_eq!(
        pvit(&world, 5801).cur_hp,
        hp_before,
        "HP_BLOCK refuses a normal hit"
    );
    combat::apply_physical_damage(
        &mut world,
        90001,
        5801,
        5.0,
        combat::DamageHit {
            dot: true,
            ..Default::default()
        },
    );
    assert_eq!(
        pvit(&world, 5801).cur_hp,
        hp_before - 5.0,
        "a DoT tick still lands through HP_BLOCK"
    );
}

#[test]
fn a_lethal_strike_answers_to_its_gates() {
    use model::skill::effects::SkillEffect;
    use model::skill::traits::TraitType;
    type Scene = fn(&mut World, i32) -> i32;
    let monster: Scene = |_, mob| mob;
    let resistant: Scene = |w, mob| {
        effects::merge_defence_traits(w, mob, &[(TraitType::Shock, 0.5)]);
        mob
    };
    let guard: Scene = |w, _| {
        let guard = NPC_OID + 15;
        add_test_npc(w, guard, 40070, "Guard", 5, 40, 0, 0);
        guard
    };
    let harmless_gm: Scene = |w, mob| {
        w.data
            .admin
            .insert_level_for_test(data::admin_data::AccessLevel {
                level: 80,
                is_gm: true,
                give_damage: false,
                ..Default::default()
            });
        w.player_mut(3001).access_level = 80;
        mob
    };
    let cases = [
        ("control", 100.0, TraitType::Shock, monster, 60, true),
        ("resistant", 100.0, TraitType::Shock, resistant, 60, false),
        ("5 of 5.5 %", 5.5, TraitType::None, monster, 5, true),
        ("a guard", 100.0, TraitType::None, guard, 0, false),
        (
            "no giveDamage",
            100.0,
            TraitType::None,
            harmless_gm,
            0,
            false,
        ),
    ];
    for (label, full_lethal, trait_type, scene, roll, lands) in cases {
        let (mut world, _db_rx, _link_rx) = combat_test_world();
        let mut a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
        let mob = spawn_debuff_target(&mut world, &mut a_rx);
        let target = scene(&mut world, mob);
        let v = world.vitals_mut(target);
        v.cur_hp = f64::from(v.max_hp);
        let full = v.cur_hp;

        let mut skill = skill_by_id(&world, 1160, 1).expect("fixture");
        skill.id = 9902;
        skill.magic_type = 0;
        skill.activate_rate = -1;
        skill.magic_level = 80;
        skill.trait_type = trait_type;
        skill.effects = vec![SkillEffect::Lethal {
            full_lethal,
            half_lethal: 0.0,
        }];
        // Rolls: instant-kill resist (resist 0, never evades), then full
        // lethal; a skill with no damage effect rolls no crit.
        world.force_rolls([0, roll]);
        effects::apply_skill_effects(&mut world, 3001, target, &skill);
        let left = world.vitals(target).cur_hp;
        assert_eq!(left, if lands { 1.0 } else { full }, "{label}");
    }
}

//! Debuffs: the land rate, resistances and traits, the damage-over-time
//! burst, and the damage block.

use super::*;

/// A single-target debuff (Decrease Speed 1160) rolls once to land. Against the
/// level-5 test mob the rate constrains to the 90 cap: a roll of 0 is below it,
/// so the mob is slowed (base 120 × 0.80 = 96); a roll of 90 is not, so its
/// speed stays. The caster hears which it was, in this server's own messages
/// 9001 (landed) and 9000 (resisted), which carry the target, the skill and the
/// chance as typed parameters.
#[test]
fn a_single_target_debuff_lands_or_is_resisted_and_reports_it() {
    use model::components::stats::Speeds;
    let landed = S1_LANDED_ON_C2_CHANCE_WAS_S3::ID as i16;
    let resisted = C1_HAS_RESISTED_S2_CHANCE_WAS_S3::ID as i16;

    for (roll, run_speed, said) in [(0, 96.0, landed), (90, 120.0, resisted)] {
        let (mut world, _db_rx, _link_rx) = combat_test_world();
        let mut a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
        let npc_oid = spawn_debuff_target(&mut world, &mut a_rx);
        let skill = skill_by_id(&world, 1160, 1).expect("Decrease Speed");
        assert!(skill.is_bad() && skill.affect_scope == AffectScope::Single);

        world.force_rolls([roll]); // a debuff rolls no magic crit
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

/// **The debuff's `<trait>` meets the target's `DefenceTrait`.** The dist's
/// stuns (Stun Attack 100, Shield Bash 352, …) declare `<trait>SHOCK`, which
/// the parse test above pins; here the fixture debuff borrows that trait so the
/// *consumption* side is visible. Against an unprotected mob the rate
/// constrains to the 90 cap, but a target made invulnerable to SHOCK drags the
/// same cast down to **0** — invulnerability skips the clamp, so the reported
/// chance drops all the way out of the retail range. That number is the proof
/// that `calcGeneralTraitBonus` reaches the landing roll.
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

    // Unprotected: (35 - 5 + 3)·30 + 80 + 30 clamps to the 90 cap.
    world.force_rolls([95]); // a losing land roll
    effects::apply_skill_effects(&mut world, 3001, npc_oid, &skill);
    let msgs = drain(&mut a_rx);
    assert!(
        msgs.iter().any(|p| {
            sysmsg_id(p) == Some(C1_HAS_RESISTED_S2_CHANCE_WAS_S3::ID as i16)
                && sysmsg_int(p) == Some(90)
        }),
        "unprotected, the stun is offered at the 90 cap",
    );

    // Invulnerable to SHOCK: the same cast is offered at the 10 floor.
    merge_defence_traits(&mut world, npc_oid, &[(TraitType::Shock, 1.0)]);
    world.force_rolls([95]);
    effects::apply_skill_effects(&mut world, 3001, npc_oid, &skill);
    let msgs = drain(&mut a_rx);
    assert!(
        msgs.iter().any(|p| {
            sysmsg_id(p) == Some(C1_HAS_RESISTED_S2_CHANCE_WAS_S3::ID as i16)
                && sysmsg_int(p) == Some(0)
        }),
        "SHOCK invulnerability refuses the debuff outright",
    );
}

/// **A resisted DoT does not burst.** Java puts the magic-crit burst in
/// `DamOverTime.onStart`, which `EffectList.add(info)` only reaches when
/// `calcEffectSuccess` passed — so a resisted poison deals nothing at all,
/// crit or no crit. The port used to apply the burst in the *instant* effect
/// pass, before the land roll, so a resisted debuff still hit for `power * 10`.
///
/// (Java carries an inline note that `M.Crit can occur even if this skill is
/// resisted` at that exact spot. It is aspirational — the shipped code does
/// not do it, and neither does this.)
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
        // 90 >= the 90 rate -> resisted, and no crit is rolled.
        ("resisted", &[90], 0.0),
        // 0 < 90 -> lands, then `onStart`'s own crit roll: power 5 x 10.
        ("landed, crit", &[0, 0], 50.0),
        ("landed, no crit", &[0, 999], 0.0),
    ];
    for (label, rolls, burst) in cases {
        let (mut world, _db_rx, _link_rx) = combat_test_world();
        let mut a_rx = ingame_caster(&mut world, 1, 3001, 0, 0);
        let npc_oid = spawn_debuff_target(&mut world, &mut a_rx);
        let skill = dot_skill(&world);
        // The crit roll reads the *caster's* `m_crit_hit`; the fixture player
        // has none, so nothing would ever crit.
        world.comp_mut::<CombatStats>(3001).m_crit_hit = 200.0;
        // `Npc::for_test` seeds a 1 000 000 HP pool, but the damage path's stat
        // recalculation clamps it to template 40001's real 100, which alone
        // would read as 999 900 "damage". Start at that real max.
        world.vitals_mut(npc_oid).cur_hp = 100.0;

        world.force_rolls(rolls.iter().copied());
        effects::apply_skill_effects(&mut world, 3001, npc_oid, &skill);
        assert_eq!(100.0 - world.vitals(npc_oid).cur_hp, burst, "{label}");
    }
}

/// `AttackTrait.onStart` / `onExit`: a buff that carries nothing else still
/// lands, its trait stands on the wearer at 1 + 30 % while it is up, and the
/// trait leaves with it (`hasAttackTrait` is false again).
#[test]
fn an_attack_trait_buff_installs_and_removes_its_trait() {
    use data::model::components::stats::AttackTraits;
    use data::model::skill::effects::SkillEffect;
    use data::model::skill::traits::{TraitType, WeaknessTrait};
    const CASTER: i32 = 5701;
    const BUFF: i32 = 9_480;

    let beast = TraitType::Weakness(WeaknessTrait::Beast);
    let trait_of = |world: &World| {
        world
            .objects
            .get_component::<AttackTraits>(&CASTER)
            .and_then(|t| t.values.get(&beast).copied())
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

/// G19 `DamageBlock` effect: Celestial Shield (1418, real dist data,
/// `isMagic`, self-targetable via `targetType TARGET`) sets `HP_BLOCK` +
/// `MP_BLOCK` — previously silently dropped, so this and the other four
/// short invulnerability shields (Flames of Invincibility, Dance of Medusa,
/// Sonic/Force Barrier) did nothing on cast. `HP_BLOCK`'s real consumer is
/// `game_loop::combat::apply_physical_damage`'s new choke-point gate: a huge
/// non-DoT hit does nothing while the shield is up, but a DoT tick (Java's
/// one exemption besides a skill's own HP cost) still lands.
#[test]
fn damage_block_refuses_incoming_hp_damage_except_a_dot() {
    let (mut world, ..) = test_world();
    world.data = dist::game_data_owned();

    // isMagic: needs a real magic casting speed, like the EnemyNot slice's
    // own test found — a level-1 default (Fighter, class 0) stretches the
    // nominal 4 s cast into minutes.
    let mut chr = dummy_char(5801, "Shielded");
    chr.class_id = 10;
    chr.base_class_id = 10;
    chr.skills = vec![(1418, 1, 0)];
    let bundle = Player::from_char(&world.data, &chr);
    let mut rx = ingame_bundle(&mut world, 1, vec![], bundle);
    world.vitals_mut(5801).cur_mp = 200.0;
    drain(&mut rx);

    handle_action(&mut world, 1, &action_body(5801, 0)); // self-target
    drain(&mut rx);
    handle_request_magic_skill_use(&mut world, 1, &magic_skill_use_body(1418, false));
    advance_world(&mut world, 60); // hitTime 4000 ms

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

    // Zero CP so a landed hit reduces HP directly, not absorbed by CP first
    // (the synthetic attacker oid below reads as "playable", which triggers
    // that absorb branch in `player_receive_damage`).
    world.comp_mut::<PlayerVitals>(5801).cur_cp = 0.0;
    let hp_before = pvit(&world, 5801).cur_hp;
    // A huge non-DoT hit: refused outright.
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
    // A DoT tick: Java's one exemption besides a skill's own HP cost.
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

/// What stops a `Lethal`, against a control that lands. Each row is the full
/// chance, the skill's trait, a change to the scene that also picks the target,
/// the full-lethal roll, and whether the target is left at 1 HP.
///
/// - **A trait resistance makes you harder to execute.** Java scales both kill
///   chances by `calcAttributeBonus * calcGeneralTraitBonus(…, false)`; the port
///   applied only the attribute half.
/// - `Rnd.get(100) < _fullLethal * chanceMultiplier` compares against the
///   unrounded `double`: a 5.5 % strike lands on a roll of 5. The port cast the
///   chance to `int` first, so 5 lost.
/// - `effected.isMonster() || effected.isSummon()`: a lethal that lands on any
///   other NPC leaves its HP alone. The port cut every NPC's.
/// - `effector.isPlayer() && !getAccessLevel().canGiveDamage()` refuses the
///   whole effect: a GM tier with `giveDamage="false"` cannot execute either.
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
        // 60 is over the halved 50.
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
        skill.magic_level = 80; // well above the mob, so the level gate passes
        skill.trait_type = trait_type;
        skill.effects = vec![SkillEffect::Lethal {
            full_lethal,
            half_lethal: 0.0,
        }];
        // The instant-kill-resist roll (resist 0, so it never evades), then
        // the full-lethal one. A skill with no damage effect rolls no crit.
        world.force_rolls([0, roll]);
        effects::apply_skill_effects(&mut world, 3001, target, &skill);
        let left = world.vitals(target).cur_hp;
        assert_eq!(left, if lands { 1.0 } else { full }, "{label}");
    }
}

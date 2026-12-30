//! `ReflectSkill` + `BlockMove` — two defensive-stance effects (G19).
//!
//! Physical Mirror 350 and Magical Mirror 351 carry **only** `ReflectSkill`, so
//! both were dropped whole. `BlockMove` is the `_isImmobilized` source that
//! `game_loop::skills::abnormal`'s own module docs listed as missing.

use super::*;

use data::model::skill::effect_flag;
use data::model::skill::effects::SkillEffect;
use data::model::stats::Stat;

const PLAYER: i32 = 9001;
const CID: u32 = 1;

// ---------------------------------------------------------------------------
// BlockMove
// ---------------------------------------------------------------------------

/// `setImmobilized(true)` — the creature can no longer move. This is the
/// `_isImmobilized` term Java's `isMovementDisabled()` ORs and the port had no
/// source for.
#[test]
fn block_move_disables_movement() {
    let (mut world, _db, _l) = cast_test_world();
    let _c = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    assert!(
        !abnormal::is_movement_disabled(&world, PLAYER),
        "mobile to begin with"
    );

    give_flag_buff(&mut world, PLAYER, 110, effect_flag::IMMOBILIZED);
    assert!(
        abnormal::is_movement_disabled(&world, PLAYER),
        "BlockMove pins them in place"
    );
}

/// Unlike a stun, an immobilised creature can still **act** — that is the whole
/// point of Ultimate Defense and Snipe. Only the movement gate closes.
#[test]
fn an_immobilised_creature_can_still_act() {
    let (mut world, _db, _l) = cast_test_world();
    let _c = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    give_flag_buff(&mut world, PLAYER, 110, effect_flag::IMMOBILIZED);

    assert!(abnormal::is_movement_disabled(&world, PLAYER));
    assert!(
        !abnormal::is_blocked_from_actions(&world, PLAYER),
        "immobilise is not a stun — attacking and casting stay available"
    );
}

/// The carriers whose `BlockMove` sits in the ordinary `<effects>` block parse
/// it, and keep the effects they already had.
///
/// **Vengeance 368 is deliberately absent.** Its `BlockMove` lives in
/// `<selfEffects>` and so lands on the caster rather than the target — see
/// `vengeance_block_move_loads_from_its_self_effect_scope` below.
#[test]
fn real_dist_block_move_skills_parse() {
    let skills = dist::skills_owned();
    // Ultimate Defense 110, Snipe 313.
    for id in [110, 313] {
        let skill = skills
            .get(id, 1)
            .unwrap_or_else(|| panic!("skill {id} loads"));
        assert!(
            skill
                .effects
                .iter()
                .any(|e| matches!(e, SkillEffect::BlockMove)),
            "skill {id} carries BlockMove: {:?}",
            skill.effects
        );
        assert_ne!(
            skill.effect_flags() & effect_flag::IMMOBILIZED,
            0,
            "skill {id} contributes the flag"
        );
        assert!(
            skill.effects.len() > 1,
            "skill {id} keeps its other effects"
        );
    }
}

/// **Gap closed.** The `BlockMove` slice found that Vengeance 368's immobilise
/// sat in `<selfEffects>`, a scope the parser did not read; the effect-scopes
/// slice ported it. This test flipped from "still unread" to asserting the
/// effect loads — into `self_effects`, not the general list, because it buffs
/// the caster rather than the target.
#[test]
fn vengeance_block_move_loads_from_its_self_effect_scope() {
    let skills = dist::skills_owned();
    let vengeance = skills.get(368, 1).expect("Vengeance loads");
    assert!(
        vengeance
            .self_effects
            .iter()
            .any(|e| matches!(e, SkillEffect::BlockMove)),
        "now read from <selfEffects>: {:?}",
        vengeance.self_effects
    );
    assert!(
        !vengeance
            .effects
            .iter()
            .any(|e| matches!(e, SkillEffect::BlockMove)),
        "and not merged into the general list, which would apply it to the target"
    );
    assert!(
        vengeance.effects.len() >= 3,
        "its ordinary <effects> still load"
    );
}

// ---------------------------------------------------------------------------
// ReflectSkill
// ---------------------------------------------------------------------------

/// The stat is additive and lands on whoever holds the buff — `pump` →
/// `mergeAdd`. Expressed through the ordinary `StatModifier` pipeline.
#[test]
fn reflect_skill_folds_into_an_additive_stat() {
    let skills = dist::skills_owned();
    // Physical Mirror 350 → the physical stat; Magical Mirror 351 → the magic one.
    let mods_of = |id: i32| {
        skills
            .get(id, 1)
            .unwrap_or_else(|| panic!("skill {id} loads"))
            .stat_modifier_effects()
            .iter()
            .map(|m| (m.stat, m.amount))
            .collect::<Vec<_>>()
    };
    let physical = mods_of(350);
    assert!(
        physical
            .iter()
            .any(|(s, a)| *s == Stat::ReflectSkillPhysic && *a > 0.0),
        "Physical Mirror pumps the physical reflect chance: {physical:?}"
    );
    let magical = mods_of(351);
    assert!(
        magical
            .iter()
            .any(|(s, a)| *s == Stat::ReflectSkillMagic && *a > 0.0),
        "Magical Mirror pumps the magic one: {magical:?}"
    );
    // Both carry both stats — the `type` value is `MAGIC`, not `MAGICAL`;
    // guessing the latter would route every magic reflect into the physical
    // stat and this assertion would fail.
    assert!(
        physical.iter().any(|(s, _)| *s == Stat::ReflectSkillMagic),
        "Physical Mirror also has a magic share"
    );
}

/// Both Mirrors carry *nothing but* `ReflectSkill` — the reason both were
/// dropped whole. Each carries **two** of them: a physical and a magic chance,
/// weighted 30/10 one way and 10/30 the other, so the two Mirrors differ by
/// emphasis rather than by kind.
#[test]
fn the_mirrors_carry_only_reflect_effects() {
    let skills = dist::skills_owned();
    for (id, physical, magic) in [(350, 30.0, 10.0), (351, 10.0, 30.0)] {
        let skill = skills.get(id, 1).unwrap();
        assert!(
            skill
                .effects
                .iter()
                .all(|e| matches!(e, SkillEffect::ReflectSkill { .. })),
            "skill {id} carries only ReflectSkill: {:?}",
            skill.effects
        );
        let got: Vec<(bool, f64)> = skill
            .effects
            .iter()
            .filter_map(|e| match e {
                SkillEffect::ReflectSkill { magic, amount } => Some((*magic, *amount)),
                _ => None,
            })
            .collect();
        assert!(
            got.contains(&(false, physical)),
            "skill {id} physical {physical}: {got:?}"
        );
        assert!(
            got.contains(&(true, magic)),
            "skill {id} magic {magic}: {got:?}"
        );
    }
}

/// Riposte Stance 340 pairs it with several already-ported effects, all of
/// which must survive.
#[test]
fn riposte_stance_keeps_its_other_effects() {
    let skills = dist::skills_owned();
    let riposte = skills.get(340, 1).expect("Riposte Stance loads");
    assert!(
        riposte
            .effects
            .iter()
            .any(|e| matches!(e, SkillEffect::ReflectSkill { magic: false, .. }))
    );
    assert!(
        riposte
            .effects
            .iter()
            .any(|e| matches!(e, SkillEffect::DamageShield { .. })),
        "its DamageShield grant survives"
    );
    assert!(
        riposte
            .stat_modifier_effects()
            .iter()
            .any(|m| m.stat == Stat::AccuracyCombat),
        "and its Accuracy bonus"
    );
}

/// The reflect stat is read off the **defender**, but which of the two applies
/// is decided by the *incoming skill's* magic flag: a defender holding only
/// the physical chance bounces a physical debuff and takes a magic one, and
/// the other way round.
#[test]
fn the_incoming_skill_picks_which_reflect_stat_is_read() {
    const FOE: i32 = 9002;
    const PHYSICAL: i32 = 0;
    const MAGIC: i32 = 1;
    // Who carries the debuff after the cast: (caster, target).
    let cast = |stat: Stat, magic_type: i32| {
        let (mut world, _db, _l) = cast_test_world();
        let _c = ingame_caster(&mut world, CID, PLAYER, 0, 0);
        let _f = ingame_caster(&mut world, CID + 1, FOE, 50, 0);
        set_add_modifier(&mut world, FOE, stat, 100.0);
        let skill = model::skill::Skill {
            id: 9_201,
            level: 1,
            magic_type,
            is_debuff: true,
            is_continuous: true,
            activate_rate: 100,
            abnormal_type: "PA_DOWN".into(),
            abnormal_level: 1,
            abnormal_time: 60,
            effects: vec![SkillEffect::StatModifier(test_stat_modifier_effect())],
            ..Default::default()
        };
        world.data.skill_data.insert_for_test(skill.clone());
        // Reflect 100 beats a 0, and the land rate (floored at 10) lands on one.
        world.force_rolls([0; 32]);
        crate::game_loop::skills::cast::activate_on_target(&mut world, PLAYER, FOE, &skill);
        let holds = |oid: i32| game_loop::skills::abnormal::has_buff(&world, oid, skill.id);
        (holds(PLAYER), holds(FOE))
    };
    let (reflected, landed) = ((true, false), (false, true));

    assert_eq!(cast(Stat::ReflectSkillPhysic, PHYSICAL), reflected);
    assert_eq!(cast(Stat::ReflectSkillPhysic, MAGIC), landed);
    assert_eq!(cast(Stat::ReflectSkillMagic, MAGIC), reflected);
    assert_eq!(cast(Stat::ReflectSkillMagic, PHYSICAL), landed);
}

/// `activateSkill`'s reflection branch, as its comment means it: "instant
/// effects should be casted on target and continuous effects on caster". A
/// reflected nuke-plus-debuff still hurts the target, and its debuff lands on
/// the caster alone — the caster takes no damage of its own.
#[test]
fn a_reflected_debuff_lands_on_the_caster_and_the_damage_on_the_target() {
    const FOE: i32 = 9002;
    let (mut world, _db, _l) = cast_test_world();
    let _c = ingame_caster(&mut world, CID, PLAYER, 0, 0);
    let _f = ingame_caster(&mut world, CID + 1, FOE, 50, 0);
    set_add_modifier(&mut world, FOE, Stat::ReflectSkillMagic, 100.0);
    let skill = model::skill::Skill {
        id: 9_200,
        level: 1,
        magic_type: 1,
        is_debuff: true,
        is_continuous: true,
        activate_rate: 100,
        abnormal_type: "PA_DOWN".into(),
        abnormal_level: 1,
        abnormal_time: 60,
        effects: vec![
            SkillEffect::MagicalDamage {
                power: 50.0,
                debuff_modifier: 1.0,
                races: Vec::new(),
                race_modifier: 1.0,
            },
            SkillEffect::StatModifier(test_stat_modifier_effect()),
        ],
        ..Default::default()
    };
    world.data.skill_data.insert_for_test(skill.clone());
    let hp = |world: &World, oid: i32| world.objects.get_component::<Vitals>(&oid).unwrap().cur_hp;
    let (caster_before, foe_before) = (hp(&world, PLAYER), hp(&world, FOE));
    // Reflect 100 beats a 0, and the land rate (floored at 10) lands on one;
    // the queue covers every roll either half takes.
    world.force_rolls([0; 32]);
    crate::game_loop::skills::cast::activate_on_target(&mut world, PLAYER, FOE, &skill);

    assert!(
        hp(&world, FOE) < foe_before,
        "the damage still hits the target"
    );
    assert_eq!(
        hp(&world, PLAYER),
        caster_before,
        "the caster takes no damage"
    );
    assert!(
        game_loop::skills::abnormal::has_buff(&world, PLAYER, 9_200),
        "the debuff turns on the caster"
    );
    assert!(
        !game_loop::skills::abnormal::has_buff(&world, FOE, 9_200),
        "and not on the target"
    );
}

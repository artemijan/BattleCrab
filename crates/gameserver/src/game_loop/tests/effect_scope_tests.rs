//! Effect scopes — `<selfEffects>`, `<pveEffects>`, `<pvpEffects>` (G19).
//!
//! The parser read only the default `<effects>` block, so every effect declared
//! in another scope silently never loaded. Found by the `BlockMove` slice, where
//! Vengeance 368's immobilise sat in `<selfEffects>` and did nothing.

use super::*;
use crate::game_loop::skills::abnormal::has_buff;

use data::model::skill::effect_flag;
use data::model::skill::effects::SkillEffect;
use data::model::stats::Stat;

const CASTER: i32 = 9501;
const CID: u32 = 1;

/// Run `load` on a throwaway datapack root (ending in `/`, as the loaders
/// expect) that holds `xml` as the only file of `dir`. `name` keeps two tests'
/// roots apart.
pub(super) fn with_datapack_file<T>(
    name: &str,
    dir: &str,
    xml: &str,
    load: impl FnOnce(&str) -> T,
) -> T {
    let root = std::env::temp_dir().join(format!("l2r_{name}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join(dir)).unwrap();
    std::fs::write(root.join(dir).join("test.xml"), xml).unwrap();
    let out = load(&format!("{}/", root.display()));
    let _ = std::fs::remove_dir_all(&root);
    out
}

/// The skills of one made-up `<list>`, through the real loader.
pub(super) fn skills_from_xml(name: &str, xml: &str) -> data::skill_data::SkillData {
    with_datapack_file(
        name,
        data::skill_data::SKILLS_DIR,
        xml,
        data::skill_data::SkillData::load_from,
    )
}

/// The `Heal` powers of an effect list, in order: a fixture that gives each
/// effect its own power can name exactly which ones loaded.
pub(super) fn heal_powers(effects: &[SkillEffect]) -> Vec<f64> {
    effects
        .iter()
        .map(|e| match e {
            SkillEffect::Heal { power } => *power,
            other => panic!("not a Heal: {other:?}"),
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Parsing
// ---------------------------------------------------------------------------

/// Vengeance 368 is the case that exposed the gap: its `BlockMove` lives in
/// `<selfEffects>` while its defence buffs live in `<effects>`. Both must now
/// load, into their own lists.
#[test]
fn vengeance_self_effect_now_loads() {
    let skills = dist::skills_owned();
    let v = skills.get(368, 1).expect("Vengeance loads");

    assert!(
        v.self_effects
            .iter()
            .any(|e| matches!(e, SkillEffect::BlockMove)),
        "its BlockMove is in self_effects: {:?}",
        v.self_effects
    );
    assert!(
        !v.effects
            .iter()
            .any(|e| matches!(e, SkillEffect::BlockMove)),
        "and not duplicated into the general list"
    );
    assert!(
        v.effects.len() >= 3,
        "its ordinary <effects> still load: {:?}",
        v.effects
    );
}

/// The other learnable `<selfEffects>` carriers. Every one of them holds an
/// already-ported effect, so this slice is pure plumbing with immediate
/// payoff — six skills gained a real self-buff.
#[test]
fn the_learnable_self_effect_skills_all_load_something() {
    let skills = dist::skills_owned();
    // Blinding Blow 321 (Speed), Sonic Rage 345 / Raging Force 346
    // (FocusMomentum), Evade Shot 369 (PhysicalEvasion), Critical Blow 409
    // (FatalBlowRate).
    for id in [321, 345, 346, 369, 409] {
        let skill = skills
            .get(id, 1)
            .unwrap_or_else(|| panic!("skill {id} loads"));
        assert!(
            !skill.self_effects.is_empty(),
            "skill {id} has self effects: {:?}",
            skill.self_effects
        );
    }
}

/// Critical Blow 409's self-effect is a `FatalBlowRate` buff — a stat the port
/// already reads in `calc_blow_success`, so the plumbing produces a real
/// mechanical change rather than an inert marker.
#[test]
fn critical_blow_self_buffs_its_own_blow_rate() {
    let skills = dist::skills_owned();
    let cb = skills.get(409, 1).expect("Critical Blow loads");
    let self_mods: Vec<_> = cb
        .self_effects
        .iter()
        .filter_map(|e| match e {
            SkillEffect::StatModifier(m) => Some(m.stat),
            _ => None,
        })
        .collect();
    assert!(
        self_mods.contains(&Stat::BlowRate),
        "self-buffs BlowRate: {self_mods:?}"
    );
}

/// Java keeps one effect list per `EffectScope`: every block fills its own
/// list and no other, and a block that names no scope fills none.
#[test]
fn each_scope_loads_into_its_own_list() {
    let skills = skills_from_xml(
        "effect_scopes",
        r#"<list><skill id="9952" toLevel="1" name="Scoped">
            <operateType>A2</operateType>
            <effects><effect name="Heal"><power>1</power></effect></effects>
            <selfEffects><effect name="Heal"><power>2</power></effect></selfEffects>
            <pveEffects><effect name="Heal"><power>3</power></effect></pveEffects>
            <pvpEffects><effect name="Heal"><power>4</power></effect></pvpEffects>
            <channelingEffects><effect name="Heal"><power>5</power></effect></channelingEffects>
            <startEffects><effect name="Heal"><power>6</power></effect></startEffects>
            <endEffects><effect name="Heal"><power>7</power></effect></endEffects>
            <unknownEffects><effect name="Heal"><power>8</power></effect></unknownEffects>
        </skill></list>"#,
    );
    let s = skills.get(9952, 1).expect("the snippet loads");
    for (scope, effects, power) in [
        ("effects", &s.effects, 1.0),
        ("selfEffects", &s.self_effects, 2.0),
        ("pveEffects", &s.pve_effects, 3.0),
        ("pvpEffects", &s.pvp_effects, 4.0),
        ("channelingEffects", &s.channeling_effects, 5.0),
        ("startEffects", &s.start_effects, 6.0),
        ("endEffects", &s.end_effects, 7.0),
    ] {
        assert_eq!(heal_powers(effects), [power], "<{scope}>");
    }
}

// ---------------------------------------------------------------------------
// Application
// ---------------------------------------------------------------------------

/// `Skill.activateSkill`'s SELF scope at the end of a real cast: the general
/// effect lands on the target, the self effect on the **caster**. A re-cast
/// takes the held copy off first (`stopSkillEffects(REMOVED, id)`), so the new
/// one lands even where the stacking would weigh it against a stronger copy.
#[test]
fn a_self_effect_lands_on_the_caster() {
    const TARGET: i32 = 9502;
    const SELF_SCOPED: i32 = 9950;
    let (mut world, _db, _l) = cast_test_world();
    let _c = ingame_caster(&mut world, CID, CASTER, 0, 0);
    let _t = ingame_caster(&mut world, 2, TARGET, 40, 0);
    let skill = Skill {
        id: SELF_SCOPED,
        name: "SelfScoped".into(),
        abnormal_type: "SELFSCOPE".into(),
        self_effects: vec![SkillEffect::BlockMove],
        ..skill_by_id(&world, 1068, 1).expect("the fixture's Might")
    };
    learn_skill(&mut world, CASTER, &skill);
    world
        .objects
        .add_components(&CASTER, TargetRef(Some(TARGET)));
    let cast = |world: &mut World| {
        handle_request_magic_skill_use(world, CID, &magic_skill_use_body(SELF_SCOPED, false));
        advance_ticks(world, 30);
    };
    let immobilized =
        |world: &World, oid| abnormal::flags_of(world, oid) & effect_flag::IMMOBILIZED != 0;

    cast(&mut world);
    assert!(has_buff(&world, TARGET, SELF_SCOPED), "the target's half");
    assert!(!immobilized(&world, TARGET), "without the self effect");
    assert!(
        immobilized(&world, CASTER),
        "the caster got the self-effect"
    );

    // The held copy outranks the skill: weighed against it, the re-cast's
    // would be refused.
    world
        .objects
        .get_component_mut::<Buffs>(&CASTER)
        .unwrap()
        .0
        .iter_mut()
        .find(|b| b.skill_id == SELF_SCOPED)
        .unwrap()
        .abnormal_level = 9;
    cast(&mut world);
    let held: Vec<i32> = world
        .objects
        .get_component::<Buffs>(&CASTER)
        .unwrap()
        .0
        .iter()
        .filter(|b| b.skill_id == SELF_SCOPED)
        .map(|b| b.abnormal_level)
        .collect();
    assert_eq!(held, [skill.abnormal_level], "one copy, the fresh one");
}

/// A skill with no scoped effects is unaffected — the overwhelming majority of
/// the datapack, and the case that must not regress.
#[test]
fn an_ordinary_skill_has_no_scoped_effects() {
    let skills = dist::skills_owned();
    // Death Whisper 1242: a plain single-scope buff.
    let dw = skills.get(1242, 1).expect("Death Whisper loads");
    assert!(!dw.effects.is_empty(), "its general effects load");
    assert!(dw.self_effects.is_empty() && dw.pve_effects.is_empty() && dw.pvp_effects.is_empty());
}

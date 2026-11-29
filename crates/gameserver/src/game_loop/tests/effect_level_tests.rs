//! Per-effect level gating — `fromLevel`/`toLevel`/`subLevel` on `<effect>`
//! elements (G19).
//!
//! Java's `SkillData.forEachNamedParamInfoParam` only attaches an effect to the
//! skill levels its declared range covers. The port ignored those attributes
//! entirely, so **775 level-gated effect elements** were live at every level of
//! their skill — Frenzy 176's `PAtk`/`CriticalRate` (`fromLevel="6"
//! toLevel="9"`) were already boosting a level-1 Frenzy, and the enchant-only
//! effects (`fromSubLevel="2001"`) applied to unenchanted skills.
//!
//! Unlike most G19 slices this fixes *already-ported* effects behaving wrongly
//! rather than adding new ones.

use crate::model::skill::effects::SkillEffect;
use crate::model::stats::Stat;

/// How many modifiers for `stat` this skill level carries.
///
/// A *count*, not a presence check: Frenzy 176 has three **ungated** `PAtk`
/// effects alongside its two `fromLevel="6"` ones, so "does level 1 have PAtk"
/// is the wrong question — the gated pair shows up as two extra entries from
/// level 6.
fn count_stat(
    skills: &crate::data::skill_data::SkillData,
    id: i32,
    level: i32,
    stat: Stat,
) -> usize {
    skills
        .get(id, level)
        .unwrap_or_else(|| panic!("skill {id} level {level} loads"))
        .effects
        .iter()
        .filter(|e| matches!(e, SkillEffect::StatModifier(m) if m.stat == stat))
        .count()
}

// ---------------------------------------------------------------------------
// fromLevel / toLevel
// ---------------------------------------------------------------------------

/// Guts 139 — the clearest case. A `MagicalDefence` and a `MaxHp` effect are
/// declared `fromLevel="8" toLevel="10"`, and Guts has no ungated copy of
/// either, so levels 1–7 carry none and 8–10 one each. Without the gate both
/// would be live from level 1.
#[test]
fn guts_gains_its_gated_effects_only_from_level_eight() {
    let skills = super::dist::skills_owned();
    assert!(
        count_stat(&skills, 139, 1, Stat::PhysicalDefence) > 0,
        "sanity: the ungated PDef effects are there at level 1"
    );
    for level in 1..=7 {
        assert_eq!(
            count_stat(&skills, 139, level, Stat::MagicalDefence),
            0,
            "level {level}: no MDef yet"
        );
        assert_eq!(
            count_stat(&skills, 139, level, Stat::MaxHp),
            0,
            "level {level}: no MaxHp yet"
        );
    }
    for level in 8..=10 {
        assert_eq!(
            count_stat(&skills, 139, level, Stat::MagicalDefence),
            1,
            "level {level}: the gated MDef joined"
        );
        assert_eq!(
            count_stat(&skills, 139, level, Stat::MaxHp),
            1,
            "level {level}: the gated MaxHp joined"
        );
    }
}

/// The boundaries are inclusive on both ends (`from <= level && to >= level`),
/// which is where an off-by-one would hide: Guts' 8–10 gate at 7, 8 and 10.
/// A gate that also names sub-levels needs both: Sword Shield 483's
/// `PhysicalAttack` is `fromLevel="7" toLevel="8" fromSubLevel="2001"
/// toSubLevel="2030"`, so the base level 7 does not carry it.
#[test]
fn the_level_range_is_inclusive_at_both_ends() {
    let skills = super::dist::skills_owned();
    assert_eq!(
        count_stat(&skills, 139, 7, Stat::MaxHp),
        0,
        "one below the range: not yet"
    );
    assert_eq!(
        count_stat(&skills, 139, 8, Stat::MaxHp),
        1,
        "the first level in range: included"
    );
    assert_eq!(
        count_stat(&skills, 139, 10, Stat::MaxHp),
        1,
        "the last level in range: still included"
    );
    assert_eq!(
        count_stat(&skills, 483, 7, Stat::PhysicalAttack),
        0,
        "sub-level 0 is outside 2001–2030"
    );
}

/// An effect with no level attributes at all is unaffected — the overwhelming
/// majority of the datapack, and the case that must not regress.
#[test]
fn an_ungated_effect_still_applies_at_every_level() {
    let skills = super::dist::skills_owned();
    // Death Whisper 1242: a plain `CriticalDamage`, no level attributes.
    let max = (1..=15).filter(|l| skills.get(1242, *l).is_some()).count();
    assert!(max > 1, "sanity: Death Whisper has several levels");
    for level in 1..=max as i32 {
        assert!(
            skills
                .get(1242, level)
                .unwrap()
                .effects
                .iter()
                .any(|e| matches!(e, SkillEffect::StatModifier(_))),
            "Death Whisper level {level} keeps its ungated effect"
        );
    }
}

// ---------------------------------------------------------------------------
// Sub-levels (skill enchanting)
// ---------------------------------------------------------------------------

/// Sub-level ranges are the **enchant routes** (1001+/2001+). This port has no
/// enchanted skills, so the sub-level always reads as 0 and an effect gated on
/// such a range must never appear — exactly what Java does for an unenchanted
/// skill.
///
/// Frenzy 176's `Heal` is `fromLevel="8" toLevel="9" fromSubLevel="2001"
/// toSubLevel="2020"`: even at levels 8-9, where the *level* clause passes, the
/// sub-level clause rejects it.
#[test]
fn enchant_only_effects_never_apply_to_an_unenchanted_skill() {
    let skills = super::dist::skills_owned();
    for level in 1..=9 {
        let Some(skill) = skills.get(176, level) else {
            continue;
        };
        assert!(
            !skill
                .effects
                .iter()
                .any(|e| matches!(e, SkillEffect::Heal { .. })),
            "Frenzy level {level} must not carry its enchant-only Heal: {:?}",
            skill.effects
        );
    }
}

/// Guts 139's `Heal` is gated the same way, and Guts is a skill the port
/// already exercises elsewhere (`ResistAbnormalByCategory`) — so its ungated
/// effect must survive while the enchant-only one is dropped.
#[test]
fn guts_keeps_its_ungated_effect_and_drops_the_enchant_only_one() {
    let skills = super::dist::skills_owned();
    let guts = skills.get(139, 1).expect("Guts loads");
    assert!(
        guts.effects.iter().any(
            |e| matches!(e, SkillEffect::StatModifier(m) if m.stat == Stat::ResistAbnormalDebuff)
        ),
        "the real debuff-resist effect survives: {:?}",
        guts.effects
    );
    assert!(
        !guts
            .effects
            .iter()
            .any(|e| matches!(e, SkillEffect::Heal { .. })),
        "the enchant-only Heal is gated out"
    );
}

// ---------------------------------------------------------------------------
// Scale of the change
// ---------------------------------------------------------------------------

/// A guard on the whole datapack: no loaded skill level may carry an effect
/// whose declared range excludes it. Rather than re-parse the XML here, this
/// asserts the *outcome* on the two weapon masteries whose
/// `TriggerSkillByDamageDealt` is level-gated — Sword / Blunt Weapon Mastery
/// 205 from 9, Fist Weapon Mastery 210 (two triggers) from 11. Their lower
/// levels must come out clean.
///
/// What is asserted is that the *count* of effects grows across the boundary by
/// exactly the triggers — the gate ran.
#[test]
fn weapon_mastery_effect_count_changes_at_its_boundary() {
    let skills = super::dist::skills_owned();
    for (id, first, triggers) in [(205, 9, 1), (210, 11, 2)] {
        let below = skills.get(id, first - 1).map(|s| s.effects.len());
        let at = skills.get(id, first).map(|s| s.effects.len());
        // Both levels must exist for the comparison to mean anything.
        assert!(
            below.is_some() && at.is_some(),
            "skill {id} has levels {} and {first}",
            first - 1
        );
        assert_eq!(
            below.unwrap() + triggers,
            at.unwrap(),
            "skill {id}: level {first} adds the triggers to the level below's effects"
        );
    }
}

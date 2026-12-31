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

/// `forEachNamedParamInfoParam`'s gate over every attribute form: a
/// `fromLevel`/`toLevel` range, `level` (both bounds at once), a range with
/// one bound (matches nothing), and the sub-level pair, which only the
/// enchanted instances meet. Each effect is a `Heal` whose power names it.
///
/// An effect without the attributes is the bulk of the datapack: it applies at
/// every level, whatever is dropped beside it (Guts 139). Sub-level ranges are
/// the enchant routes (1001+/2001+): Frenzy 176's `Heal` must not reach an
/// unenchanted Frenzy, even at the levels where its level clause passes.
#[test]
fn each_level_attribute_gates_its_own_effect() {
    let skills = crate::game_loop::testutils::skills_from_xml(
        r#"<list><skill id="9960" toLevel="5" name="Gated">
            <operateType>A1</operateType>
            <effects>
                <effect name="Heal"><power>1</power></effect>
                <effect name="Heal" fromLevel="2" toLevel="3"><power>2</power></effect>
                <effect name="Heal" level="4"><power>3</power></effect>
                <effect name="Heal" fromLevel="3"><power>4</power></effect>
                <effect name="Heal" fromLevel="5" toLevel="5" fromSubLevel="1001" toSubLevel="1002"><power>5</power></effect>
                <effect name="Heal" level="5" subLevel="1002"><power>6</power></effect>
            </effects>
        </skill></list>"#,
    );
    let powers = |level, sub| {
        data::model::skill::effects::SkillEffect::heal_powers_for_test(
            &skills
                .get_enchanted(9960, level, sub)
                .unwrap_or_else(|| panic!("level {level}, sub-level {sub} is built"))
                .effects,
        )
    };
    assert_eq!(powers(1, 0), [1.0], "below every range");
    assert_eq!(powers(2, 0), [1.0, 2.0], "the first level of 2-3");
    assert_eq!(powers(3, 0), [1.0, 2.0], "the last level of 2-3");
    assert_eq!(powers(4, 0), [1.0, 3.0], "`level` is that level alone");
    assert_eq!(powers(5, 0), [1.0], "the enchant-only pair stays out");
    assert_eq!(powers(5, 1001), [1.0, 5.0], "inside the sub-level range");
    assert_eq!(powers(5, 1002), [1.0, 5.0, 6.0], "`subLevel` alone too");
}

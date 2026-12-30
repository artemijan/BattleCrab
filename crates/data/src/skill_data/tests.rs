use super::ParsedSkills;
use super::SkillData;
use super::parse::parse_str;
use crate::dist;
use crate::model::skill;

use crate::model::skill::condition::SkillCondition;
use crate::model::skill::effects::SkillEffect;
use crate::model::skill::target::{AffectObject, AffectScope, OperateType, SkillFly, TargetType};
use crate::model::skill::traits::TraitType;
use crate::model::skill::{AffectType, BasicProperty, NextAction, PercentType, Skill, Vital};
use crate::model::stats::Element;
use rustc_hash::FxHashMap;
use std::collections::BTreeSet;

mod conditions;
mod effects;

/// `key=value` pairs as `<key>value</key>`; text that opens with `<` is XML
/// already.
fn params_xml(params: &str) -> String {
    if params.starts_with('<') {
        return params.to_string();
    }
    params
        .split_whitespace()
        .map(|p| {
            let (key, value) = p.split_once('=').expect("key=value");
            format!("<{key}>{value}</{key}>")
        })
        .collect()
}

/// `<tag name="…">` around its [`params_xml`]; self-closing without any.
fn named_xml(tag: &str, name: &str, params: &str) -> String {
    match params_xml(params) {
        p if p.is_empty() => format!(r#"<{tag} name="{name}" />"#),
        p => format!(r#"<{tag} name="{name}">{p}</{tag}>"#),
    }
}

/// [`parse_str`] over these `<skill>`s.
fn parse(skills: &str) -> SkillData {
    let mut out = ParsedSkills::default();
    parse_str(&format!("<list>{skills}</list>"), &mut out);
    SkillData::from_parsed(out)
}

/// Skill 1 at its only level, with this body.
fn one_skill(body: &str) -> Skill {
    let sd = parse(&format!(
        r#"<skill id="1" toLevel="1" name="T">{body}</skill>"#
    ));
    sd.get(1, 1).expect("the skill").clone()
}

/// The powers of a list of `Heal`s, which these tests use to tell effects
/// apart.
fn heals(effects: &[SkillEffect]) -> Vec<f64> {
    effects
        .iter()
        .map(|e| match e {
            SkillEffect::Heal { power } => *power,
            other => panic!("not a Heal: {other:?}"),
        })
        .collect()
}

/// `Skill.getName()`: one name for every level. A blank one is "no name", so a
/// caller can choose its own fallback.
#[test]
fn names_are_kept_per_skill_id() {
    let sd = parse(
        r#"<skill id="1" toLevel="2" displayId="77" name="Wind Strike"></skill>
           <skill id="2" toLevel="1" name=""></skill>"#,
    );
    assert_eq!(sd.name(1), Some("Wind Strike"));
    assert_eq!(sd.get(1, 2).map(|s| s.name.as_str()), Some("Wind Strike"));
    assert_eq!(sd.get(1, 2).and_then(|s| s.display_id), Some(77));
    assert_eq!(sd.name(2), None);
    assert!(sd.get(2, 1).is_some(), "the nameless skill itself is built");
}

/// A `<skill>` with no fields is Java's `Skill(StatSet)` defaults, and each
/// field changes its own part of it.
#[test]
fn skill_fields_load_over_javas_defaults() {
    let plain = || Skill {
        id: 1,
        level: 1,
        name: "T".to_string(),
        // No `<operateType>` at all: not castable.
        operate_type: OperateType::Other,
        cast_range: -1,
        effect_range: -1,
        ..Skill::default()
    };
    #[rustfmt::skip]
    let rows = [
        ("", plain()),
        ("castRange=600 effectRange=1100", Skill { cast_range: 600, effect_range: 1100, ..plain() }),
        ("hitTime=4000 coolTime=500 hitCancelTime=0.5", Skill { hit_time: 4000, cool_time: 500, hit_cancel_time: 0.5, ..plain() }),
        ("reuseDelay=1200 reuseDelayGroup=10008 staticReuse=true", Skill { reuse_delay: 1200, reuse_delay_group: 10008, static_reuse: true, ..plain() }),
        // `mpPerChanneling` follows `mpConsume` unless it is given.
        ("mpConsume=7 mpInitialConsume=2 hpConsume=3", Skill { mp_consume: 7, mp_initial_consume: 2, hp_consume: 3, mp_per_channeling: 7, ..plain() }),
        ("mpConsume=7 mpPerChanneling=80", Skill { mp_consume: 7, mp_per_channeling: 80, ..plain() }),
        // Seconds in the file, milliseconds here.
        ("channelingTickInterval=2.0 channelingStart=1.5 channelingSkillId=5104", Skill { channeling_tick_ms: 2000, channeling_start_ms: 1500, channeling_skill_id: 5104, ..plain() }),
        ("itemConsumeId=736 itemConsumeCount=1", Skill { item_consume_id: 736, item_consume_count: 1, ..plain() }),
        ("soulMaxConsumeCount=5 chargeConsume=2", Skill { soul_max_consume_count: 5, charge_consume_count: 2, ..plain() }),
        ("famePointConsume=1500 clanRepConsume=100", Skill { fame_point_consume: 1500, clan_rep_consume: 100, ..plain() }),
        ("isMagic=2 magicLevel=40 magicCriticalRate=5", Skill { magic_type: 2, magic_level: 40, magic_critical_rate: 5.0, ..plain() }),
        ("activateRate=80 lvlBonusRate=30 effectPoint=-92", Skill { activate_rate: 80, lvl_bonus_rate: 30, effect_point: -92, ..plain() }),
        ("trait=SHOCK basicProperty=PHYSICAL", Skill { trait_type: TraitType::Shock, basic_property: BasicProperty::Physical, ..plain() }),
        ("attributeType=FIRE attributeValue=20", Skill { attribute_type: Some(Element::Fire), attribute_value: 20, ..plain() }),
        ("attributeType=NONE", plain()),
        ("abnormalType=STUN abnormalLevel=3 abnormalTime=-1", Skill { abnormal_type: "STUN".to_string(), abnormal_level: 3, abnormal_time: -1, ..plain() }),
        // An enchant expression can come out fractional; `getInt` truncates it.
        ("abnormalTime=10.5", Skill { abnormal_time: 10, ..plain() }),
        ("abnormalResists=STUN;ROOT subordinationAbnormalType=POISON", Skill { abnormal_resists: vec!["STUN".to_string(), "ROOT".to_string()], subordination_abnormal_type: "POISON".to_string(), ..plain() }),
        // The names' client ids; an unknown one is skipped.
        ("abnormalVisualEffect=STUN;NO_SUCH_VISUAL;DOT_BLEEDING", Skill { abnormal_visuals: vec![7, 1], ..plain() }),
        ("affectRange=200", Skill { affect_range: 200, ..plain() }),
        ("affectLimit=5-12", Skill { affect_limit: (5, 12), ..plain() }),
        ("affectLimit=5", Skill { affect_limit: (5, 0), ..plain() }),
        ("fanRange=0;10;200;180", Skill { fan_range: [0, 10, 200, 180], ..plain() }),
        ("nextAction=ATTACK", Skill { next_action: NextAction::Attack, ..plain() }),
        ("nextAction=CAST icon=icon.skill1177", Skill { next_action: NextAction::Cast, icon: "icon.skill1177".to_string(), ..plain() }),
        ("canBeDispelled=false isDebuff=true", Skill { can_be_dispelled: false, is_debuff: true, ..plain() }),
        ("isSharedWithSummon=false displayInList=false", Skill { shared_with_summon: false, display_in_list: false, ..plain() }),
        ("isTriggeredSkill=true excludedFromCheck=true", Skill { is_triggered_skill: true, excluded_from_check: true, ..plain() }),
        ("withoutAction=true isSuicideAttack=true", Skill { without_action: true, is_suicide_attack: true, ..plain() }),
        ("isMentoring=true isRecoveryHerb=true", Skill { is_mentoring: true, is_recovery_herb: true, ..plain() }),
        ("blockedInOlympiad=true deleteAbnormalOnLeave=true", Skill { blocked_in_olympiad: true, delete_abnormal_on_leave: true, ..plain() }),
        ("canCastWhileDisabled=true blockActionUseSkill=true", Skill { can_cast_while_disabled: true, block_action_use_skill: true, ..plain() }),
        ("removedOnDamage=True abnormalInstant=true", Skill { removed_on_damage: true, abnormal_instant: true, ..plain() }),
        ("removedOnAnyActionExceptMove=true isHidingMessages=true", Skill { removed_on_any_action_except_move: true, hiding_messages: true, ..plain() }),
        // `isStayAfterDeath()` is any of three tags, in any case.
        ("stayAfterDeath=True", Skill { stay_after_death: true, ..plain() }),
        ("irreplaceableBuff=true", Skill { stay_after_death: true, irreplaceable_buff: true, ..plain() }),
        ("isNecessaryToggle=true", Skill { stay_after_death: true, necessary_toggle: true, ..plain() }),
        ("toggleGroupId=4 attachToggleGroupId=1", Skill { toggle_group_id: 4, attach_toggle_group_id: 1, ..plain() }),
        // (required toggle, attached skill)
        ("attachSkillList=<item><requiredSkillId>5</requiredSkillId><skillId>6</skillId></item><item><requiredSkillId>7</requiredSkillId><skillId>8</skillId></item>", Skill { attach_skills: vec![(5, 6), (7, 8)], ..plain() }),
    ];
    for (fields, want) in rows {
        // `Skill` has no `PartialEq`; its `Debug` text names every field.
        let got = one_skill(&params_xml(fields));
        assert_eq!(format!("{got:?}"), format!("{want:?}"), "[{fields}]");
    }
}

/// What the readers make of the raw fields.
#[test]
fn derived_answers_follow_the_fields() {
    let rolled = one_skill("<affectLimit>5-12</affectLimit>");
    assert_eq!(rolled.affect_limit(|_| 0), 5);
    assert_eq!(
        rolled.affect_limit(|bound| bound - 1),
        16,
        "`5-12` is 5 + Rnd.get(12)"
    );
    let plain = one_skill("");
    assert_eq!(plain.affect_limit(|_| 0), 0, "no limit, no cap");
    assert_eq!(plain.reuse_key(), 1, "the skill's own id");
    assert_eq!(
        one_skill("<reuseDelayGroup>10008</reuseDelayGroup>").reuse_key(),
        10008
    );
    assert!(one_skill("<effectPoint>-1</effectPoint>").is_bad());
    assert!(!one_skill("<effectPoint>1</effectPoint>").is_bad());
}

/// `overHit` is a param of the damage effects, hoisted to the skill.
#[test]
fn over_hit_is_read_from_the_damage_effects() {
    let over_hit = |attrs: &str| {
        one_skill(&format!(
            "<effects><effect {attrs}><overHit>true</overHit></effect></effects>"
        ))
        .over_hit
    };
    assert!(over_hit(r#"name="PhysicalDamage""#));
    assert!(
        !over_hit(r#"name="MagicalSoulDamage""#),
        "the one damage handler that never reads it"
    );
    assert!(
        !over_hit(r#"name="PhysicalDamage" fromLevel="2" toLevel="3""#),
        "an effect of other levels"
    );
    assert!(!one_skill("").over_hit);
}

/// Enchant routes: `<value>` rows with a sub-level range patch the level's own
/// values, one route per thousand.
#[test]
fn enchant_sub_levels_resolve_over_the_base_level() {
    let sd = parse(
        r#"<skill id="1" toLevel="2" name="T">
            <abnormalTime>
                <value fromLevel="1" toLevel="2">10</value>
                <value fromLevel="2" toLevel="2" fromSubLevel="2001" toSubLevel="2003">{base + 0.5 * subIndex}</value>
            </abnormalTime>
            <magicLevel>
                <value fromLevel="1" toLevel="2">{38 + index * 2}</value>
            </magicLevel>
            <effects>
                <effect name="EnergyDamage">
                    <power>
                        <value level="1">100</value>
                        <value level="2">200</value>
                        <value fromLevel="2" toLevel="2" fromSubLevel="1001" toSubLevel="1002">{base + base / 100 * subIndex}</value>
                        <value fromLevel="2" toLevel="2" fromSubLevel="1003" toSubLevel="1003">500</value>
                    </power>
                    <criticalChance><value fromLevel="1" toLevel="2">15</value></criticalChance>
                </effect>
            </effects>
        </skill>"#,
    );

    assert_eq!(
        sd.enchant_routes(1, 2),
        [(1001, 1003), (2001, 2003)],
        "the two rows of route 1 are one route"
    );
    assert!(sd.enchant_routes(1, 1).is_empty(), "level 1 has no route");

    // (level, sub-level) -> power, critical chance, abnormal time, magic level
    for (why, level, sub, want) in [
        ("level 1", 1, 0, (100.0, 15.0, 10, 40)),
        ("level 2", 2, 0, (200.0, 15.0, 10, 42)),
        (
            "route 1, +1: 1% of the base",
            2,
            1001,
            (202.0, 15.0, 10, 42),
        ),
        ("route 1, +2", 2, 1002, (204.0, 15.0, 10, 42)),
        ("route 1, +3: a plain row", 2, 1003, (500.0, 15.0, 10, 42)),
        (
            "route 2, +1: 10.5 is 10 as an int",
            2,
            2001,
            (200.0, 15.0, 10, 42),
        ),
        ("route 2, +2", 2, 2002, (200.0, 15.0, 11, 42)),
    ] {
        let s = sd.get_enchanted(1, level, sub).expect(why);
        assert_eq!((s.level, s.sub_level), (level, sub), "{why}");
        let (power, critical) = match s.effects.as_slice() {
            [
                SkillEffect::EnergyDamage {
                    power,
                    critical_chance,
                    ..
                },
            ] => (*power, *critical_chance),
            other => panic!("{why}: {other:?}"),
        };
        assert_eq!(
            (power, critical, s.abnormal_time, s.magic_level),
            want,
            "{why}"
        );
    }
}

/// Salvation renamed the skills' legacy `<cond msgId>` block to
/// `<conditions msgId>`, the same element name as the skill-condition block.
/// Java's `SkillData` reads only `<condition>` children of a `<conditions>`
/// node, so the legacy block (`<not><player …/></not>`) contributes nothing —
/// Chant of Gate (1429) keeps exactly its `OpCallPc` cast condition.
#[test]
fn a_legacy_msg_id_conditions_block_adds_no_condition() {
    let xml = r#"
    <list>
        <skill id="1429" toLevel="1" name="Chant of Gate">
            <operateType>A1</operateType>
            <conditions msgId="113" addName="1">
                <not>
                    <player insideZoneId="10501, 10502, 10503" />
                </not>
            </conditions>
            <conditions>
                <condition name="OpCallPc" />
            </conditions>
            <effects>
                <effect name="CallParty" />
            </effects>
        </skill>
    </list>"#;
    let mut out = ParsedSkills::default();
    parse_str(xml, &mut out);
    let s = out.skills.get(&(1429, 1)).expect("parsed");
    assert_eq!(s.conditions, vec![skill::condition::SkillCondition::CallPc]);
    assert!(out.gaps.borrow().conditions.is_empty());
}

/// A trimmed Wind Strike (1177): per-level `targetType` and
/// `MagicalDamage` power, scalar `isMagic`/`castRange`, per-level
/// `effectPoint` — the exact shapes in `01100-01199.xml`.
#[test]
fn parses_wind_strike_shaped_skill() {
    let xml = r#"
    <list>
        <skill id="1177" toLevel="2" name="Wind Strike">
            <castRange>600</castRange>
            <effectPoint>
                <value level="1">-92</value>
                <value level="2">-106</value>
            </effectPoint>
            <effectRange>1100</effectRange>
            <hitTime>4000</hitTime>
            <isMagic>1</isMagic>
            <mpConsume>
                <value level="1">7</value>
                <value level="2">7</value>
            </mpConsume>
            <mpInitialConsume>
                <value level="1">2</value>
                <value level="2">2</value>
            </mpInitialConsume>
            <operateType>A1</operateType>
            <reuseDelay>1200</reuseDelay>
            <targetType>
                <value level="1">ENEMY_ONLY</value>
                <value level="2">ENEMY</value>
            </targetType>
            <effects>
                <effect name="MagicalDamage">
                    <power>
                        <value level="1">12</value>
                        <value level="2">13</value>
                    </power>
                </effect>
            </effects>
        </skill>
    </list>"#;
    let mut out = ParsedSkills::default();
    parse_str(xml, &mut out);

    let l1 = out.skills.get(&(1177, 1)).expect("level 1 parsed");
    assert_eq!(l1.target_type, skill::target::TargetType::EnemyOnly);
    assert_eq!(l1.magic_type, 1);
    assert_eq!(l1.effect_point, -92);
    assert!(l1.is_bad());
    assert_eq!(l1.cast_range, 600);
    assert_eq!(l1.effect_range, 1100);
    assert_eq!(l1.hit_time, 4000);
    assert_eq!(l1.reuse_delay, 1200);
    assert_eq!(l1.mp_consume, 7);
    assert_eq!(l1.mp_initial_consume, 2);
    assert!(
        matches!(l1.effects.as_slice(), [skill::effects::SkillEffect::MagicalDamage { power, .. }] if *power == 12.0)
    );

    let l2 = out.skills.get(&(1177, 2)).expect("level 2 parsed");
    assert_eq!(l2.target_type, skill::target::TargetType::Enemy);
    assert!(
        matches!(l2.effects.as_slice(), [skill::effects::SkillEffect::MagicalDamage { power, .. }] if *power == 13.0)
    );
}

/// `EnableModifySkillDuration`/`SkillDurationList`: an ordinary-level buff in
/// the list has its `abnormalTime` replaced, a `T` toggle in the list is exempt
/// (a `TG` one is not),
/// and a skill absent from the list is untouched (Java `Skill` constructor).
#[test]
fn skill_duration_list_overrides_abnormal_time() {
    let xml = r#"
    <list>
        <skill id="1078" toLevel="1" name="Concentration">
            <operateType>A2</operateType>
            <abnormalTime>1200</abnormalTime>
            <targetType>TARGET</targetType>
        </skill>
        <skill id="9999" toLevel="1" name="A Toggle">
            <operateType>T</operateType>
            <abnormalTime>1200</abnormalTime>
            <targetType>SELF</targetType>
        </skill>
        <skill id="9998" toLevel="1" name="A Group Toggle">
            <operateType>TG</operateType>
            <abnormalTime>1200</abnormalTime>
            <targetType>SELF</targetType>
        </skill>
        <skill id="5555" toLevel="1" name="Not Listed">
            <operateType>A2</operateType>
            <abnormalTime>1200</abnormalTime>
            <targetType>TARGET</targetType>
        </skill>
    </list>"#;
    let mut out = ParsedSkills::default();
    parse_str(xml, &mut out);
    let mut sd = SkillData::from_parsed(out);

    let list = FxHashMap::from_iter([(1078, 7200), (9999, 7200), (9998, 7200)]);
    sd.apply_skill_duration_list(&list);

    assert_eq!(
        sd.get(1078, 1).unwrap().abnormal_time,
        7200,
        "active buff time replaced"
    );
    assert_eq!(
        sd.get(9999, 1).unwrap().abnormal_time,
        1200,
        "toggle is exempt"
    );
    // Java exempts `SkillOperateType.T` alone; a `TG` toggle takes the list.
    assert_eq!(
        sd.get(9998, 1).unwrap().abnormal_time,
        7200,
        "only T is exempt"
    );
    assert_eq!(
        sd.get(5555, 1).unwrap().abnormal_time,
        1200,
        "skill not in list is untouched"
    );

    // Enchanted levels (100..=140) add rather than replace.
    let enchanted = skill::Skill {
        self_continuous: false,
        level: 101,
        ..sd.get(1078, 1).unwrap().clone()
    };
    sd.insert_for_test(enchanted);
    sd.apply_skill_duration_list(&FxHashMap::from_iter([(1078, 100)]));
    assert_eq!(
        sd.get(1078, 101).unwrap().abnormal_time,
        7300,
        "enchanted level adds to base"
    );
}

/// **Every `abnormalVisualEffect` name the dist's own skills use resolves.**
/// The name→client-id table used to stop at id 38 while the datapack
/// references 133 distinct names, so 102 of them (`AURA_BUFF`,
/// `ABSORB_SHIELD`, the grade-change glows…) parsed into nothing and the
/// visual never reached the client. The table is now generated from Java's
/// enum in full, so every name the dist uses resolves.
#[test]
fn every_datapack_abnormal_visual_name_resolves() {
    use crate::model::skill::abnormal::abnormal_visual_client_id;
    const ROOT: &str = crate::DIST_GAME;
    let dir = format!("{ROOT}data/stats/skills");
    let mut names = BTreeSet::new();
    for entry in std::fs::read_dir(&dir).expect("skills dir").flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("xml") {
            continue;
        }
        let xml = std::fs::read_to_string(&path).unwrap_or_default();
        for chunk in xml.split("abnormalVisualEffect>").skip(1) {
            let Some(value) = chunk.split('<').next() else {
                continue;
            };
            for n in value.split(';').map(str::trim).filter(|n| !n.is_empty()) {
                names.insert(n.to_string());
            }
        }
    }
    assert!(names.len() > 100, "the dist really does use many of them");
    let unresolved: Vec<&String> = names
        .iter()
        .filter(|n| abnormal_visual_client_id(n).is_none())
        .collect();
    assert!(
        unresolved.is_empty(),
        "every name the dist skills use must resolve, missing: {unresolved:?}"
    );
    // Spot-check a few that the truncated table used to drop.
    assert_eq!(abnormal_visual_client_id("AURA_BUFF"), Some(57));
    assert_eq!(abnormal_visual_client_id("CHANGE_HAIR_B"), Some(39));
    assert_eq!(abnormal_visual_client_id("ABSORB_SHIELD"), Some(152));
}

/// **Only a recorded decision is demoted.** With the list empty (S7 ported its
/// last entry, `OpSweeper`), every learnable carrier of a gap is a warning
/// again; carriers no tree can reach stay out of this report either way,
/// since the off-chronicle `info` line covers them.
#[test]
fn an_unrecorded_learnable_gap_stays_a_warning() {
    use super::is_recorded_decision;

    let learnable = BTreeSet::from([42, 4242]);
    assert!(!is_recorded_decision(&BTreeSet::from([42]), &learnable));
    assert!(!is_recorded_decision(
        &BTreeSet::from([42, 4242]),
        &learnable
    ));
    assert!(is_recorded_decision(&BTreeSet::from([999_999]), &learnable));
}

/// `SkillOperateType`: how each type is cast, and the `is…()` answers the port
/// keeps as fields.
#[test]
fn operate_types_set_the_cast_flags() {
    use OperateType::{Active, Channeling, Passive, Toggle};
    use SkillFly::{Back, TargetLeft, TargetRight, ToTarget};

    // (type, kind, fly, the other flags that are set)
    for (code, kind, fly, flags) in [
        ("A1", Active, None, ""),
        ("A2", Active, None, "continuous"),
        ("A3", Active, None, "continuous self_continuous"),
        ("A4", Active, None, "continuous"),
        ("A5", Active, None, "continuous silent hiding"),
        ("A6", Active, None, "continuous synergy silent hiding"),
        ("DA1", Active, Some(ToTarget), ""),
        ("DA2", Active, Some(ToTarget), "continuous"),
        ("DA3", Active, Some(Back), ""),
        ("DA4", Active, Some(TargetLeft), "continuous"),
        ("DA5", Active, Some(TargetRight), "continuous"),
        ("CA1", Channeling, None, ""),
        ("CA2", Channeling, None, ""),
        ("CA5", Channeling, None, ""),
        ("T", Toggle, None, "silent"),
        ("TG", Toggle, None, "silent hiding"),
        ("AU", Toggle, None, "silent"),
        ("P", Passive, None, "hiding"),
    ] {
        let s = one_skill(&format!("<operateType>{code}</operateType>"));
        let set: Vec<&str> = [
            (s.is_continuous, "continuous"),
            (s.self_continuous, "self_continuous"),
            (s.synergy, "synergy"),
            (s.not_broadcastable, "silent"),
            (s.hiding_messages, "hiding"),
        ]
        .into_iter()
        .filter_map(|(on, name)| on.then_some(name))
        .collect();
        assert_eq!(
            (s.operate_type, s.fly, set.join(" ").as_str()),
            (kind, fly, flags),
            "{code}"
        );
        assert_eq!(s.operate_code, code);
    }
}

/// `<targetType>`, `<affectScope>` and `<affectObject>` by Java's enum names.
#[test]
fn target_and_affect_names_resolve() {
    use AffectObject as O;
    use AffectScope as A;
    use TargetType as T;
    let read = |tag: &str, name: &str| one_skill(&format!("<{tag}>{name}</{tag}>"));
    for (name, want) in [
        ("SELF", T::Self_),
        ("MY_PARTY", T::MyParty),
        ("TARGET", T::Target),
        ("ENEMY", T::Enemy),
        ("ENEMY_ONLY", T::EnemyOnly),
        ("ENEMY_NOT", T::EnemyNot),
        ("NONE", T::None_),
        ("PC_BODY", T::PcBody),
        ("NPC_BODY", T::NpcBody),
        ("GROUND", T::Ground),
        ("OTHERS", T::Others),
        ("DOOR_TREASURE", T::DoorTreasure),
        ("SUMMON", T::Summon),
        ("OWNER_PET", T::OwnerPet),
        ("HOLYTHING", T::HolyThing),
        ("ITEM", T::Item),
        ("ARTILLERY", T::Artillery),
        ("ADVANCE_BASE", T::AdvanceBase),
        ("FORTRESS_FLAGPOLE", T::FortressFlagpole),
        ("MY_MENTOR", T::MyMentor),
        ("WYVERN_TARGET", T::WyvernTarget),
    ] {
        assert_eq!(read("targetType", name).target_type, want, "{name}");
    }
    for (name, want) in [
        ("SINGLE", A::Single),
        ("NONE", A::Single),
        ("RANGE", A::Range),
        ("POINT_BLANK", A::PointBlank),
        ("PARTY", A::Party),
        ("PLEDGE", A::Pledge),
        ("PARTY_PLEDGE", A::PartyPledge),
        ("DEAD_PLEDGE", A::DeadPledge),
        ("DEAD_PARTY", A::DeadParty),
        ("DEAD_PARTY_PLEDGE", A::DeadPartyPledge),
        ("DEAD_UNION", A::DeadUnion),
        ("FAN", A::Fan),
        ("FAN_PB", A::FanPointBlank),
        ("SQUARE", A::Square),
        ("SQUARE_PB", A::SquarePointBlank),
        ("RING_RANGE", A::RingRange),
        ("RANGE_SORT_BY_HP", A::RangeSortByHp),
        ("SUMMON_EXCEPT_MASTER", A::SummonExceptMaster),
        ("STATIC_OBJECT_SCOPE", A::StaticObject),
        ("VALAKAS_SCOPE", A::Valakas),
        ("WYVERN_SCOPE", A::Wyvern),
    ] {
        assert_eq!(read("affectScope", name).affect_scope, want, "{name}");
    }
    for (name, want) in [
        ("ALL", O::All),
        ("NOT_FRIEND", O::NotFriend),
        ("NOT_FRIEND_PC", O::NotFriendPc),
        ("FRIEND", O::Friend),
        ("FRIEND_PC", O::FriendPc),
        ("CLAN", O::Clan),
        ("UNDEAD_REAL_ENEMY", O::UndeadRealEnemy),
        ("OBJECT_DEAD_NPC_BODY", O::DeadNpcBody),
        ("INVISIBLE", O::Invisible),
        ("HIDDEN_PLACE", O::HiddenPlace),
        ("WYVERN_OBJECT", O::WyvernObject),
    ] {
        assert_eq!(read("affectObject", name).affect_object, want, "{name}");
    }
}

/// A name the port does not know reads as `Other` (or drops the condition) and
/// is recorded, once per skill, for the boot report.
#[test]
fn unknown_names_are_recorded_as_gaps() {
    let sd = parse(
        r#"<skill id="1" toLevel="2" name="T">
            <operateType>X9</operateType>
            <targetType>MOON</targetType>
            <affectScope>TIDE</affectScope>
            <affectObject>CRATER</affectObject>
            <targetConditions><condition name="MoonPhase" /></targetConditions>
            <passiveConditions><condition name="MoonPhase"><phase>3</phase></condition></passiveConditions>
        </skill>"#,
    );
    let s = sd.get(1, 1).expect("the skill is still built");
    assert_eq!(s.operate_type, OperateType::Other);
    assert_eq!(s.target_type, TargetType::Other);
    assert_eq!(s.affect_scope, AffectScope::Other);
    assert_eq!(s.affect_object, AffectObject::Other);
    assert!(s.target_conditions.is_empty() && s.passive_conditions.is_empty());

    let recorded: Vec<String> = sd
        .gaps()
        .categories()
        .into_iter()
        .flat_map(|(kind, map)| {
            map.iter()
                .map(move |(n, ids)| format!("{kind} {n} {ids:?}"))
        })
        .collect();
    assert_eq!(
        recorded,
        [
            "condition passiveConditions/MoonPhase {1}",
            "condition targetConditions/MoonPhase {1}",
            "targetType MOON {1}",
            "affectScope TIDE {1}",
            "affectObject CRATER {1}",
            "operateType X9 {1}",
        ]
    );
}

/// Java keeps one effect list per `EffectScope`; a block of no known scope is
/// recorded and not merged into another.
#[test]
fn effects_are_filed_by_their_block() {
    let heal = |power: i32| named_xml("effect", "Heal", &format!("power={power} abnormalTime=5"));
    let sd = parse(&format!(
        r#"<skill id="1" toLevel="1" name="T">
            <effects>{}<effect name="NoSuchEffect" />{}</effects>
            <selfEffects>{}</selfEffects>
            <pveEffects>{}</pveEffects>
            <pvpEffects>{}</pvpEffects>
            <channelingEffects>{}</channelingEffects>
            <startEffects>{}</startEffects>
            <endEffects><effect name="TrackLimitedSkill" />{}</endEffects>
            <moonEffects>{}</moonEffects>
        </skill>"#,
        heal(1),
        heal(2),
        heal(3),
        heal(4),
        heal(5),
        heal(6),
        heal(7),
        heal(8),
        heal(9),
    ));
    let s = sd.get(1, 1).expect("the skill");
    assert_eq!(heals(&s.effects), [1.0, 2.0], "in file order");
    assert_eq!(heals(&s.self_effects), [3.0]);
    assert_eq!(heals(&s.pve_effects), [4.0]);
    assert_eq!(heals(&s.pvp_effects), [5.0]);
    assert_eq!(heals(&s.channeling_effects), [6.0]);
    assert_eq!(heals(&s.start_effects), [7.0]);
    assert_eq!(
        heals(&s.end_effects),
        [8.0],
        "a continuous effect never starts in the END scope"
    );
    assert_eq!(
        s.effect_names,
        ["Heal", "NoSuchEffect", "Heal"],
        "the general block by name, built or not"
    );
    assert_eq!(
        s.abnormal_time, 0,
        "a tag inside an effect is the effect's, not the skill's"
    );
    let scopes: Vec<&String> = sd.gaps().effect_scopes.keys().collect();
    assert_eq!(scopes, ["moonEffects/Heal"]);
}

/// An `<effect>`'s own level attributes: inclusive at both ends, and a
/// sub-level range keeps it out of the plain level.
#[test]
fn effects_are_gated_by_level_and_sub_level() {
    let sd = parse(
        r#"<skill id="1" toLevel="4" name="T"><effects>
            <effect name="Heal"><power>1</power></effect>
            <effect name="Heal" fromLevel="2" toLevel="3"><power>2</power></effect>
            <effect name="Heal" level="4"><power>3</power></effect>
            <effect name="Heal" fromLevel="2" toLevel="2" fromSubLevel="1001" toSubLevel="1002"><power>4</power></effect>
            <effect name="Heal" fromLevel="1"><power>5</power></effect>
        </effects></skill>"#,
    );
    for (why, level, sub, want) in [
        ("below the range", 1, 0, vec![1.0]),
        ("its first level", 2, 0, vec![1.0, 2.0]),
        ("its last level", 3, 0, vec![1.0, 2.0]),
        ("above it; `level` is a range of one", 4, 0, vec![1.0, 3.0]),
        ("the enchant-only effect", 2, 1001, vec![1.0, 2.0, 4.0]),
    ] {
        let s = sd.get_enchanted(1, level, sub).expect(why);
        assert_eq!(heals(&s.effects), want, "{why}");
    }
}

/// `<skill fromLevel>` starts the level range, and Java's `getSkill` answers a
/// level above the highest with the highest one.
#[test]
fn a_level_outside_the_range() {
    let sd = parse(r#"<skill id="1" fromLevel="2" toLevel="3" name="T"></skill>"#);
    let level = |l: i32| sd.get(1, l).map(|s| s.level);
    assert_eq!(sd.max_level(1), 3);
    for (asked, got) in [
        (0, None),
        (1, None),
        (2, Some(2)),
        (3, Some(3)),
        (8, Some(3)),
    ] {
        assert_eq!(level(asked), got, "level {asked}");
    }
    assert_eq!(
        sd.get_enchanted(1, 8, 1001).map(|s| (s.level, s.sub_level)),
        Some((3, 0)),
        "an enchanted level too"
    );
    assert!(sd.get(2, 1).is_none(), "an unknown skill");
}

/// Java builds an instance for every `(level, subLevel)` a row declares,
/// condition params included.
#[test]
fn enchant_routes_declared_by_a_condition_are_built() {
    let sd = parse(
        r#"<skill id="1" toLevel="1" name="T"><conditions>
            <condition name="RemainHpPer">
                <amount>
                    <value fromLevel="1" toLevel="1">60</value>
                    <value fromLevel="1" toLevel="1" fromSubLevel="2001" toSubLevel="2002">{base + subIndex}</value>
                </amount>
                <percentType>LESS</percentType>
            </condition>
        </conditions></skill>"#,
    );
    assert_eq!(sd.enchant_routes(1, 1), [(2001, 2002)]);
    for (sub, amount) in [(0, 60), (2001, 61), (2002, 62)] {
        assert_eq!(
            sd.get_enchanted(1, 1, sub).expect("built").conditions,
            [SkillCondition::RemainVital {
                vital: Vital::Hp,
                amount,
                percent: PercentType::Less,
                affect: AffectType::Caster,
            }],
            "sub-level {sub}"
        );
    }
}

/// Levels an effect range declares past `toLevel` exist in Java and count
/// toward `getMaxLevel`: plain ones without a sub-level range, enchanted ones
/// with it. A level its own params key is not declared by the range.
#[test]
fn levels_declared_past_to_level_are_built() {
    let sd = parse(
        r#"<skill id="1" toLevel="1" name="T"><effects>
            <effect name="Heal" fromLevel="6" toLevel="7"><power>1</power></effect>
            <effect name="Heal" fromLevel="8" toLevel="8" fromSubLevel="3001" toSubLevel="3002"><power>2</power></effect>
        </effects></skill>
        <skill id="2" toLevel="1" name="T"><effects>
            <effect name="Heal" fromLevel="6" toLevel="7"><power><value level="7">1</value></power></effect>
        </effects></skill>"#,
    );
    let built = |id: i32| -> Vec<i32> {
        (1..=9)
            .filter(|&l| sd.skills.contains_key(&(id, l)))
            .collect()
    };
    assert_eq!(built(1), [1, 6, 7]);
    assert_eq!(sd.max_level(1), 8);
    assert!(
        sd.get(1, 8).is_none(),
        "8 exists only enchanted, and is not above the highest"
    );
    assert_eq!(
        sd.get_enchanted(1, 8, 3002).map(|s| (s.level, s.sub_level)),
        Some((8, 3002))
    );
    assert_eq!(built(2), [1, 6]);
}

/// Java's `matchesLevelAndSubLevel`: a param row keyed exactly `(level, sub)`
/// carries an effect outside its own range.
#[test]
fn an_exactly_keyed_param_row_carries_its_effect() {
    let sd = parse(
        r#"<skill id="1" toLevel="1" name="T">
            <hitTime><value fromLevel="1" toLevel="1" fromSubLevel="1001" toSubLevel="1001">9</value></hitTime>
            <effects>
                <effect name="MagicalDefence" fromLevel="1" toLevel="1" fromSubLevel="2001" toSubLevel="2001">
                    <amount><value fromLevel="1" toLevel="1" fromSubLevel="3001" toSubLevel="3001">5</value></amount>
                </effect>
            </effects>
        </skill>"#,
    );
    for (why, sub, carried) in [
        ("the plain level", 0, false),
        ("another route", 1001, false),
        ("its own range", 2001, true),
        ("the route its amount is keyed on", 3001, true),
    ] {
        let s = sd.get_enchanted(1, 1, sub).expect(why);
        assert_eq!(s.sub_level, sub, "{why}");
        assert_eq!(!s.effect_names.is_empty(), carried, "{why}");
    }
}

/// Every `<effect>` in a dist file, as `(name, params)` — the child elements
/// with plain text, which is all an option effect carries. Read with a regex
/// rather than the parsers under test, so a parser that drops a name cannot
/// also hide it here.
fn dist_effects_in(dir: &str) -> Vec<(String, FxHashMap<String, String>)> {
    let effect =
        regex::Regex::new(r#"(?s)<effect name="([A-Za-z0-9]+)"[^>]*?(/>|>(.*?)</effect>)"#)
            .expect("effect regex");
    let param =
        regex::Regex::new(r"<([A-Za-z0-9]+)>([^<]*)</([A-Za-z0-9]+)>").expect("param regex");
    let mut out = Vec::new();
    for file in crate::xml::xml_files_in(format!("{}{dir}", crate::DIST_GAME)) {
        let text = std::fs::read_to_string(&file).expect("dist file");
        for c in effect.captures_iter(&text) {
            let params = c
                .get(3)
                .map(|body| {
                    param
                        .captures_iter(body.as_str())
                        .filter(|p| p[1] == p[3])
                        .map(|p| (p[1].to_string(), p[2].trim().to_string()))
                        .collect()
                })
                .unwrap_or_default();
            out.push((c[1].to_string(), params));
        }
    }
    out
}

/// Round 13, `EffectMasterHandler`: Java registers a factory for every
/// `<effect name>` the dist uses, in skills and augment options alike (checked
/// against `368d1d560b0`: no dist name is missing from the master handler). The
/// port must likewise build every one, or name it here as deliberately
/// skipped with the reason.
///
/// * Skills: no dist name may land in the parser's gap record.
/// * Options: every name must build at least one stat modifier or trait
///   effect through [`super::option_effects`] (round 17: the trait options are
///   folded too).
#[test]
fn every_dist_effect_name_is_built() {
    let skill_names: BTreeSet<String> = dist_effects_in(super::SKILLS_DIR)
        .into_iter()
        .map(|(name, _)| name)
        .collect();
    assert!(
        skill_names.len() > 300,
        "{} skill effect names",
        skill_names.len()
    );
    let gaps = &dist::skills().gaps().effects;
    let unbuilt: Vec<&String> = skill_names
        .iter()
        .filter(|n| gaps.contains_key(*n))
        .collect();
    assert!(
        unbuilt.is_empty(),
        "skill effects the port drops: {unbuilt:?}"
    );

    let options = dist_effects_in(crate::option_data::OPTIONS_DIR);
    assert!(options.len() > 30_000, "{} option effects", options.len());
    let mut dropped: BTreeSet<&str> = BTreeSet::new();
    for (name, params) in &options {
        if !super::option_effects(name, params).iter().any(|e| {
            matches!(
                e,
                crate::model::skill::effects::SkillEffect::StatModifier(_)
                    | crate::model::skill::effects::SkillEffect::AttackTrait { .. }
                    | crate::model::skill::effects::SkillEffect::DefenceTrait { .. }
            )
        }) {
            dropped.insert(name);
        }
    }
    assert!(
        dropped.is_empty(),
        "option effects the port drops: {dropped:?}"
    );
}

/// Round 13: the registry's two side tables stay consistent with it. A
/// `PERCENT_EFFECTS` name is an `AbstractStatPercentEffect`; it must either
/// resolve through `EFFECT_REGISTRY`, be built by its own arm
/// (`VampiricDefence`), or have no dist carrier at all (the five
/// `ImmobileDamage*`/`PveRaid*DamageBonus` handlers Java registers and no skill
/// or option uses).
#[test]
fn percent_effects_resolve_or_are_unused() {
    let used: BTreeSet<String> = [super::SKILLS_DIR, crate::option_data::OPTIONS_DIR]
        .into_iter()
        .flat_map(dist_effects_in)
        .map(|(name, _)| name)
        .collect();
    for name in super::registry::PERCENT_EFFECTS {
        let in_registry = super::registry::EFFECT_REGISTRY
            .iter()
            .any(|(n, _)| n == name);
        assert!(
            in_registry || *name == "VampiricDefence" || !used.contains(*name),
            "{name}: a percent effect the dist uses but nothing builds"
        );
    }
    // No registry name appears twice (the first would shadow the second).
    let mut seen = BTreeSet::new();
    for (name, _) in super::registry::EFFECT_REGISTRY {
        assert!(seen.insert(name), "{name} registered twice");
    }
}

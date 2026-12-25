mod aggro;
mod control;
mod damage;
mod dispel;
pub(super) mod effect;
mod gathering;
mod stats;
mod summoning;
mod support;
mod ticks;
mod traits;
mod triggers;
mod utility;

use super::CondScope;
use super::EffectScope;
use super::LeveledValues;
use super::ParsedCondition;
use super::ParsedEffect;
use super::SkillGaps;
use super::conditions::build_condition;
use super::record_unported_condition;
use super::value_at;
use crate::model::skill;

use std::cell::RefCell;
pub(crate) fn build_skill(
    id: i32,
    name: &str,
    level: i32,
    sub: i32,
    values: &LeveledValues,
    effects: &[ParsedEffect],
    conditions: &[ParsedCondition],
    gaps: &RefCell<SkillGaps>,
) -> skill::Skill {
    {
        // Integer reads fall back through f64 truncation — an enchant-route
        // expression can evaluate fractionally (`Curse Gloom +1` abnormalTime
        // = 10.5) and Java's `StatSet.getInt` truncates via `Number.intValue`.
        let get_i = |field: &str, default: i32| {
            value_at(values, field, level)
                .and_then(|v| {
                    v.parse::<i32>()
                        .ok()
                        .or_else(|| v.parse::<f64>().ok().map(|f| f as i32))
                })
                .unwrap_or(default)
        };
        let get_f = |field: &str, default: f64| {
            value_at(values, field, level)
                .and_then(|v| v.parse().ok())
                .unwrap_or(default)
        };
        // `SkillOperateType.isSelfContinuous()` — A3 and nothing else.
        let self_continuous = value_at(values, "operateType", level) == Some("A3");
        let operate_type = operate_type_of(values, level, id, gaps);
        let synergy = value_at(values, "operateType", level) == Some("A6");
        // `SkillOperateType.isNotBroadcastable()`.
        let not_broadcastable = matches!(
            value_at(values, "operateType", level),
            Some("AU" | "A5" | "A6" | "TG" | "T")
        );
        // `SkillOperateType.isFlyType()` — the rush skills, by where
        // `handleSkillFly` sends the caster.
        let fly = match value_at(values, "operateType", level) {
            Some("DA1" | "DA2") => Some(skill::target::SkillFly::ToTarget),
            Some("DA3") => Some(skill::target::SkillFly::Back),
            Some("DA4") => Some(skill::target::SkillFly::TargetLeft),
            Some("DA5") => Some(skill::target::SkillFly::TargetRight),
            _ => None,
        };
        // Java `SkillOperateType.isContinuous()` — the A2..A6/DA2..DA5 family.
        // `OperateType` above collapses A1 and A2 into `Active` (the cast
        // pipeline treats them alike), so continuity is read from the raw
        // string instead of derived from it. The NPC AI needs it to tell a
        // buff/debuff apart from an instant nuke when bucketing skills.
        let is_continuous = matches!(
            value_at(values, "operateType", level),
            Some("A2" | "A3" | "A4" | "A5" | "A6" | "DA2" | "DA4" | "DA5")
        );
        let target_type = match value_at(values, "targetType", level) {
            Some(raw) => target_type_from_name(raw).unwrap_or_else(|| {
                SkillGaps::record(&mut gaps.borrow_mut().target_types, raw, id);
                skill::target::TargetType::Other
            }),
            // Java `set.getEnum("targetType", TargetType.class, SELF)`: 3,385
            // active skills on this dist (item skills mostly) declare none.
            None => skill::target::TargetType::Self_,
        };
        // `<abnormalVisualEffect>` is a `;`-separated list of enum names.
        let abnormal_visuals: Vec<i16> = value_at(values, "abnormalVisualEffect", level)
            .unwrap_or("")
            .split(';')
            .filter_map(|n| crate::model::skill::abnormal::abnormal_visual_client_id(n.trim()))
            .collect();
        // `overHit` is an **effect** parameter, not a skill field — the damage
        // handlers (Backstab, EnergyDamage, PhysicalDamage, …) each read
        // `params.getBoolean("overHit", false)`. A skill carries at most one
        // damage effect in practice, so hoisting "any effect declares it" to the
        // skill is behaviourally identical and avoids threading the flag
        // through every `SkillEffect` variant. `MagicalSoulDamage` is the one
        // damage handler that never reads it, so its declaration (skill 1512)
        // arms nothing.
        let over_hit = effects
            .iter()
            .filter(|e| e.applies_at(level, sub) && e.name != "MagicalSoulDamage")
            .any(|e| {
                value_at(&e.params, "overHit", level)
                    .is_some_and(|v| v.trim().eq_ignore_ascii_case("true"))
            });
        let toggle_group_id = get_i("toggleGroupId", 0);
        // `<trait>` — the debuff's own trait, matched against the target's
        // `DefenceTrait` resistances when it lands.
        let trait_type = value_at(values, "trait", level)
            .map(crate::model::skill::traits::TraitType::from_xml)
            .unwrap_or_default();
        let affect_scope = affect_scope_of(values, level, id, gaps);
        let affect_object = affect_object_of(values, level, id, gaps);
        let affect_range = get_i("affectRange", 0);
        // `<affectLimit>min-max</affectLimit>`; a bare value sets min only.
        let affect_limit = value_at(values, "affectLimit", level)
            .map(|v| {
                let mut parts = v.split('-').map(|p| p.trim().parse::<i32>().unwrap_or(0));
                (parts.next().unwrap_or(0), parts.next().unwrap_or(0))
            })
            .unwrap_or((0, 0));
        // `<fanRange>unk;startDegree;fanAffectRange;fanAffectAngle</fanRange>`
        // (Java splits on ';' into `_fanRange[4]`); level-valued in the XML.
        let fan_range = value_at(values, "fanRange", level)
            .map(|v| {
                let mut out = [0i32; 4];
                for (slot, part) in out.iter_mut().zip(v.split(';')) {
                    *slot = part.trim().parse().unwrap_or(0);
                }
                out
            })
            .unwrap_or([0; 4]);

        // Java keeps one condition list per `SkillConditionScope`; unported
        // names drop out here (see `build_condition`'s fail-open note).
        let cond_scope = |want: CondScope| -> Vec<skill::condition::SkillCondition> {
            conditions
                .iter()
                .filter(|c| c.scope == want)
                .filter_map(|c| {
                    let built = build_condition(c, level, sub);
                    if built.is_none() {
                        record_unported_condition(&mut gaps.borrow_mut(), c, id);
                    }
                    built
                })
                .collect()
        };
        let build_scope = |want: EffectScope| {
            effects
                .iter()
                // Java `forEachNamedParamInfoParam`: an effect whose declared level
                // range excludes this level is simply not part of the skill here.
                .filter(|e| e.applies_at(level, sub) && e.scope == want)
                .flat_map(|e| effect::of(e, level, id, gaps))
                .collect::<Vec<_>>()
        };
        // Java keeps one effect list per `EffectScope`; the port carries the
        // ones it can act on. `START`/`END` parse as `Other` and are dropped —
        // they hang off lifecycle hooks this port doesn't have.
        let skill_effects = build_scope(EffectScope::General);
        // The `<effects>` names at this level, ported or not: what Java's
        // `//viewskilleffects` lists (one effect class per name).
        let effect_names: Vec<String> = effects
            .iter()
            .filter(|e| e.applies_at(level, sub) && e.scope == EffectScope::General)
            .map(|e| e.name.clone())
            .collect();
        let self_effects = build_scope(EffectScope::SelfScope);
        let pve_effects = build_scope(EffectScope::Pve);
        let pvp_effects = build_scope(EffectScope::Pvp);
        let channeling_effects = build_scope(EffectScope::Channeling);
        // `applyEffectScope(END, info, true, false)`: instant effects only — a
        // continuous one is never started. Protection of Faith's END
        // `TrackLimitedSkill` is the one on this dist, so it does nothing.
        // `applyEffectScope(START, info, true, false)`: instants only, as END.
        let start_effects = build_scope(EffectScope::Start);
        let end_effects: Vec<_> = build_scope(EffectScope::End)
            .into_iter()
            .filter(|e| !matches!(e, skill::effects::SkillEffect::TrackLimitedSkill))
            .collect();

        // Effect names present in the XML but not in `EFFECT_REGISTRY` are
        // silently dropped (see module docs) — expected for the vast majority
        // of skills, which are outside G6's scope.
        skill::Skill {
            id,
            level,
            sub_level: sub,
            name: name.to_string(),
            display_id: None,
            // Java `set.getString("icon", "icon.skill0000")`.
            icon: value_at(values, "icon", level)
                .unwrap_or("icon.skill0000")
                .to_string(),
            operate_type,
            is_continuous,
            target_type,
            over_hit,
            soul_max_consume_count: get_i("soulMaxConsumeCount", 0),
            charge_consume_count: get_i("chargeConsume", 0),
            abnormal_visuals,
            toggle_group_id,
            affect_scope,
            trait_type,
            affect_object,
            affect_range,
            affect_limit,
            fan_range,
            magic_type: get_i("isMagic", 0),
            static_reuse: value_at(values, "staticReuse", level) == Some("true"),
            magic_level: get_i("magicLevel", 0),
            activate_rate: get_i("activateRate", -1),
            lvl_bonus_rate: get_i("lvlBonusRate", 0),
            magic_critical_rate: get_f("magicCriticalRate", 0.0),
            effect_point: get_i("effectPoint", 0),
            blocked_in_olympiad: value_at(values, "blockedInOlympiad", level)
                .is_some_and(|v| v.eq_ignore_ascii_case("true")),
            // Java `set.getInt("castRange", -1)` / `("effectRange", -1)`. Every
            // consumer either gates on `> 0` or adds the collision radii the
            // way Java does, so -1 and 0 part only by that one unit.
            cast_range: get_i("castRange", -1),
            effect_range: get_i("effectRange", -1),
            hit_time: get_i("hitTime", 0),
            next_action: match value_at(values, "nextAction", level) {
                Some("ATTACK") => crate::model::skill::NextAction::Attack,
                Some("CAST") => crate::model::skill::NextAction::Cast,
                _ => crate::model::skill::NextAction::None,
            },
            // `;`-separated abnormal type names, kept as strings because that
            // is how `abnormal_type` itself is stored — the comparison is a
            // name match, not an enum one.
            abnormal_resists: semicolon_list(values, "abnormalResists", level),
            hit_cancel_time: get_f("hitCancelTime", 0.0),
            cool_time: get_i("coolTime", 0),
            reuse_delay: get_i("reuseDelay", 0),
            reuse_delay_group: get_i("reuseDelayGroup", -1),
            mp_consume: get_i("mpConsume", 0),
            mp_initial_consume: get_i("mpInitialConsume", 0),
            hp_consume: get_i("hpConsume", 0),
            without_action: value_at(values, "withoutAction", level) == Some("true"),
            is_suicide_attack: value_at(values, "isSuicideAttack", level) == Some("true"),
            is_mentoring: value_at(values, "isMentoring", level) == Some("true"),
            is_recovery_herb: value_at(values, "isRecoveryHerb", level) == Some("true"),
            item_consume_id: get_i("itemConsumeId", 0),
            item_consume_count: get_i("itemConsumeCount", 0),
            abnormal_time: get_i("abnormalTime", 0),
            abnormal_level: get_i("abnormalLevel", 0),
            abnormal_type: value_at(values, "abnormalType", level)
                .unwrap_or("NONE")
                .to_string(),
            // Java `set.getBoolean("canBeDispelled", true)` / `("isDebuff", false)`.
            can_be_dispelled: value_at(values, "canBeDispelled", level).is_none_or(|v| v == "true"),
            is_debuff: value_at(values, "isDebuff", level) == Some("true"),
            is_triggered_skill: value_at(values, "isTriggeredSkill", level) == Some("true"),
            // Java `set.getBoolean("excludedFromCheck", false)`.
            excluded_from_check: value_at(values, "excludedFromCheck", level)
                .is_some_and(|v| v.eq_ignore_ascii_case("true")),
            // Java `set.getBoolean("isSharedWithSummon", true)` — note the
            // `true` default: absent tag means shared.
            shared_with_summon: value_at(values, "isSharedWithSummon", level)
                .is_none_or(|v| v.eq_ignore_ascii_case("true")),
            // Java `set.getBoolean("stayAfterDeath", false)`. The dist writes
            // both `true` and `True` for this tag and `Boolean.parseBoolean`
            // is case-insensitive, so compare loosely.
            // Java `isStayAfterDeath()` is `_stayAfterDeath || _irreplaceableBuff
            // || _isNecessaryToggle` — one getter over three tags, so all three
            // are folded here (G34 S3). Salvation spells the tag
            // `irreplaceableBuff` (Interlude's datapack had `irreplacableBuff`)
            // and ships it on 1074 skill levels; reading only
            // `<stayAfterDeath>` would strip every one of them on death.
            delete_abnormal_on_leave: value_at(values, "deleteAbnormalOnLeave", level)
                .is_some_and(|v| v.eq_ignore_ascii_case("true")),
            stay_after_death: ["stayAfterDeath", "irreplaceableBuff", "isNecessaryToggle"]
                .iter()
                .any(|tag| {
                    value_at(values, tag, level).is_some_and(|v| v.eq_ignore_ascii_case("true"))
                }),
            // Java `set.getBoolean("canCastWhileDisabled", false)`.
            can_cast_while_disabled: value_at(values, "canCastWhileDisabled", level)
                .is_some_and(|v| v.eq_ignore_ascii_case("true")),
            // Java `set.getBoolean("removedOnDamage", false)` — same loose
            // compare as above, the dist writes `true` and `True` both.
            removed_on_damage: value_at(values, "removedOnDamage", level)
                .is_some_and(|v| v.eq_ignore_ascii_case("true")),
            removed_on_any_action_except_move: value_at(
                values,
                "removedOnAnyActionExceptMove",
                level,
            )
            .is_some_and(|v| v.eq_ignore_ascii_case("true")),
            abnormal_instant: value_at(values, "abnormalInstant", level)
                .is_some_and(|v| v.eq_ignore_ascii_case("true")),
            irreplaceable_buff: value_at(values, "irreplaceableBuff", level)
                .is_some_and(|v| v.eq_ignore_ascii_case("true")),
            // Java `set.getEnum("subordinationAbnormalType", …, NONE)`.
            subordination_abnormal_type: value_at(values, "subordinationAbnormalType", level)
                .unwrap_or("NONE")
                .to_string(),
            fame_point_consume: get_i("famePointConsume", 0),
            clan_rep_consume: get_i("clanRepConsume", 0),
            block_action_use_skill: value_at(values, "blockActionUseSkill", level)
                .is_some_and(|v| v.eq_ignore_ascii_case("true")),
            // Java `set.getBoolean("displayInList", true)`.
            display_in_list: value_at(values, "displayInList", level)
                .is_none_or(|v| v.eq_ignore_ascii_case("true")),
            // `_isHidingMessages || _operateType.isHidingMessages()`, the
            // latter being P, A5, A6 and TG.
            hiding_messages: value_at(values, "isHidingMessages", level)
                .is_some_and(|v| v.eq_ignore_ascii_case("true"))
                || matches!(
                    value_at(values, "operateType", level),
                    Some("P" | "A5" | "A6" | "TG")
                ),
            operate_code: value_at(values, "operateType", level)
                .unwrap_or_default()
                .to_string(),
            effects: skill_effects,
            effect_names,
            self_continuous,
            synergy,
            not_broadcastable,
            // Java `set.getBoolean("isNecessaryToggle", false)`.
            necessary_toggle: value_at(values, "isNecessaryToggle", level)
                .is_some_and(|v| v.eq_ignore_ascii_case("true")),
            attach_toggle_group_id: get_i("attachToggleGroupId", -1),
            attach_skills: value_at(values, "attachSkillList", level)
                .unwrap_or("")
                .split(';')
                .filter_map(|pair| {
                    let (required, skill) = pair.split_once(',')?;
                    Some((required.trim().parse().ok()?, skill.trim().parse().ok()?))
                })
                .collect(),
            fly,
            self_effects,
            pve_effects,
            pvp_effects,
            channeling_effects,
            start_effects,
            end_effects,
            basic_property: value_at(values, "basicProperty", level)
                .map(skill::BasicProperty::from_xml)
                .unwrap_or_default(),
            conditions: cond_scope(CondScope::General),
            target_conditions: cond_scope(CondScope::Target),
            passive_conditions: cond_scope(CondScope::Passive),
            // Java `set.getInt("mpPerChanneling", _mpConsume)` — the
            // default is the skill's own mpConsume, not 0.
            mp_per_channeling: get_i("mpPerChanneling", get_i("mpConsume", 0)),
            channeling_skill_id: get_i("channelingSkillId", 0),
            // XML values are seconds; Java stores ms (`getFloat × 1000`).
            channeling_tick_ms: (get_f("channelingTickInterval", 0.0) * 1000.0) as i32,
            channeling_start_ms: (get_f("channelingStart", 0.0) * 1000.0) as i32,
            // `<attributeType>FIRE</attributeType>` + `<attributeValue>20` — the skill's element for `calcAttributeBonus`. `NONE` and
            // unknown names read as no element, like Java's enum default.
            attribute_type: value_at(values, "attributeType", level)
                .and_then(crate::model::stats::Element::from_xml),
            attribute_value: get_i("attributeValue", 0),
        }
    }
}

/// The `<operateType>` as an `OperateType`; an unmapped name is recorded as a gap.
fn operate_type_of(
    values: &LeveledValues,
    level: i32,
    id: i32,
    gaps: &RefCell<SkillGaps>,
) -> skill::target::OperateType {
    match value_at(values, "operateType", level) {
        // `SkillOperateType.isActive()` minus the channeling and fly
        // families. A1..A6 differ in continuity, which is read off the
        // `operateType` string into `is_continuous` rather than from this
        // enum, so they collapse here.
        //
        // A3 additionally sets `isSelfContinuous()`, which
        // `BuffInfo.isDisplayedForEffected` reads — see
        // `ActiveBuff::displayed`. It is carried on the skill separately
        // (`self_continuous`) rather than through this enum, because the
        // enum is about *castability* and A3 is an ordinary active here.
        //
        // Falling to `Other` is not a cosmetic gap: `use_magic_on` bails
        // outright on anything that is neither `Active` nor `Channeling`,
        // so an unmapped active operate type means the skill **cannot be
        // cast at all**. A3 (Blinding Blow 321, Vengeance 368, Evade Shot
        // 369, Critical Blow 409, Aura Flare 1231) and CA5 (Battle Stance
        // 426, Spell Stance 427) were seven learnable skills in exactly
        // that state.
        //
        // The DA family casts through the same pipeline. What sets it
        // apart is `isFlyType()`, carried separately as `fly` in
        // `build_skill`. (Java's `isActive()` leaves DA3 out, but nothing on the cast path asks
        // it — only item-skill reuse and `calcMagicAffected` do.)
        Some("A1" | "A2" | "A3" | "A4" | "A5" | "A6" | "DA1" | "DA2" | "DA3" | "DA4" | "DA5") => {
            skill::target::OperateType::Active
        }
        Some("P") => skill::target::OperateType::Passive,
        // `SkillOperateType.isToggle()`: T, TG, AU.
        Some("T" | "TG" | "AU") => skill::target::OperateType::Toggle,
        // `SkillOperateType.isChanneling()`: CA1, CA2, CA5.
        Some("CA1" | "CA2" | "CA5") => skill::target::OperateType::Channeling,
        other => {
            if let Some(raw) = other {
                SkillGaps::record(&mut gaps.borrow_mut().operate_types, raw, id);
            }
            skill::target::OperateType::Other
        }
    }
}

/// `affectScope` defaults to SINGLE when absent (Java's Skill ctor). An
/// unmapped name is recorded as a gap.
fn affect_scope_of(
    values: &LeveledValues,
    level: i32,
    id: i32,
    gaps: &RefCell<SkillGaps>,
) -> skill::target::AffectScope {
    match value_at(values, "affectScope", level) {
        Some("RANGE") => skill::target::AffectScope::Range,
        Some("POINT_BLANK") => skill::target::AffectScope::PointBlank,
        Some("PARTY") => skill::target::AffectScope::Party,
        Some("PLEDGE") => skill::target::AffectScope::Pledge,
        Some("DEAD_PLEDGE") => skill::target::AffectScope::DeadPledge,
        Some("DEAD_PARTY") => skill::target::AffectScope::DeadParty,
        Some("DEAD_UNION") => skill::target::AffectScope::DeadUnion,
        Some("FAN") => skill::target::AffectScope::Fan,
        Some("FAN_PB") => skill::target::AffectScope::FanPointBlank,
        Some("SQUARE") => skill::target::AffectScope::Square,
        Some("SQUARE_PB") => skill::target::AffectScope::SquarePointBlank,
        Some("RING_RANGE") => skill::target::AffectScope::RingRange,
        Some("PARTY_PLEDGE") => skill::target::AffectScope::PartyPledge,
        Some("DEAD_PARTY_PLEDGE") => skill::target::AffectScope::DeadPartyPledge,
        Some("RANGE_SORT_BY_HP") => skill::target::AffectScope::RangeSortByHp,
        Some("SUMMON_EXCEPT_MASTER") => skill::target::AffectScope::SummonExceptMaster,
        Some("STATIC_OBJECT_SCOPE") => skill::target::AffectScope::StaticObject,
        Some("VALAKAS_SCOPE") => skill::target::AffectScope::Valakas,
        Some("WYVERN_SCOPE") => skill::target::AffectScope::Wyvern,
        Some("SINGLE") | Some("NONE") | None => skill::target::AffectScope::Single,
        other => {
            if let Some(raw) = other {
                SkillGaps::record(&mut gaps.borrow_mut().affect_scopes, raw, id);
            }
            skill::target::AffectScope::Other
        }
    }
}

/// `affectObject` defaults to ALL. An unmapped name is recorded as a gap.
fn affect_object_of(
    values: &LeveledValues,
    level: i32,
    id: i32,
    gaps: &RefCell<SkillGaps>,
) -> skill::target::AffectObject {
    match value_at(values, "affectObject", level) {
        Some("NOT_FRIEND") => skill::target::AffectObject::NotFriend,
        Some("NOT_FRIEND_PC") => skill::target::AffectObject::NotFriendPc,
        Some("FRIEND") => skill::target::AffectObject::Friend,
        Some("FRIEND_PC") => skill::target::AffectObject::FriendPc,
        Some("CLAN") => skill::target::AffectObject::Clan,
        Some("UNDEAD_REAL_ENEMY") => skill::target::AffectObject::UndeadRealEnemy,
        Some("INVISIBLE") => skill::target::AffectObject::Invisible,
        Some("OBJECT_DEAD_NPC_BODY") => skill::target::AffectObject::DeadNpcBody,
        Some("HIDDEN_PLACE") => skill::target::AffectObject::HiddenPlace,
        Some("WYVERN_OBJECT") => skill::target::AffectObject::WyvernObject,
        Some("ALL") | None => skill::target::AffectObject::All,
        other => {
            if let Some(raw) = other {
                SkillGaps::record(&mut gaps.borrow_mut().affect_objects, raw, id);
            }
            skill::target::AffectObject::Other
        }
    }
}

/// Java's `TargetType` enum by name — a skill's `<targetType>` and the
/// triggers' `targetType` param both read it.
pub(super) fn target_type_from_name(raw: &str) -> Option<skill::target::TargetType> {
    Some(match raw {
        "SELF" => skill::target::TargetType::Self_,
        "MY_PARTY" => skill::target::TargetType::MyParty,
        "TARGET" => skill::target::TargetType::Target,
        "ENEMY" => skill::target::TargetType::Enemy,
        "ENEMY_ONLY" => skill::target::TargetType::EnemyOnly,
        "ENEMY_NOT" => skill::target::TargetType::EnemyNot,
        "NPC_BODY" => skill::target::TargetType::NpcBody,
        "DOOR_TREASURE" => skill::target::TargetType::DoorTreasure,
        "OTHERS" => skill::target::TargetType::Others,
        "SUMMON" => skill::target::TargetType::Summon,
        "OWNER_PET" => skill::target::TargetType::OwnerPet,
        "HOLYTHING" => skill::target::TargetType::HolyThing,
        "ARTILLERY" => skill::target::TargetType::Artillery,
        "ADVANCE_BASE" => skill::target::TargetType::AdvanceBase,
        "FORTRESS_FLAGPOLE" => skill::target::TargetType::FortressFlagpole,
        "ITEM" => skill::target::TargetType::Item,
        "MY_MENTOR" => skill::target::TargetType::MyMentor,
        "WYVERN_TARGET" => skill::target::TargetType::WyvernTarget,
        "PC_BODY" => skill::target::TargetType::PcBody,
        "GROUND" => skill::target::TargetType::Ground,
        "NONE" => skill::target::TargetType::None_,
        _ => return None,
    })
}

/// A `;`-separated `<param>` as its trimmed, non-empty entries (Java's
/// `params.getString(key).split(";")`); empty when the param is absent.
pub(super) fn semicolon_list(values: &LeveledValues, key: &str, level: i32) -> Vec<String> {
    value_at(values, key, level)
        .map(|v| {
            v.split(';')
                .map(str::trim)
                .filter(|t| !t.is_empty())
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

/// The `instanceId` param: a `;` list that Java keeps in a set, so here it
/// comes back sorted with duplicates dropped.
pub(super) fn instance_id_set(params: &LeveledValues, level: i32) -> Vec<i32> {
    let mut instance_ids: Vec<i32> = value_at(params, "instanceId", level)
        .map(|v| {
            v.split(';')
                .filter_map(|id| id.trim().parse().ok())
                .collect()
        })
        .unwrap_or_default();
    instance_ids.sort_unstable();
    instance_ids.dedup();
    instance_ids
}

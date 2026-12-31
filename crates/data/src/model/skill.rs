pub mod abnormal;
pub mod active_buff;
pub mod condition;
pub mod effect_flag;
pub mod effects;
pub mod target;
pub mod traits;

use crate::model::stats::{Stat, StatModifierType};

use condition::SkillCondition;
use effects::{SkillEffect, StatModifierEffect};
use target::{AffectObject, AffectScope, OperateType, TargetType};
use traits::TraitType;

#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Default,
    serde::Serialize,
    serde::Deserialize,
    strum::EnumString,
)]
#[strum(serialize_all = "SCREAMING_SNAKE_CASE")]
pub enum NextAction {
    #[default]
    None,
    Attack,
    Cast,
}

#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Default,
    serde::Serialize,
    serde::Deserialize,
    strum::EnumString,
)]
#[strum(serialize_all = "SCREAMING_SNAKE_CASE")]
pub enum ReduceDropKind {
    #[default]
    Mob,
    Pk,
    Raid,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "one field per boolean of the skill XML"
)]
pub struct Skill {
    pub id: i32,
    pub level: i32,
    pub name: String,
    /// `None` means the skill's own id.
    pub display_id: Option<i32>,
    pub icon: String,
    pub operate_type: OperateType,
    pub is_continuous: bool,
    pub target_type: TargetType,
    pub over_hit: bool,
    /// Souls a cast spends, and the cap on the soul boost of the soul damage
    /// effects.
    pub soul_max_consume_count: i32,
    /// Charges a cast spends; `EnergyDamage` reads its own effect-level value
    /// instead.
    pub charge_consume_count: i32,
    pub abnormal_visuals: Vec<i16>,
    /// Switching a toggle on stops the others of its group; 0 = no group.
    pub toggle_group_id: i32,
    pub affect_scope: AffectScope,
    pub trait_type: TraitType,
    pub affect_object: AffectObject,
    pub affect_range: i32,
    pub affect_limit: (i32, i32),
    /// `[unused, start degree, fan radius / rect length / ring inner radius,
    /// full angle / rect width]`; the start degree is relative to the caster's
    /// heading.
    pub fan_range: [i32; 4],
    /// 0 physical, 1 magic, 2 static, 3 dance/song, 4 trigger.
    pub magic_type: i32,
    pub magic_level: i32,
    /// Base landing rate of a debuff; -1 = always lands, no resist roll, never
    /// reflected.
    pub activate_rate: i32,
    pub lvl_bonus_rate: i32,
    pub magic_critical_rate: f64,
    /// Negative marks an offensive skill.
    pub effect_point: i32,
    pub blocked_in_olympiad: bool,
    pub cast_range: i32,
    pub effect_range: i32,
    /// Milliseconds from cast start to landing, before casting-speed scaling.
    pub hit_time: i32,
    pub next_action: NextAction,
    /// Abnormal types the caster is immune to while casting this skill.
    pub abnormal_resists: Vec<String>,
    /// Seconds.
    pub hit_cancel_time: f64,
    pub cool_time: i32,
    /// Milliseconds.
    pub reuse_delay: i32,
    /// Skills with the same positive group share a cooldown. Sent raw to the
    /// client, which reads 0 as "every skill": ungrouped must stay -1.
    pub reuse_delay_group: i32,
    /// The cooldown is the raw `reuse_delay`: no reuse-rate buff shortens it.
    pub static_reuse: bool,
    pub mp_consume: i32,
    pub mp_initial_consume: i32,
    pub hp_consume: i32,
    /// An item skill with this fires instantly, without a cast bar.
    pub without_action: bool,
    pub is_suicide_attack: bool,
    /// Mentoring buffs: never saved with the effects, and dropped all together.
    pub is_mentoring: bool,
    /// Herb of Life/Mana: the instant heal reaches the eater's servitors too.
    pub is_recovery_herb: bool,
    pub item_consume_id: i32,
    pub item_consume_count: i32,
    /// Seconds a landed buff/debuff lasts; 0 for instant skills.
    pub abnormal_time: i32,
    pub abnormal_level: i32,
    pub abnormal_type: String,
    pub can_be_dispelled: bool,
    pub is_debuff: bool,
    /// Takes precedence over `is_debuff` in [`Skill::is_debuff_type`].
    pub is_triggered_skill: bool,
    pub excluded_from_check: bool,
    /// Defaults to true, and hardly any skill declares it: a `false` default
    /// would stop all buff sharing with servitors.
    pub shared_with_summon: bool,
    /// Also true for irreplaceable buffs and necessary toggles.
    pub stay_after_death: bool,
    /// Not written to the effect save, so gone at the next login.
    pub delete_abnormal_on_leave: bool,
    pub can_cast_while_disabled: bool,
    pub removed_on_damage: bool,
    /// The buff drops when its holder auto-attacks or starts a cast that is not
    /// `without_action`.
    pub removed_on_any_action_except_move: bool,
    /// Herbs: cast instantly; an overridden buff of the same abnormal type is
    /// parked hidden, not removed.
    pub abnormal_instant: bool,
    pub irreplaceable_buff: bool,
    /// Two buffs of one abnormal type sharing this stack side by side when
    /// different casters landed them.
    pub subordination_abnormal_type: String,
    pub fame_point_consume: i32,
    pub clan_rep_consume: i32,
    pub block_action_use_skill: bool,
    pub display_in_list: bool,
    pub hiding_messages: bool,
    pub operate_code: String,
    pub effects: Vec<SkillEffect>,
    /// Includes effects that have no handler.
    #[serde(default)]
    pub effect_names: Vec<String>,
    pub self_continuous: bool,
    pub synergy: bool,
    pub not_broadcastable: bool,
    /// A toggle that recasting does not switch off; only another of its toggle
    /// group replaces it.
    pub necessary_toggle: bool,
    /// The toggle group whose active member picks the variant from
    /// `attach_skills`; -1 = none.
    pub attach_toggle_group_id: i32,
    /// `(required skill id, variant cast instead)`.
    pub attach_skills: Vec<(i32, i32)>,
    pub fly: Option<target::SkillFly>,
    pub self_effects: Vec<SkillEffect>,
    pub pve_effects: Vec<SkillEffect>,
    pub pvp_effects: Vec<SkillEffect>,
    /// Applied by the channeling tick while the cast is held, never at cast
    /// finish.
    pub channeling_effects: Vec<SkillEffect>,
    pub end_effects: Vec<SkillEffect>,
    /// Applied to the target as the cast begins; instants only.
    pub start_effects: Vec<SkillEffect>,
    /// Defaults to `mp_consume`; running dry aborts the cast.
    pub mp_per_channeling: i32,
    /// Skill the channeler puts on its targets, at a level equal to the number
    /// of distinct channelers on that target (capped at its max); 0 when the
    /// skill channels effects instead.
    pub channeling_skill_id: i32,
    pub channeling_tick_ms: i32,
    pub channeling_start_ms: i32,
    /// `None` = no element: the attacker's strongest element stat then picks
    /// it.
    pub attribute_type: Option<crate::model::stats::Element>,
    pub attribute_value: i32,
    /// 0 = unenchanted, 1001-3020 = an enchant route step.
    pub sub_level: i32,
    pub basic_property: BasicProperty,
    pub conditions: Vec<SkillCondition>,
    pub target_conditions: Vec<SkillCondition>,
    pub passive_conditions: Vec<SkillCondition>,
}

/// Family of a control debuff: picks the abnormal-resist stat and drives the
/// stun-lock resistance chain.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Default,
    serde::Serialize,
    serde::Deserialize,
    strum::EnumString,
)]
#[strum(serialize_all = "SCREAMING_SNAKE_CASE")]
pub enum BasicProperty {
    #[default]
    None,
    Physical,
    Magic,
}

/// `More` and `Less` both include equality.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, strum::EnumString,
)]
#[strum(serialize_all = "SCREAMING_SNAKE_CASE")]
pub enum PercentType {
    More,
    Less,
}

impl PercentType {
    #[must_use]
    pub fn test(self, current: i32, amount: i32) -> bool {
        match self {
            Self::More => current >= amount,
            Self::Less => current <= amount,
        }
    }
}

/// No condition handles `Both`: it refuses the cast.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Default,
    serde::Serialize,
    serde::Deserialize,
    strum::EnumString,
)]
#[strum(serialize_all = "SCREAMING_SNAKE_CASE")]
pub enum AffectType {
    Both,
    #[default]
    Caster,
    Target,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Vital {
    Hp,
    Mp,
    Cp,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum MountKind {
    Strider,
    Wyvern,
}

impl Default for Skill {
    fn default() -> Self {
        Self {
            effect_names: Vec::new(),
            trait_type: TraitType::None,
            static_reuse: false,
            id: 0,
            level: 1,
            name: String::new(),
            display_id: None,
            icon: String::from("icon.skill0000"),
            operate_type: OperateType::Active,
            is_continuous: false,
            target_type: TargetType::Self_,
            over_hit: false,
            soul_max_consume_count: 0,
            is_triggered_skill: false,
            charge_consume_count: 0,
            abnormal_visuals: Vec::new(),
            toggle_group_id: 0,
            affect_scope: AffectScope::Single,
            affect_object: AffectObject::All,
            affect_range: 0,
            affect_limit: (0, 0),
            fan_range: [0; 4],
            magic_type: 0,
            magic_level: 0,
            activate_rate: -1,
            lvl_bonus_rate: 0,
            magic_critical_rate: 0.0,
            effect_point: 0,
            blocked_in_olympiad: false,
            cast_range: 0,
            effect_range: 0,
            hit_time: 0,
            next_action: NextAction::None,
            abnormal_resists: Vec::new(),
            hit_cancel_time: 0.0,
            cool_time: 0,
            reuse_delay: 0,
            reuse_delay_group: -1,
            mp_consume: 0,
            mp_initial_consume: 0,
            hp_consume: 0,
            without_action: false,
            is_suicide_attack: false,
            is_mentoring: false,
            is_recovery_herb: false,
            item_consume_id: 0,
            item_consume_count: 0,
            abnormal_time: 0,
            abnormal_level: 0,
            abnormal_type: "NONE".to_string(),
            can_be_dispelled: true,
            is_debuff: false,
            excluded_from_check: false,
            shared_with_summon: true,
            stay_after_death: false,
            delete_abnormal_on_leave: false,
            can_cast_while_disabled: false,
            removed_on_damage: false,
            removed_on_any_action_except_move: false,
            abnormal_instant: false,
            irreplaceable_buff: false,
            subordination_abnormal_type: "NONE".to_string(),
            fame_point_consume: 0,
            clan_rep_consume: 0,
            block_action_use_skill: false,
            display_in_list: true,
            hiding_messages: false,
            operate_code: String::new(),
            effects: Vec::new(),
            self_continuous: false,
            synergy: false,
            not_broadcastable: false,
            necessary_toggle: false,
            attach_toggle_group_id: -1,
            attach_skills: Vec::new(),
            fly: None,
            self_effects: Vec::new(),
            pve_effects: Vec::new(),
            pvp_effects: Vec::new(),
            channeling_effects: Vec::new(),
            end_effects: Vec::new(),
            start_effects: Vec::new(),
            mp_per_channeling: 0,
            channeling_skill_id: 0,
            channeling_tick_ms: 0,
            channeling_start_ms: 0,
            basic_property: BasicProperty::default(),
            conditions: Vec::new(),
            target_conditions: Vec::new(),
            passive_conditions: Vec::new(),
            attribute_type: None,
            attribute_value: 0,
            sub_level: 0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuffSlot {
    Buff,
    Dance,
    Trigger,
    Debuff,
    /// Toggle, passive or healing potion: not slot-limited.
    Uncapped,
}

impl Skill {
    pub fn has_effect(&self, pred: impl Fn(&SkillEffect) -> bool) -> bool {
        self.effects.iter().any(pred)
    }

    #[must_use]
    pub fn name_param(&self) -> commons::system_messages::SmParam {
        match self.display_id {
            Some(display) if display != self.id => {
                commons::system_messages::SmParam::Text(self.name.clone())
            }
            _ => commons::system_messages::SmParam::SkillName {
                id: self.id,
                level: self.level,
                sub_level: self.sub_level,
            },
        }
    }

    fn has_effect_in_any_scope(&self, pred: impl Fn(&SkillEffect) -> bool) -> bool {
        [
            &self.effects,
            &self.self_effects,
            &self.pve_effects,
            &self.pvp_effects,
            &self.channeling_effects,
            &self.end_effects,
            &self.start_effects,
        ]
        .into_iter()
        .flatten()
        .any(pred)
    }

    #[must_use]
    pub fn has_extract_item_effect(&self) -> bool {
        use SkillEffect::{GiveItem, GiveItemRandom};
        self.has_effect_in_any_scope(|e| matches!(e, GiveItem { .. } | GiveItemRandom { .. }))
    }

    #[must_use]
    pub fn has_teleport_effect(&self) -> bool {
        use SkillEffect::{Escape, Teleport};
        self.has_effect_in_any_scope(|e| matches!(e, Teleport { .. } | Escape { .. }))
    }

    #[must_use]
    pub fn is_bad(&self) -> bool {
        self.effect_point < 0
    }

    /// Rolled per cast as `min + roll(max)`, not within `min..=max`: `5-12`
    /// gives 5..=16. 0 = no cap.
    pub fn affect_limit(&self, roll: impl FnOnce(i32) -> i32) -> i32 {
        let (min, max) = self.affect_limit;
        if min > 0 || max > 0 {
            min + if max > 0 { roll(max) } else { 0 }
        } else {
            0
        }
    }

    #[must_use]
    pub fn is_static(&self) -> bool {
        self.magic_type == 2
    }

    /// Only a skill aimed at one chosen creature procs: a mass skill would roll
    /// on everyone hit, and a ground skill's target is the caster, who could be
    /// rooted by their own weapon.
    #[must_use]
    pub fn procs_weapon_skills(&self) -> bool {
        self.target_type != TargetType::Ground
            && matches!(self.affect_scope, AffectScope::Single | AffectScope::Other)
    }

    #[must_use]
    pub fn is_dance(&self) -> bool {
        self.magic_type == 3
    }

    /// A debuff that is also a trigger, toggle or dance is not counted against
    /// the debuff cap.
    #[must_use]
    pub fn is_debuff_type(&self) -> bool {
        self.is_debuff
            && !self.is_triggered_skill
            && self.operate_type != OperateType::Toggle
            && !self.is_dance()
    }

    #[must_use]
    pub fn buff_slot(&self) -> BuffSlot {
        if self.operate_type == OperateType::Passive {
            BuffSlot::Uncapped
        } else if self.is_triggered_skill {
            BuffSlot::Trigger
        } else if self.operate_type == OperateType::Toggle {
            BuffSlot::Uncapped
        } else if self.is_dance() {
            BuffSlot::Dance
        } else if self.is_debuff {
            BuffSlot::Debuff
        } else if self.abnormal_type == "HP_RECOVER" {
            BuffSlot::Uncapped
        } else {
            BuffSlot::Buff
        }
    }

    #[must_use]
    pub fn is_aura(&self) -> bool {
        matches!(self.operate_code.as_str(), "A5" | "A6" | "AU")
    }

    #[must_use]
    pub fn reuse_key(&self) -> i32 {
        if self.reuse_delay_group > 0 {
            self.reuse_delay_group
        } else {
            self.id
        }
    }

    /// Looks in every effect scope. A skill that sheds aggro must not wake the
    /// mob it is cast at; its hate addition is not gated.
    #[must_use]
    pub fn has_hate_effect(&self) -> bool {
        [
            &self.effects,
            &self.self_effects,
            &self.pve_effects,
            &self.pvp_effects,
            &self.channeling_effects,
        ]
        .into_iter()
        .flatten()
        .any(|e| {
            matches!(
                e,
                SkillEffect::DeleteHate { .. }
                    | SkillEffect::DeleteHateOfMe { .. }
                    | SkillEffect::DeleteTopAgro { .. }
            )
        })
    }

    #[must_use]
    pub fn effect_flags(&self) -> u64 {
        self.effects.iter().fold(0, |acc, e| {
            acc | match e {
                SkillEffect::BlockActions { .. }
                | SkillEffect::KnockBack {
                    knock_down: true, ..
                } => effect_flag::BLOCK_ACTIONS,
                SkillEffect::Root => effect_flag::ROOTED,
                SkillEffect::Mute => effect_flag::MUTED,
                SkillEffect::PhysicalMute => effect_flag::PHYSICAL_MUTED,
                SkillEffect::DebuffBlock => effect_flag::DEBUFF_BLOCK,
                SkillEffect::BlockControl => effect_flag::BLOCK_CONTROL,
                SkillEffect::Fear { .. } => effect_flag::FEAR,
                SkillEffect::Confuse { .. } => effect_flag::CONFUSED,
                SkillEffect::BlockMove | SkillEffect::ImmobilePetBuff => effect_flag::IMMOBILIZED,
                SkillEffect::Betray => effect_flag::BETRAYED,
                SkillEffect::BlockChat => effect_flag::CHAT_BLOCK,
                SkillEffect::Disarm => effect_flag::DISARMED,
                SkillEffect::Faceoff => effect_flag::FACEOFF,
                SkillEffect::DuelistFury => effect_flag::DUELIST_FURY,
                SkillEffect::IgnoreDeath => effect_flag::IGNORE_DEATH,
                SkillEffect::BlockLifeDrain => effect_flag::BLOCK_LIFE_DRAIN,
                SkillEffect::CheapShot => effect_flag::CHEAPSHOT,
                SkillEffect::HpCpHealCritical => effect_flag::HPCPHEAL_CRITICAL,
                SkillEffect::ProtectDeathPenalty => effect_flag::PROTECT_DEATH_PENALTY,
                SkillEffect::ResurrectionSpecial { .. } => effect_flag::RESURRECTION_SPECIAL,
                SkillEffect::SilentMove | SkillEffect::ChameleonRest { .. } => {
                    effect_flag::SILENT_MOVE
                }
                SkillEffect::FakeDeath { .. } => effect_flag::FAKE_DEATH,
                SkillEffect::NoblesseBless => effect_flag::NOBLESS_BLESSING,
                // Flag-only effects: `has_state_flag` is what lets them pass
                // the empty-effects guard in `apply_skill_effects`.
                SkillEffect::BuffBlock => effect_flag::BUFF_BLOCK,
                SkillEffect::PhysicalShieldAngleAll => effect_flag::PHYSICAL_SHIELD_ANGLE_ALL,
                SkillEffect::Passive => effect_flag::PASSIVE,
                SkillEffect::Untargetable => effect_flag::UNTARGETABLE,
                SkillEffect::DisableTargeting => effect_flag::TARGETING_DISABLED,
                SkillEffect::PhysicalDamageMute => effect_flag::PSYCHICAL_ATTACK_MUTED,
                SkillEffect::BlockResurrection => effect_flag::BLOCK_RESURRECTION,
                SkillEffect::BlockEscape => effect_flag::CANNOT_ESCAPE,
                SkillEffect::AbnormalShield { .. } => effect_flag::ABNORMAL_SHIELD,
                SkillEffect::DamageBlock { block_hp, block_mp } => {
                    (if *block_hp { effect_flag::HP_BLOCK } else { 0 })
                        | (if *block_mp { effect_flag::MP_BLOCK } else { 0 })
                }
                _ => 0,
            }
        })
    }

    #[must_use]
    pub fn blocked_abnormals(&self) -> Vec<String> {
        self.effects
            .iter()
            .filter_map(|e| match e {
                SkillEffect::BlockAbnormalSlot { slots } => Some(slots.clone()),
                _ => None,
            })
            .flatten()
            .collect()
    }

    #[must_use]
    pub fn stat_modifier_effects(&self) -> Vec<StatModifierEffect> {
        let one = |stat, amount| StatModifierEffect {
            stat,
            mode: StatModifierType::Diff,
            amount,
            armor_condition: 0,
            weapon_condition: 0,
            qualifier: None,
            two_handed: false,
            hp_percent: 0,
        };
        self.effects
            .iter()
            .flat_map(|e| match e {
                SkillEffect::StatModifier(m) => vec![*m],
                SkillEffect::PolearmSingleTarget => {
                    vec![one(Stat::PhysicalPolearmTargetSingle, 1.0)]
                }
                // A multiplier, not a difference: the parser already turned
                // `amount` into `amount/100 + 1`.
                SkillEffect::ReduceDropPenalty {
                    exp_mul,
                    death_penalty_mul,
                    kind,
                } => {
                    let (exp, death_penalty) = match kind {
                        ReduceDropKind::Mob => {
                            (Stat::ReduceExpLostByMob, Stat::ReduceDeathPenaltyByMob)
                        }
                        ReduceDropKind::Pk => {
                            (Stat::ReduceExpLostByPvp, Stat::ReduceDeathPenaltyByPvp)
                        }
                        ReduceDropKind::Raid => {
                            (Stat::ReduceExpLostByRaid, Stat::ReduceDeathPenaltyByRaid)
                        }
                    };
                    [(exp, exp_mul), (death_penalty, death_penalty_mul)]
                        .into_iter()
                        .map(|(stat, mul)| StatModifierEffect {
                            stat,
                            mode: StatModifierType::Per,
                            amount: (mul - 1.0) * 100.0,
                            ..Default::default()
                        })
                        .collect()
                }
                SkillEffect::VampiricAttack { amount, chance } => vec![
                    one(Stat::AbsorbDamagePercent, amount / 100.0),
                    one(Stat::VampiricSum, amount * chance),
                ],
                SkillEffect::SphericBarrier { amount } => {
                    vec![one(Stat::SphericBarrierRange, *amount)]
                }
                SkillEffect::DamageShield { amount } => {
                    vec![one(Stat::ReflectDamagePercent, *amount)]
                }
                SkillEffect::ReflectSkill { magic, amount } => vec![one(
                    if *magic {
                        Stat::ReflectSkillMagic
                    } else {
                        Stat::ReflectSkillPhysic
                    },
                    *amount,
                )],
                _ => Vec::new(),
            })
            .collect()
    }

    /// Kept out of [`Self::stat_modifier_effects`], which has no clock: add
    /// these only while it is night.
    pub fn night_stat_effects(&self) -> impl Iterator<Item = StatModifierEffect> + '_ {
        self.effects.iter().filter_map(|e| match e {
            SkillEffect::NightStatModify { stat, amount, mode } => Some(StatModifierEffect {
                stat: *stat,
                mode: *mode,
                amount: *amount,
                ..Default::default()
            }),
            _ => None,
        })
    }
}

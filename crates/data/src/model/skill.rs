//! Port of `model/skill/Skill.java` — scoped to the fields G6's cast pipeline
//! actually reads (targeting/timing/costs/abnormal info), plus the effect
//! list. Full `Skill.java` has ~40 more fields (traits, elements, fan/affect
//! shapes, …) — added when combat (G9) or AoE/PvP targeting need them.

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

/// Java `NextActionType` — what `SkillCaster.finishSkill` queues after a cast.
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

/// `ReduceDropType` — which of `ReduceDropPenalty`'s three stat pairs to grant.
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

/// `dist/game/data/stats/skills/*.xml` → `Skill.java`, scoped to G6.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "one field per boolean of the skill XML"
)]
pub struct Skill {
    pub id: i32,
    pub level: i32,
    pub name: String,
    /// Java `displayId` where the XML sets one (`None`: the id itself). Only
    /// three custom skills on this dist do (the mount dragons, `TvT`'s Ghost
    /// Walking).
    pub display_id: Option<i32>,
    /// `<icon>` — the client-side icon path (Java `Skill.getIcon()`, default
    /// `icon.skill0000`). Cosmetic: read by the shift-click NPC skill view.
    pub icon: String,
    pub operate_type: OperateType,
    /// Java `Skill.isContinuous()` — an effect that sits on the target for
    /// `abnormal_time` rather than resolving instantly. Drives the NPC AI's
    /// BUFF/DEBUFF bucketing and its "target already has this abnormal" skip.
    pub is_continuous: bool,
    pub target_type: TargetType,
    /// Java `<overHit>` — a killing blow from this skill grants bonus XP
    /// proportional to the *excess* damage (`Attackable.calculateOverhitExp`).
    /// 59 learnable skills carry it (Triple Slash, Power Strike, Sonic Storm…).
    pub over_hit: bool,
    /// Java `<soulMaxConsumeCount>` (`getMaxSoulConsumeCount`): the souls a
    /// cast spends, and the cap `PhysicalSoulDamage`/`MagicalSoulDamage`/
    /// `SoulBlow` put on their soul boost.
    pub soul_max_consume_count: i32,
    /// Java `<chargeConsume>` at skill level (`getChargeConsumeCount`): the
    /// charges a cast spends. `EnergyDamage` reads its own effect-level
    /// `<chargeConsume>` instead.
    pub charge_consume_count: i32,
    /// Java `<abnormalVisualEffect>` as resolved client ids — what the client
    /// draws on anyone carrying this skill's abnormal. Cosmetic only.
    pub abnormal_visuals: Vec<i16>,
    /// Java `toggleGroupId` — toggles sharing a group are mutually exclusive:
    /// switching one on stops the others (`stopAllTogglesOfGroup`). 0 = no
    /// group.
    pub toggle_group_id: i32,
    /// Java `affectScope` — how the primary target expands into the affected
    /// set (`Skill.forEachTargetAffected`). Defaults to `SINGLE`.
    pub affect_scope: AffectScope,
    /// `<trait>` — the debuff's own `TraitType`, matched against the target's
    /// `DefenceTrait` resistances when it tries to land. `NONE` for most
    /// skills; the dist's stuns declare `SHOCK`, its fear/confuse
    /// `DERANGEMENT`, and so on.
    pub trait_type: TraitType,
    /// Java `affectObject` — the friend/foe filter each swept-up candidate must
    /// pass. Defaults to `ALL` (Java's "no handler" = no filtering).
    pub affect_object: AffectObject,
    /// Java `affectRange` — the radius the scope sweeps (0 = no sweep).
    pub affect_range: i32,
    /// Java `_affectLimit` `[min, max]` from `<affectLimit>min-max</affectLimit>`.
    /// Read through [`Skill::affect_limit`], which reproduces Java's roll.
    pub affect_limit: (i32, i32),
    /// Java `_fanRange` from `<fanRange>` — `unk;startDegree;fanAffectRange;
    /// fanAffectAngle`, the geometry behind the `FAN/SQUARE/RING_RANGE` scopes.
    /// `[1]` rotates the arc/rect off the caster's heading, `[2]` is the fan
    /// radius / rect length / ring inner radius, `[3]` the fan's full angle /
    /// rect width. `[0]` is never read (non-zero exactly once in the dist).
    /// Level-valued in the XML (one SQUARE breath declares six tuples).
    pub fan_range: [i32; 4],
    /// Java `isMagic`: 0 physical, 1 magic, 2 static, 3 dance/song, 4 trigger.
    /// Drives cast-time scaling (`calc_skill_time_factor`) and crit rolls.
    pub magic_type: i32,
    /// Java `magicLevel` — the skill's own level for magic-hit math. Feeds
    /// `Formulas.calcMagicSuccess` when `CalculateMagicSuccessBySkillMagicLevel`
    /// is on (the dist default), used by the Spoil landing roll.
    pub magic_level: i32,
    /// Java `activateRate` (default -1) — a debuff's base landing rate before the
    /// level/resist math in `Formulas.calcEffectSuccess`. `-1` means the effect
    /// always lands (no resist roll). Feeds `formulas::land_rate::calc_effect_land_rate`.
    pub activate_rate: i32,
    /// Java `lvlBonusRate` (default 0) — how steeply the caster/target level gap
    /// swings the debuff landing rate; multiplies the level term in
    /// `calc_effect_land_rate`.
    pub lvl_bonus_rate: i32,
    /// Java `magicCriticalRate` (default 0): `calcCrit`'s base rate, read by
    /// its physical-skill branch when a non-magic skill carries a magic
    /// damage effect.
    pub magic_critical_rate: f64,
    /// Java `effectPoint` — negative marks an offensive ("bad") skill.
    pub effect_point: i32,
    /// Java `blockedInOlympiad`: refused in a match, and stripped on the way
    /// into one.
    pub blocked_in_olympiad: bool,
    pub cast_range: i32,
    pub effect_range: i32,
    /// Milliseconds from cast start to the skill "landing" (Java `hitTime`),
    /// before casting-speed scaling.
    pub hit_time: i32,
    /// Java `<nextAction>` — what the caster does once the cast finishes.
    /// `SkillCaster.finishSkill`: with `ATTACK` (339 skills on this dist) the
    /// caster resumes attacking the target, with `CAST` (11) it repeats the
    /// skill; `NONE` just fires `EVT_FINISH_CASTING`. Java gates both on the
    /// AI having no queued intention, a real target that is not the caster and
    /// is auto-attackable, and — for `ATTACK` only — shift not being held.
    ///
    /// This is why a Power Strike leaves you swinging rather than standing
    /// still: without it every offensive skill ends combat.
    pub next_action: NextAction,
    /// Java `<abnormalResists>` — abnormal types this skill makes its caster
    /// immune to **while it is casting** (`Formulas.calcEffectSuccess`:
    /// `target.isCastingNow(s -> s.getSkill().getAbnormalResists().contains(
    /// skill.getAbnormalType()))`). 176 skills declare one; the long list on
    /// 146 of them is the "uninterruptible ritual" set.
    pub abnormal_resists: Vec<String>,
    /// Java `hitCancelTime` (seconds) — the launch→finish phase length input;
    /// almost always 0, floored to 500 ms by `calc_skill_cancel_time`.
    pub hit_cancel_time: f64,
    /// Extra server-side cooldown after `finishSkill` (Java `coolTime`).
    pub cool_time: i32,
    /// Reuse delay in ms (Java `reuseDelay`) — enforced server-side via
    /// `Player.reuses` and shown client-side via the `MagicSkillUse` fields.
    pub reuse_delay: i32,
    /// Java `reuseDelayGroup` (default -1): skills sharing a positive group id
    /// share one cooldown. Sent raw in `MagicSkillUse`/`SkillList` — the
    /// client treats 0 as "every skill", so ungrouped must stay -1.
    pub reuse_delay_group: i32,
    /// `<staticReuse>` (Java `Skill._staticReuse`, default false; **1297
    /// skills on this dist set it**). A static-reuse skill's cooldown is its
    /// raw `reuse_delay` — `CreatureStat.getReuseTime` returns before applying
    /// the per-magic-type reuse rate — so no [`SkillEffect::Reuse`] buff can
    /// shorten it.
    pub static_reuse: bool,
    pub mp_consume: i32,
    pub mp_initial_consume: i32,
    pub hp_consume: i32,
    /// `<withoutAction>` (Java `Skill._withoutAction`, default false). An
    /// item skill flagged this way is fired instantly by
    /// `ItemSkillsTemplate` (the `SkillCaster.triggerCast` branch) instead of
    /// going through `useMagic`'s cast bar. Only four skills in the whole
    /// dist set it, but the flag is half of
    /// Java's instant/cast decision so it is parsed rather than assumed.
    pub without_action: bool,
    /// Java `isSuicideAttack` — its only consumer is `NpcData.parse`, which
    /// routes the skill into the AI's SUICIDE bucket (cast below 30 % HP).
    pub is_suicide_attack: bool,
    /// Java `isMentoring`: the mentor/mentee buffs, which are never saved
    /// with the effects and are dropped together (`cancelAllMentoringBuffs`).
    pub is_mentoring: bool,
    /// Java `isRecoveryHerb`: a Herb of Life/Mana, whose instant heal is
    /// shared with the eater's servitors too (`applyEffects`' "buff sharing
    /// feature including healing herbs").
    pub is_recovery_herb: bool,
    /// `<itemConsumeId>`/`<itemConsumeCount>` (Java `Skill.getItemConsumeId`
    /// / `getItemConsumeCount`, 0 = none) — the "reagent" the skill spends.
    /// Read by `ItemSkillsTemplate.checkConsume` to decide whether the item
    /// handler is the one that destroys the item.
    pub item_consume_id: i32,
    pub item_consume_count: i32,
    /// Seconds a landed buff/debuff lasts (Java `abnormalTime`); 0 for
    /// instant/non-buff skills.
    pub abnormal_time: i32,
    pub abnormal_level: i32,
    /// Raw `<abnormalType>` XML text (Java `AbnormalType` has ~500 entries —
    /// only resolved to a client id, via `abnormal_type_client_id`, for the
    /// handful `AbnormalStatusUpdate` actually needs so far).
    pub abnormal_type: String,
    /// Java `Skill.canBeDispelled()` (`<canBeDispelled>`, default true) — whether
    /// the client's alt+click buff-cancel (`RequestDispel`) is allowed to strip it.
    pub can_be_dispelled: bool,
    /// Java `Skill.isDebuff()` (`<isDebuff>`, default false). A debuff can't be
    /// self-dispelled via alt+click even when `can_be_dispelled` is set.
    pub is_debuff: bool,
    /// Java `<isTriggeredSkill>` (default false): the `TRIGGER` buff type,
    /// which wins over `isDebuff` in [`Skill::is_debuff_type`].
    pub is_triggered_skill: bool,
    /// Java `Skill.isExcludedFromCheck()` (`<excludedFromCheck>`, default
    /// false) — the first arm of `SkillTreeData.isSkillAllowed`: a skill
    /// flagged here is legitimate no matter which tree does or does not list
    /// it. On this dist the 86 flagged levels are the subclass certification
    /// families (631–655, 799–804, 1956–1986), the Exalted line and the two
    /// storage expansions — all learned by routes that are not class trees.
    pub excluded_from_check: bool,
    /// Java `Skill.isSharedWithSummon()` (`<isSharedWithSummon>`, **default
    /// true**) — a continuous, non-debuff buff landing on a player is re-applied
    /// to each of their servitors (`Skill.applyEffects`'s "buff sharing"
    /// branch). The default being `true` is the load-bearing part: only three
    /// skills in the whole datapack declare the tag at all, so parsing this like
    /// a normal `false`-default flag would silently stop sharing every buff in
    /// the game.
    pub shared_with_summon: bool,
    /// Java `Skill.isStayAfterDeath()` (`<stayAfterDeath>`, default false) — the
    /// buff survives its holder's death (`EffectList
    /// .stopAllEffectsExceptThoseThatLastThroughDeath`).
    ///
    /// Java's getter is `_stayAfterDeath || _irreplaceableBuff ||
    /// _isNecessaryToggle` — **one getter over three tags** — and all three are
    /// folded into this field at parse (G34 S3). `<irreplaceableBuff>` alone is
    /// on 30 learnable skills, so reading only `<stayAfterDeath>` stripped the
    /// clan/pledge and noblesse buffs on every death.
    pub stay_after_death: bool,
    /// Java `Skill.isDeleteAbnormalOnLeave()` (`<deleteAbnormalOnLeave>`,
    /// default false): the buff is not written to the effect save, so it is
    /// gone at the next login. Eight skills carry it (the `TvT` team transforms
    /// 6035/6036 among them).
    pub delete_abnormal_on_leave: bool,
    /// Java `Skill.canCastWhileDisabled()` (`<canCastWhileDisabled>`, default
    /// false) — `isSkillDisabled` skips its `isAllSkillsDisabled()` leg for
    /// such a skill, so a stun does not stop it.
    pub can_cast_while_disabled: bool,
    /// Java `Skill.isRemovedOnDamage()` (`<removedOnDamage>`, default false) —
    /// the buff drops the moment its holder takes damage
    /// (`CreatureStatus.reduceHp` → `EffectList.stopEffectsOnDamage`). This is
    /// what makes **sleep** a one-hit crowd control: 36 skills carry the tag on
    /// this dist and most of them are `SLEEP`, the rest `HIDE`,
    /// `FORCE_MEDITATION` and a few transforms. Without it a slept player stays
    /// action-blocked while the mob beats on them.
    pub removed_on_damage: bool,
    /// Java `Skill.isRemovedOnAnyActionExceptMove()` (default false): the buff
    /// drops when its holder swings (`Creature.doAutoAttack`) or starts a cast
    /// that is not `withoutAction` (`SkillCaster.startCasting`) —
    /// `EffectList.stopEffectsOnAction`. Hide-type stealth on this dist.
    pub removed_on_any_action_except_move: bool,
    /// Java `Skill.isAbnormalInstant()` (default false), the herbs: cast
    /// instantly, and when it overrides a buff of its abnormal type it parks
    /// that buff hidden instead of removing it (`EffectList.addActive`).
    pub abnormal_instant: bool,
    /// Java `Skill.isIrreplaceableBuff()` on its own — `stay_after_death`
    /// folds it together with two other tags, but the stacking rule in
    /// `EffectList.addActive` reads this one alone.
    pub irreplaceable_buff: bool,
    /// Java `Skill.getSubordinationAbnormalType()` (default `NONE`): two buffs
    /// of one abnormal type that share this subordination type stack side by
    /// side when different casters landed them (poisons and bleeds).
    pub subordination_abnormal_type: String,
    /// Java `famePointConsume` / `clanRepConsume`: checked by
    /// `checkUseConditions`, paid at `startCasting`.
    pub fame_point_consume: i32,
    pub clan_rep_consume: i32,
    /// Java `blockActionUseSkill` (default false): `RequestMagicSkillUse`
    /// refuses it and the skill list leaves it out.
    pub block_action_use_skill: bool,
    /// Java `displayInList` (default true): false keeps the skill off the list.
    pub display_in_list: bool,
    /// Java `Skill.isHidingMessages()`: the `isHidingMessages` tag or an
    /// operate type that hides them (P, A5, A6, TG).
    pub hiding_messages: bool,
    /// Java's `SkillOperateType` name, as written (`T`, `TG`, `A2`, …), for
    /// the rules that tell apart the codes [`OperateType`] folds together.
    pub operate_code: String,
    pub effects: Vec<SkillEffect>,
    /// The `<effects>` (General scope) names at this level, including ones
    /// the port has no handler for: Java's effect classes, as
    /// `//viewskilleffects` lists them.
    #[serde(default)]
    pub effect_names: Vec<String>,
    /// Java `SkillOperateType.isSelfContinuous()` — true for `A3` alone.
    /// Read only by [`active_buff::ActiveBuff::displayed`]; the effects themselves behave
    /// exactly like any other active skill's.
    pub self_continuous: bool,
    /// Java `SkillOperateType.isSynergy()` — true for `A6` alone: the party
    /// synergy an aura pulses, which also lands on the aura's own holder.
    pub synergy: bool,
    /// Java `SkillOperateType.isNotBroadcastable()` — `T`, `TG`, `AU`, `A5`
    /// and `A6`: the cast sends no `MagicSkillUse` (nor `MagicSkillLaunched`).
    pub not_broadcastable: bool,
    /// Java `Skill.isNecessaryToggle()` — a toggle that recasting does not
    /// switch off; only a sibling in its toggle group replaces it.
    pub necessary_toggle: bool,
    /// Java `attachToggleGroupId` (default -1): the toggle group whose live
    /// member picks this skill's variant from `attach_skills`
    /// (`Skill.getAttachedSkill`). Set on the 17 Feoh elemental attacks.
    pub attach_toggle_group_id: i32,
    /// Java `attachSkillList` as `(requiredSkillId, skillId)` pairs — the
    /// stance a variant needs and the variant cast in its place. The holders'
    /// own levels are 1 on every item of this dist.
    pub attach_skills: Vec<(i32, i32)>,
    /// Java `SkillOperateType.isFlyType()` — set for the rush skills, whose
    /// cast moves the caster (`cast::fly`). `None` for everything else.
    pub fly: Option<target::SkillFly>,
    /// Java `EffectScope.SELF` (`<selfEffects>`) — applied to the **caster**,
    /// as a separate `applyEffects(caster, caster, …)` after the target loop.
    /// Blinding Blow 321, Sonic Rage 345, Raging Force 346, Vengeance 368,
    /// Evade Shot 369, Critical Blow 409 all put a real self-buff here, and the
    /// parser used to read only `<effects>` — so none of them landed.
    pub self_effects: Vec<SkillEffect>,
    /// Java `EffectScope.PVE` / `PVP` (`<pveEffects>`/`<pvpEffects>`) — applied
    /// to the same target as `effects`, but only for the matching matchup:
    /// `effector.isPlayable() && effected.isAttackable()` → PVE, else
    /// `effector.isPlayable() && effected.isPlayable()` → PVP, else neither.
    pub pve_effects: Vec<SkillEffect>,
    pub pvp_effects: Vec<SkillEffect>,
    /// Java `EffectScope.CHANNELING` (`<channelingEffects>`) — applied by the
    /// `SkillChannelizer` tick to each swept target while a `CA1` cast runs
    /// (Volcano's `MagicalAttack power=500`), never at cast finish.
    pub channeling_effects: Vec<SkillEffect>,
    /// Java `EffectScope.END` (`<endEffects>`) — applied when the buff comes
    /// **off**, as the last thing `EffectList` does on removal. Anchor (1170)
    /// is the learnable carrier: its first stage holds the body rigid, and the
    /// end-effect fires skill 6091 for the paralysis its own description
    /// promises. Without it Anchor did half its job.
    pub end_effects: Vec<SkillEffect>,
    /// Java `EffectScope.START` (`<startEffects>`) — applied to the target as
    /// the cast begins, instants only (Imprint of Light/Darkness'
    /// `TakeCastleStart`).
    pub start_effects: Vec<SkillEffect>,
    /// Java `mpPerChanneling` — MP drained per channeling tick, **defaulting
    /// to `mpConsume`** (`set.getInt("mpPerChanneling", _mpConsume)`), so a
    /// channeling skill without the tag still drains. Running dry aborts the
    /// cast with SM 140.
    pub mp_per_channeling: i32,
    /// Java `Skill.getChannelingSkillId()` (`<channelingSkillId>`) — the skill a
    /// channeler *applies to its targets* while the cast is held, as opposed to
    /// `channeling_effects` which it applies directly.
    ///
    /// The distinction matters because the applied **level is the number of
    /// distinct channelers** aimed at that target (capped at the channeled
    /// skill's max level), which is the whole point of the mechanic: two
    /// Warcryers holding Battle Stance 426 on the same ally stack it to Battle
    /// Force 5104 level 2. `0` when the skill channels effects instead.
    pub channeling_skill_id: i32,
    /// Java `channelingTickInterval` in ms (XML seconds × 1000; Java defaults
    /// the raw value to 2000 s — dead for non-channeling skills, and every
    /// channeler on this dist declares it).
    pub channeling_tick_ms: i32,
    /// Java `channelingStart` in ms — delay before the first tick.
    pub channeling_start_ms: i32,
    /// Java `<attributeType>`/`<attributeValue>` — the skill's element and its
    /// flat attack contribution (Volcano is FIRE 20). Feeds
    /// `Formulas.calcAttributeBonus`'s attack side; `None` = no element, and
    /// the attacker's strongest POWER stat elects the element instead.
    pub attribute_type: Option<crate::model::stats::Element>,
    pub attribute_value: i32,
    /// The enchant sub-level this instance was built for (0 = unenchanted;
    /// 1001–3020 = an enchant-route step — `PLAN_G19_SKILL_ENCHANT.md`).
    pub sub_level: i32,
    /// Java `Skill._conditionLists` — the parsed `<conditions>` /
    /// `<targetConditions>` / `<passiveConditions>` blocks
    /// (`SkillConditionScope.GENERAL` / `TARGET` / `PASSIVE`).
    ///
    /// **GENERAL and TARGET are both checked at cast**, in that order, by
    /// `Skill.checkCondition` — the split exists for the datapack's benefit,
    /// not the engine's, and Java evaluates them back to back. PASSIVE is read
    /// by `Player.isSkillActive`-style gating instead: a passive skill whose
    /// conditions fail contributes no stat modifiers.
    ///
    /// A condition name this port doesn't implement is **not** in these lists
    /// — it is recorded by `SkillGaps` instead and the skill behaves as if it
    /// weren't declared, which is what the port did for every condition before
    /// G34 S1. See `PLAN_G34_SKILL_PARITY.md` §S1.
    /// Java `<basicProperty>` (390 learnable skills declare one). See
    /// [`BasicProperty`] — this is what ties a debuff into the stun-lock
    /// resistance chain.
    pub basic_property: BasicProperty,
    pub conditions: Vec<SkillCondition>,
    pub target_conditions: Vec<SkillCondition>,
    pub passive_conditions: Vec<SkillCondition>,
}

/// Java `BasicProperty` — the "mesmerizing debuff" family a skill belongs to.
///
/// Quoting Java's own enum docs (from Juji): **PHYSICAL** is Stun, Paralyze,
/// Knockback, Knock Down, Hold, Disarm, Petrify; **MAGIC** is Sleep, Mutate,
/// Fear, Aerial Yoke, Silence. Everything else is `NONE`.
///
/// Two independent mechanics read it, and conflating them is how the port
/// missed both (see `game_loop::stats::basic_property`):
///
/// 1. `Formulas.getAbnormalResist` — a *stat* lookup
///    (`ABNORMAL_RESIST_PHYSICAL` / `_MAGICAL`), subtracted inside `baseMod`.
/// 2. `Formulas.getBasicPropertyResistBonus` — the **accrual chain**, a
///    multiplier applied *after* the min/max clamp.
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

/// Java `SkillConditionPercentType` — the comparison a `Remain*Per` condition
/// makes. `MORE` is `current >= amount`, `LESS` is `current <= amount`; both
/// are inclusive, which matters for the skills that gate on exactly 100 %.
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

/// Java `SkillConditionAffectType` — whose state a condition reads. Java's
/// `BOTH` is declared but **no handler branches on it**: every `switch` in the
/// condition handlers covers `CASTER` and `TARGET` and falls through to
/// `return false` otherwise, so a `BOTH` condition refuses the cast outright.
/// Ported as written.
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

/// Which vital a `Remain*Per` condition reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Vital {
    Hp,
    Mp,
    Cp,
}

/// Java `MountType`, as far as the mount conditions need it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum MountKind {
    Strider,
    Wyvern,
}

impl Default for Skill {
    /// A blank skill: no effects, no costs, single-target, instant.
    ///
    /// Exists so struct literals can use `..Default::default()` and stop
    /// breaking every time a field is added — adding `magic_critical_rate` once
    /// churned 15 test files and was backed out partly for that reason. Only
    /// the non-zero defaults below need thought; the rest are Java's own
    /// zero/absent values.
    fn default() -> Self {
        Self {
            effect_names: Vec::new(),
            trait_type: TraitType::None,
            static_reuse: false,
            id: 0,
            level: 1,
            name: String::new(),
            display_id: None,
            // Java's own `getString("icon", …)` default.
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
            // Java's "no declared rate", which several gates test for
            // explicitly (a skill with -1 always lands and is never reflected).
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
            // Java's "no group" sentinel.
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

/// Which count-cap pool a landed buff occupies (Java `SkillBuffType`, trimmed
/// to the pools `EffectList.isLimitExceeded` caps). `Uncapped` folds Java's
/// TOGGLE and NONE types and the passives, none of which are limited.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuffSlot {
    /// A good buff — counted against `MaxBuffAmount`.
    Buff,
    /// A dance/song (`isMagic == 3`) — counted against `MaxDanceAmount`.
    Dance,
    /// A triggered skill's buff — counted against `MaxTriggeredBuffAmount`.
    Trigger,
    /// An `isDebuff` skill — at most 24 at once.
    Debuff,
    /// Toggle / passive / healing potion — not slot-limited.
    Uncapped,
}

impl Skill {
    /// Whether one of the skill's general effects is what `pred` looks for.
    pub fn has_effect(&self, pred: impl Fn(&SkillEffect) -> bool) -> bool {
        self.effects.iter().any(pred)
    }

    /// `SystemMessage.addSkillName(Skill)`: a skill shown under another id
    /// (`getId() != getDisplayId()`) is named by its text; any other by its
    /// id, level and sub-level.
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

    /// Java `Skill.hasEffectType(..)`: [`Self::has_effect`] over every scope.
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

    /// `hasEffectType(EffectType.EXTRACT_ITEM)`: a `Restoration` or
    /// `RestorationRandom` in any scope.
    #[must_use]
    pub fn has_extract_item_effect(&self) -> bool {
        use SkillEffect::{GiveItem, GiveItemRandom};
        self.has_effect_in_any_scope(|e| matches!(e, GiveItem { .. } | GiveItemRandom { .. }))
    }

    /// `hasEffectType(EffectType.TELEPORT)`: a `Teleport` or `Escape` effect in
    /// any scope.
    #[must_use]
    pub fn has_teleport_effect(&self) -> bool {
        use SkillEffect::{Escape, Teleport};
        self.has_effect_in_any_scope(|e| matches!(e, Teleport { .. } | Escape { .. }))
    }

    /// Java `Skill.isBad()`: `effectPoint < 0` (aggro/debuff/damage skills).
    #[must_use]
    pub fn is_bad(&self) -> bool {
        self.effect_point < 0
    }

    /// Java `Skill.getAffectLimit()` — the per-cast cap on how many targets a
    /// scope may sweep up, rolled fresh each cast, or 0 for "no cap".
    ///
    /// The roll is `min + Rnd.get(max)`, **not** `Rnd.get(min..=max)`: Java
    /// passes the *max* as the exclusive bound of a 0-based roll, so the
    /// dist's common `5-12` yields 5..=16, and `10-10` yields 10..=19. That
    /// reads like a datapack authoring assumption more than an intent, but it
    /// is what the live server does, so it is reproduced exactly. `roll` takes
    /// the exclusive bound, matching `World::roll`.
    pub fn affect_limit(&self, roll: impl FnOnce(i32) -> i32) -> i32 {
        let (min, max) = self.affect_limit;
        if min > 0 || max > 0 {
            min + if max > 0 { roll(max) } else { 0 }
        } else {
            0
        }
    }

    /// Java `Skill.isStatic()` — `isMagic == 2`. A static skill's cast time and
    /// reuse are fixed (no attack-speed scaling, no reuse-rate buff).
    #[must_use]
    pub fn is_static(&self) -> bool {
        self.magic_type == 2
    }

    /// Whether the cast may set off the weapon's procs (`ON_MAGIC_SKILL` and
    /// the augment options): only a skill aimed at one chosen creature.
    ///
    /// A deliberate departure from Java (F136), which procs once per affected
    /// creature. A mass skill would roll the weapon on everyone it hits, and
    /// a ground skill's only "target" is the caster standing in for the
    /// point (`Ground.java`), so Shadow Snare with a Magic Hold weapon rooted
    /// its own caster.
    #[must_use]
    pub fn procs_weapon_skills(&self) -> bool {
        self.target_type != TargetType::Ground
            && matches!(self.affect_scope, AffectScope::Single | AffectScope::Other)
    }

    /// Java `Skill.isDance()` — `isMagic == 3`, the dance/song pool.
    #[must_use]
    pub fn is_dance(&self) -> bool {
        self.magic_type == 3
    }

    /// Java `getBuffType() == SkillBuffType.DEBUFF` — what
    /// `EffectList.getDebuffCount` counts. `_buffType` tests trigger, toggle
    /// and dance before `isDebuff`, so a debuff of one of those kinds is not
    /// counted.
    #[must_use]
    pub fn is_debuff_type(&self) -> bool {
        self.is_debuff
            && !self.is_triggered_skill
            && self.operate_type != OperateType::Toggle
            && !self.is_dance()
    }

    /// Java `Skill.getBuffType()` as a [`BuffSlot`] pool, in Java's order:
    /// a triggered skill is `TRIGGER`, a toggle `TOGGLE`, a dance/song
    /// (`isMagic == 3`) `DANCE`, an `isDebuff` skill `DEBUFF`, and anything
    /// else a `BUFF` — except a healing potion (`HP_RECOVER`), which is `NONE`
    /// and takes no buff slot. A passive never enters the active list.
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

    /// Java `SkillOperateType.isAura()`: `A5`, `A6` and `AU`.
    #[must_use]
    pub fn is_aura(&self) -> bool {
        matches!(self.operate_code.as_str(), "A5" | "A6" | "AU")
    }

    /// The id a reuse is tracked and broadcast under: the shared
    /// `reuseDelayGroup` when one is set, else the skill's own id. Java's
    /// `Skill._reuseHashCode` minus the level/sub-level dimensions —
    /// `Player.reuses` is keyed per skill, not per level.
    #[must_use]
    pub fn reuse_key(&self) -> i32 {
        if self.reuse_delay_group > 0 {
            self.reuse_delay_group
        } else {
            self.id
        }
    }

    /// The continuous stat-pump subset of `effects` — what lands as an
    /// `ActiveBuff` (instant effects never enter a buff).
    /// Java `Skill.hasEffectType(EffectType.HATE)` — whether any of this
    /// skill's effects is an aggro-management one (`DeleteHate`,
    /// `DeleteHateOfMe`, `DeleteTopAgro`).
    ///
    /// `hasEffectType` scans **every** effect scope (`_effectLists.values()`),
    /// not just `<effects>`, so this does too. The one gate that reads it is
    /// `SkillCaster.callSkill`'s `EVT_ATTACKED` notify: a skill that exists to
    /// *shed* aggro must not wake the mob it was cast at. The hate *addition*
    /// beside it (`addDamageHate(caster, 0, -effectPoint)`) is **not** gated —
    /// only the AI wake is.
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

    /// OR of the [`effect_flag`] bits this skill's effects contribute — Java's
    /// `AbstractEffect.getEffectFlags()` summed over the effect list.
    #[must_use]
    pub fn effect_flags(&self) -> u64 {
        self.effects.iter().fold(0, |acc, e| {
            acc | match e {
                // Java splits these into BLOCK_ACTIONS vs
                // CONDITIONAL_BLOCK_ACTIONS, but `hasBlockActions()` ORs them,
                // so a single bit is behaviourally identical here.
                // `KnockBack.getEffectFlags()`: `_knockDown ? BLOCK_ACTIONS : 0`.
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
                // `ChameleonRest.getEffectFlags()` returns SILENT_MOVE **and**
                // RELAXING. The stealth half is what the skill is for — resting
                // under it hides you from a monster's pre-emptive aggro — and
                // it is the half with a consumer here; `RELAXING` is read in
                // Java only by `Player.standUp`, which this port expresses
                // through `sit_stand::stop_relaxing` instead.
                SkillEffect::SilentMove | SkillEffect::ChameleonRest { .. } => {
                    effect_flag::SILENT_MOVE
                }
                SkillEffect::FakeDeath { .. } => effect_flag::FAKE_DEATH,
                SkillEffect::NoblesseBless => effect_flag::NOBLESS_BLESSING,
                // G34 S3 — flag-only effects: the whole mechanic is the bit,
                // so `apply_skill_effects`' empty-effects guard keeps them
                // alive via `has_state_flag` and nothing else is needed.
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

    /// The abnormal types this skill blocks while active — Java
    /// `EffectList.addBlockedAbnormalTypes` on effect start.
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
                // `VampiricAttack.pump` grants **two** values, which is why this
                // is a `flat_map`: the absorb percentage (Java stores
                // `amount / 100`) and the `amount · chance` term the chance
                // finalizer divides back out.
                // `PolearmSingleTarget.onStart` is `addFixedValue(stat, 1.0)`
                // and `onExit` removes it. Expressed as an ordinary additive 1
                // so it rides the buff lifecycle that already merges and
                // unmerges every other stat grant — nothing else on this dist
                // touches the stat, so `fixed` and `add` are indistinguishable
                // at the one read site (`> 0`).
                SkillEffect::PolearmSingleTarget => {
                    vec![one(Stat::PhysicalPolearmTargetSingle, 1.0)]
                }
                // `ReduceDropPenalty.pump` merges a **mul**, not a diff — the
                // parser has already turned `amount` into `amount/100 + 1`.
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
                // `ReflectSkill.pump` is `mergeAdd(stat, amount)` — an ordinary
                // additive stat contribution that happens to have its own
                // handler class in Java rather than being an
                // `AbstractStatEffect`. Expressed here as the equivalent
                // `StatModifierEffect` so it rides the existing buff/passive
                // pipeline instead of needing its own plumbing.
                // `DamageShield`/`VampiricAttack` are the same shape: Java
                // handlers that only `pump` additive stats.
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

    /// `NightStatModify.pump`'s grants: each `NightStatModify` effect as the
    /// stat modifier it merges at night. Kept out of
    /// [`Self::stat_modifier_effects`], which has no clock; the callers that
    /// know the hour (`night_stats` for a landed buff, the passive pump for
    /// Shadow Sense 294) add these only while it is night.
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

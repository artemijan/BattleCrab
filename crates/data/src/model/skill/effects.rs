//! The `<effect name="…">` list a skill carries — Java's
//! `handlers/effecthandlers/*` as one closed enum, with the payload structs
//! the richer variants need.

use crate::model::stats::{Stat, StatModifierType};

use super::ReduceDropKind;
use super::traits::TraitType;

/// The Rust counterpart of Java's `AbstractStatAddEffect`/
/// `AbstractStatPercentEffect` — one generic type instead of the 63 one-line
/// subclasses Java has (each just names a `Stat` and a fixed mode).
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct StatModifierEffect {
    pub stat: Stat,
    pub mode: StatModifierType,
    pub amount: f64,
    /// `ConditionUsingItemType` armor mask from the effect's `<armorType>`
    /// list (OR of `ArmorType::mask_bit`s), or `0` when the effect has no such
    /// condition and always applies. Only meaningful for passive skills whose
    /// contribution depends on the worn armor (Spellcraft 163, Magician's
    /// Movement 118); active-buff effects leave it `0`.
    pub armor_condition: u8,
    /// OR of `WeaponType::mask_bit`s from the effect's `<weaponType>` list, or
    /// `0` when the effect has no such condition and always applies. Gates the
    /// effect on the *equipped weapon* (e.g. Weapon Mastery 249's
    /// `-30% MagicalAttackSpeed` applies only with a BOW/POLE in hand) — the
    /// weapon-side counterpart of `armor_condition`.
    pub weapon_condition: u32,
    /// A condition narrowing *when* this contribution counts —
    /// `StatByMoveType`'s locomotion state (Vital Force 148, Esprit 171,
    /// Acrobatic Move 225, Clear Mind 1297) or `CriticalDamagePosition`'s
    /// attacker position (Focus Death 355, Focus Power 357). `None` — every
    /// other effect — always counts.
    ///
    /// Java keeps these in maps *separate* from add/mul on `CreatureStat`
    /// (`_moveTypeStats`, `_positionTypeStats`) and reads them at finalize time
    /// against the creature's live state. Riding the qualifier along on this
    /// struct keeps the whole buff pipeline (landing, stacking, removal,
    /// passive folding) unchanged; the split happens in `apply_modifier`, which
    /// routes a qualified effect into the matching
    /// [`crate::model::components::stats::StatModifiers`] map instead of `add`/`mul`.
    ///
    /// Each kind carries its own merge semantics — additive for move type,
    /// multiplicative for position — so `mode` is not consulted on either path.
    /// See [`crate::model::stats::StatQualifier`].
    pub qualifier: Option<crate::model::stats::StatQualifier>,
    /// `TwoHandedBluntBonus` / `TwoHandedSwordBonus`: the contribution counts
    /// only while the equipped weapon occupies **both hands**.
    ///
    /// Java expresses this as a second condition beside the weapon-type one —
    /// `ConditionUsingSlotType(SLOT_LR_HAND)` — so it is a separate axis from
    /// [`Self::weapon_condition`] rather than another mask bit: "a blunt" and
    /// "a two-handed weapon" are independent tests that both have to pass.
    pub two_handed: bool,
    /// `AbstractConditionalHpEffect`'s `<hpPercent>` — the contribution counts
    /// only while the *effected* creature's HP is at or below this percentage.
    /// `0` (the absent case) means unconditional.
    ///
    /// ```java
    /// public boolean canPump(Creature effector, Creature effected, Skill skill)
    /// {
    ///     return (_hpPercent <= 0) || (effected.getCurrentHpPercent() <= _hpPercent);
    /// }
    /// ```
    ///
    /// Java re-evaluates it on every stat recompute and registers an
    /// `ON_CREATURE_HP_CHANGE` listener that forces one whenever the predicate
    /// flips. Two learnable skills carry it here — **Final Frenzy (290)**
    /// (+P.Atk below 30 % HP) and **Final Fortress (291)** (+P.Def below 30 %).
    pub hp_percent: i32,
}

impl Default for StatModifierEffect {
    /// An unconditioned flat modifier. Exists so literals can use
    /// `..Default::default()` and stop breaking when a condition axis is added
    /// — the same reason [`super::Skill`] has one.
    fn default() -> Self {
        Self {
            stat: Stat::PhysicalAttack,
            mode: StatModifierType::Diff,
            amount: 0.0,
            armor_condition: 0,
            weapon_condition: 0,
            qualifier: None,
            two_handed: false,
            hp_percent: 0,
        }
    }
}

/// A modifier that nothing narrows.
#[cfg(any(test, feature = "test-support"))]
#[must_use]
pub fn stat_modifier_for_test(
    stat: Stat,
    mode: StatModifierType,
    amount: f64,
) -> StatModifierEffect {
    StatModifierEffect {
        stat,
        mode,
        amount,
        armor_condition: 0,
        weapon_condition: 0,
        qualifier: None,
        two_handed: false,
        hp_percent: 0,
    }
}

/// One entry inside a `RestorationRandom` reward group (Java
/// `RestorationItemHolder`). `min_enchant`/`max_enchant` drive the grant-time
/// enchant roll (`game_loop::skills::effects::support::give_item_random`: when
/// `max_enchant > 0`, the created item gets `Rnd.get(min_enchant, max_enchant)`).
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct RestorationItem {
    pub item_id: i32,
    pub count: i64,
    pub min_enchant: i32,
    pub max_enchant: i32,
}

/// One `<items><item chance="..">...</item></items>` roulette slice (Java
/// `ExtractableProductItem`): a chance-weighted set of items granted
/// together when this slice is picked. `chance` is the raw XML percentage
/// (0-100 space, slices summing to ~100), matching Java's
/// `100 * Rnd.nextDouble()` roulette roll — not pre-scaled like
/// `item_data::template::CapsuledItem::chance`.
/// `Escape.java`'s `escapeType`, i.e. the `TeleportWhereType` it hands to
/// `teleToLocation` — see [`SkillEffect::Escape`].
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, strum::EnumString,
)]
#[strum(serialize_all = "SCREAMING_SNAKE_CASE")]
pub enum EscapeDest {
    /// `TOWN` — the enclosing map region's respawn point. 38 skills.
    Town,
    /// `CLANHALL` — `ClanHallData.getClanHallByClan(clan).getOwnerLocation()`,
    /// i.e. the hall's `<ownerRestartPoint>`. Scroll of Escape: Clan Hall
    /// (2040) and its blessed twin (2177).
    #[strum(serialize = "CLANHALL")]
    ClanHall,
    /// `CASTLE` — the owned castle's `getResidenceZone().getSpawnLoc()`, or its
    /// `getChaoticSpawnLoc()` when the player's reputation is negative. Java
    /// also accepts a *defender* standing on castle ground during a live siege,
    /// not only the owning clan.
    Castle,
    /// `FORTRESS` — the same for the fortress the clan holds.
    Fortress,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct RestorationGroup {
    pub chance: f64,
    pub items: Vec<RestorationItem>,
}

/// Which `PlayerAppearance` field an appearance potion writes
/// ([`SkillEffect::ChangeAppearance`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum AppearancePart {
    /// `ChangeFace` — `setFace`.
    Face,
    /// `ChangeHairStyle` — `setHairStyle`.
    HairStyle,
    /// `ChangeHairColor` — `setHairColor`.
    HairColor,
}

/// `FlyToLocation`'s trailing fly speed, delay and animation speed, which the
/// packet always carries (zero unless a `KnockBack` or `PullBack` sets them).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct FlyTiming {
    pub speed: i32,
    pub delay: i32,
    pub animation_speed: i32,
}

/// `ModifyVital`'s `<type>`.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, strum::EnumString,
)]
#[strum(serialize_all = "SCREAMING_SNAKE_CASE")]
pub enum VitalModify {
    Diff,
    Set,
    Per,
}

/// A skill effect the pipeline knows how to apply. Java registers ~380 effect
/// handler scripts by name; here each supported kind is a variant —
/// `StatModifier` covers the whole `AbstractStatAddEffect`/
/// `AbstractStatPercentEffect` family, the instant kinds get one variant per
/// ported handler. Unregistered effect names are still dropped at load.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub enum SkillEffect {
    /// Continuous stat pump (goes into an `ActiveBuff` for `abnormal_time`).
    StatModifier(StatModifierEffect),
    /// `handlers/effecthandlers/BlockActions.java` — stun / sleep / paralyze:
    /// the target can neither act nor move for the buff's duration. Carries no
    /// stat modifier; the state lives in the [`super::effect_flag`] mask.
    ///
    /// `allowed_skills` is Java's `allowedSkills` whitelist; a non-empty one
    /// makes the effect `CONDITIONAL_BLOCK_ACTIONS`. `hasBlockActions()` reads
    /// both forms alike. The difference is in `isSkillDisabled`: under the
    /// conditional form a skill that may be cast while disabled (Crystal Form,
    /// Strong Will) still needs to be on the list.
    BlockActions {
        allowed_skills: Vec<i32>,
    },
    /// `handlers/effecthandlers/BlockChat.java` — the bot-report chat
    /// punishment (skill 6038). Starts a `CHAT_BAN` punishment on the bearer for
    /// the buff's life and carries [`super::effect_flag::CHAT_BLOCK`], which is what
    /// makes `Say2` use the "reported as an illegal program user" wording.
    BlockChat,
    /// `handlers/effecthandlers/BlockParty.java` — the party twin (skill
    /// 6039): a `PARTY_BAN` punishment for the buff's life.
    BlockParty,
    /// `handlers/effecthandlers/BlockAction.java` — blocks the listed action
    /// ids (`BotReportTable`'s negative constants; skills 6055/6056 block
    /// `-2`, trade). Two of the ids additionally start a punishment while the
    /// buff is up, and `checkCondition` is consulted by `TradeRequest`.
    BlockAction {
        blocked_actions: Vec<i32>,
    },
    /// `handlers/effecthandlers/Flag.java` — force the `PvP` flag on for the
    /// buff's life (bot-report skill 6040: "you can be attacked").
    PvpFlag,
    /// `handlers/effecthandlers/BlockAbnormalSlot.java` — while this buff is
    /// up, the listed abnormal types cannot land on the target at all. Backs
    /// the Prophecy family's mutual exclusion (Prophecy of Water 1355 blocks
    /// every `BUFF_SPECIAL_*` slot) and Heroic Miracle 395 (`INVINCIBILITY`).
    BlockAbnormalSlot {
        slots: Vec<String>,
    },
    /// `handlers/effecthandlers/Mute.java` — silence: magic skills refused.
    /// Landing it also aborts the victim's current cast; raid bosses are immune
    /// (`onStart`'s `isRaid()` bail).
    Mute,
    /// `handlers/effecthandlers/PhysicalMute.java` — the physical twin,
    /// refusing non-magic skills.
    PhysicalMute,
    /// `OpenDoor` (Unlock 27) — pick a lock. `chance` is per skill level
    /// (30/50/75, then 100 from level 4). Java refuses outright, with its own
    /// message, when the door is not `openMethod="BY_SKILL"` (unless the cast
    /// came from an *item*, which is what `is_item` records) or belongs to a
    /// fort; a roll that misses gets the softer "failed to unlock" message.
    OpenDoor {
        chance: i32,
        is_item: bool,
    },
    /// `OpenChest` (Unlock 27) — the treasure-box half of the same skill, and
    /// a parameterless effect whose entire behaviour is a **level check**:
    /// within 6 levels (5 above 77) the box pops open, dies without exp/sp and
    /// rolls its *own* drop list; outside that band it turns on you instead.
    OpenChest,
    /// `Bluff` (Blinding Blow 321, Bluff 358) — spin the target to face the
    /// **caster's** heading, so a rogue behind you leaves you facing away.
    /// Chance-rolled through `calcProbability`; raid bosses and their minions
    /// are immune.
    Bluff {
        chance: i32,
    },
    /// `Unsummon` (Erase 1395) — dismiss the target's servitor. `canStart`
    /// requires the *effected* to **be** a summon, so the skill is aimed at the
    /// pet, not its owner.
    Unsummon {
        chance: i32,
    },
    /// `DeathLink` (Curse Death Link 1159) — magic damage scaled by how close
    /// the **caster** is to death: `power × (2 − 2·curHp/maxHp)`, i.e. ×2 at
    /// 0 HP and ×0 at full. Casting it healthy does nothing at all.
    DeathLink {
        power: f64,
    },
    /// `CpHealPercent` — restore a share of the target's **max CP**, clamped
    /// by `MAX_RECOVERABLE_CP` (Victories of Pa'agrio 1414, Pa'agrio's Fist
    /// 1416).
    CpHealPercent {
        power: f64,
    },
    /// `CpHeal` — restore a flat `power` of CP, clamped the same way (Blessing
    /// of Eva 1506, the CP potions).
    CpHeal {
        power: f64,
    },
    /// `HpByLevel` — a flat HP restore on the **effector**, i.e. the caster,
    /// not the target (Life Scavenge 46, Corpse Life Drain 1151: you drain a
    /// corpse to heal *yourself*). Reads `<power>`, not `<amount>`.
    HpByLevel {
        power: f64,
    },
    /// `Lucky` (194) — an **empty effect**: Java's handler carries only a
    /// `canStart` player guard and no mechanic at all. `Player.isLucky()` is
    /// `level <= 9 && isAffectedBySkill(194)`, so the buff's *presence* is the
    /// whole implementation; it exempts a newbie from the death exp penalty
    /// and from vitality consumption.
    Lucky,
    /// `MaxHp`/`MaxMp`/`MaxCp` with `<heal>true</heal>` — Java's
    /// `continuousInstant` on those handlers: when the buff lands from a cast
    /// (not a login restore, not a passive) the vital is topped up by `amount`
    /// (`DIFF`) or `max × amount / 100` (`PER`), read against the raised max.
    /// HP only while not HP-blocked. `stat` names the vital; the stat half of
    /// the effect is the ordinary [`SkillEffect::StatModifier`] beside it.
    MaxVitalHeal {
        stat: Stat,
        per: bool,
        amount: f64,
    },
    /// `Crystallize` (248) — sets `Player._crystallizeGrade` on start and
    /// clears it on exit. Its one reader is `UserInfo`'s "can crystallize"
    /// byte, which `network::user_info` answers from the known
    /// passive carrying this effect.
    Crystallize {
        grade: crate::item_data::kinds::CrystalType,
    },
    /// `DispelBySlotMyself` — strip the bearer's own buffs of the listed
    /// abnormal types (Flames of Invincibility 1427 clears `MAGICAL_STANCE`
    /// before it lands). Two differences from `DispelBySlot`: the list carries
    /// **no levels**, and an `irreplaceableBuff` is **spared**.
    DispelBySlotMyself {
        dispel: Vec<String>,
    },
    /// `SkillEvasion` — a flat % chance to dodge an incoming skill of a given
    /// `magicType` (Ultimate Evasion 111, Evasion 446; both `magicType 0`, the
    /// physical-skill bucket). Java keeps a **per-magicType map**, not a single
    /// stat, so a buff that dodges physical skills does nothing against magic.
    SkillEvasion {
        magic_type: i32,
        amount: f64,
    },
    /// `SkillTurning` — Spell Turning (1412), despite the name an offensive
    /// `ENEMY_ONLY` instant that **breaks the target's cast** on a chance roll.
    /// Never fires on the caster themselves, and raid bosses are immune.
    SkillTurning {
        chance: i32,
        static_chance: bool,
    },
    /// `TargetMe` — force the effected **playable** to target the caster and
    /// **lock** it there for the buff's duration (Aggression 28, Aggression
    /// Aura 18). `TargetMeProbability` is the instant, chance-rolled variant
    /// with no lock (Vengeance 368).
    TargetMe,
    TargetMeProbability {
        chance: i32,
    },
    /// G34 S3 flag-only effects — each is a single [`super::effect_flag`] bit and
    /// nothing else; the constants say what reads them. They survive
    /// `apply_skill_effects`' empty-effects guard through `has_state_flag`.
    BuffBlock,
    PhysicalShieldAngleAll,
    Passive,
    Untargetable,
    DisableTargeting,
    PhysicalDamageMute,
    BlockResurrection,
    BlockEscape,
    /// `handlers/skill/effects/AbnormalShield.java` — the next `times`
    /// debuffs aimed at the bearer are resisted outright
    /// (`Creature.setAbnormalShieldBlocks`, read by
    /// `Formulas.calcEffectSuccess` and `calcMagicAffected`). `-1` when the
    /// XML has no `times`.
    AbnormalShield {
        times: i32,
    },
    /// `handlers/effecthandlers/DebuffBlock.java` — incoming debuffs fail while
    /// this is up.
    DebuffBlock,
    /// `handlers/effecthandlers/BlockControl.java` — the "out of control"
    /// state; blocks item use in this port.
    BlockControl,
    /// `handlers/effecthandlers/TargetCancel.java` — an instant, chance-rolled
    /// effect that drops the victim's target and aborts their attack and cast
    /// (Trick 11, Switch 12, Aura Flash 1417).
    TargetCancel {
        chance: i32,
    },
    /// The MP-restore family — four Java handlers that differ only in how they
    /// compute the amount, then share one apply path (dead/door/`isMpBlocked`
    /// gate, overheal clamp, `broadcastStatusUpdate`, and the self-vs-other
    /// system message).
    ///
    /// | variant | Java handler | amount |
    /// |---|---|---|
    /// | [`Self::ManaHeal`] | `ManaHeal` | flat `power`, then `MANA_CHARGE` |
    /// | [`Self::ManaHealByLevel`] | `ManaHealByLevel` | as above, then a level-gap penalty |
    /// | [`Self::ManaHealPercent`] | `ManaHealPercent` | `maxMp * power / 100` |
    /// | [`Self::MpRestore`] | `Mp` | flat, or `maxMp * amount / 100` in `PER` mode |
    ///
    /// Mortal Strike 410 is the one learnable `ManaHeal`; Recharge 1013,
    /// Servitor Recharge 1126 and Mass Recharge 1428 are the `ManaHealByLevel`
    /// ones; Pain of Sagittarius 417 and Body To Mind 1157 the `Mp` ones.
    ManaHeal {
        power: f64,
    },
    ManaHealByLevel {
        power: f64,
    },
    ManaHealPercent {
        power: f64,
    },

    /// `Feed` — restores a food bar (Java `effecthandlers/Feed`). Which of the
    /// three params applies is decided by *who is fed*: `normal` for a pet,
    /// and for a player `wyvern` while riding one, else `ride`. The same food
    /// item therefore serves a summoned strider and a ridden one.
    Feed {
        normal: i32,
        ride: i32,
        wyvern: i32,
    },

    /// `SummonAgathion` — sets the target player's agathion.
    SummonAgathion {
        npc_id: i32,
    },
    /// `UnsummonAgathion` — clears the caster's agathion.
    UnsummonAgathion,
    /// `SummonCubic` — attaches a cubic to the caster (see `game_loop/cubic`).
    SummonCubic {
        cubic_id: i32,
        cubic_level: i32,
    },
    MpRestore {
        amount: f64,
        percent: bool,
    },
    /// `handlers/skill/effects/MagicalDamageMp.java` — an MP drain (Mana Burn
    /// 1398, Mana Storm 1399, Aura Sink 1102, Seal of Gloom 1210). Damage is
    /// dealt to the target's **MP pool**, not HP, by its own `calcManaDam`
    /// formula. Mana Burn and Mana Storm carry only this effect, so both were
    /// dropped whole before it was ported.
    MagicalDamageMp {
        power: f64,
        critical: bool,
        critical_limit: f64,
    },
    /// `handlers/skill/effects/TriggerSkillByDamageDealt.java` — a chance to fire
    /// another skill when the bearer **deals** damage (`OnCreatureDamageDealt`).
    /// 137 carriers on the dist: weapon masteries, dances, item and NPC
    /// passives.
    TriggerSkillByDamageDealt {
        trigger: DamageTrigger,
        /// Java compares this for **equality** with the hit's own criticality —
        /// `isCritical=false` means the trigger fires only on *non*-crits, not
        /// "crits don't matter".
        is_critical: bool,
        /// `allowNormalAttack` (default true) / `allowSkillAttack` (default
        /// false): which kind of hit — `skill == null` or not — may fire it.
        allow_normal_attack: bool,
        allow_skill_attack: bool,
        /// `allowReflect` (default false) — whether reflected damage counts.
        allow_reflect: bool,
        /// `allowWeapons` as a `WeaponType` mask (0 = ALL).
        allow_weapons: u32,
    },
    /// `handlers/skill/effects/TriggerSkillByDamageReceived.java` — the mirror of
    /// [`SkillEffect::TriggerSkillByDamageDealt`]: it fires when the bearer
    /// **receives** a hit (`OnCreatureDamageReceived`). Mirage (445) is the
    /// classic carrier — take a hit from a *Playable* and there is an 80 %
    /// chance to cast Mirage (5144) back at the attacker.
    TriggerSkillByDamageReceived {
        trigger: DamageTrigger,
        /// `hpPercent` — an upper bound on the *bearer's* HP share (100 = no
        /// gate). Java compares `currentHpPercent > hpPercent` and bails.
        hp_percent: i32,
    },
    /// `TriggerSkillBySkill` — fires when the bearer finishes casting
    /// `cast_skill_id` (at `cast_skill_level` when that is positive).
    /// Defaults as on [`SkillEffect::TriggerSkillByMagicType`]: `TARGET`,
    /// `skillLevel` 0 disabling, `replace` true.
    TriggerSkillBySkill {
        cast_skill_id: i32,
        cast_skill_level: i32,
        chance: i32,
        skill_id: i32,
        skill_level: i32,
        skill_level_scale_to: i32,
        target_type: super::target::TargetType,
        replace: bool,
    },
    /// `TriggerSkillBySkillDamage` — fires when the bearer's `attack_skill_id`
    /// deals damage (`OnCreatureDamageDealt`). The shared [`DamageTrigger`]
    /// knobs, with `targetType` defaulting to `TARGET` and no ladder.
    TriggerSkillBySkillDamage {
        attack_skill_id: i32,
        trigger: DamageTrigger,
    },
    /// `TriggerSkillByKill` — fires when the bearer kills a `victim_type`
    /// (`OnCreatureKilled`), cast by the bearer on itself. Salvation has no
    /// `isToTarget`. `skillLevel` 0 disables it.
    TriggerSkillByKill {
        chance: i32,
        skill_id: i32,
        skill_level: i32,
        victim_type: AttackerType,
    },
    /// `TriggerSkillByAvoid` — fires when the bearer dodges an auto-attack
    /// (`OnCreatureAttackAvoid`). The target handler runs from the bearer's
    /// side with the attacker as the selection, and the *attacker* casts.
    /// `targetType` defaults to `TARGET`; `skillLevel` 0 disables it.
    TriggerSkillByAvoid {
        chance: i32,
        skill_id: i32,
        skill_level: i32,
        target_type: super::target::TargetType,
        skill_level_scale_to: i32,
    },
    /// `handlers/skill/effects/TriggerSkillByMagicType.java` — fires when the
    /// bearer **finishes casting** a skill whose `magicType` is in the list
    /// (`OnCreatureSkillFinishCast`). 16 carriers on the dist: dances, dual
    /// passives, augment activations.
    ///
    /// Note the default `targetType` here is `TARGET`, not `SELF` as on the
    /// damage twins — and the handler resolves it from the caster against the
    /// *triggering cast's* target.
    TriggerSkillByMagicType {
        /// `magicTypes`, a `;`-separated list. An empty list disables it.
        magic_types: Vec<i32>,
        chance: i32,
        skill_id: i32,
        /// `skillLevel` — Java's default here is 0, which disables the effect.
        skill_level: i32,
        /// `skillLevelScaleTo` (default 0 = off): each fire steps the target's
        /// copy one level up, to this cap.
        skill_level_scale_to: i32,
        /// `targetType` (default `TARGET`).
        target_type: super::target::TargetType,
        /// `replace` (default true): the target's copy is silently removed
        /// before the re-cast, so a fire always restarts the buff.
        replace: bool,
    },
    /// `handlers/effecthandlers/Resurrection.java` — Resurrection 1016, Mass
    /// Resurrection 1254. Does not revive directly: it *proposes* a revive, and
    /// the dead player accepts through a `ConfirmDlg`. `power` is the percentage
    /// of XP lost on death that the revive restores (run through
    /// `calculateSkillResurrectRestorePercent` first); the three percentages are
    /// how much HP/MP/CP they come back with.
    Resurrection {
        power: i32,
        hp_percent: i32,
        mp_percent: i32,
        cp_percent: i32,
    },
    /// `handlers/effecthandlers/Summon.java` — summon a **servitor** (24
    /// learnable skills: Summon Dark Panther 283, Summon Kat the Cat 1111,
    /// Summon Shadow 1128, the golems, …).
    ///
    /// `npc_id` is per skill *level*, so each level summons a stronger
    /// template. `life_time` is in seconds and `<= 0` means "no expiry" (Java
    /// maps it to `Integer.MAX_VALUE` with the note "Classic hack. Resummon
    /// upon entering game.").
    Summon {
        npc_id: i32,
        life_time: i32,
        consume_item_id: i32,
        consume_item_count: i64,
    },
    /// `ServitorShare` — while its `ABILITY_CHANGE` buff is up on the owner,
    /// each summon's stat recompute adds `owner.getValue(stat) × fraction`
    /// for every `(stat, fraction)` here. The owner's own stats are untouched
    /// (`canPump` wants a summon).
    ServitorShare {
        shares: Vec<(Stat, f64)>,
    },
    /// `handlers/skill/effects/UnsummonServitors.java` — the *effector's*
    /// servitors go home (the Summoner's spirit transformations 929–931).
    UnsummonServitors,
    /// `handlers/skill/effects/SummonMulti.java` — [`Summon`](Self::Summon)
    /// without unsummoning the servitors already out: the new one costs
    /// `summon_points` against the owner's `MAX_SUMMON_POINTS`.
    SummonMulti {
        npc_id: i32,
        life_time: i32,
        consume_item_id: i32,
        consume_item_count: i64,
        summon_points: i32,
    },
    /// `handlers/effecthandlers/SummonPet.java` — bring out the pet bound to
    /// the collar the player just used. Carries no params: the collar arrives
    /// through `Player.pending_pet_collar` (Java's `PetItemHolder`), and every
    /// stat comes from `PetData`.
    SummonPet,
    /// `handlers/effecthandlers/BlockMove.java` — `setImmobilized(true)` for
    /// the buff's duration (Ultimate Defense 110, Snipe 313, Vengeance 368).
    /// A pure state flag: the whole mechanic is `IMMOBILIZED` being read by the
    /// movement gate.
    BlockMove,
    /// `handlers/effecthandlers/ReflectSkill.java` — a percent chance to bounce
    /// an incoming **debuff** back at its caster (Riposte Stance 340, Physical
    /// Mirror 350, Magical Mirror 351). `magic` selects which of the two Java
    /// stats it pumps; the incoming skill's own `isMagic` decides which is read.
    ReflectSkill {
        magic: bool,
        amount: f64,
    },
    /// `handlers/skill/effects/Distrust.java` — the effected monster turns on
    /// a random monster near it for the debuff's length (Curse Discord 1163).
    /// Its `onStart` picks the monster and its `onExit` sends the AI back to
    /// ACTIVE; `DistrustAI.thinkAttack` swings at nothing else meanwhile.
    Distrust,
    /// The `onStart`/`onExit` half of `TransferDamageToPlayer` (Shelter
    /// 47310): a playable effected by a player's buff sends its damage share
    /// to that player. The `TRANSFER_DAMAGE_TO_PLAYER` pump is a sibling
    /// `StatModifier`.
    TransferDamageToPlayer,
    /// `handlers/skill/effects/ChangeBody.java` — one `Rnd.get(100)` picks the
    /// `(template, min, max)` row with `min <= roll < max`, and the effected
    /// takes that transform **without** its skills (`transform(id, false)`);
    /// `onExit` reverts it. Frantic Curse (14524), Change All (15073).
    ChangeBody {
        templates: Vec<(i32, i32, i32)>,
    },
    /// `handlers/skill/effects/AirBind.java` — no stat of its own (the
    /// `BlockActions` beside it does the holding). Landing on a creature not
    /// already bound offers nearby Awakened players their Heavy Hit chain
    /// skill for 5 seconds.
    AirBind,
    /// `handlers/effecthandlers/Confuse.java` — the victim turns on a random
    /// bystander (Madness 1105, Seal of Mirage 1213). Chance-gated by
    /// `calcProbability`. Madness carries only this effect, so it was dropped
    /// whole before it was ported.
    Confuse {
        chance: i32,
    },
    /// `handlers/effecthandlers/RandomizeHate.java` — move the caster's hate
    /// onto a random bystander (Confusion 2, Switch 12). Confusion carries only
    /// this effect. Same chance gate as [`Self::Confuse`].
    RandomizeHate {
        chance: i32,
    },
    /// `handlers/effecthandlers/SilentMove.java` — stealth (Silent Move 221,
    /// Stealth 411, Dance of Shadows 366, Fake Death 60). A pure state flag:
    /// the Java handler has an empty constructor and nothing but
    /// `getEffectFlags`, and the whole mechanic is the aggro-scan gate.
    SilentMove,
    /// `handlers/effecthandlers/FakeDeath.java` — feign death (Fake Death 60).
    /// A state flag *plus* an MP upkeep on the same 5-tick cadence as
    /// `ManaDamOverTime`, which it shares the tick chain with.
    FakeDeath {
        power: f64,
        ticks: i32,
    },
    /// `handlers/effecthandlers/Fear.java` — forced flight (Horror 65, Banish
    /// Undead 405, Banish Seraph 450, Fear 1092, Curse Fear 1169, Word of Fear
    /// 1272, Mass Curse Fear 1381, Turn Undead 1400).
    ///
    /// Periodic: `onStart` shoves the victim 500 units directly away from the
    /// caster, then every tick repeats the shove along the victim's *current
    /// heading*, so they keep running in the direction they were first thrown.
    /// `ticks` is Java's hard-coded `getTicks() == 5` — a `Fear` element in
    /// this dist carries no params at all — kept as a field so the effect
    /// shares the `DoT` tick chain's cadence arithmetic rather than hard-coding
    /// an interval of its own.
    Fear {
        ticks: i32,
    },
    /// `handlers/effecthandlers/GetAgro.java` — forces the effected NPC to
    /// intend-attack the caster (Aggression 28, Aggression Aura 18, plus the
    /// aggro side-effect on the debuffs Judgment 401/Tribunal 400). No params.
    /// Java also pre-seeds nearby clan-mates with `addDamageHate(effector, 1,
    /// 200)`; this port leaves that to the already-ported
    /// `npc_ai::faction_call`, which pulls clan-mates in on its own once the
    /// taunted NPC is actually landing hits on the caster (at most one
    /// think-tick later than Java's immediate pre-seed) — an argued deviation;
    /// revisit only if that one-tick gap ever turns out to matter in play.
    GetAgro,
    /// `handlers/effecthandlers/AddHate.java` — a flat hate change with no
    /// damage. Positive `power` (Charm 15, Lure 51) adds hate for the caster;
    /// negative reduces it (unused on this dist, but Java supports it).
    AddHate {
        power: f64,
    },
    /// `handlers/effecthandlers/DeleteHate.java` — chance-rolled: wipes the
    /// target's *entire* aggro list and disengages its AI (Java
    /// `setWalking()` + `setIntention(ACTIVE)`). Eva's Serenade 1273, Peace
    /// 1075, Repose 1034.
    DeleteHate {
        chance: i32,
    },
    /// `handlers/effecthandlers/DeleteHateOfMe.java` — chance-rolled: zeroes
    /// just the caster's own aggro entry (`stopHating`), but — matching Java
    /// exactly — still disengages the target's AI wholesale (`setWalking()` +
    /// `setIntention(ACTIVE)`) even if other attackers remain in the list;
    /// the AI naturally re-picks the next-most-hated target on its following
    /// think tick if any hate remains. Bluff 358, Forget 1156, Trick 11.
    DeleteHateOfMe {
        chance: i32,
    },
    /// `handlers/effecthandlers/Root.java` — immobilised. Unlike a stun the
    /// target may still attack and cast.
    Root,
    /// `handlers/skill/effects/MagicalDamage.java` — instant magic damage.
    /// `debuff_modifier` multiplies the hit when the target carries any
    /// debuff (`getEffectList().getDebuffCount() > 0`); `race_modifier`
    /// when the target's race is one of `races`.
    MagicalDamage {
        power: f64,
        debuff_modifier: f64,
        races: Vec<crate::enums::Race>,
        race_modifier: f64,
    },
    /// `handlers/skill/effects/MagicalSoulDamage.java` — [`SkillEffect::MagicalDamage`]'s
    /// `calcMagicDam` core with mAtk scaled by `1 + souls·0.022`, where
    /// `souls = min(skill.soul_max_consume_count, player.charges)` is spent
    /// from the caster's **charges** (Mobius reads `getCharges`, not the soul
    /// counter, here). No debuff or race terms, and no `overHit`.
    MagicalSoulDamage {
        power: f64,
    },
    /// `handlers/skill/effects/MagicalDamageByAbnormal.java` — the plain
    /// `calcMagicDam`, scaled by `(buffCount · 0.3 + 1.3) / 4` over the
    /// target's good buffs.
    MagicalDamageByAbnormal {
        power: f64,
    },
    /// `handlers/effecthandlers/RealDamage.java` — HP taken straight off,
    /// past CP and every damage modifier. `DIFF` (the default) is `power`
    /// less `power · (min(REAL_DAMAGE_RESIST mul, 1.8) − 1)`; `PER` is
    /// `power`% of the current HP. Doors, raids, HP-blocked or invulnerable
    /// targets and non-`Attackable` NPCs are spared.
    RealDamage {
        power: f64,
        per: bool,
    },
    /// `handlers/skill/effects/SummonTrap.java` — lay a trap NPC at the
    /// caster (`game_loop::skills::trap`). `despawn_ms` 0 is Java's 30 s
    /// lifetime, a negative one no lifetime at all.
    SummonTrap {
        npc_id: i32,
        despawn_ms: i32,
    },
    /// `handlers/skill/effects/SummonHallucination.java` — Clone Attack
    /// (10532): `npc_count` Doppelganger clones of the caster beside the
    /// target, for `despawn_ms` (`game_loop::npc::doppelganger`).
    SummonHallucination {
        npc_id: i32,
        npc_count: i32,
        despawn_ms: i32,
    },
    /// `handlers/skill/effects/TrapDetect.java` — reveal a trap of level
    /// `power` or below to the caster.
    TrapDetect {
        power: i32,
    },
    /// `handlers/skill/effects/TrapRemove.java` — disarm a seen trap of level
    /// `power` or below.
    TrapRemove {
        power: i32,
    },
    /// `handlers/effecthandlers/SummonNpc.java`, narrowed to the `EffectPoint`
    /// branch (`PLAN_G19_SYMBOLS.md)`: drop a totem NPC at the aimed ground
    /// point that pulses its template's `union_skill` every `skill_delay`
    /// seconds until `despawn_time`; any other template takes the plain-spawn
    /// branch. The `Decoy` branch is not ported — Decoy's only carrier (525)
    /// is in no skill tree. `despawn_delay` is the effect's fallback when the
    /// template declares no `despawn_time`; `single_instance` deletes the
    /// player's earlier plain spawns of the same id first. `summon_spawn`
    /// (`isSummonSpawn`) shows a plain spawn with the summon animation.
    SummonNpc {
        npc_id: i32,
        npc_count: i32,
        despawn_delay: i32,
        single_instance: bool,
        summon_spawn: bool,
    },
    /// `handlers/skill/effects/PhysicalDamage.java` — instant physical skill
    /// damage (`77·((pAtk·pAtkMod)·levelMod + power) / (pDef·pDefMod)`). The
    /// dagger-blow skills (`FatalBlow`/`Backstab`/`SoulBlow`) use a different
    /// `calcBlowDamage` formula and are NOT routed here.
    ///
    /// When the target carries any of `abnormals`, `power` is scaled by
    /// `abnormal_power_mod` and the result by `abnormal_damage_mod`; a target
    /// whose race is in `races` takes `race_modifier` on top.
    ///
    /// `ignore_shield_defence` is `<ignoreShieldDefence>` (55 skills on this
    /// dist declare it): when false, `calcShldUse` runs and a normal block adds
    /// the shield's `sDef` to the divisor while a perfect block cuts the hit to
    /// **1**.
    PhysicalDamage {
        power: f64,
        p_atk_mod: f64,
        p_def_mod: f64,
        critical_chance: f64,
        ignore_shield_defence: bool,
        abnormals: Vec<String>,
        abnormal_damage_mod: f64,
        abnormal_power_mod: f64,
        races: Vec<crate::enums::Race>,
        race_modifier: f64,
    },
    /// `handlers/skill/effects/PhysicalDamageWeaponBonus.java` — the
    /// [`SkillEffect::PhysicalDamage`] core with a `pDefMod` but no pAtk mod,
    /// abnormal, race or crit-add terms and no `max(1, …)`, times the bonus
    /// for the caster's attack type (each `WeaponType` name is a param,
    /// default 1). No carrier on this dist declares a bonus.
    PhysicalDamageWeaponBonus {
        power: f64,
        p_def_mod: f64,
        critical_chance: f64,
        ignore_shield_defence: bool,
        weapon_bonus: Vec<(crate::item_data::kinds::WeaponType, f64)>,
    },
    /// `handlers/skill/effects/PhysicalDamageSaveHp.java` — Time Bomb and
    /// Bullseye (fired from their debuffs' `<endEffects>`): the
    /// [`SkillEffect::PhysicalDamage`] core with no pAtk/pDef mods, abnormal,
    /// race or crit-add terms, a raw `generalTraitMod` and no `max(1, …)`,
    /// then cut so the target keeps `save_hp` percent of its max HP.
    PhysicalDamageSaveHp {
        power: f64,
        critical_chance: f64,
        ignore_shield_defence: bool,
        save_hp: f64,
    },
    /// `handlers/skill/effects/PhysicalSoulDamage.java` — the
    /// [`SkillEffect::PhysicalDamage`] core without its pAtk/pDef mods,
    /// abnormal, race and crit-add terms, times `1 + souls·0.048`, where
    /// `souls = min(skill.soul_max_consume_count, player.charges)` is spent
    /// from the caster's **charges**. Player casters only.
    PhysicalSoulDamage {
        power: f64,
        critical_chance: f64,
        ignore_shield_defence: bool,
    },
    /// `handlers/skill/effects/PhysicalDamageHpLink.java` — Fatal Counter
    /// (314) and Fatal Arrow (10905). The [`SkillEffect::PhysicalDamage`]
    /// formula (minus its abnormal, race and crit-add terms) with one extra
    /// multiplier at the end:
    /// `−(curHp·2 / maxHp) + 2`, keyed on the **caster's** missing HP. At full
    /// health that is 0 and the shot does nothing; the skill's own description
    /// says "the power of the attack increases as your HP decreases".
    ///
    /// Two defaults differ from `PhysicalAttack` and both matter: Java's
    /// `criticalChance` default here is **0**, not 10 (and Fatal Counter
    /// declares none, so it never crits), and there is no
    /// `ignoreShieldDefence` param at all, so `calcShldUse` always runs.
    PhysicalDamageHpLink {
        power: f64,
        p_atk_mod: f64,
        p_def_mod: f64,
        critical_chance: f64,
        ignore_shield_defence: bool,
    },
    /// `handlers/effecthandlers/PolearmSingleTarget.java` — Focus Attack (317),
    /// a toggle that trades the polearm **sweep** for accuracy and crit damage.
    /// Java sets `PHYSICAL_POLEARM_TARGET_SINGLE` as a *fixed* value of 1 on
    /// start and removes it on exit; `generateAttackTargetData` skips the whole
    /// `ATTACK_COUNT_MAX` loop while it is above 0.
    ///
    /// Its two stat halves already landed through the registry, so without this
    /// one Focus Attack was a **pure bonus with no cost** — the trade it exists
    /// to offer was missing entirely.
    PolearmSingleTarget,
    /// `handlers/effecthandlers/Betray.java` — Betray (1380). `canStart`
    /// requires a **player** effector and a **summon** effected, so the skill
    /// is aimed at somebody else's servitor. It stamps `EffectFlag.BETRAYED`
    /// (the servitor stops obeying and becomes auto-attackable) and points its
    /// AI at its own owner; `onExit` returns it to idle.
    Betray,
    /// `handlers/effecthandlers/ImmobilePetBuff.java` — Servitor Empowerment
    /// (1299). `setImmobilized(true)` on the effected **summon**, but only when
    /// the effector is the summon itself or its owner, so you cannot root
    /// somebody else's pet with it. The port already has the flag
    /// (`IMMOBILIZED`); what is new is the ownership gate.
    ImmobilePetBuff,
    /// `handlers/effecthandlers/CallParty.java` — Chant of Gate (1429). Recall
    /// every *other* party member to the caster, each gated by `CallPc`'s shared
    /// `checkSummonTargetStatus`. Unlike Summon Friend there is **no
    /// `ConfirmDlg`**: Java calls `teleToLocation` directly, so the members
    /// have no say in it.
    CallParty,
    /// `handlers/effecthandlers/ReduceDropPenalty.java` — Residence Death
    /// Fortune (610) and Noblesse Fortune (1325). Grants **two** stats per
    /// `type`: the exp-loss reduction and a death-penalty twin.
    ///
    /// The exp half scales the death exp loss; the death-penalty half scales
    /// the Shilen's Breath roll (`death::shilens_breath`), so Noblesse
    /// Fortune's `deathPenalty -100` against raids zeroes that chance.
    ///
    /// `type` selects which trio: `MOB` (the default), `PK` → the `PvP` stats,
    /// `RAID`.
    ReduceDropPenalty {
        /// The exp-loss multiplier as Java merges it: `amount/100 + 1`, so
        /// `-12` becomes ×0.88.
        exp_mul: f64,
        /// The Shilen's Breath chance multiplier, merged the same way from
        /// `deathPenalty` (`REDUCE_DEATH_PENALTY_BY_*`).
        death_penalty_mul: f64,
        kind: ReduceDropKind,
    },
    /// `handlers/effecthandlers/ResurrectionSpecial.java` — Salvation (1410),
    /// Soul of the Phoenix (438). The auto-resurrect: a self-buff that does
    /// nothing while it is up and proposes a revive on **`onExit`**, which is
    /// what fires when death strips it. `power` is the share of lost XP the
    /// revive restores, as with the ordinary `Resurrection`.
    ResurrectionSpecial {
        power: i32,
        hp_percent: i32,
        mp_percent: i32,
        cp_percent: i32,
        /// Java `_instanceId` — the `;`-separated `<instanceId>` list of
        /// instance **template** ids (Burning Blood 15401 names
        /// 205;206;207). Non-empty: the revive is proposed only while the
        /// caster stands in an instance of one of them. Sorted, deduplicated.
        instance_ids: Vec<i32>,
    },
    /// `handlers/effecthandlers/NightStatModify.java` — Shadow Sense (294),
    /// "increases Accuracy by 3 **at night**".
    ///
    /// Java's `pump` simply returns during the day, so the stat is granted or
    /// not depending on the clock, and a global `OnDayNightChange` listener
    /// re-pumps every bearer when it flips. This port does the same thing from
    /// the other end: the grant is *not* emitted by `stat_modifier_effects`
    /// (which has no clock), and `game_loop::stats::night_stats` rewrites the landed
    /// buff's stored modifiers on every day/night change and when the buff
    /// lands. Same observable behaviour, and the stat hot path stays clean.
    ///
    /// Java also messages the bearer on each flip — but only if they *know*
    /// Shadow Sense, which is its own quirk: a character carrying the effect
    /// from some other source gets the stat and no message.
    NightStatModify {
        stat: Stat,
        amount: f64,
        mode: StatModifierType,
    },
    /// `handlers/effecthandlers/Teleport.java` — a jump to fixed coordinates:
    /// `teleToLocation(new Location(x, y, z), true, null)`.
    ///
    /// This is what every **destination** Scroll of Escape is: 107 reachable
    /// skills on this dist, and until G34 S6 the effect was unparsed, so every
    /// one of them loaded with an empty effect list and did nothing at all.
    /// The `SoE` scrolls key their destination off the skill **level** (skill
    /// 2213 alone carries 22 towns), which is why the coordinates are ordinary
    /// per-level values rather than constants.
    Teleport {
        x: i32,
        y: i32,
        z: i32,
    },
    /// `handlers/effecthandlers/Hp.java` — an instant HP change, `DIFF` (a flat
    /// amount) or `PER` (a share of **max** HP). Distinct from `Heal`: no
    /// `calcHeal` pipeline, no healing-stat scaling, no overheal message — it
    /// is the raw item effect behind Elixir of Life (2287) and the food/snack
    /// items, which parsed to *nothing* before this.
    Hp {
        amount: f64,
        percent: bool,
    },
    /// `handlers/skill/effects/CallLearnedSkill.java` — trigger-cast the
    /// effector's own known level of `skill_id` at the effected; nothing when
    /// the effector has not learned it (Ensemble Melody 19421 calls the four melodies).
    CallLearnedSkill {
        skill_id: i32,
    },
    /// `handlers/skill/effects/CallSkill.java` — trigger-cast another skill at
    /// the effected, after its `hitTime` when it has one. Java guards against
    /// the obvious infinite loop (a skill that calls itself at the same level
    /// returns immediately).
    CallSkill {
        skill_id: i32,
        /// 0 is Mobius's "the effector's own learned level".
        skill_level: i32,
        /// `skillLevelScaleTo` (0 = off): step the effected's existing copy of
        /// the called skill one level up, to this cap.
        skill_level_scale_to: i32,
        chance: i32,
    },
    /// `handlers/skill/effects/AbnormalTimeChange.java` — reset the duration
    /// of the effected's dispellable effects, those of `slots` when listed:
    /// `DIFF` adds `time` seconds to what is left of every effect, `DEBUFF`
    /// restarts each debuff from its full duration.
    AbnormalTimeChange {
        slots: Vec<String>,
        time: i32,
        debuff: bool,
    },
    /// `handlers/skill/effects/Faceoff.java` — the `FACEOFF` flag, on a
    /// player.
    Faceoff,
    /// `handlers/skill/effects/Ride.java` — a player mounts `npc_id` through
    /// `mount(npcId, 0, false)`: no siege gate, no feed clock.
    Ride {
        npc_id: i32,
    },
    /// `handlers/skill/effects/DuelistFury.java` — the `DUELIST_FURY` flag,
    /// on a player.
    DuelistFury,
    /// `handlers/skill/effects/MagicalDamageByAbnormalSlot.java` — the plain
    /// `calcMagicDam(mAtk, power, mDef)` nuke, landing only on a target that
    /// carries one of `abnormals`.
    MagicalDamageByAbnormalSlot {
        power: f64,
        abnormals: Vec<String>,
    },
    /// `handlers/skill/effects/ModifyVital.java` — set (`SET`, `-1` leaves a
    /// pool alone), add (`DIFF`) or add a share of the max (`PER`, where
    /// Java's `int / 100` truncates anything under 100 to nothing) of CP, HP
    /// and MP. Raids and their minions are immune.
    ModifyVital {
        mode: VitalModify,
        hp: i32,
        mp: i32,
        cp: i32,
    },
    /// `handlers/skill/effects/CallRandomSkill.java` — trigger-cast one of
    /// `skills` (`(id, level)`), picked uniformly, at the effected.
    CallRandomSkill {
        skills: Vec<(i32, i32)>,
    },
    /// `handlers/skill/effects/CheapShot.java` — the `CHEAPSHOT` flag: bow
    /// and crossbow shots cost no MP.
    CheapShot,
    /// `handlers/skill/effects/HairAccessorySet.java` — Change Hair Accessory
    /// (17192): a live player shows or hides their hair accessories. Instant.
    HairAccessorySet,
    /// `handlers/skill/effects/ReplaceSkillBySkill.java` — while it lasts the
    /// bearer's `existing_id` gives way to `replacement_id` (a level of `-1`
    /// means the known one). See `game_loop::skills::replace`.
    /// `handlers/skill/effects/TriggerSkill.java` — an instant that has the
    /// player `triggerCast` `skill` on the effected. `target_type` and
    /// `adjust_level` only gate it: the (adjusted) skill must exist and
    /// `target_type` must resolve to a creature, yet Java casts the plain
    /// `skill` either way.
    TriggerSkill {
        skill: (i32, i32),
        target_type: super::target::TargetType,
        adjust_level: bool,
    },
    ReplaceSkillBySkill {
        existing_id: i32,
        existing_level: i32,
        replacement_id: i32,
        replacement_level: i32,
    },
    /// `handlers/skill/effects/BlockSkill.java` — an `OnCreatureSkillUse`
    /// listener on the bearer: a skill of one of `magic_types`, or one of
    /// `skill_ids`, is refused at `checkUseConditions` (`ActionFailed`).
    BlockSkill {
        magic_types: Vec<i32>,
        skill_ids: Vec<i32>,
    },
    /// `handlers/skill/effects/DisableSkill.java` — the bearer's known
    /// `skill_ids` are `disableSkill`ed for good on start and re-enabled on
    /// exit (which also lifts any cooldown lock they carried).
    DisableSkill {
        skill_ids: Vec<i32>,
    },
    /// `handlers/skill/effects/ResistSkill.java` — the bearer ignores the
    /// listed skills' effects (`isIgnoringSkillEffects`, the first gate of
    /// `Skill.applyEffects`); a level below 1 means every level. Java keys the
    /// set by skill id, so the first holder of an id fixes its level.
    ResistSkill {
        skills: Vec<(i32, i32)>,
    },
    /// `handlers/skill/effects/TriggerSkillByHpPercent.java` — on every HP
    /// change of the bearer (`OnCreatureHpChange`): inside
    /// `percent_from..=percent_to` it casts `skill` on itself unless that is
    /// already up, outside it removes it. Salvation's has none of Essence's
    /// `isAffectedBySkillId` gates.
    TriggerSkillByHpPercent {
        skill: (i32, i32),
        percent_from: i32,
        percent_to: i32,
    },
    /// `handlers/skill/effects/SkillTurningOverTime.java` — each tick may
    /// break the effected's magic cast (`breakCast`).
    SkillTurningOverTime {
        chance: i32,
        static_chance: bool,
        ticks: i32,
    },
    /// `handlers/skill/effects/HpCpHeal.java` — a `Heal` whose overflow past
    /// the HP cap spills into CP.
    HpCpHeal {
        power: f64,
    },
    /// `handlers/skill/effects/TransferHate.java` — Shift Target: the
    /// attackables near the caster move their hate of the caster onto the
    /// effected.
    TransferHate {
        chance: i32,
    },
    /// `handlers/skill/effects/Disarmor.java` — a player's `slot` (a body-part
    /// mask, `chest` by default) comes off and is blocked for the buff's
    /// duration, then the same item goes back on.
    Disarmor {
        slot: i64,
    },
    /// `handlers/skill/effects/ConvertItem.java` — the effected player's
    /// weapon becomes its template's `change_weapon_id`, keeping the enchant.
    ConvertItem,
    /// `handlers/skill/effects/Compelling.java` — the effected runs to where
    /// the effector stood when it landed.
    Compelling,
    /// `handlers/skill/effects/BlinkSwap.java` — effector and effected trade
    /// places.
    BlinkSwap,
    /// `handlers/skill/effects/AbsorbDamage.java` — a damage shield. `DIFF`
    /// soaks up to `damage` in all, `PER` cuts each hit by that many
    /// percent; `DoT` ticks pass through.
    AbsorbDamage {
        damage: f64,
        per: bool,
    },
    /// `handlers/skill/effects/CheatDeath.java` — a blow that would kill the
    /// bearer leaves their HP as it was, then sets the listed pools (-1 =
    /// untouched) and trigger-casts `trigger_skills` at them.
    CheatDeath {
        hp: i32,
        mp: i32,
        cp: i32,
        hp_percent: i32,
        mp_percent: i32,
        cp_percent: i32,
        removed: bool,
        trigger_skills: Vec<(i32, i32)>,
    },
    /// `handlers/effecthandlers/Heal.java` — instant HP restore.
    Heal {
        power: f64,
    },
    /// `handlers/effecthandlers/HealPercent.java` — instant HP restore as a
    /// `power`% share of the target's max HP (100 = full). Backs core priest
    /// heals — Miracle (1426), Benediction (1271), Restore Life (1258),
    /// Revival (181, self-res follow-up), Touch of Life (341, alongside its
    /// own `HealOverTime`/`HealEffect`) — none of which had ever restored HP
    /// on this port; the effect name wasn't recognized, so the buff/cast
    /// landed but the heal amount was always 0. Unlike [`SkillEffect::Heal`]
    /// this does **not** read the recipient's `HealEffect`/`HealEffectAdd`
    /// stats (Java's `HealPercent.instant` never touches them). A negative
    /// `power` (present elsewhere in the datapack, none of it learnable) is
    /// damage instead of healing, via the shared `apply_skill_damage` path —
    /// ported for parity even though no reachable skill exercises it today.
    /// Also skips a *positive*-power (heal) landing while
    /// `effected.isHpBlocked()` — the negative-power (damage) branch already
    /// gets this for free through the shared `apply_skill_damage` path.
    HealPercent {
        power: f64,
    },
    /// `handlers/skill/effects/FocusMomentum.java` — the "Force" gain half of
    /// the Sonic/Force skill family (Sonic Focus 8, Focus Force 50, Sonic Rage
    /// 345, Raging Force 346, …): `+amount` charges (default 1), capped at
    /// `min(max_charges, MAX_MOMENTUM)`. `MAX_MOMENTUM` has base 0 and is fed
    /// by the `FocusEnergy` passives (Sonic/Force Mastery), so without one the
    /// cap is 0. Already at the cap: SM 324 (unless the skill was triggered),
    /// no gain. Otherwise SM 324 on reaching the cap, else SM 323
    /// (`"Your force has increased to level $s1"`), then `EtcStatusUpdate`.
    FocusMomentum {
        amount: i32,
        max_charges: i32,
    },
    /// `handlers/skill/effects/FocusMaxMomentum.java` — Maximum Force/Sonic
    /// Focus (918/919, 10276): charges set straight to `MAX_MOMENTUM`, SM 323
    /// with the count, `EtcStatusUpdate`.
    FocusMaxMomentum,
    /// `handlers/skill/effects/GetMomentum.java` — Momentum Charge (10280),
    /// a toggle: one more charge (up to `MAX_MOMENTUM`) every `ticks`, on its
    /// own period — Java ticks each effect separately, so it does not share
    /// the skill's `DamOverTime` interval.
    GetMomentum {
        ticks: i32,
    },
    /// `handlers/skill/effects/FocusSouls.java` — Soul Cry and friends (502,
    /// 625, 939): `charge` more souls for a living player target, capped at
    /// `MAX_SOULS`; already full → SM 2163.
    FocusSouls {
        charge: i32,
    },
    /// `handlers/skill/effects/SoulEating.java` — Soul Mastery (467). The
    /// `maxSouls` pump is built as a sibling `MAX_SOULS` stat modifier; this
    /// marker carries the exp-gain listener's threshold: an exp gain of at
    /// least `exp_needed` absorbs a soul (`souls::on_exp_gained`).
    SoulEating {
        exp_needed: i64,
    },
    /// `handlers/skill/effects/EnergyDamage.java` — the "Force" *spend* half:
    /// instant physical damage (Double Sonic Slash 5, Sonic Blaster 6, Sonic
    /// Buster 9, Force Burst/Storm/Blaster 17/35/54, …): a melee-only
    /// `77·((pAtk·levelMod) + power) / (pDef·pDefMod)` core with no random
    /// term, times `energyChargesBoost = 1 + charge·0.1`, where
    /// `charge = min(charge_consume, player.charges)` is spent on landing.
    /// `charge_consume` is the effect's own `<chargeConsume>`; a skill-level
    /// `<chargeConsume>` is [`super::Skill::charge_consume_count`], spent by
    /// the cast itself.
    EnergyDamage {
        power: f64,
        critical_chance: f64,
        p_def_mod: f64,
        charge_consume: i32,
        ignore_shield_defence: bool,
    },
    /// Dagger blow skills (`FatalBlow`/`Backstab`/`SoulBlow`) — instant physical
    /// damage via `Formulas.calcBlowDamage`, gated by a `calcBlowSuccess` land
    /// roll (blows can miss). `critical_chance` is `Some` for FatalBlow/Backstab
    /// (rolls `calcCrit` to double the hit) and `None` for `SoulBlow`, which
    /// instead multiplies by `1 + min(souls, soulMaxConsumeCount) · 0.048`
    /// for a player caster. `backstab` requires the caster to be outside the
    /// target's front arc.
    ///
    /// `FatalBlow` alone reads `abnormals`/`abnormal_power`: a target carrying
    /// any of the listed abnormal types adds `abnormal_power` to `power`.
    Blow {
        power: f64,
        chance_boost: f64,
        critical_chance: Option<f64>,
        backstab: bool,
        abnormals: Vec<String>,
        abnormal_power: f64,
    },
    /// `handlers/effecthandlers/Lethal.java` — the instant-kill/half-kill
    /// secondary effect riding alongside `Backstab`/`FatalBlow`/
    /// `PhysicalAttack` on Backstab (30), Lethal Blow (344), Deadly Blow
    /// (263), Critical Blow (409), Lethal Shot (343), … — previously dropped
    /// (the doc comment on [`SkillEffect::Blow`] above names it), so
    /// those skills' damage landed but the bonus kill chance never rolled.
    /// `full_lethal`/`half_lethal` are already 0-100 percentages (unlike
    /// Java's `AttackTrait` effect, this constructor doesn't `/100` these).
    /// A landed full-lethal sets HP (and CP, for a player) to 1; a half-kill
    /// sets a player's CP to 1 or halves a monster's HP. Java's
    /// `chanceMultiplier` (`calcAttributeBonus * calcGeneralTraitBonus`) scales
    /// both kill chances, and both halves are real. Raid bosses are
    /// immune (`isLethalable()`, mirroring the same raid-immunity check
    /// `Mute`'s cast-interrupt already has); `INSTANT_KILL_RESIST` isn't
    /// rolled at all — no skill/item/npc in this
    /// datapack ever sets it, so Java's own roll against it is unconditionally
    /// lost and would never change the outcome.
    /// The three checks this arm was once missing are all present now, and
    /// two of the three had stopped being gaps before they were closed:
    /// `isHpBlocked()` was already consulted, and grand bosses were already
    /// immune because `is_raid()` matches the `GrandBoss` type name as well as
    /// `RaidBoss`. What actually needed doing was the door case and
    /// `calcCounterAttack`, which Java fires whether or not the kill landed.
    Lethal {
        full_lethal: f64,
        half_lethal: f64,
    },
    /// `handlers/effecthandlers/HpDrain.java` — magic damage (same
    /// `calcMagicDam` core as `MagicalAttack`) that also heals the caster by
    /// `percentage`% of the HP actually drained (CP absorbs first, clamped to
    /// the target's remaining HP). Backs Vampiric Touch/Claw.
    HpDrain {
        power: f64,
        percentage: f64,
    },
    /// `handlers/effecthandlers/DamOverTime.java` — a poison/bleed damage-over-
    /// time debuff. Lands as an `ActiveBuff` for `abnormalTime` and ticks every
    /// `ticks * EFFECT_TICK_RATIO` ms (Java `BuffInfo.scheduleEffects`) for
    /// `power * ticks * EFFECT_TICK_RATIO / 1000` damage per tick
    /// (`AbstractEffect.getTicksMultiplier`), stopping when the buff expires or
    /// the target dies. `can_kill == false` (the XML default) clamps each tick
    /// so it leaves the target at 1 HP. Backs Curse Poison (1168), Poison,
    /// Bleed, etc.
    DamOverTime {
        power: f64,
        ticks: i32,
        can_kill: bool,
    },
    /// `handlers/skill/effects/DamOverTimePercent.java` — [`DamOverTime`]
    /// with the tick a share of the **current** HP: `curHp · power ·
    /// getTicksMultiplier()`. No `onStart` crit burst.
    ///
    /// [`DamOverTime`]: SkillEffect::DamOverTime
    DamOverTimePercent {
        power: f64,
        ticks: i32,
        can_kill: bool,
    },
    /// `handlers/skill/effects/MagicalDamageOverTime.java` — [`DamOverTime`]
    /// with each tick a magic hit: `calcMagicDam(mAtk, power, mDef)` with no
    /// shots, crit or `bss`, times `getTicksMultiplier()`.
    ///
    /// [`DamOverTime`]: SkillEffect::DamOverTime
    MagicalDamageOverTime {
        power: f64,
        ticks: i32,
        can_kill: bool,
    },
    /// `handlers/effecthandlers/Cp.java` — an instant CP change. `percent`
    /// selects Java's `PER` mode (a share of max CP) over `DIFF` (a flat
    /// amount). Braveheart 440 grants `+1000 DIFF`; Wrath 320 and Touch of
    /// Death 342 take CP away.
    Cp {
        amount: f64,
        percent: bool,
    },
    /// `handlers/effecthandlers/HealOverTime.java` — periodic HP change on the
    /// same tick chain as [`SkillEffect::DamOverTime`]. **`power` is routinely
    /// negative on this dist** (Fury Fists 222 `-12`, Arcane Wisdom 336 `-50`):
    /// those are toggles that *drain* HP for their upkeep, so this is not a
    /// heal-only effect despite the name.
    HealOverTime {
        power: f64,
        ticks: i32,
    },
    /// `handlers/effecthandlers/ManaDamOverTime.java` — periodic MP drain
    /// (positive `power` = MP removed). Silent Move 221 and friends are toggles
    /// paying MP upkeep; when a tick's drain exceeds current MP the toggle is
    /// switched off (Java returns `false`, which cancels a toggle).
    ManaDamOverTime {
        power: f64,
        ticks: i32,
    },
    /// `handlers/effecthandlers/KnockBack.java` — shove the effected creature
    /// `distance` directly away from the effector.
    ///
    /// Two effects in one handler, split by `knock_down`: without it this is
    /// an *instant* push gated on `Formulas.calcProbability(100, …)`; with it
    /// the push rides a landed continuous skill, which also holds the victim
    /// in `BLOCK_ACTIONS` for its duration and turns them to face the effector.
    KnockBack {
        distance: i32,
        knock_down: bool,
        fly_type: crate::enums::FlyType,
        timing: FlyTiming,
    },
    /// `handlers/skill/effects/PullBack.java` — an instant drag of the
    /// effected creature onto the effector, behind `calcProbability(100, …)`.
    /// `delay` defaults to `speed`, `type` to `WARP_FORWARD`.
    PullBack {
        fly_type: crate::enums::FlyType,
        timing: FlyTiming,
    },
    /// `handlers/effecthandlers/Blink.java` — warp the effected creature
    /// `range` along `angle` from its own heading (0 = straight back, 180 =
    /// straight ahead), stopping at the last walkable point. Refused under
    /// `CANNOT_ESCAPE`. `speed`, `delay` and `animationSpeed` ride the
    /// `FlyToLocation` tail.
    Blink {
        angle: i32,
        range: i32,
        fly_type: crate::enums::FlyType,
        timing: FlyTiming,
    },
    /// `handlers/skill/effects/Synergy.java` — a ticking dance/song effect:
    /// with every `required_slots` abnormal on the caster and at least
    /// `min_slot` of `optional_slots`, `party_buff_skill_id` at
    /// `min(count − 1, skill_level_scale_to)` is trigger-cast — unless the
    /// caster already holds that buff's abnormal at another level, which is
    /// then only removed. Fewer than `min_slot` removes it.
    Synergy {
        required_slots: Vec<String>,
        optional_slots: Vec<String>,
        party_buff_skill_id: i32,
        skill_level_scale_to: i32,
        min_slot: i32,
        ticks: i32,
    },
    /// `handlers/effecthandlers/CallSkillOnActionTime.java` — the pulse of an
    /// aura toggle (`operateType AU`). Every `ticks` it trigger-casts
    /// `skill_id` at each creature within that skill's `affectRange` of the
    /// effector; while it is up the bearer is immune to the pulsed skill's own
    /// abnormal type (`game_loop::skills::effects::triggers`).
    /// `skill_sub_level` is the pulse's enchant route: an enchanted aura
    /// (Paladin's Aura 10108 and its three kin) pulses the matching enchanted
    /// pulse, `{1000 + subIndex}`.
    CallSkillOnActionTime {
        skill_id: i32,
        skill_level: i32,
        skill_sub_level: i32,
        ticks: i32,
    },
    /// `handlers/effecthandlers/Relax.java` — the Relax toggle (skill **226**,
    /// learnable at level 5 by Human and Orc Fighters, so this is early-game
    /// content rather than a curiosity).
    ///
    /// Sits the caster down on start, then drains `power` MP per tick while
    /// they stay seated. Java stops it — via the toggle-cancelling `false`
    /// return — on three conditions the plain MP-upkeep effects do not have:
    /// the holder stood up, their HP came back to full (with its own message),
    /// or the drain exceeds current MP.
    Relax {
        power: f64,
        ticks: i32,
    },
    /// `handlers/effecthandlers/ChameleonRest.java` — Chameleon Rest (296),
    /// which is [`SkillEffect::Relax`] with two differences that matter.
    ///
    /// It carries `SILENT_MOVE` **as well as** `RELAXING`, so resting under it
    /// also hides you from a monster's pre-emptive aggro (that is the whole
    /// point of the skill, per its own description). And it has *no* HP-full
    /// stop: Relax retires itself once there is nothing left to heal, while
    /// this one keeps running until you stand up or run out of MP — you are
    /// not resting to heal, you are resting to hide.
    ChameleonRest {
        power: f64,
        ticks: i32,
    },
    /// `handlers/effecthandlers/ManaHealOverTime.java` — the mirror of
    /// [`SkillEffect::ManaDamOverTime`]: positive `power` **restores** MP each
    /// tick, clamped to the recoverable ceiling. Force Meditation (441),
    /// Invocation (1430) and Soul Harmony (1480) on this dist.
    ///
    /// Java's guard is asymmetric and worth keeping: a *positive* power stops
    /// early when already at full MP, while a *negative* one (a drain wearing
    /// this handler) stops when the tick would take MP to 0 or below, and
    /// floors at 1 rather than 0 — a drain of this shape can never kill the MP
    /// pool outright.
    ManaHealOverTime {
        power: f64,
        ticks: i32,
    },
    /// `handlers/effecthandlers/RebalanceHP.java` — Balance Life (1043): pool
    /// the HP of every living party member (plus pets and servitors) in range,
    /// take the party's average HP **percentage**, and set everyone to it. It
    /// is a redistribution, not a heal: the total does not change, so it robs
    /// the healthy to save the dying.
    RebalanceHp,
    /// `handlers/skill/effects/RebalanceHPSummon.java` — Servitor Balance
    /// Life (11299): the caster and their servitors in range share one HP
    /// percentage.
    RebalanceHpSummon,
    /// `handlers/skill/effects/SacrificeSummon.java` — Sacrificial Soul
    /// (11152): with a summon as the effected, every servitor of the
    /// effector dies.
    SacrificeSummon,
    /// `handlers/effecthandlers/MpConsumePerLevel.java` — periodic MP drain
    /// for fighter-class toggles (Accuracy 256, Guard Stance 288, Vicious
    /// Stance 312, Parry/Riposte Stance 339/340, War Frenzy 424, Super Haste
    /// 7029, …): every learnable/reachable skill carrying this pairs it with
    /// a real `StatModifier` (e.g. Accuracy's own `+3 ACCUSTOM_COMBAT`), which
    /// already landed via `EFFECT_REGISTRY` — without this effect the toggle
    /// was a free buff with no MP upkeep at all. Ticks and toggle-off-on-
    /// insufficient-MP share `SkillEffect::ManaDamOverTime`'s tick-chain arm
    /// (`handle_dam_over_time_tick`): Java's formula is `power *
    /// getTicksMultiplier()` when the skill has no `abnormalTime` (every
    /// instance in this datapack — all 19 are toggles/`AU` skills with none
    /// set), identical to `ManaDamOverTime`'s. SKIP(G19): Java also has a
    /// level-scaled branch (`((level-1)/7.5) * base * abnormalTime`) for a
    /// skill *with* an `abnormalTime` — all 19 carriers in this datapack
    /// re-verified `abnormalTime`-less on 2026-08-06, so no cast can reach
    /// that branch; split it out of the shared arm if a carrier ever gains
    /// one.
    MpConsumePerLevel {
        power: f64,
        ticks: i32,
    },
    /// `handlers/skill/effects/MagicalDamageRange.java` — the ranged nuke
    /// (Prominence 1230 family): `MagicalAttack`'s exact `calcMagicDam` core
    /// plus a shield term — a successful block adds `shldDef ·
    /// shieldDefPercent / 100` to mDef, a perfect block caps the hit at 1.
    MagicalDamageRange {
        power: f64,
        shield_def_percent: f64,
    },
    /// `handlers/effecthandlers/Restoration.java` — instant single-item
    /// grant. Backs item-use skills wrapping a fixed pack/box reward (e.g.
    /// spiritshot packs): the item's `<skills>` entry casts this, which is
    /// where the actual reward comes from.
    GiveItem {
        item_id: i32,
        item_count: i64,
        item_enchant_level: i32,
    },
    /// `handlers/effecthandlers/RestorationRandom.java` — one weighted
    /// roulette pick among reward groups (each group can grant multiple
    /// items at once). Used by "pick one of N" reward boxes.
    GiveItemRandom {
        groups: Vec<RestorationGroup>,
    },
    /// `handlers/effecthandlers/Escape.java` — the `/unstuck` skills
    /// (2099/2100) and the Scrolls of Escape: teleport the target to the
    /// destination its `escapeType` names.
    ///
    /// Java runs all of these through one `teleToLocation(TeleportWhereType)`
    /// call, so they share `MapRegionManager.getTeleToLocation`'s **fallthrough**
    /// as well: a residence destination the player has no claim on does not
    /// fail the cast, it lands them in town like a plain `TOWN` escape. See
    /// [`EscapeDest`].
    Escape {
        dest: EscapeDest,
    },
    /// `handlers/effecthandlers/DispelAll.java` — `effected.stopAllEffects()`,
    /// i.e. strip *every* abnormal, not the ranked subset `Dispel`/`DispelBySlot`
    /// pick from. Nothing on this dist teaches it; the reachable carrier is
    /// skill 4177 "Cancellation", cast by ~40 raid bosses (Pan Dryad, Verfa,
    /// Chertuba of Great Soul, …) as a `POINT_BLANK`/`NOT_FRIEND` sweep.
    ///
    /// `stopAllEffects` is `stopEffects(b -> !b.getSkill().isIrreplacableBuff())`,
    /// so an `irreplaceableBuff` (Noblesse Blessing, the clan/pledge buffs) does
    /// survive a raid-boss cancel — but nothing else does, at any abnormal
    /// level, which is what makes this far blunter than `DispelBySlot`.
    DispelAll,
    /// `handlers/skill/effects/Disarm.java` — a player's right-hand weapon
    /// comes off for the buff's length and goes back on after; `DISARMED`
    /// keeps them from equipping another.
    Disarm,
    /// `Hide` — the bearer is invisible while it is up (`setInvisible`), and
    /// whoever had them targeted lets go.
    Hide,
    /// `Detection` — strip `HIDE` off an invisible player outside the
    /// caster's party, clan and alliance. Instant.
    Detection,
    /// `handlers/effecthandlers/Grow.java` — an NPC-only pair of hooks:
    /// `onStart` swaps the collision cylinder for the template's `grown` one
    /// and `onExit` puts the normal one back. Nothing else; the visible swell
    /// is the whole mechanic, and it rides buffs whose stat half already
    /// worked (Might 4028, Spirit Ogre 4091, Ultimate Buff 4318/4341,
    /// Berserker Spirit 4585 — the Orc Prefect and Grandis family).
    ///
    /// It is not cosmetic-only: the cylinder feeds every reach test, so a
    /// grown mob really does swing from further out.
    Grow,
    /// `ChangeFace` / `ChangeHairStyle` / `ChangeHairColor` — the appearance
    /// potions (Facelifting, Hair Style Change, Dye), instant and
    /// players-only, each setting one `PlayerAppearance` field and
    /// re-broadcasting `UserInfo`. Three Java classes with the same body, so
    /// one variant names which field it writes.
    ChangeAppearance {
        part: AppearancePart,
        value: i32,
    },
    /// `handlers/effecthandlers/SendSystemMessageToClan.java` — an instant
    /// that broadcasts one `SystemMessageId` to the caster's clan. Clan Gate
    /// (3632) is the only carrier on this dist.
    SendSystemMessageToClan {
        message_id: i16,
    },
    /// `handlers/skill/effects/Recovery.java` — Scroll: Recovery and its
    /// kin: a player's Shilen's Breath drops one level
    /// (`Player.decreaseShilensBreathDebuff`, `death::shilens_breath`).
    Recovery,
    /// `handlers/skill/effects/AttackBehind.java` — Distortion (30512). Its
    /// whole body is the `ATTACK_BEHIND` flag, and the only reader in Java is
    /// a commented-out line in `Formulas`, so the flag does nothing. The
    /// buff's stat half lands as usual.
    AttackBehind,
    /// `handlers/skill/effects/HpCpHealCritical.java` — the
    /// `HPCPHEAL_CRITICAL` flag.
    HpCpHealCritical,
    /// `handlers/skill/effects/ProtectDeathPenalty.java` — the
    /// `PROTECT_DEATH_PENALTY` flag.
    ProtectDeathPenalty,
    /// `handlers/skill/effects/DeleteTopAgro.java` — Mischief (10526): the
    /// attackable stops hating its most-hated and walks back to idle. Gated by
    /// `calcProbability(chance)`, as `DeleteHate`.
    DeleteTopAgro {
        chance: i32,
    },
    /// `handlers/skill/effects/MagicalAbnormalDispelDamage.java` — Mark
    /// Retriever (11271): strips the target's `abnormal_type` debuff and, only
    /// if one was there, hits it with a bare `calcMagicDam`. A carrier with
    /// `amount` throws in Java and is dropped.
    MagicalAbnormalDispelDamage {
        power: f64,
        abnormal_type: String,
    },
    /// `handlers/skill/effects/RemoveEquipPenalty.java` — the Expertise
    /// passive (239). Java's `onStart` sets the expertise grade from `grade`;
    /// the port reads the same grade off the skill's level
    /// (`skills::expertise::expertise_level`), so the effect has nothing to do.
    RemoveEquipPenalty,
    /// `handlers/skill/effects/DetectHiddenObjects.java` — Nornil's Power
    /// (2353) reveals a stealth door. No door on this dist is `stealth`, so
    /// the effect can never find one to reveal.
    DetectHiddenObjects,
    /// `handlers/skill/effects/ChangeFishingMastery.java` — the Fisherman's
    /// Potions. An empty class in Java: the buff and its icon are all there is.
    ChangeFishingMastery,
    /// `handlers/skill/effects/TriggerSkillByDeathBlow.java` — the Empire
    /// Legendary Cloak's augment (28009): a hit that would kill the bearer
    /// (`damage >= currentHp`, a `DoT` tick included) casts `skill_id` from the
    /// bearer. `min_damage`, `skill_level_scale_to` and `trigger_skills` are
    /// unused. A carrier without `skillId` throws in Java and is dropped.
    TriggerSkillByDeathBlow {
        trigger: DamageTrigger,
    },
    /// `handlers/skill/effects/TeleportToPlayer.java` — Belief of the Exalted
    /// (19223): the caster jumps to its selected player.
    TeleportToPlayer,
    /// `handlers/skill/effects/CallTargetParty.java` — Master's Call (23249):
    /// the target's party is pulled to the target.
    CallTargetParty,
    /// `handlers/skill/effects/GiveItemByExp.java` — Nevit's Gold Hourglass
    /// (18797): every `exp` gained while it is up earns one `item_id`.
    GiveItemByExp {
        exp: i64,
        item_id: i32,
    },
    /// `handlers/skill/effects/CreateItem.java` / `CreateCommonItem.java` —
    /// Create Item (172) and Create Common Item (1320). Java's `onStart` sets
    /// the craft level to `value`, which on this dist equals the skill's level
    /// at every level; `crafting` reads that level off the skill book, so the
    /// effects have nothing to do.
    CreateItem {
        recipe_level: i32,
    },
    CreateCommonItem {
        recipe_level: i32,
    },
    /// `handlers/skill/effects/AddTeleportBookmarkSlot.java` — the My
    /// Teleport Book (2587, 2610): `amount` more My Teleport slots.
    AddTeleportBookmarkSlot {
        amount: i32,
    },
    /// `handlers/skill/effects/FlipBlock.java` — Flip Block (5852/5853): a
    /// Block Checker player turns an enemy-coloured block
    /// (`game_loop::events::block_checker`).
    FlipBlock,
    /// `handlers/skill/effects/AddPcCafePoints.java` — PA Points (2841).
    AddPcCafePoints {
        amount: i32,
    },
    /// `handlers/effecthandlers/GiveSp.java` — a flat SP grant.
    ///
    /// Two Java quirks that read like bugs and are kept verbatim: the SP goes
    /// to the **effector**, not the effected (they are the same player for
    /// every carrier on this dist, all `SELF` item skills), and the guard
    /// requires *both* ends to be players with the effected not alike-dead.
    GiveSp {
        sp: i64,
    },
    /// `handlers/effecthandlers/RefuelAirship.java` — `value` more fuel in the
    /// effector's airship.
    RefuelAirship {
        value: i32,
    },
    /// `handlers/effecthandlers/VitalityPointUp.java` — the quiet-less,
    /// rate-free `updateVitalityPoints(value)` on a player, then `UserInfo`.
    VitalityPointUp {
        value: i32,
    },
    /// `handlers/effecthandlers/PkCount.java` — the PK scrolls: a player with
    /// any PK kills moves by `amount` (negative on this dist), floored at 0.
    PkCount {
        amount: i32,
    },
    /// `handlers/effecthandlers/KarmaCount.java` — a player with negative
    /// reputation moves by `amount` (`DIFF`, capped at 0) or is cleared
    /// (`RESET`).
    KarmaCount {
        amount: i32,
        reset: bool,
    },
    /// `handlers/effecthandlers/GiveXp.java` — the XP scrolls. A player below
    /// `level` gets only `xp / 100 · percentage`; the grant is the two-argument
    /// `addExpAndSp(amount, 0)`, credited to the **effector**.
    GiveXp {
        xp: i64,
        level: i32,
        percentage: f64,
    },
    /// `handlers/effecthandlers/ReuseSkillById.java` — an instant on the
    /// caster's own cooldowns: cut `skill_id`'s running reuse by `amount` ms,
    /// or clear it when `amount` is 0.
    ReuseSkillById {
        skill_id: i32,
        amount: i32,
    },
    /// `handlers/effecthandlers/ResetInstanceEntry.java` — for each listed
    /// instance template, `deleteInstanceTime` on the effector and the
    /// `"<name> entry has been reset."` line.
    ResetInstanceEntry {
        instance_ids: Vec<i32>,
    },
    /// `handlers/skill/effects/TeleportToNpc.java` — the effected (or, with
    /// `party`, the effected's whole party) goes to the NPC of `npc_id` that
    /// the caster summoned: a hop within 900, a teleport further off.
    /// Carriers: Power of Sayha (9373) to the T-shirt Portal, Instant Teleport
    /// (11363) to the Instant Portal.
    TeleportToNpc {
        npc_id: i32,
        party: bool,
    },
    /// `handlers/effecthandlers/TeleportToTarget.java` — the caster jumps to a
    /// point 25 units **behind** the target (the target's heading, flipped),
    /// with a `FlyToLocation(DUMMY)` so the client animates the dash.
    ///
    /// Carrier on this dist: skill 4671, the "Teleport" the Splendor mobs
    /// (21524/21531/21539) use to close on a fleeing player.
    TeleportToTarget,
    /// `handlers/skill/effects/EnableCloak.java` — the armor-set passives
    /// (Dynasty, Vesper Noble, Moirai, Vorpal, Elegia, …) open the cloak slot:
    /// `PlayerStat.setCloakSlotStatus(true)` on start, `false` on exit. Read by
    /// the items' `cloakStatus` condition through `can_equip_cloak`.
    EnableCloak,
    /// `handlers/skill/effects/IgnoreDeath.java` — raises
    /// [`IGNORE_DEATH`](super::effect_flag::IGNORE_DEATH) while it lasts.
    IgnoreDeath,
    /// Not Java's: raises
    /// [`BLOCK_LIFE_DRAIN`](super::effect_flag::BLOCK_LIFE_DRAIN) while it lasts.
    BlockLifeDrain,
    /// `handlers/skill/effects/ClassChange.java` — the class panel's Class
    /// Change skills (1566–1569): switch to class slot `index`.
    ClassChange {
        index: i32,
    },
    /// `handlers/skill/effects/TrackLimitedSkill.java` — on the invincibility
    /// buffs: see `game_loop::skills::limits`.
    TrackLimitedSkill,
    /// `handlers/skill/effects/LimitSkill.java` — on the Limit debuffs: see
    /// `game_loop::skills::limits`.
    LimitSkill,
    /// `handlers/skill/effects/AddSkillBySkill.java` — while a player knows
    /// `existing_id` at exactly `existing_level`, the carrier passive gives
    /// it `added_id` at `added_level`, unsaved (see
    /// `game_loop::skills::added`).
    AddSkillBySkill {
        existing_id: i32,
        existing_level: i32,
        added_id: i32,
        added_level: i32,
    },
    /// `handlers/skill/effects/GiveFame.java` — the fame scrolls: the
    /// **effector** gains `fame`, when both sides are players and the
    /// effected is not alike dead.
    GiveFame {
        fame: i32,
    },
    /// `handlers/skill/effects/RecoverVitalityInPeaceZone.java` — the
    /// vitality treats: every `ticks` tick a living player inside a peace zone
    /// gains `amount` vitality points, quietly.
    RecoverVitalityInPeaceZone {
        amount: f64,
        ticks: i32,
    },
    /// `handlers/skill/effects/CrystalGradeModify.java` — the Expertise Rune
    /// passives: `amount` grades added to the player's expertise for the
    /// grade penalty (`Player.setExpertisePenaltyBonus`), 0 again on exit.
    CrystalGradeModify {
        amount: i32,
    },
    /// `handlers/skill/effects/FlyAway.java` — Gust (1672) and the boss
    /// stuns: the effected is thrown to `effector radius + effected radius +
    /// radius` from the effector, along the line through it (so one already
    /// farther out is drawn in), `THROW_UP`, clipped by geodata.
    FlyAway {
        radius: i32,
    },
    /// `handlers/skill/effects/TeleportToSummon.java` — Return (11775): the
    /// caster dashes to 25 units behind the effected player's first servitor.
    /// Nothing when the servitor is `distance` or more away (2D; `-1` = any
    /// range). Salvation's has none of Essence's `summonId` or recall-creature
    /// targets.
    TeleportToSummon {
        max_distance: f64,
    },
    /// `handlers/effecthandlers/SetSkill.java` — grant a skill outright
    /// (`addSkill(skill, true)`, so it persists). The Ancient Book: Divine
    /// Inspiration family (skills 9214-9217 → Divine Inspiration 1405 levels
    /// 1-4) is the only reachable carrier.
    SetSkill {
        skill_id: i32,
        skill_level: i32,
    },
    /// `handlers/effecthandlers/CallPc.java` — drag the effected player to the
    /// effector.
    ///
    /// The handler has two halves and only the **NPC** one is ported. When the
    /// effector is a player it opens a Summon Friend `ConfirmDlg` (item cost,
    /// the store/combat/olympiad refusals, a 30 s answer window); when it is
    /// *not* a player — a monster — an `ENEMY`-targeted cast yanks the victim
    /// to the caster outright: abort their cast, abort their attack, stop their
    /// move, `FlyToLocation(DUMMY)`, `setLocation(effector)`.
    ///
    /// That NPC half is Porta's (20213) signature move: skill 4161 "Summon",
    /// `castRange=600`, `ENEMY`/`SINGLE`, 20 s reuse. Without the effect the
    /// skill still parsed, still bucketed into the AI's long-range list and
    /// still cast on cooldown — two seconds of animation that did nothing, so
    /// Porta read as an ordinary melee mob.
    ///
    /// `item_id`/`item_count` are the Summon Friend toll — Spirit Ore or a
    /// Summoning Crystal — and Java charges them to the **target**, not the
    /// caster. Both are 0 on the monster carriers.
    CallPc {
        item_id: i32,
        item_count: i64,
    },
    /// `handlers/effecthandlers/GiveRecommendation.java` — grant the target
    /// `amount` recommendations received (`rec_have`), capped at 255. Backs the
    /// "recommendation certificate" self-target skills.
    GiveRecommendation {
        amount: i32,
    },
    /// `handlers/effecthandlers/HeadquarterCreate.java` — the "Build
    /// Headquarters" siege skill (247): the caster (an attacker clan leader)
    /// plants an HQ flag (NPC 35062) in the siege zone as a respawn point.
    /// `isAdvanced` distinguishes skill **326 "Build Advanced Headquarters"**
    /// (`autoGet` in the noble tree) from the basic 247. Both plant the same
    /// NPC (35062); the advanced camp takes **half** incoming damage.
    ///
    /// Java's `SiegeFlagStatus.reduceHp` omits an `else` and applies
    /// `value/2` *and* `value`, i.e. 1.5x; the port halves (plan F16).
    CreateHeadquarter {
        advanced: bool,
    },
    /// `handlers/effecthandlers/TakeCastle.java` — the engraving itself:
    /// `castle.engrave(effector.getClan(), effected, side)` hands the castle
    /// the caster stands in to their clan, on `side`, provided `effected` is
    /// one of that castle's Holy Artifacts. This is the only way a castle
    /// changes hands mid-siege.
    TakeCastle {
        side: crate::model::castle::CastleSide,
    },
    /// `handlers/effecthandlers/OpenCommonRecipeBook.java` /
    /// `OpenDwarfRecipeBook.java` — the "Common Craft" (1322) / "Dwarven Craft"
    /// (1321) ability skills: casting one opens the matching recipe window
    /// (`RecipeManager.requestBookOpen`). Refused while the caster runs a
    /// private store. Instant, self-target.
    OpenRecipeBook {
        dwarven: bool,
    },
    /// `handlers/effecthandlers/Spoil.java` — marks a live monster as spoiled
    /// (`Attackable.setSpoilerObjectId`) so its `<spoil>` list rolls into sweep
    /// loot on death. Gated by `calcSuccess` = `Formulas.calcMagicSuccess`, and
    /// wakes the mob's AI (`EVT_ATTACKED`). Instant.
    Spoil,
    /// `handlers/effecthandlers/Sweeper.java` — on a dead, spoiled corpse the
    /// caster owns (or is in the spoiler's looter party), hands out the loot
    /// rolled at death (`takeSweep`), solo or party-distributed. Instant.
    Sweeper,
    /// `handlers/skill/effects/Plunder.java` — Spoil and Sweeper at once on
    /// a live monster, behind `calcMagicSuccess`. Instant.
    Plunder,
    /// `handlers/effecthandlers/ConsumeBody.java` — decays the targeted corpse
    /// immediately (`Npc.endDecayTask`). Paired with `Sweeper` on skill 42 so
    /// the swept body vanishes at once. Instant.
    ConsumeBody,
    /// `handlers/effecthandlers/Sow.java` — the manor sow (skill 2097, cast via
    /// a Seed item). On a live `canBeSown` monster the caller has flagged with
    /// the seed, rolls `calcSuccess` and — on success — marks it seeded and
    /// stashes the crop it will yield on harvest (`Attackable.setSeeded`).
    /// Instant.
    Sow,
    /// `handlers/effecthandlers/Harvesting.java` — the manor harvest (skill
    /// 2098). On a dead, seeded corpse the caster sowed, rolls `calcSuccess` and
    /// hands over the stashed crop (`Attackable.takeHarvest`). Instant.
    Harvesting,
    /// `handlers/effecthandlers/DispelBySlot.java` — instant cleanse. Stops
    /// every active buff/debuff whose originating skill's `<abnormalType>` is in
    /// the dispel set, provided the listed level is negative (dispel all levels)
    /// or `>=` the buff skill's own `abnormalLevel`. Each `(abnormal_type, level)`
    /// pair comes from the `<dispel>` string (`"POISON,3"`), which is per-skill-
    /// level. Backs Cure Poison (1012), Cure Bleeding, etc. Java's special-cased
    /// `AbnormalType.TRANSFORM` branch is omitted — no transforms in scope yet.
    DispelBySlot {
        dispel: Vec<(String, i32)>,
    },
    /// `handlers/effecthandlers/DispelBySlotProbability.java` — the Bane family
    /// (Warrior Bane 1350, Mass Warrior Bane 1344, …): cleanse a set of
    /// abnormal types, but roll `rate`% **per buff** rather than stripping all
    /// of them. Unlike [`SkillEffect::DispelBySlot`] the spec carries no
    /// per-type level, so every level of a listed type is a candidate.
    DispelBySlotProbability {
        dispel: Vec<String>,
        rate: i32,
    },
    /// `handlers/effecthandlers/DispelByCategory.java` — the "Cancel" family
    /// (Cancellation 1056, Touch of Death 342: `BUFF`/`rate=25`/`max=5`;
    /// Cleanse 1409, Purification Field 1425: `DEBUFF`/`rate=100`/`max=10`).
    /// Unlike [`SkillEffect::DispelBySlot`]/[`SkillEffect::
    /// DispelBySlotProbability`] (a fixed abnormal-type list) this strips
    /// *whatever* is up, walking dances then buffs (`BUFF` slot) or debuffs
    /// (`DEBUFF` slot) in reverse cast order, up to `max`, each gated by
    /// `Formulas.calcCancelSuccess` (`BUFF`: `clamp(rate + (casterMagicLvl -
    /// buffMagicLvl)*2 + (buffAbnormalTime/120)*Stat.RESIST_DISPEL_BUFF, 25,
    /// 75)`, skipped entirely — treated as automatic — when `rate>=100`) or a
    /// flat `rate`% roll (`DEBUFF`). This is `Stat::ResistDispelBuff`'s only
    /// consumer, pumped by an earlier slice but unread until now. Java's
    /// `ALL` slot is dead code — no shipped skill uses it — and is a no-op
    /// here too. `isIrreplacableBuff()`/hero/GM/static-skill exclusions
    /// aren't modeled, matching `DispelBySlotProbability`'s own precedent.
    DispelByCategory {
        slot: DispelSlot,
        rate: i32,
        max: i32,
    },
    /// `handlers/skill/effects/StealAbnormal.java` — the
    /// [`SkillEffect::DispelByCategory`] selection, moved onto the caster
    /// rather than removed (Soul Steal, Buff Thief, Soul Snatch).
    StealAbnormal {
        slot: DispelSlot,
        rate: i32,
        max: i32,
    },
    /// `handlers/effecthandlers/ProtectionBlessing.java` — the Newbie Helper's
    /// Blessing of Protection (5182): a chaotic (PK) character 10+ levels above
    /// the target cannot damage or be damaged by them. Carries no stat
    /// modifier, so it lands as an icon-only timed `ActiveBuff` (like a bare
    /// `DamOverTime`) — the `PK_PROTECT` abnormal + 7200 s duration are
    /// honored, and the immunity itself is `pvp::protection_blessing_blocks`,
    /// run from both the attack and bad-cast intention paths (Java
    /// `PlayableAI`).
    ProtectionBlessing,
    /// `handlers/effecthandlers/NoblesseBless.java` — Noblesse Blessing (1323):
    /// the target keeps its buffs through death, losing only this blessing.
    /// Carries no stat modifier; its whole mechanic is the
    /// [`super::effect_flag::NOBLESS_BLESSING`] bit read by `Playable.doDie`, so it
    /// lands as an icon-only timed `ActiveBuff` (kept off the empty-effects
    /// bail by `has_state_flag`).
    NoblesseBless,
    /// `handlers/effecthandlers/DefenceTrait.java` — raises the target's
    /// resistance to a set of `TraitType`s (Mental Shield's HOLD/SLEEP/
    /// DERANGEMENT, Stun Resistance's SHOCK, …) via `mergeDefenceTrait`. The
    /// per-trait resistances are not a single `Stat`, so they live in their own
    /// [`DefenceTraits`](crate::model::components::stats::DefenceTraits) component,
    /// merged on buff start and unmerged on expiry, and are read by
    /// `calc_general_trait_bonus` in the debuff-landing roll.
    DefenceTrait {
        /// `(trait, resistance)` — Java divides the XML percent by 100, so
        /// `<SHOCK>30</SHOCK>` is 0.30. A value **≥ 1.0** is not a 100 %
        /// resistance but an *invulnerability* (Java branches to
        /// `mergeInvulnerableTrait`), which makes the debuff simply never land.
        traits: Vec<(TraitType, f64)>,
    },
    /// `handlers/effecthandlers/VampiricAttack.java` — Vampiric Rage: a chance to
    /// recover a % of melee damage dealt as HP (`ABSORB_DAMAGE_PERCENT` +
    /// `vampiricSum`). The melee HP-absorb path isn't modeled yet, so like
    /// `ProtectionBlessing` this carries no stat modifier and lands as an
    /// icon-only timed `ActiveBuff` (abnormal + duration honored).
    ///
    /// Java `pump`s two values: `ABSORB_DAMAGE_PERCENT += amount/100` and
    /// `vampiricSum += amount · chance`. The pair is what
    /// `VampiricChanceFinalizer` turns into a roll chance, so both ride the
    /// ordinary stat pipeline here (see [`Stat::VampiricSum`]).
    VampiricAttack {
        amount: f64,
        chance: f64,
    },
    /// `handlers/effecthandlers/AttackTrait.java` — the "Detect &lt;Category&gt;
    /// Weakness" family (Insect/Beast/Animal/Dragon/Plant 75/80/87/88/104, Eye
    /// of Hunter/Slayer 359/360): raises the caster's bonus damage against a
    /// set of creature-category `*_WEAKNESS` traits via `mergeAttackTrait`,
    /// the attacker-side counterpart of [`SkillEffect::DefenceTrait`]'s
    /// `mergeDefenceTrait`.
    ///
    /// Merges `amount / 100` onto the caster's [`AttackTraits`](crate::model::components::stats::AttackTraits) table for each
    /// named trait, which `calcWeaknessBonus` / `calcAttackTraitBonus` read
    /// against the *target's* matching `DefenceTrait`.
    ///
    AttackTrait {
        traits: Vec<(TraitType, f64)>,
    },
    /// `handlers/effecthandlers/DamageBlock.java` — one `<effect>` instance
    /// per block kind (a skill carrying both writes two separate elements,
    /// e.g. Celestial Shield 1418's `BLOCK_HP` + `BLOCK_MP`). Carries no stat
    /// modifier; the whole mechanic is the [`super::effect_flag::HP_BLOCK`]/
    /// [`super::effect_flag::MP_BLOCK`] bits, folded into `Skill::effect_flags()`
    /// like `BlockActions`/`Root`/… — so it lands via `has_state_flag`, not
    /// `has_iconless_buff`. `HP_BLOCK` has a real consumer (`game_loop::
    /// combat::is_hp_blocked`, gating `player_receive_damage`/
    /// `npc_receive_damage`); `MP_BLOCK` doesn't, matching Java's own dead
    /// `isMpBlocked()`.
    DamageBlock {
        block_hp: bool,
        block_mp: bool,
    },
    /// `handlers/effecthandlers/MagicMpCost.java` — scales the bearer's
    /// MP-consume rate for **one** `magicType` bucket: `onStart` merges
    /// `amount/100 + 1` into `_mpConsumeStat` with `mul`, `onExit` with `div`,
    /// and `CreatureStat.getMpConsume` multiplies the skill's raw cost by the
    /// bucket for that skill's own `magicType`.
    ///
    /// The bucket is the effect's own `<magicType>` param (defaulting to 0),
    /// **not** the carrying skill's: Arcane Wisdom (336, −30) and Clarity
    /// (1397) discount magic (1), Zealot (420, −50) and Champion Song (364)
    /// discount physical (0), Inner Rhythm (428) discounts dances (3). A
    /// positive amount is a *penalty* — Magical Backfire (1396) triples magic
    /// cost at +200.
    MagicMpCost {
        magic_type: i32,
        amount: f64,
    },
    /// `handlers/effecthandlers/Reuse.java` — the same shape for skill reuse
    /// (`mergeReuseTypeValue` / `CreatureStat.getReuseTime`). Quick Recovery
    /// (164) and Song of Renewal (349) shorten physical cooldowns, Arcane
    /// Agility (338) magical ones; Seal of Suspension (1248) trebles them at
    /// +200. Static-reuse skills bypass it entirely — see [`super::Skill::static_reuse`].
    Reuse {
        magic_type: i32,
        amount: f64,
    },
    /// `handlers/skill/effects/TakeCastleStart.java` — the Imprint skills'
    /// `<startEffects>`: the castle's defenders are told the engraving began.
    TakeCastleStart,
    /// `handlers/skill/effects/TakeFort.java` — Flag Display (3318): the
    /// fortress the caster stands in goes to their clan.
    TakeFort,
    /// `handlers/skill/effects/TakeFortStart.java` — its `<startEffects>`.
    TakeFortStart,
    /// `handlers/skill/effects/SphericBarrier.java` — Spallation (16843,
    /// 30515) and the Legendary Cloak's (28015, 28019): `amount` onto
    /// `SPHERIC_BARRIER_RANGE`, and a damage listener that zeroes any hit from
    /// an attacker farther than `amount` (`DoT` ticks included).
    SphericBarrier {
        amount: f64,
    },
    /// `handlers/effecthandlers/DamageShield.java` — `Stat.REFLECT_DAMAGE_PERCENT`:
    /// reflects `amount`% of received damage back at the attacker. Backs Song of
    /// Vengeance (305). The combat damage-reflect path isn't modeled yet, so this
    /// carries no stat modifier and lands as an icon-only timed `ActiveBuff`
    /// (abnormal + duration honored).
    ///
    /// A plain additive `REFLECT_DAMAGE_PERCENT` grant (Java's handler is an
    /// `AbstractStatEffect` in all but name), read off the **target** by
    /// `Creature.doAttack`.
    DamageShield {
        amount: f64,
    },
    /// `handlers/effecthandlers/Transformation.java` — polymorph the caster
    /// into `transformation_id` (Java `TransformData.getTransform`), backing
    /// the "Transform &lt;Monster&gt;" scroll family (541-558, 617-674: Grail
    /// Apostle, Unicorn, Doom Wraith, …). Self-target, `abnormalType
    /// TRANSFORM`, always `<targetType>SELF</targetType>`. Reuses the
    /// `//transform` admin runtime's state mutation
    /// (`game_loop::admin::transforms::apply_transform_state`) —
    /// display id, collision, granted transform skills, recomputed speed —
    /// but not its broadcast, since the buff-landing path in
    /// `apply_continuous_effects` already sends `UserInfo`/`CharInfo`; only
    /// the transform-specific self packets (`ExUserInfoAbnormalVisualEffect`
    /// carrying the display id + refreshed `SkillList`) are added on top via
    /// `game_loop::admin::transforms::refresh_transform_visuals`.
    /// Reverts on `BuffExpire`/dispel/death like any other timed buff, via
    /// `game_loop::admin::transforms::remove_transform_state`.
    ///
    /// Java's `ConditionPlayerCanTransform` gates the *cast* (refused while
    /// already transformed, sitting, in water, mounted, alike-dead or
    /// cursed-weapon-equipped) — ported at the cast-condition check in
    /// `game_loop::skills::cast` for the already-transformed, in-water and
    /// cursed-weapon-equipped legs (mounted collapses into "already
    /// transformed" on this port, since a horse/bike mount is itself a
    /// transform), the registered-on-event leg (the `TvT` roster) and the
    /// **sitting** leg.
    Transform {
        transformation_id: i32,
    },
}

impl SkillEffect {
    /// The `Heal` powers of an effect list, in order: a fixture that gives
    /// each effect its own power can name exactly which ones loaded.
    ///
    /// # Panics
    ///
    /// When an effect is not a `Heal`.
    #[cfg(any(test, feature = "test-support"))]
    #[must_use]
    pub fn heal_powers_for_test(effects: &[SkillEffect]) -> Vec<f64> {
        effects
            .iter()
            .map(|e| match e {
                SkillEffect::Heal { power } => *power,
                other => panic!("not a Heal: {other:?}"),
            })
            .collect()
    }
}

/// The parameters both damage triggers read (Java declares them twice, field
/// for field).
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct DamageTrigger {
    /// `minAttackerLevel` (1) / `maxAttackerLevel` (`Integer.MAX_VALUE`) — the
    /// window the *attacker's* level must sit in.
    pub min_attacker_level: i32,
    pub max_attacker_level: i32,
    /// The hit must deal at least this much (default 1).
    pub min_damage: i32,
    /// Percent chance (default 100).
    pub chance: i32,
    /// `skillId` / `skillLevel` (default 1) — the skill to cast.
    pub skill_id: i32,
    pub skill_level: i32,
    /// `targetType` (default `SELF`), resolved through Java's target handlers
    /// from the attacker's side (dealt) or the bearer's (received).
    pub target_type: super::target::TargetType,
    /// `attackerType` (default `Creature`).
    pub attacker_type: AttackerType,
    /// `skillLevelScaleTo` (default 0 = off): each fire steps the target's
    /// copy of the skill one level up, to this cap.
    pub skill_level_scale_to: i32,
    /// `triggerSkills` — `"id,level;id,level;…"`, a ladder that replaces
    /// `skillId` when set: a target already under one entry has it silently
    /// removed and gets the next.
    pub trigger_skills: Vec<(i32, i32)>,
}

/// Java `InstanceType`, as `attackerType` and `victimType` use it — `isType`
/// walks the class hierarchy, so each name stands for its whole subtree. The
/// dist names only these four.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, strum::EnumString,
)]
pub enum AttackerType {
    Creature,
    Playable,
    Player,
    Attackable,
}

/// Java `DispelSlotType` (`<effect name="DispelByCategory"><slot>…`) — which
/// pool [`SkillEffect::DispelByCategory`] steals from.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, strum::EnumString,
)]
#[strum(serialize_all = "SCREAMING_SNAKE_CASE")]
pub enum DispelSlot {
    Buff,
    Debuff,
    /// Dead in Java too — no shipped skill's `<slot>` is `ALL`.
    All,
}

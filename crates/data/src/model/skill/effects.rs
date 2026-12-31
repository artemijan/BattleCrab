use crate::model::stats::{Stat, StatModifierType};

use super::ReduceDropKind;
use super::traits::TraitType;

#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct StatModifierEffect {
    pub stat: Stat,
    pub mode: StatModifierType,
    pub amount: f64,
    /// Armor type mask; 0 = no armor condition.
    pub armor_condition: u8,
    /// Equipped weapon type mask; 0 = no weapon condition.
    pub weapon_condition: u32,
    /// `None` always counts. A qualified value goes to its own map (move type
    /// adds, position multiplies), and `mode` is ignored.
    pub qualifier: Option<crate::model::stats::StatQualifier>,
    pub two_handed: bool,
    /// Counts only while the effected creature's HP is at or below this
    /// percent; 0 = always.
    pub hp_percent: i32,
}

impl Default for StatModifierEffect {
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

/// When `max_enchant > 0` the item is created with a random enchant in
/// `min_enchant..=max_enchant`.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct RestorationItem {
    pub item_id: i32,
    pub count: i64,
    pub min_enchant: i32,
    pub max_enchant: i32,
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, strum::EnumString,
)]
#[strum(serialize_all = "SCREAMING_SNAKE_CASE")]
pub enum EscapeDest {
    Town,
    #[strum(serialize = "CLANHALL")]
    ClanHall,
    Castle,
    Fortress,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct RestorationGroup {
    pub chance: f64,
    pub items: Vec<RestorationItem>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum AppearancePart {
    Face,
    HairStyle,
    HairColor,
}

/// Zero unless a `KnockBack` or `PullBack` sets them; the packet always carries
/// them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct FlyTiming {
    pub speed: i32,
    pub delay: i32,
    pub animation_speed: i32,
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, strum::EnumString,
)]
#[strum(serialize_all = "SCREAMING_SNAKE_CASE")]
pub enum VitalModify {
    Diff,
    Set,
    Per,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub enum SkillEffect {
    StatModifier(StatModifierEffect),
    /// With a non-empty `allowed_skills`, even a skill castable while disabled
    /// must be on the list.
    BlockActions {
        allowed_skills: Vec<i32>,
    },
    BlockChat,
    BlockParty,
    BlockAction {
        blocked_actions: Vec<i32>,
    },
    PvpFlag,
    BlockAbnormalSlot {
        slots: Vec<String>,
    },
    Mute,
    PhysicalMute,
    OpenDoor {
        chance: i32,
        is_item: bool,
    },
    /// A level check: within 6 levels (5 above level 77) the chest opens,
    /// otherwise it turns on the caster.
    OpenChest,
    Bluff {
        chance: i32,
    },
    Unsummon {
        chance: i32,
    },
    /// `power * (2 - 2 * curHp / maxHp)` of the caster: nothing at full HP,
    /// double at 0.
    DeathLink {
        power: f64,
    },
    CpHealPercent {
        power: f64,
    },
    CpHeal {
        power: f64,
    },
    /// Heals the caster, not the target. Reads `<power>`, not `<amount>`.
    HpByLevel {
        power: f64,
    },
    /// No effect of its own: the buff's presence is what counts, sparing a
    /// newbie (level 9 or less) the death XP penalty and vitality use.
    Lucky,
    /// Tops the vital up only when the buff lands from a cast, not on login
    /// restore or from a passive.
    MaxVitalHeal {
        stat: Stat,
        per: bool,
        amount: f64,
    },
    Crystallize {
        grade: crate::item_data::kinds::CrystalType,
    },
    /// Lists no levels, and spares irreplaceable buffs.
    DispelBySlotMyself {
        dispel: Vec<String>,
    },
    SkillEvasion {
        magic_type: i32,
        amount: f64,
    },
    /// Despite the name, an offensive skill that breaks the target's cast.
    SkillTurning {
        chance: i32,
        static_chance: bool,
    },
    /// Also locks the target on the caster for the buff's duration.
    TargetMe,
    TargetMeProbability {
        chance: i32,
    },
    BuffBlock,
    PhysicalShieldAngleAll,
    Passive,
    Untargetable,
    DisableTargeting,
    PhysicalDamageMute,
    BlockResurrection,
    BlockEscape,
    /// The next `times` debuffs are resisted outright; -1 when `times` is
    /// absent.
    AbnormalShield {
        times: i32,
    },
    DebuffBlock,
    BlockControl,
    TargetCancel {
        chance: i32,
    },
    ManaHeal {
        power: f64,
    },
    ManaHealByLevel {
        power: f64,
    },
    ManaHealPercent {
        power: f64,
    },

    /// `normal` feeds a pet; a player gets `wyvern` while riding one, else
    /// `ride`.
    Feed {
        normal: i32,
        ride: i32,
        wyvern: i32,
    },

    SummonAgathion {
        npc_id: i32,
    },
    UnsummonAgathion,
    SummonCubic {
        cubic_id: i32,
        cubic_level: i32,
    },
    MpRestore {
        amount: f64,
        percent: bool,
    },
    MagicalDamageMp {
        power: f64,
        critical: bool,
        critical_limit: f64,
    },
    TriggerSkillByDamageDealt {
        trigger: DamageTrigger,
        /// Compared for equality with the hit: `false` fires on non-crits only,
        /// not on any hit.
        is_critical: bool,
        allow_normal_attack: bool,
        allow_skill_attack: bool,
        allow_reflect: bool,
        /// `WeaponType` mask, 0 = all.
        allow_weapons: u32,
    },
    TriggerSkillByDamageReceived {
        trigger: DamageTrigger,
        /// Upper bound on the bearer's HP percent; 100 = no gate.
        hp_percent: i32,
    },
    /// `cast_skill_level` counts only when positive; `skill_level` 0 disables
    /// the trigger.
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
    TriggerSkillBySkillDamage {
        attack_skill_id: i32,
        trigger: DamageTrigger,
    },
    /// The bearer casts on itself; `skill_level` 0 disables it.
    TriggerSkillByKill {
        chance: i32,
        skill_id: i32,
        skill_level: i32,
        victim_type: AttackerType,
    },
    /// The attacker is the one who casts; `skill_level` 0 disables it.
    TriggerSkillByAvoid {
        chance: i32,
        skill_id: i32,
        skill_level: i32,
        target_type: super::target::TargetType,
        skill_level_scale_to: i32,
    },
    /// `targetType` defaults to `TARGET` here, not `SELF` as on the damage
    /// triggers.
    TriggerSkillByMagicType {
        magic_types: Vec<i32>,
        chance: i32,
        skill_id: i32,
        skill_level: i32,
        /// 0 = off; otherwise each fire raises the target's copy one level, up
        /// to this cap.
        skill_level_scale_to: i32,
        target_type: super::target::TargetType,
        /// The target's copy is silently removed first, so each fire restarts
        /// the buff.
        replace: bool,
    },
    /// Only proposes a revive, which the dead player accepts. `power` is the
    /// percent of the XP lost on death that is restored.
    Resurrection {
        power: i32,
        hp_percent: i32,
        mp_percent: i32,
        cp_percent: i32,
    },
    /// `life_time` is in seconds; `<= 0` means no expiry.
    Summon {
        npc_id: i32,
        life_time: i32,
        consume_item_id: i32,
        consume_item_count: i64,
    },
    ServitorShare {
        shares: Vec<(Stat, f64)>,
    },
    UnsummonServitors,
    SummonMulti {
        npc_id: i32,
        life_time: i32,
        consume_item_id: i32,
        consume_item_count: i64,
        summon_points: i32,
    },
    SummonPet,
    BlockMove,
    ReflectSkill {
        magic: bool,
        amount: f64,
    },
    Distrust,
    TransferDamageToPlayer,
    /// One `rand(100)` picks the row with `min <= roll < max`; the transform
    /// comes without its skills and is reverted on exit.
    ChangeBody {
        templates: Vec<(i32, i32, i32)>,
    },
    AirBind,
    Confuse {
        chance: i32,
    },
    RandomizeHate {
        chance: i32,
    },
    SilentMove,
    FakeDeath {
        power: f64,
        ticks: i32,
    },
    /// `ticks` is always 5 (the effect has no params). After the first shove
    /// the victim keeps being pushed along its own heading.
    Fear {
        ticks: i32,
    },
    GetAgro,
    AddHate {
        power: f64,
    },
    DeleteHate {
        chance: i32,
    },
    /// Disengages the target's AI even when other attackers remain on its hate
    /// list.
    DeleteHateOfMe {
        chance: i32,
    },
    Root,
    MagicalDamage {
        power: f64,
        debuff_modifier: f64,
        races: Vec<crate::enums::Race>,
        race_modifier: f64,
    },
    /// `souls` are spent from the caster's charges, not the soul counter.
    MagicalSoulDamage {
        power: f64,
    },
    MagicalDamageByAbnormal {
        power: f64,
    },
    RealDamage {
        power: f64,
        per: bool,
    },
    /// `despawn_ms` 0 means a 30 s lifetime, negative means none.
    SummonTrap {
        npc_id: i32,
        despawn_ms: i32,
    },
    SummonHallucination {
        npc_id: i32,
        npc_count: i32,
        despawn_ms: i32,
    },
    TrapDetect {
        power: i32,
    },
    TrapRemove {
        power: i32,
    },
    /// `despawn_delay` applies only when the template has no `despawn_time`.
    SummonNpc {
        npc_id: i32,
        npc_count: i32,
        despawn_delay: i32,
        single_instance: bool,
        summon_spawn: bool,
    },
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
    PhysicalDamageWeaponBonus {
        power: f64,
        p_def_mod: f64,
        critical_chance: f64,
        ignore_shield_defence: bool,
        weapon_bonus: Vec<(crate::item_data::kinds::WeaponType, f64)>,
    },
    PhysicalDamageSaveHp {
        power: f64,
        critical_chance: f64,
        ignore_shield_defence: bool,
        save_hp: f64,
    },
    PhysicalSoulDamage {
        power: f64,
        critical_chance: f64,
        ignore_shield_defence: bool,
    },
    /// The multiplier `2 - 2 * curHp / maxHp` uses the caster's HP, so it does
    /// nothing at full health. Crit chance defaults to 0 and the shield check
    /// always runs.
    PhysicalDamageHpLink {
        power: f64,
        p_atk_mod: f64,
        p_def_mod: f64,
        critical_chance: f64,
        ignore_shield_defence: bool,
    },
    PolearmSingleTarget,
    Betray,
    /// Applies only when cast by the summon itself or its owner.
    ImmobilePetBuff,
    CallParty,
    ReduceDropPenalty {
        /// Stored as `amount/100 + 1`, so -12 becomes x0.88.
        exp_mul: f64,
        death_penalty_mul: f64,
        kind: ReduceDropKind,
    },
    /// Does nothing while up: it proposes the revive when it is removed, which
    /// is what death does. `power` is the share of lost XP restored.
    ResurrectionSpecial {
        power: i32,
        hp_percent: i32,
        mp_percent: i32,
        cp_percent: i32,
        /// When not empty, the revive is proposed only while the caster is in
        /// an instance of one of these templates. Sorted, unique.
        instance_ids: Vec<i32>,
    },
    /// Granted at night only, by `game_loop::stats::night_stats`;
    /// `stat_modifier_effects` does not emit it.
    NightStatModify {
        stat: Stat,
        amount: f64,
        mode: StatModifierType,
    },
    Teleport {
        x: i32,
        y: i32,
        z: i32,
    },
    /// A raw HP change: no healing stats apply. `PER` is a share of max HP.
    Hp {
        amount: f64,
        percent: bool,
    },
    CallLearnedSkill {
        skill_id: i32,
    },
    CallSkill {
        skill_id: i32,
        /// 0 means the effector's own learned level.
        skill_level: i32,
        /// 0 = off; otherwise raises the effected's copy of the skill one
        /// level, up to this cap.
        skill_level_scale_to: i32,
        chance: i32,
    },
    /// `DIFF` adds `time` seconds to every effect; `DEBUFF` restarts each
    /// debuff at its full duration.
    AbnormalTimeChange {
        slots: Vec<String>,
        time: i32,
        debuff: bool,
    },
    Faceoff,
    Ride {
        npc_id: i32,
    },
    DuelistFury,
    MagicalDamageByAbnormalSlot {
        power: f64,
        abnormals: Vec<String>,
    },
    /// With `SET`, -1 leaves a pool alone. `PER` uses integer `value / 100`, so
    /// anything under 100 adds nothing. Raids and minions are immune.
    ModifyVital {
        mode: VitalModify,
        hp: i32,
        mp: i32,
        cp: i32,
    },
    CallRandomSkill {
        skills: Vec<(i32, i32)>,
    },
    CheapShot,
    HairAccessorySet,
    /// `target_type` and `adjust_level` only gate the cast: the plain `skill`
    /// is cast either way.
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
    BlockSkill {
        magic_types: Vec<i32>,
        skill_ids: Vec<i32>,
    },
    /// Re-enabling the skills on exit also lifts any cooldown they carried.
    DisableSkill {
        skill_ids: Vec<i32>,
    },
    /// A level below 1 means every level; the first entry of a skill id fixes
    /// its level.
    ResistSkill {
        skills: Vec<(i32, i32)>,
    },
    /// Inside `percent_from..=percent_to` the skill is cast on the bearer
    /// (unless already up), outside it is removed.
    TriggerSkillByHpPercent {
        skill: (i32, i32),
        percent_from: i32,
        percent_to: i32,
    },
    SkillTurningOverTime {
        chance: i32,
        static_chance: bool,
        ticks: i32,
    },
    HpCpHeal {
        power: f64,
    },
    TransferHate {
        chance: i32,
    },
    Disarmor {
        slot: i64,
    },
    ConvertItem,
    Compelling,
    BlinkSwap,
    /// `DIFF` soaks up to `damage` in total, `PER` cuts each hit by that
    /// percent; damage-over-time ticks pass through.
    AbsorbDamage {
        damage: f64,
        per: bool,
    },
    /// A killing blow leaves HP unchanged; a pool set to -1 is untouched.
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
    Heal {
        power: f64,
    },
    /// Ignores the recipient's `HealEffect` stats. A negative `power` is
    /// damage.
    HealPercent {
        power: f64,
    },
    /// Capped at `min(max_charges, MAX_MOMENTUM)`, which is 0 without a Force
    /// Mastery passive.
    FocusMomentum {
        amount: i32,
        max_charges: i32,
    },
    FocusMaxMomentum,
    GetMomentum {
        ticks: i32,
    },
    FocusSouls {
        charge: i32,
    },
    SoulEating {
        exp_needed: i64,
    },
    EnergyDamage {
        power: f64,
        critical_chance: f64,
        p_def_mod: f64,
        charge_consume: i32,
        ignore_shield_defence: bool,
    },
    /// `critical_chance` is `None` for `SoulBlow`, which scales with souls
    /// instead of critting.
    Blow {
        power: f64,
        chance_boost: f64,
        critical_chance: Option<f64>,
        backstab: bool,
        abnormals: Vec<String>,
        abnormal_power: f64,
    },
    /// `full_lethal`/`half_lethal` are already 0-100: do not divide by 100.
    /// Raid bosses are immune.
    Lethal {
        full_lethal: f64,
        half_lethal: f64,
    },
    /// The heal is a share of the HP actually drained: what CP absorbs gives
    /// nothing.
    HpDrain {
        power: f64,
        percentage: f64,
    },
    /// `can_kill` false (the default) leaves the target at 1 HP.
    DamOverTime {
        power: f64,
        ticks: i32,
        can_kill: bool,
    },
    /// Each tick is a share of the current HP, not max HP.
    DamOverTimePercent {
        power: f64,
        ticks: i32,
        can_kill: bool,
    },
    MagicalDamageOverTime {
        power: f64,
        ticks: i32,
        can_kill: bool,
    },
    Cp {
        amount: f64,
        percent: bool,
    },
    /// `power` is often negative: toggles use it to drain HP as upkeep.
    HealOverTime {
        power: f64,
        ticks: i32,
    },
    /// Positive `power` removes MP; a toggle switches off when MP runs short.
    ManaDamOverTime {
        power: f64,
        ticks: i32,
    },
    /// Without `knock_down` an instant push; with it, part of a continuous
    /// skill that also blocks the victim's actions and turns them to the
    /// effector.
    KnockBack {
        distance: i32,
        knock_down: bool,
        fly_type: crate::enums::FlyType,
        timing: FlyTiming,
    },
    PullBack {
        fly_type: crate::enums::FlyType,
        timing: FlyTiming,
    },
    /// `angle` is from the effected's heading: 0 = straight back, 180 =
    /// straight ahead.
    Blink {
        angle: i32,
        range: i32,
        fly_type: crate::enums::FlyType,
        timing: FlyTiming,
    },
    /// With every `required_slots` abnormal and at least `min_slot` of
    /// `optional_slots`, casts the party buff at level `min(count - 1, cap)`;
    /// with fewer, removes it.
    Synergy {
        required_slots: Vec<String>,
        optional_slots: Vec<String>,
        party_buff_skill_id: i32,
        skill_level_scale_to: i32,
        min_slot: i32,
        ticks: i32,
    },
    /// While the aura is up the bearer is immune to the pulsed skill's abnormal
    /// type.
    CallSkillOnActionTime {
        skill_id: i32,
        skill_level: i32,
        skill_sub_level: i32,
        ticks: i32,
    },
    Relax {
        power: f64,
        ticks: i32,
    },
    /// Unlike `Relax` it also hides from aggressive monsters and does not stop
    /// at full HP.
    ChameleonRest {
        power: f64,
        ticks: i32,
    },
    /// Positive `power` stops at full MP; negative drains but floors at 1 MP.
    ManaHealOverTime {
        power: f64,
        ticks: i32,
    },
    RebalanceHp,
    RebalanceHpSummon,
    SacrificeSummon,
    /// MP upkeep of toggles. Only skills without `abnormal_time` are handled:
    /// one with it would need a level-scaled formula.
    MpConsumePerLevel {
        power: f64,
        ticks: i32,
    },
    MagicalDamageRange {
        power: f64,
        shield_def_percent: f64,
    },
    GiveItem {
        item_id: i32,
        item_count: i64,
        item_enchant_level: i32,
    },
    GiveItemRandom {
        groups: Vec<RestorationGroup>,
    },
    /// A residence destination the player has no claim on does not fail: it
    /// lands them in town.
    Escape {
        dest: EscapeDest,
    },
    /// Irreplaceable buffs survive; everything else is removed.
    DispelAll,
    Disarm,
    Hide,
    /// Removes `HIDE` only from players outside the caster's party, clan and
    /// alliance.
    Detection,
    /// Swaps the collision cylinder, which every reach test uses: a grown mob
    /// hits from farther out.
    Grow,
    ChangeAppearance {
        part: AppearancePart,
        value: i32,
    },
    SendSystemMessageToClan {
        message_id: i16,
    },
    Recovery,
    AttackBehind,
    HpCpHealCritical,
    ProtectDeathPenalty,
    DeleteTopAgro {
        chance: i32,
    },
    MagicalAbnormalDispelDamage {
        power: f64,
        abnormal_type: String,
    },
    RemoveEquipPenalty,
    DetectHiddenObjects,
    ChangeFishingMastery,
    TriggerSkillByDeathBlow {
        trigger: DamageTrigger,
    },
    TeleportToPlayer,
    CallTargetParty,
    GiveItemByExp {
        exp: i64,
        item_id: i32,
    },
    CreateItem {
        recipe_level: i32,
    },
    CreateCommonItem {
        recipe_level: i32,
    },
    AddTeleportBookmarkSlot {
        amount: i32,
    },
    FlipBlock,
    AddPcCafePoints {
        amount: i32,
    },
    /// The SP goes to the effector, not the effected.
    GiveSp {
        sp: i64,
    },
    RefuelAirship {
        value: i32,
    },
    VitalityPointUp {
        value: i32,
    },
    PkCount {
        amount: i32,
    },
    KarmaCount {
        amount: i32,
        reset: bool,
    },
    /// A player below `level` gets only `percentage` of the XP; it is credited
    /// to the effector.
    GiveXp {
        xp: i64,
        level: i32,
        percentage: f64,
    },
    /// Cuts the running reuse by `amount` ms; 0 clears it.
    ReuseSkillById {
        skill_id: i32,
        amount: i32,
    },
    ResetInstanceEntry {
        instance_ids: Vec<i32>,
    },
    TeleportToNpc {
        npc_id: i32,
        party: bool,
    },
    TeleportToTarget,
    EnableCloak,
    IgnoreDeath,
    BlockLifeDrain,
    ClassChange {
        index: i32,
    },
    TrackLimitedSkill,
    LimitSkill,
    AddSkillBySkill {
        existing_id: i32,
        existing_level: i32,
        added_id: i32,
        added_level: i32,
    },
    GiveFame {
        fame: i32,
    },
    RecoverVitalityInPeaceZone {
        amount: f64,
        ticks: i32,
    },
    CrystalGradeModify {
        amount: i32,
    },
    /// The effected is placed `both collision radii + radius` from the
    /// effector, so one already farther out is pulled in.
    FlyAway {
        radius: i32,
    },
    /// `distance` -1 means any range.
    TeleportToSummon {
        max_distance: f64,
    },
    SetSkill {
        skill_id: i32,
        skill_level: i32,
    },
    /// `item_id`/`item_count` are charged to the target, not the caster.
    CallPc {
        item_id: i32,
        item_count: i64,
    },
    GiveRecommendation {
        amount: i32,
    },
    /// The advanced headquarters takes half damage.
    CreateHeadquarter {
        advanced: bool,
    },
    TakeCastle {
        side: crate::model::castle::CastleSide,
    },
    OpenRecipeBook {
        dwarven: bool,
    },
    Spoil,
    Sweeper,
    Plunder,
    ConsumeBody,
    Sow,
    Harvesting,
    /// Removes a listed abnormal type when its listed level is negative (all
    /// levels) or at least the buff's abnormal level.
    DispelBySlot {
        dispel: Vec<(String, i32)>,
    },
    /// `rate` is rolled per buff; every level of a listed type is a candidate.
    DispelBySlotProbability {
        dispel: Vec<String>,
        rate: i32,
    },
    /// Strips newest first, up to `max`: `BUFF` walks dances then buffs,
    /// `DEBUFF` debuffs. A `rate` of 100 or more skips the buff resist formula.
    DispelByCategory {
        slot: DispelSlot,
        rate: i32,
        max: i32,
    },
    StealAbnormal {
        slot: DispelSlot,
        rate: i32,
        max: i32,
    },
    /// A chaotic character 10+ levels above the bearer can neither damage nor
    /// be damaged by them.
    ProtectionBlessing,
    NoblesseBless,
    DefenceTrait {
        /// `(trait, resistance)` with 30% as 0.30. A value of 1.0 or more is
        /// invulnerability: the debuff never lands.
        traits: Vec<(TraitType, f64)>,
    },
    VampiricAttack {
        amount: f64,
        chance: f64,
    },
    AttackTrait {
        traits: Vec<(TraitType, f64)>,
    },
    DamageBlock {
        block_hp: bool,
        block_mp: bool,
    },
    /// The bucket is this effect's own `magicType`, not the carrying skill's. A
    /// positive amount is a penalty.
    MagicMpCost {
        magic_type: i32,
        amount: f64,
    },
    Reuse {
        magic_type: i32,
        amount: f64,
    },
    TakeCastleStart,
    TakeFort,
    TakeFortStart,
    /// Cancels any hit or debuff from farther than `amount`, damage-over-time
    /// ticks included.
    SphericBarrier {
        amount: f64,
    },
    DamageShield {
        amount: f64,
    },
    Transform {
        transformation_id: i32,
    },
}

impl SkillEffect {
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

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct DamageTrigger {
    pub min_attacker_level: i32,
    pub max_attacker_level: i32,
    pub min_damage: i32,
    pub chance: i32,
    pub skill_id: i32,
    pub skill_level: i32,
    /// Resolved from the attacker's side for damage dealt, from the bearer's
    /// for damage received.
    pub target_type: super::target::TargetType,
    pub attacker_type: AttackerType,
    pub skill_level_scale_to: i32,
    /// When set, replaces `skill_id` as a ladder: a target under one entry
    /// loses it and gets the next.
    pub trigger_skills: Vec<(i32, i32)>,
}

/// Each name stands for its whole class subtree.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, strum::EnumString,
)]
pub enum AttackerType {
    Creature,
    Playable,
    Player,
    Attackable,
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, strum::EnumString,
)]
#[strum(serialize_all = "SCREAMING_SNAKE_CASE")]
pub enum DispelSlot {
    Buff,
    Debuff,
    All,
}

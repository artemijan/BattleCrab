//! `<effect name="…">` → [`SkillEffect`]: one made-up effect per row, for every
//! builder in `skill_data/build/`.

use super::{named_xml, one_skill};
use crate::model::movement::Position;
use crate::model::skill::effect_flag;
use crate::model::skill::effects::{AttackerType, DamageTrigger, SkillEffect, StatModifierEffect};
use crate::model::skill::target::TargetType;
use crate::model::stats::StatModifierType::{Diff, Per};
use crate::model::stats::{Element, MoveType, Stat, StatModifierType, StatQualifier};
use crate::skill_data::{ParsedSkills, SkillGaps, parse::parse_str};

/// (effect name, its params, the `Debug` text of what it builds).
type Row = (&'static str, &'static str, &'static str);

/// The plain stat modifiers an effect builds.
type Stats = &'static [(Stat, StatModifierType, f64)];

fn effect_xml(name: &str, params: &str) -> String {
    named_xml("effect", name, params)
}

/// What one effect builds, and what the parser recorded as dropped.
fn build(name: &str, params: &str) -> (Vec<SkillEffect>, SkillGaps) {
    let mut out = ParsedSkills::default();
    let xml = format!(
        r#"<list><skill id="1" toLevel="1" name="T"><effects>{}</effects></skill></list>"#,
        effect_xml(name, params)
    );
    parse_str(&xml, &mut out);
    let built = out.skills.remove(&(1, 1)).expect("the skill").effects;
    (built, out.gaps.into_inner())
}

/// Compared as `Debug` text because [`SkillEffect`] has no `PartialEq`. Every
/// wrong row is listed, not just the first.
fn check(rows: &[Row]) {
    let mut wrong = String::new();
    for &(name, params, want) in rows {
        let (built, gaps) = build(name, params);
        let got: Vec<String> = built.iter().map(|e| format!("{e:?}")).collect();
        let got = got.join("; ");
        if got != want || !gaps.effects.is_empty() {
            wrong += &format!(
                "\n{name} [{params}]\n   got {got}\n  want {want}\n  gaps {:?}",
                gaps.effects
            );
        }
    }
    assert!(wrong.is_empty(), "{wrong}");
}

#[rustfmt::skip]
const HATE: &[Row] = &[
    ("TargetMe", "", "TargetMe"),
    ("TargetMeProbability", "", "TargetMeProbability { chance: 100 }"),
    ("TargetMeProbability", "chance=30", "TargetMeProbability { chance: 30 }"),
    ("TargetCancel", "", "TargetCancel { chance: 100 }"),
    ("TargetCancel", "chance=60", "TargetCancel { chance: 60 }"),
    ("GetAgro", "", "GetAgro"),
    ("AddHate", "", "AddHate { power: 0.0 }"),
    ("AddHate", "power=500", "AddHate { power: 500.0 }"),
    ("DeleteHate", "", "DeleteHate { chance: 100 }"),
    ("DeleteHate", "chance=80", "DeleteHate { chance: 80 }"),
    ("DeleteTopAgro", "", "DeleteTopAgro { chance: 100 }"),
    ("DeleteHateOfMe", "chance=80", "DeleteHateOfMe { chance: 80 }"),
    ("RandomizeHate", "", "RandomizeHate { chance: 100 }"),
    ("RandomizeHate", "chance=80", "RandomizeHate { chance: 80 }"),
    ("TransferHate", "", "TransferHate { chance: 100 }"),
    ("TransferHate", "chance=70", "TransferHate { chance: 70 }"),
];

#[rustfmt::skip]
const CONTROL: &[Row] = &[
    ("BlockChat", "", "BlockChat"),
    ("BlockParty", "", "BlockParty"),
    ("BlockAction", "blockedActions=-2,10", "BlockAction { blocked_actions: [-2, 10] }"),
    ("BlockActions", "", "BlockActions { allowed_skills: [] }"),
    ("BlockActions", "allowedSkills=10279;10517", "BlockActions { allowed_skills: [10279, 10517] }"),
    ("Root", "", "Root"),
    ("Mute", "", "Mute"),
    ("PhysicalMute", "", "PhysicalMute"),
    ("PhysicalDamageMute", "", "PhysicalDamageMute"),
    ("DebuffBlock", "", "DebuffBlock"),
    ("BuffBlock", "", "BuffBlock"),
    ("Untargetable", "", "Untargetable"),
    ("DisableTargeting", "", "DisableTargeting"),
    ("BlockResurrection", "", "BlockResurrection"),
    ("BlockEscape", "", "BlockEscape"),
    ("AbnormalShield", "", "AbnormalShield { times: -1 }"),
    ("AbnormalShield", "times=3", "AbnormalShield { times: 3 }"),
    ("BlockControl", "", "BlockControl"),
    ("BlockMove", "", "BlockMove"),
    // `Fear.getTicks()` is a literal 5.
    ("Fear", "", "Fear { ticks: 5 }"),
    ("Confuse", "", "Confuse { chance: 100 }"),
    ("Confuse", "chance=40", "Confuse { chance: 40 }"),
    ("Distrust", "", "Distrust"),
    // The numbered ids stop at the first missing one.
    ("ResistSkill", "skillId1=7 skillLevel1=2 skillId2=8 skillId4=9", "ResistSkill { skills: [(7, 2), (8, 0)] }"),
    ("TriggerSkillByHpPercent", "skillId=9", "TriggerSkillByHpPercent { skill: (9, 1), percent_from: 0, percent_to: 100 }"),
    ("TriggerSkillByHpPercent", "skillId=9 skillLevel=3 percentFrom=10 percentTo=30", "TriggerSkillByHpPercent { skill: (9, 3), percent_from: 10, percent_to: 30 }"),
    ("BlockSkill", "magicTypes=0;1", "BlockSkill { magic_types: [0, 1], skill_ids: [] }"),
    ("BlockSkill", "skillIds=5;6", "BlockSkill { magic_types: [], skill_ids: [5, 6] }"),
    ("DisableSkill", "disable=5;6", "DisableSkill { skill_ids: [5, 6] }"),
    // SLOT_CHEST (0x400) by default, SLOT_R_HAND (0x80).
    ("Disarmor", "", "Disarmor { slot: 1024 }"),
    ("Disarmor", "slot=rhand", "Disarmor { slot: 128 }"),
    ("Compelling", "", "Compelling"),
    ("BlinkSwap", "", "BlinkSwap"),
    ("ConvertItem", "", "ConvertItem"),
    ("CallRandomSkill", "skills=5,1;6,2;", "CallRandomSkill { skills: [(5, 1), (6, 2)] }"),
    ("ReplaceSkillBySkill", "existingSkillId=5 replacementSkillId=6", "ReplaceSkillBySkill { existing_id: 5, existing_level: -1, replacement_id: 6, replacement_level: -1 }"),
    ("ReplaceSkillBySkill", "existingSkillId=5 existingSkillLevel=2 replacementSkillId=6 replacementSkillLevel=3", "ReplaceSkillBySkill { existing_id: 5, existing_level: 2, replacement_id: 6, replacement_level: 3 }"),
    ("AirBind", "", "AirBind"),
    ("Betray", "", "Betray"),
    ("FakeDeath", "power=5 ticks=3", "FakeDeath { power: 5.0, ticks: 3 }"),
    ("SilentMove", "", "SilentMove"),
    ("KnockBack", "", "KnockBack { distance: 50, knock_down: false, fly_type: PushHorizontal, timing: FlyTiming { speed: 0, delay: 0, animation_speed: 0 } }"),
    ("KnockBack", "distance=100 speed=400 delay=600 animationSpeed=7 knockDown=true", "KnockBack { distance: 100, knock_down: true, fly_type: PushDownHorizontal, timing: FlyTiming { speed: 400, delay: 600, animation_speed: 7 } }"),
    ("KnockBack", "knockDown=true type=THROW_UP", "KnockBack { distance: 50, knock_down: true, fly_type: ThrowUp, timing: FlyTiming { speed: 0, delay: 0, animation_speed: 0 } }"),
    // `delay` follows `speed` unless it is given.
    ("PullBack", "speed=600", "PullBack { fly_type: WarpForward, timing: FlyTiming { speed: 600, delay: 600, animation_speed: 0 } }"),
    ("PullBack", "speed=600 delay=200 type=THROW_HORIZONTAL", "PullBack { fly_type: ThrowHorizontal, timing: FlyTiming { speed: 600, delay: 200, animation_speed: 0 } }"),
    ("Blink", "angle=180 range=600", "Blink { angle: 180, range: 600, fly_type: Dummy, timing: FlyTiming { speed: 0, delay: 0, animation_speed: 0 } }"),
    ("Blink", "range=600 flyType=WARP_BACK speed=1 delay=2 animationSpeed=3", "Blink { angle: 0, range: 600, fly_type: WarpBack, timing: FlyTiming { speed: 1, delay: 2, animation_speed: 3 } }"),
    ("Hide", "", "Hide"),
    ("Detection", "", "Detection"),
    ("Bluff", "", "Bluff { chance: 100 }"),
    ("BlockAbnormalSlot", "slot=STUN;SLEEP;", r#"BlockAbnormalSlot { slots: ["STUN", "SLEEP"] }"#),
    ("ChangeBody", r#"<templates><item templateId="302" minChance="0" maxChance="50"/><item templateId="303" minChance="50" maxChance="100"/></templates>"#, "ChangeBody { templates: [(302, 0, 50), (303, 50, 100)] }"),
    ("Transformation", "transformationId=301", "Transform { transformation_id: 301 }"),
];

#[rustfmt::skip]
const DAMAGE: &[Row] = &[
    ("MagicalDamage", "", "MagicalDamage { power: 0.0, debuff_modifier: 1.0, races: [], race_modifier: 1.0 }"),
    ("MagicalDamage", "power=12 debuffModifier=1.5 races=ORC;ELF raceModifier=2", "MagicalDamage { power: 12.0, debuff_modifier: 1.5, races: [Orc, Elf], race_modifier: 2.0 }"),
    ("MagicalDamageRange", "power=108", "MagicalDamageRange { power: 108.0, shield_def_percent: 0.0 }"),
    ("MagicalDamageRange", "power=108 shieldDefPercent=40", "MagicalDamageRange { power: 108.0, shield_def_percent: 40.0 }"),
    ("MagicalDamageByAbnormal", "power=50", "MagicalDamageByAbnormal { power: 50.0 }"),
    ("MagicalDamageByAbnormalSlot", "power=50 abnormalType=STUN;ROOT", r#"MagicalDamageByAbnormalSlot { power: 50.0, abnormals: ["STUN", "ROOT"] }"#),
    ("RealDamage", "power=50", "RealDamage { power: 50.0, per: false }"),
    ("RealDamage", "power=5 mode=PER", "RealDamage { power: 5.0, per: true }"),
    ("MagicalSoulDamage", "power=50", "MagicalSoulDamage { power: 50.0 }"),
    ("MagicalDamageMp", "power=50", "MagicalDamageMp { power: 50.0, critical: false, critical_limit: 0.0 }"),
    ("MagicalDamageMp", "power=50 critical=true criticalLimit=900", "MagicalDamageMp { power: 50.0, critical: true, critical_limit: 900.0 }"),
    ("HpDrain", "power=18 percentage=40", "HpDrain { power: 18.0, percentage: 40.0 }"),
    // The three blows: only SoulBlow has no critical, only FatalBlow reads the abnormals.
    ("FatalBlow", "power=73 chanceBoost=200", "Blow { power: 73.0, chance_boost: 200.0, critical_chance: Some(0.0), backstab: false, abnormals: [], abnormal_power: 1.0 }"),
    ("FatalBlow", "power=73 criticalChance=5 abnormalType=BLEEDING abnormalPower=1.5", r#"Blow { power: 73.0, chance_boost: 0.0, critical_chance: Some(5.0), backstab: false, abnormals: ["BLEEDING"], abnormal_power: 1.5 }"#),
    ("Backstab", "power=73 chanceBoost=400 criticalChance=5 abnormalType=BLEEDING", "Blow { power: 73.0, chance_boost: 400.0, critical_chance: Some(5.0), backstab: true, abnormals: [], abnormal_power: 0.0 }"),
    ("SoulBlow", "power=73 criticalChance=5", "Blow { power: 73.0, chance_boost: 0.0, critical_chance: None, backstab: false, abnormals: [], abnormal_power: 0.0 }"),
    ("Lethal", "fullLethal=3 halfLethal=7", "Lethal { full_lethal: 3.0, half_lethal: 7.0 }"),
    ("PhysicalDamage", "power=30", "PhysicalDamage { power: 30.0, p_atk_mod: 1.0, p_def_mod: 1.0, critical_chance: 10.0, ignore_shield_defence: false, abnormals: [], abnormal_damage_mod: 1.0, abnormal_power_mod: 1.0, races: [], race_modifier: 1.0 }"),
    ("PhysicalDamage", "power=30 pAtkMod=1.1 pDefMod=0.9 criticalChance=15 ignoreShieldDefence=true abnormalType=STUN damageModifier=1.2 powerModifier=1.3 races=ORC raceModifier=1.4", r#"PhysicalDamage { power: 30.0, p_atk_mod: 1.1, p_def_mod: 0.9, critical_chance: 15.0, ignore_shield_defence: true, abnormals: ["STUN"], abnormal_damage_mod: 1.2, abnormal_power_mod: 1.3, races: [Orc], race_modifier: 1.4 }"#),
    // Its critical chance defaults to 0, unlike PhysicalDamage's 10.
    ("PhysicalDamageHpLink", "power=30", "PhysicalDamageHpLink { power: 30.0, p_atk_mod: 1.0, p_def_mod: 1.0, critical_chance: 0.0, ignore_shield_defence: false }"),
    ("PhysicalDamageSaveHp", "power=30 criticalChance=15 ignoreShieldDefence=true saveHp=25", "PhysicalDamageSaveHp { power: 30.0, critical_chance: 15.0, ignore_shield_defence: true, save_hp: 25.0 }"),
    // A bonus of 1 is no bonus.
    ("PhysicalDamageWeaponBonus", "power=30 BOW=1.5 SWORD=2 POLE=1", "PhysicalDamageWeaponBonus { power: 30.0, p_def_mod: 1.0, critical_chance: 10.0, ignore_shield_defence: false, weapon_bonus: [(Sword, 2.0), (Bow, 1.5)] }"),
    ("PhysicalSoulDamage", "power=30", "PhysicalSoulDamage { power: 30.0, critical_chance: 0.0, ignore_shield_defence: false }"),
    ("EnergyDamage", "power=30", "EnergyDamage { power: 30.0, critical_chance: 10.0, p_def_mod: 1.0, charge_consume: 0, ignore_shield_defence: false }"),
    ("EnergyDamage", "power=30 criticalChance=15 pDefMod=0.7 chargeConsume=2 ignoreShieldDefence=true", "EnergyDamage { power: 30.0, critical_chance: 15.0, p_def_mod: 0.7, charge_consume: 2, ignore_shield_defence: true }"),
    ("DeathLink", "power=30", "DeathLink { power: 30.0 }"),
    ("MagicalAbnormalDispelDamage", "power=30", r#"MagicalAbnormalDispelDamage { power: 30.0, abnormal_type: "NONE" }"#),
    ("MagicalAbnormalDispelDamage", "power=30 abnormalType=MARK_DEBUF_B", r#"MagicalAbnormalDispelDamage { power: 30.0, abnormal_type: "MARK_DEBUF_B" }"#),
];

#[rustfmt::skip]
const DISPEL_AND_GATHERING: &[Row] = &[
    ("DispelBySlot", "dispel=POISON,3;BLEEDING,7", r#"DispelBySlot { dispel: [("POISON", 3), ("BLEEDING", 7)] }"#),
    ("DispelBySlotMyself", "dispel=POISON;BLEEDING", r#"DispelBySlotMyself { dispel: ["POISON", "BLEEDING"] }"#),
    ("DispelBySlotProbability", "dispel=SPEED_UP;PA_UP", r#"DispelBySlotProbability { dispel: ["SPEED_UP", "PA_UP"], rate: 100 }"#),
    ("DispelBySlotProbability", "dispel=SPEED_UP rate=40", r#"DispelBySlotProbability { dispel: ["SPEED_UP"], rate: 40 }"#),
    ("DispelByCategory", "rate=25 max=5", "DispelByCategory { slot: Buff, rate: 25, max: 5 }"),
    ("DispelByCategory", "slot=DEBUFF rate=100 max=10", "DispelByCategory { slot: Debuff, rate: 100, max: 10 }"),
    ("DispelByCategory", "slot=ALL", "DispelByCategory { slot: All, rate: 0, max: 0 }"),
    ("StealAbnormal", "rate=25 max=5", "StealAbnormal { slot: Buff, rate: 25, max: 5 }"),
    ("DispelAll", "", "DispelAll"),
    // Its mode defaults to DEBUFF, not DIFF.
    ("AbnormalTimeChange", "", r#"AbnormalTimeChange { slots: [], time: -1, debuff: true }"#),
    ("AbnormalTimeChange", "slot=STUN;ROOT", r#"AbnormalTimeChange { slots: ["STUN", "ROOT"], time: -1, debuff: true }"#),
    ("AbnormalTimeChange", "slot=STUN time=30 mode=DIFF", r#"AbnormalTimeChange { slots: ["STUN"], time: 30, debuff: false }"#),
    ("Spoil", "", "Spoil"),
    ("Sweeper", "", "Sweeper"),
    ("Plunder", "", "Plunder"),
    ("ConsumeBody", "", "ConsumeBody"),
    ("Sow", "", "Sow"),
    ("Harvesting", "", "Harvesting"),
];

#[rustfmt::skip]
const STATS_OF_THEIR_OWN: &[Row] = &[
    ("VampiricAttack", "amount=6 chance=80", "VampiricAttack { amount: 6.0, chance: 80.0 }"),
    ("SkillEvasion", "amount=20", "SkillEvasion { magic_type: 0, amount: 20.0 }"),
    ("SkillEvasion", "amount=20 magicType=1", "SkillEvasion { magic_type: 1, amount: 20.0 }"),
    ("SkillTurning", "", "SkillTurning { chance: 100, static_chance: false }"),
    ("SkillTurning", "chance=30 staticChance=true", "SkillTurning { chance: 30, static_chance: true }"),
    ("NightStatModify", "stat=ACCURACY_COMBAT amount=3", "NightStatModify { stat: AccuracyCombat, amount: 3.0, mode: Diff }"),
    // `<mode>` is decorative on these two.
    ("MagicMpCost", "amount=-20 mode=PER", "MagicMpCost { magic_type: 0, amount: -20.0 }"),
    ("MagicMpCost", "amount=-30 magicType=1", "MagicMpCost { magic_type: 1, amount: -30.0 }"),
    ("Reuse", "amount=-10 mode=PER magicType=3", "Reuse { magic_type: 3, amount: -10.0 }"),
    ("Reuse", "", "Reuse { magic_type: 0, amount: 0.0 }"),
    ("MpConsumePerLevel", "power=0.2 ticks=5", "MpConsumePerLevel { power: 0.2, ticks: 5 }"),
    ("PhysicalShieldAngleAll", "", "PhysicalShieldAngleAll"),
    ("Lucky", "", "Lucky"),
    ("Crystallize", "grade=D", "Crystallize { grade: D }"),
    ("Crystallize", "grade=R", "Crystallize { grade: R }"),
    ("ReduceDropPenalty", "exp=-50 deathPenalty=-100", "ReduceDropPenalty { exp_mul: 0.5, death_penalty_mul: 0.0, kind: Mob }"),
    ("ReduceDropPenalty", "type=PK", "ReduceDropPenalty { exp_mul: 1.0, death_penalty_mul: 1.0, kind: Pk }"),
    ("ReduceDropPenalty", "deathPenalty=-100 type=RAID", "ReduceDropPenalty { exp_mul: 1.0, death_penalty_mul: 0.0, kind: Raid }"),
    ("FocusMomentum", "", "FocusMomentum { amount: 1, max_charges: 0 }"),
    ("FocusMomentum", "amount=2 maxCharges=8", "FocusMomentum { amount: 2, max_charges: 8 }"),
    ("FocusMaxMomentum", "", "FocusMaxMomentum"),
    ("GetMomentum", "ticks=5", "GetMomentum { ticks: 5 }"),
    ("FocusSouls", "charge=5", "FocusSouls { charge: 5 }"),
    ("ProtectionBlessing", "", "ProtectionBlessing"),
    ("NoblesseBless", "", "NoblesseBless"),
    ("SphericBarrier", "amount=5000", "SphericBarrier { amount: 5000.0 }"),
    ("DamageShield", "amount=20", "DamageShield { amount: 20.0 }"),
    ("DamageBlock", "type=BLOCK_HP", "DamageBlock { block_hp: true, block_mp: false }"),
    ("DamageBlock", "type=BLOCK_MP", "DamageBlock { block_hp: false, block_mp: true }"),
    ("ReflectSkill", "amount=30", "ReflectSkill { magic: false, amount: 30.0 }"),
    ("ReflectSkill", "amount=30 type=PHYSICAL", "ReflectSkill { magic: false, amount: 30.0 }"),
    ("ReflectSkill", "amount=30 type=MAGIC", "ReflectSkill { magic: true, amount: 30.0 }"),
    ("PolearmSingleTarget", "", "PolearmSingleTarget"),
    ("Passive", "", "Passive"),
    ("ServitorShare", "MAX_HP=10 PHYSICAL_ATTACK=50", "ServitorShare { shares: [(PhysicalAttack, 0.5), (MaxHp, 0.1)] }"),
];

#[rustfmt::skip]
const SUMMONING: &[Row] = &[
    ("SummonTrap", "npcId=13000 despawnTime=60000", "SummonTrap { npc_id: 13000, despawn_ms: 60000 }"),
    ("TrapDetect", "power=5", "TrapDetect { power: 5 }"),
    ("TrapRemove", "power=5", "TrapRemove { power: 5 }"),
    ("SummonHallucination", "npcId=13000", "SummonHallucination { npc_id: 13000, npc_count: 1, despawn_ms: 20000 }"),
    ("SummonHallucination", "npcId=13000 npcCount=3 despawnDelay=30000", "SummonHallucination { npc_id: 13000, npc_count: 3, despawn_ms: 30000 }"),
    ("SummonNpc", "npcId=13000", "SummonNpc { npc_id: 13000, npc_count: 1, despawn_delay: 0, single_instance: false, summon_spawn: false }"),
    ("SummonNpc", "npcId=13000 npcCount=2 despawnDelay=15000 singleInstance=true isSummonSpawn=true", "SummonNpc { npc_id: 13000, npc_count: 2, despawn_delay: 15000, single_instance: true, summon_spawn: true }"),
    ("Summon", "npcId=14000", "Summon { npc_id: 14000, life_time: 3600, consume_item_id: 0, consume_item_count: 1 }"),
    ("Summon", "npcId=14000 lifeTime=1200 consumeItemId=1459 consumeItemCount=3", "Summon { npc_id: 14000, life_time: 1200, consume_item_id: 1459, consume_item_count: 3 }"),
    ("SummonMulti", "npcId=14000 summonPoints=2", "SummonMulti { npc_id: 14000, life_time: 3600, consume_item_id: 0, consume_item_count: 1, summon_points: 2 }"),
    ("SummonPet", "", "SummonPet"),
    ("UnsummonServitors", "", "UnsummonServitors"),
    ("Faceoff", "", "Faceoff"),
    ("DuelistFury", "", "DuelistFury"),
    // An unset vital is -1 ("leave it") under SET and 0 otherwise.
    ("ModifyVital", "type=SET hp=1", "ModifyVital { mode: Set, hp: 1, mp: -1, cp: -1 }"),
    ("ModifyVital", "type=PER cp=50", "ModifyVital { mode: Per, hp: 0, mp: 0, cp: 50 }"),
    ("ModifyVital", "type=DIFF mp=-100", "ModifyVital { mode: Diff, hp: 0, mp: -100, cp: 0 }"),
    ("CheapShot", "", "CheapShot"),
    ("HairAccessorySet", "", "HairAccessorySet"),
    ("Disarm", "", "Disarm"),
    ("SummonAgathion", "npcId=1501", "SummonAgathion { npc_id: 1501 }"),
    ("UnsummonAgathion", "", "UnsummonAgathion"),
    ("Ride", "npcId=12621", "Ride { npc_id: 12621 }"),
    ("SummonCubic", "", "SummonCubic { cubic_id: -1, cubic_level: 0 }"),
    ("SummonCubic", "cubicId=3 cubicLvl=8", "SummonCubic { cubic_id: 3, cubic_level: 8 }"),
    // A negative chance is "always".
    ("Unsummon", "", "Unsummon { chance: -1 }"),
    ("Unsummon", "chance=80", "Unsummon { chance: 80 }"),
    ("CallPc", "", "CallPc { item_id: 0, item_count: 0 }"),
    ("CallPc", "itemId=8615 itemCount=1", "CallPc { item_id: 8615, item_count: 1 }"),
    ("CallParty", "", "CallParty"),
    ("ImmobilePetBuff", "", "ImmobilePetBuff"),
    ("Grow", "", "Grow"),
];

#[rustfmt::skip]
const SUPPORT: &[Row] = &[
    ("Heal", "power=67", "Heal { power: 67.0 }"),
    ("HealPercent", "power=30", "HealPercent { power: 30.0 }"),
    ("HpCpHeal", "power=67", "HpCpHeal { power: 67.0 }"),
    ("Cp", "amount=1000", "Cp { amount: 1000.0, percent: false }"),
    ("Cp", "amount=-90 mode=PER", "Cp { amount: -90.0, percent: true }"),
    ("CpHeal", "power=50", "CpHeal { power: 50.0 }"),
    ("CpHealPercent", "power=100", "CpHealPercent { power: 100.0 }"),
    ("HpByLevel", "power=50", "HpByLevel { power: 50.0 }"),
    ("Hp", "amount=-10", "Hp { amount: -10.0, percent: false }"),
    ("Hp", "amount=-10 mode=PER", "Hp { amount: -10.0, percent: true }"),
    ("Mp", "amount=10", "MpRestore { amount: 10.0, percent: false }"),
    ("Mp", "amount=10 mode=PER", "MpRestore { amount: 10.0, percent: true }"),
    ("ManaHeal", "power=50", "ManaHeal { power: 50.0 }"),
    ("ManaHealByLevel", "power=50", "ManaHealByLevel { power: 50.0 }"),
    ("ManaHealPercent", "power=50", "ManaHealPercent { power: 50.0 }"),
    ("RebalanceHP", "", "RebalanceHp"),
    ("RebalanceHPSummon", "", "RebalanceHpSummon"),
    ("SacrificeSummon", "", "SacrificeSummon"),
    ("Recovery", "", "Recovery"),
    ("AttackBehind", "", "AttackBehind"),
    ("TeleportToPlayer", "", "TeleportToPlayer"),
    ("CallTargetParty", "", "CallTargetParty"),
    ("GiveItemByExp", "exp=1000000 itemId=57", "GiveItemByExp { exp: 1000000, item_id: 57 }"),
    ("CreateItem", "value=5", "CreateItem { recipe_level: 5 }"),
    ("CreateCommonItem", "value=5", "CreateCommonItem { recipe_level: 5 }"),
    ("HpCpHealCritical", "", "HpCpHealCritical"),
    ("ProtectDeathPenalty", "", "ProtectDeathPenalty"),
    ("RemoveEquipPenalty", "", "RemoveEquipPenalty"),
    ("DetectHiddenObjects", "", "DetectHiddenObjects"),
    ("ChangeFishingMastery", "", "ChangeFishingMastery"),
    ("AddTeleportBookmarkSlot", "amount=3", "AddTeleportBookmarkSlot { amount: 3 }"),
    ("FlipBlock", "", "FlipBlock"),
    ("AddPcCafePoints", "amount=700", "AddPcCafePoints { amount: 700 }"),
    ("Feed", "normal=10 ride=20 wyvern=30", "Feed { normal: 10, ride: 20, wyvern: 30 }"),
    ("Resurrection", "power=70", "Resurrection { power: 70, hp_percent: 0, mp_percent: 0, cp_percent: 0 }"),
    ("Resurrection", "power=70 hpPercent=10 mpPercent=20 cpPercent=30", "Resurrection { power: 70, hp_percent: 10, mp_percent: 20, cp_percent: 30 }"),
    ("ResurrectionSpecial", "power=70 hpPercent=10", "ResurrectionSpecial { power: 70, hp_percent: 10, mp_percent: 0, cp_percent: 0, instance_ids: [] }"),
    // Java keeps the instance ids in a set.
    ("ResurrectionSpecial", "instanceId=207;205;207", "ResurrectionSpecial { power: 0, hp_percent: 0, mp_percent: 0, cp_percent: 0, instance_ids: [205, 207] }"),
    ("Restoration", "itemId=57 itemCount=5000", "GiveItem { item_id: 57, item_count: 5000, item_enchant_level: 0 }"),
    // The "+N … Pack" shape, with the params one level down.
    ("Restoration", "<items><itemId>6660</itemId><itemCount>1</itemCount><itemEnchantmentLevel>10</itemEnchantmentLevel></items>", "GiveItem { item_id: 6660, item_count: 1, item_enchant_level: 10 }"),
    ("RestorationRandom", r#"<items><item chance="30"><item id="17" count="700"/><item id="18" count="1" minEnchant="3" maxEnchant="5"/></item><item chance="2.5"><item id="19" count="2"/></item></items>"#, "GiveItemRandom { groups: [RestorationGroup { chance: 30.0, items: [RestorationItem { item_id: 17, count: 700, min_enchant: 0, max_enchant: 0 }, RestorationItem { item_id: 18, count: 1, min_enchant: 3, max_enchant: 5 }] }, RestorationGroup { chance: 2.5, items: [RestorationItem { item_id: 19, count: 2, min_enchant: 0, max_enchant: 0 }] }] }"),
    ("AbsorbDamage", "damage=500", "AbsorbDamage { damage: 500.0, per: false }"),
    ("AbsorbDamage", "damage=50 mode=PER", "AbsorbDamage { damage: 50.0, per: true }"),
    ("CheatDeath", "", "CheatDeath { hp: -1, mp: -1, cp: -1, hp_percent: -1, mp_percent: -1, cp_percent: -1, removed: true, trigger_skills: [] }"),
    // A triggered skill without a level is level 1.
    ("CheatDeath", "hp=1 mpPercent=50 removed=false triggerSkill=5;6,2", "CheatDeath { hp: 1, mp: -1, cp: -1, hp_percent: -1, mp_percent: 50, cp_percent: -1, removed: false, trigger_skills: [(5, 1), (6, 2)] }"),
];

#[rustfmt::skip]
const OVER_TIME_AND_TRAITS: &[Row] = &[
    ("SkillTurningOverTime", "ticks=5", "SkillTurningOverTime { chance: 100, static_chance: false, ticks: 5 }"),
    ("SkillTurningOverTime", "ticks=5 chance=30 staticChance=true", "SkillTurningOverTime { chance: 30, static_chance: true, ticks: 5 }"),
    ("DamOverTime", "power=24 ticks=5", "DamOverTime { power: 24.0, ticks: 5, can_kill: false }"),
    ("DamOverTime", "power=24 ticks=5 canKill=true", "DamOverTime { power: 24.0, ticks: 5, can_kill: true }"),
    ("DamOverTimePercent", "power=2 ticks=5", "DamOverTimePercent { power: 2.0, ticks: 5, can_kill: false }"),
    ("MagicalDamageOverTime", "power=24 ticks=5 canKill=true", "MagicalDamageOverTime { power: 24.0, ticks: 5, can_kill: true }"),
    ("ManaDamOverTime", "power=9 ticks=5", "ManaDamOverTime { power: 9.0, ticks: 5 }"),
    ("Synergy", "partyBuffSkillId=9 ticks=5", "Synergy { required_slots: [], optional_slots: [], party_buff_skill_id: 9, skill_level_scale_to: 1, min_slot: 2, ticks: 5 }"),
    ("Synergy", "partyBuffSkillId=9 ticks=5 requiredSlots=A;B optionalSlots=C skillLevelScaleTo=4 minSlot=3", r#"Synergy { required_slots: ["A", "B"], optional_slots: ["C"], party_buff_skill_id: 9, skill_level_scale_to: 4, min_slot: 3, ticks: 5 }"#),
    ("CallSkillOnActionTime", "skillId=9 ticks=7", "CallSkillOnActionTime { skill_id: 9, skill_level: 1, skill_sub_level: 0, ticks: 7 }"),
    // A negative power (an HP upkeep) is kept.
    ("HealOverTime", "power=-12 ticks=2", "HealOverTime { power: -12.0, ticks: 2 }"),
    ("ManaHealOverTime", "power=3 ticks=2", "ManaHealOverTime { power: 3.0, ticks: 2 }"),
    ("Relax", "power=3 ticks=2", "Relax { power: 3.0, ticks: 2 }"),
    ("ChameleonRest", "power=3 ticks=2", "ChameleonRest { power: 3.0, ticks: 2 }"),
    // One trait a row: the params are a hash map. Percent over 100.
    ("DefenceTrait", "SHOCK=15", "DefenceTrait { traits: [(Shock, 0.15)] }"),
    ("AttackTrait", "SLEEP=20", "AttackTrait { traits: [(Sleep, 0.2)] }"),
    ("AttackTrait", "BEAST_WEAKNESS=30", "AttackTrait { traits: [(Weakness(Beast), 0.3)] }"),
];

#[rustfmt::skip]
const UTILITY: &[Row] = &[
    ("Escape", "escapeType=TOWN", "Escape { dest: Town }"),
    ("Escape", "escapeType=CLANHALL", "Escape { dest: ClanHall }"),
    ("Escape", "escapeType=CASTLE", "Escape { dest: Castle }"),
    ("Escape", "escapeType=FORTRESS", "Escape { dest: Fortress }"),
    ("Teleport", "x=-80826 y=149775 z=-3043", "Teleport { x: -80826, y: 149775, z: -3043 }"),
    ("TeleportToTarget", "", "TeleportToTarget"),
    ("EnableCloak", "", "EnableCloak"),
    ("IgnoreDeath", "", "IgnoreDeath"),
    ("BlockLifeDrain", "", "BlockLifeDrain"),
    ("ClassChange", "index=1", "ClassChange { index: 1 }"),
    ("TeleportToNpc", "npcId=30001", "TeleportToNpc { npc_id: 30001, party: false }"),
    ("TeleportToNpc", "npcId=30001 party=true", "TeleportToNpc { npc_id: 30001, party: true }"),
    ("TrackLimitedSkill", "", "TrackLimitedSkill"),
    ("LimitSkill", "", "LimitSkill"),
    ("AddSkillBySkill", "existingSkillId=5 existingSkillLevel=1 addedSkillId=6 addedSkillLevel=2", "AddSkillBySkill { existing_id: 5, existing_level: 1, added_id: 6, added_level: 2 }"),
    ("GiveFame", "fame=100", "GiveFame { fame: 100 }"),
    ("RecoverVitalityInPeaceZone", "amount=10", "RecoverVitalityInPeaceZone { amount: 10.0, ticks: 10 }"),
    ("CrystalGradeModify", "amount=1", "CrystalGradeModify { amount: 1 }"),
    ("FlyAway", "radius=600", "FlyAway { radius: 600 }"),
    ("TeleportToSummon", "", "TeleportToSummon { max_distance: -1.0 }"),
    ("TeleportToSummon", "distance=2000", "TeleportToSummon { max_distance: 2000.0 }"),
    ("GiveSp", "sp=5000", "GiveSp { sp: 5000 }"),
    ("PkCount", "amount=-1", "PkCount { amount: -1 }"),
    ("KarmaCount", "amount=-500", "KarmaCount { amount: -500, reset: false }"),
    ("KarmaCount", "mode=RESET", "KarmaCount { amount: 0, reset: true }"),
    ("GiveXp", "xp=1000 level=40 percentage=5", "GiveXp { xp: 1000, level: 40, percentage: 5.0 }"),
    ("ReuseSkillById", "skillId=5 amount=10", "ReuseSkillById { skill_id: 5, amount: 10 }"),
    ("RefuelAirship", "value=600", "RefuelAirship { value: 600 }"),
    ("VitalityPointUp", "value=5000", "VitalityPointUp { value: 5000 }"),
    ("ResetInstanceEntry", "instanceId=9;4;9", "ResetInstanceEntry { instance_ids: [4, 9] }"),
    ("GiveRecommendation", "amount=20", "GiveRecommendation { amount: 20 }"),
    ("SetSkill", "skillId=5", "SetSkill { skill_id: 5, skill_level: 1 }"),
    ("ChangeFace", "value=1", "ChangeAppearance { part: Face, value: 1 }"),
    ("ChangeHairStyle", "value=2", "ChangeAppearance { part: HairStyle, value: 2 }"),
    ("ChangeHairColor", "value=3", "ChangeAppearance { part: HairColor, value: 3 }"),
    ("SendSystemMessageToClan", "id=1924", "SendSystemMessageToClan { message_id: 1924 }"),
    // No chance, no opening; `Boolean.parseBoolean` takes any case.
    ("OpenDoor", "", "OpenDoor { chance: 0, is_item: false }"),
    ("OpenDoor", "chance=60 isItem=TRUE", "OpenDoor { chance: 60, is_item: true }"),
    ("OpenChest", "", "OpenChest"),
    ("OpenCommonRecipeBook", "", "OpenRecipeBook { dwarven: false }"),
    ("OpenDwarfRecipeBook", "", "OpenRecipeBook { dwarven: true }"),
    ("HeadquarterCreate", "", "CreateHeadquarter { advanced: false }"),
    ("HeadquarterCreate", "isAdvanced=true", "CreateHeadquarter { advanced: true }"),
    ("TakeCastleStart", "", "TakeCastleStart"),
    ("TakeFort", "", "TakeFort"),
    ("TakeFortStart", "", "TakeFortStart"),
    ("TakeCastle", "side=DARK", "TakeCastle { side: Dark }"),
    ("Flag", "", "PvpFlag"),
    ("CallLearnedSkill", "skillId=5", "CallLearnedSkill { skill_id: 5 }"),
    ("TriggerSkill", "skillId=5", "TriggerSkill { skill: (5, 1), target_type: Target, adjust_level: false }"),
    ("TriggerSkill", "skillId=5 skillLevel=2 targetType=SELF adjustLevel=true", "TriggerSkill { skill: (5, 2), target_type: Self_, adjust_level: true }"),
    ("CallSkill", "skillId=5", "CallSkill { skill_id: 5, skill_level: 1, skill_level_scale_to: 0, chance: 100 }"),
    ("CallSkill", "skillId=5 skillLevel=0 skillLevelScaleTo=3 chance=30", "CallSkill { skill_id: 5, skill_level: 0, skill_level_scale_to: 3, chance: 30 }"),
];

/// The triggers that carry no [`DamageTrigger`]; those are below.
#[rustfmt::skip]
const TRIGGERS: &[Row] = &[
    // `skillLevel` 0 disables these, unlike the damage triggers' 1.
    ("TriggerSkillByMagicType", "magicTypes=0;1 skillId=9", "TriggerSkillByMagicType { magic_types: [0, 1], chance: 100, skill_id: 9, skill_level: 0, skill_level_scale_to: 0, target_type: Target, replace: true }"),
    ("TriggerSkillByMagicType", "magicTypes=1 chance=5 skillId=9 skillLevel=2 skillLevelScaleTo=4 targetType=SELF replace=false", "TriggerSkillByMagicType { magic_types: [1], chance: 5, skill_id: 9, skill_level: 2, skill_level_scale_to: 4, target_type: Self_, replace: false }"),
    ("TriggerSkillBySkill", "castSkillId=5 skillId=9", "TriggerSkillBySkill { cast_skill_id: 5, cast_skill_level: 0, chance: 100, skill_id: 9, skill_level: 0, skill_level_scale_to: 0, target_type: Target, replace: true }"),
    ("TriggerSkillBySkill", "castSkillId=5 castSkillLevel=2 chance=5 skillId=9 skillLevel=3 skillLevelScaleTo=4 targetType=ENEMY replace=false", "TriggerSkillBySkill { cast_skill_id: 5, cast_skill_level: 2, chance: 5, skill_id: 9, skill_level: 3, skill_level_scale_to: 4, target_type: Enemy, replace: false }"),
    ("TriggerSkillByKill", "skillId=9 skillLevel=1", "TriggerSkillByKill { chance: 100, skill_id: 9, skill_level: 1, victim_type: Creature }"),
    ("TriggerSkillByKill", "chance=5 skillId=9 skillLevel=1 victimType=Player", "TriggerSkillByKill { chance: 5, skill_id: 9, skill_level: 1, victim_type: Player }"),
    ("TriggerSkillByAvoid", "skillId=9 skillLevel=1", "TriggerSkillByAvoid { chance: 100, skill_id: 9, skill_level: 1, target_type: Target, skill_level_scale_to: 0 }"),
    ("TriggerSkillByAvoid", "chance=5 skillId=9 skillLevel=2 targetType=SELF skillLevelScaleTo=4", "TriggerSkillByAvoid { chance: 5, skill_id: 9, skill_level: 2, target_type: Self_, skill_level_scale_to: 4 }"),
];

#[test]
fn hate_and_control_effects_build() {
    check(HATE);
    check(CONTROL);
}

#[test]
fn damage_and_dispel_effects_build() {
    check(DAMAGE);
    check(DISPEL_AND_GATHERING);
}

#[test]
fn summon_support_and_utility_effects_build() {
    check(SUMMONING);
    check(SUPPORT);
    check(UTILITY);
}

#[test]
fn ticking_trigger_and_own_stat_effects_build() {
    check(OVER_TIME_AND_TRAITS);
    check(TRIGGERS);
    check(STATS_OF_THEIR_OWN);
}

/// A body Java's constructor throws on builds nothing. `true`: the name falls
/// through every builder, so the boot report lists it as well.
#[test]
fn an_unusable_effect_body_builds_nothing() {
    #[rustfmt::skip]
    let rows = [
        ("NoSuchEffect", "power=5", true),
        // "should use power instead of amount"
        ("MagicalDamageByAbnormal", "amount=5", true),
        ("MagicalDamageByAbnormalSlot", "amount=5", true),
        ("RealDamage", "amount=5", true),
        ("MagicalAbnormalDispelDamage", "amount=5", true),
        ("PhysicalDamageSaveHp", "amount=5", true),
        ("HpCpHeal", "amount=5", true),
        ("DamOverTimePercent", "power=2 ticks=5 amount=5", false),
        ("MagicalDamageOverTime", "ticks=5 amount=5", false),
        // A mandatory param is missing or unknown.
        ("Escape", "escapeType=MOON", true),
        ("TriggerSkillByDeathBlow", "", true),
        ("ResistSkill", "", false),
        ("BlockSkill", "", false),
        ("DisableSkill", "", false),
        ("Disarmor", "slot=tail", false),
        ("CallRandomSkill", "skills=5", false),
        ("ReplaceSkillBySkill", "existingSkillId=5", false),
        ("BlockAbnormalSlot", "", false),
        ("Transformation", "transformationId=0", false),
        ("DeathLink", "", false),
        ("DispelBySlot", "dispel=POISON", false),
        ("DispelBySlotMyself", "", false),
        ("DispelBySlotProbability", "rate=40", false),
        ("AbnormalTimeChange", "slot=STUN mode=PER", false),
        ("TrapDetect", "", false),
        ("TrapRemove", "", false),
        ("Summon", "lifeTime=1200", false),
        ("SummonMulti", "", false),
        ("ModifyVital", "hp=1", false),
        ("Cp", "", false),
        ("Restoration", "itemId=57", false),
        ("CheatDeath", "triggerSkill=x", false),
        ("SkillTurningOverTime", "chance=30", false),
        ("DamOverTimePercent", "power=2", false),
        ("MagicalDamageOverTime", "power=2", false),
        ("HealOverTime", "power=2 ticks=0", false),
        ("ManaDamOverTime", "ticks=5", false),
        ("Relax", "power=2", false),
        ("Synergy", "partyBuffSkillId=9", false),
        ("CallSkillOnActionTime", "skillId=9", false),
        ("TeleportToNpc", "", false),
        ("FlyAway", "", false),
        ("KarmaCount", "amount=1 mode=PER", false),
        ("GiveRecommendation", "", false),
        ("TakeCastle", "", false),
        ("TriggerSkill", "", false),
        ("TriggerSkill", "skillId=5 targetType=MOON", false),
        ("CallSkill", "", false),
        ("TriggerSkillByKill", "victimType=Moon", false),
        ("TriggerSkillByDamageDealt", "attackerType=Moon", false),
        ("NightStatModify", "stat=MOON amount=3", false),
        ("ServitorShare", "MOON=10", false),
        ("MpConsumePerLevel", "power=2", false),
        ("StatByMoveType", "stat=MOON type=RUNNING value=1", false),
        ("DamageByAttack", "amount=5", false),
        ("StatUp", "stat=STR,MOON amount=1", false),
        ("StatBonusSpeed", "stat=MOON", false),
        // Java's handlers act on one slot each.
        ("ResistAbnormalByCategory", "amount=5 slot=BUFF", false),
        ("ResistDispelByCategory", "amount=5 slot=DEBUFF", false),
    ];
    for (name, params, gap) in rows {
        let (built, gaps) = build(name, params);
        assert!(built.is_empty(), "{name} [{params}] builds {built:?}");
        assert_eq!(gaps.effects.contains_key(name), gap, "{name} [{params}]");
    }
}

/// The effects that are nothing but stat modifiers, and which of them listen to
/// `<mode>`.
#[test]
fn stat_effects_pick_their_stat_and_mode() {
    #[rustfmt::skip]
    let rows: &[(&str, &str, Stats)] = &[
        // One name, one stat: DIFF unless PER is declared, a missing amount is 0.
        ("PhysicalAttack", "amount=10", &[(Stat::PhysicalAttack, Diff, 10.0)]),
        ("PhysicalAttack", "amount=10 mode=PER", &[(Stat::PhysicalAttack, Per, 10.0)]),
        ("PhysicalAttackSpeed", "", &[(Stat::PhysicalAttackSpeed, Diff, 0.0)]),
        ("ReduceCancel", "amount=-18", &[(Stat::AttackCancel, Diff, -18.0)]),
        ("ShieldDefenceRate", "amount=30 mode=PER", &[(Stat::ShieldDefenceRate, Per, 30.0)]),
        ("Accuracy", "amount=-6", &[(Stat::AccuracyCombat, Diff, -6.0)]),
        ("FatalBlowRate", "amount=3 mode=PER", &[(Stat::BlowRate, Per, 3.0)]),
        ("ManaCharge", "amount=9", &[(Stat::ManaCharge, Diff, 9.0)]),
        ("LimitHp", "amount=-30 mode=PER", &[(Stat::MaxRecoverableHp, Per, -30.0)]),
        ("LimitMp", "amount=-30 mode=PER", &[(Stat::MaxRecoverableMp, Per, -30.0)]),
        ("LimitCp", "amount=-30 mode=PER", &[(Stat::MaxRecoverableCp, Per, -30.0)]),
        ("WorldChatPoints", "amount=5", &[(Stat::WorldChatPoints, Diff, 5.0)]),
        ("ReflectMagic", "amount=30", &[(Stat::VengeanceSkillMagicDamage, Diff, 30.0)]),
        ("CounterPhysicalSkill", "amount=30", &[(Stat::VengeanceSkillPhysicalDamage, Diff, 30.0)]),
        ("AddMaxMagicCriticalRate", "amount=3", &[(Stat::AddMaxMagicCriticalRate, Diff, 3.0)]),
        ("DamageShieldResist", "amount=30", &[(Stat::ReflectDamagePercentDefense, Diff, 30.0)]),
        ("EnchantRate", "amount=2", &[(Stat::EnchantRate, Diff, 2.0)]),
        ("AdditionalPotionHp", "amount=50", &[(Stat::AdditionalPotionHp, Diff, 50.0)]),
        ("AdditionalPotionMp", "amount=50", &[(Stat::AdditionalPotionMp, Diff, 50.0)]),
        ("AdditionalPotionCp", "amount=50", &[(Stat::AdditionalPotionCp, Diff, 50.0)]),
        ("Breath", "amount=400 mode=PER", &[(Stat::Breath, Per, 400.0)]),
        ("SafeFallHeight", "amount=60", &[(Stat::Fall, Diff, 60.0)]),
        ("WeightLimit", "amount=50 mode=PER", &[(Stat::WeightLimit, Per, 50.0)]),
        ("WeightPenalty", "amount=3000", &[(Stat::WeightPenalty, Diff, 3000.0)]),
        ("GetDamageLimit", "amount=900", &[(Stat::DamageLimit, Diff, 900.0)]),
        ("SkillPowerAdd", "amount=338", &[(Stat::SkillPowerAdd, Diff, 338.0)]),
        // `AbstractStatPercentEffect`: PER with or without a mode, amount 1 by default.
        ("DragonWeaponDefence", "", &[(Stat::DragonWeaponDefence, Per, 1.0)]),
        ("PvpMagicalSkillDamageBonus", "amount=10", &[(Stat::PvpMagicalSkillDamage, Per, 10.0)]),
        ("AutoAttackDamageBonus", "amount=10 mode=DIFF", &[(Stat::AutoAttackDamageBonus, Per, 10.0)]),
        ("MagicalSuccessResistance", "amount=10", &[(Stat::MagicSuccessRes, Per, 10.0)]),
        ("BonusDropRate", "amount=10", &[(Stat::BonusDropRate, Per, 10.0)]),
        ("BonusDropAmount", "amount=10", &[(Stat::BonusDropAmount, Per, 10.0)]),
        ("BonusDropAdena", "amount=10", &[(Stat::BonusDropAdena, Per, 10.0)]),
        ("BonusSpoilRate", "amount=10", &[(Stat::BonusSpoilRate, Per, 10.0)]),
        ("BonusRaidPoints", "amount=10", &[(Stat::BonusRaidPoints, Per, 10.0)]),
        ("FishingExpSpBonus", "amount=10", &[(Stat::FishingExpSpBonus, Per, 10.0)]),
        ("RearDamage", "amount=10", &[(Stat::RearDamageRate, Per, 10.0)]),
        ("RealDamageResist", "amount=10", &[(Stat::RealDamageResist, Per, 10.0)]),
        ("VitalityExpRate", "amount=10", &[(Stat::VitalityExpRate, Per, 10.0)]),
        ("VampiricDefence", "amount=10", &[(Stat::AbsorbDamageDefence, Per, 10.0)]),
        // PER by their handler too.
        ("ResistAbnormalByCategory", "amount=-50", &[(Stat::ResistAbnormalDebuff, Per, -50.0)]),
        ("ResistDispelByCategory", "amount=-80 slot=BUFF", &[(Stat::ResistDispelBuff, Per, -80.0)]),
        // `AbstractStatAddEffect` and the other `mergeAdd`s: DIFF whatever is declared.
        ("ExpModify", "amount=10 mode=PER", &[(Stat::BonusExp, Diff, 10.0)]),
        ("SpModify", "amount=10 mode=PER", &[(Stat::BonusSp, Diff, 10.0)]),
        ("InstantKillResist", "amount=50 mode=PER", &[(Stat::InstantKillResist, Diff, 50.0)]),
        ("SummonPoints", "amount=2 mode=PER", &[(Stat::MaxSummonPoints, Diff, 2.0)]),
        ("MpShield", "amount=70 mode=PER", &[(Stat::ManaShieldPercent, Diff, 70.0)]),
        ("CraftRate", "amount=5 mode=PER", &[(Stat::CraftRate, Diff, 5.0)]),
        ("CraftingCritical", "amount=5.4 mode=PER", &[(Stat::CraftingCritical, Diff, 5.4)]),
        ("AgathionSlot", "amount=1 mode=PER", &[(Stat::AgathionSlots, Diff, 1.0)]),
        ("JewelSlot", "amount=2 mode=PER", &[(Stat::BroochJewels, Diff, 2.0)]),
        // The slot counters named `slots`.
        ("TalismanSlot", "slots=1", &[(Stat::TalismanSlots, Diff, 1.0)]),
        ("EnlargeAbnormalSlot", "slots=4", &[(Stat::MaxBuffSlots, Diff, 4.0)]),
        // Two stats, picked by mode.
        ("CriticalDamage", "amount=25 mode=PER", &[(Stat::CriticalDamage, Per, 25.0)]),
        ("CriticalDamage", "amount=25", &[(Stat::CriticalDamageAdd, Diff, 25.0)]),
        ("DefenceCriticalRate", "amount=25 mode=PER", &[(Stat::DefenceCriticalRate, Per, 25.0)]),
        ("DefenceCriticalRate", "amount=25", &[(Stat::DefenceCriticalRateAdd, Diff, 25.0)]),
        ("DefenceCriticalDamage", "amount=25 mode=PER", &[(Stat::DefenceCriticalDamage, Per, 25.0)]),
        ("DefenceCriticalDamage", "amount=25", &[(Stat::DefenceCriticalDamageAdd, Diff, 25.0)]),
        ("MagicCriticalDamage", "amount=25 mode=PER", &[(Stat::MagicCriticalDamage, Per, 25.0)]),
        ("MagicCriticalDamage", "amount=25", &[(Stat::MagicCriticalDamageAdd, Diff, 25.0)]),
        ("DefenceMagicCriticalDamage", "amount=25", &[(Stat::DefenceMagicCriticalDamageAdd, Diff, 25.0)]),
        ("DefenceMagicCriticalRate", "amount=25", &[(Stat::DefenceMagicCriticalRateAdd, Diff, 25.0)]),
        ("PhysicalSkillCriticalDamage", "amount=25", &[(Stat::PhysicalSkillCriticalDamageAdd, Diff, 25.0)]),
        ("DefencePhysicalSkillCriticalDamage", "amount=25", &[(Stat::DefencePhysicalSkillCriticalDamageAdd, Diff, 25.0)]),
        ("HealEffect", "amount=30 mode=PER", &[(Stat::HealEffect, Per, 30.0)]),
        ("HealEffect", "amount=30", &[(Stat::HealEffectAdd, Diff, 30.0)]),
        ("PhysicalSkillPower", "amount=10 mode=PER", &[(Stat::PhysicalSkillPower, Per, 10.0)]),
        ("PhysicalSkillPower", "amount=40", &[(Stat::SkillPowerAdd, Diff, 40.0)]),
        ("MagicalSkillPower", "amount=30", &[(Stat::SkillPowerAdd, Diff, 30.0)]),
        // One effect, several modifiers.
        ("Speed", "amount=33", &[(Stat::RunSpeed, Diff, 33.0), (Stat::WalkSpeed, Diff, 33.0), (Stat::SwimRunSpeed, Diff, 33.0), (Stat::SwimWalkSpeed, Diff, 33.0)]),
        ("MpVampiricAttack", "amount=3", &[(Stat::AbsorbManaDamagePercent, Diff, 0.03), (Stat::MpVampiricSum, Diff, 300.0)]),
        ("MpVampiricAttack", "amount=3 chance=30", &[(Stat::AbsorbManaDamagePercent, Diff, 0.03), (Stat::MpVampiricSum, Diff, 90.0)]),
        // The stat is a param.
        ("HitNumber", "amount=5", &[(Stat::AttackCountMax, Diff, 5.0)]),
        ("EnlargeSlot", "amount=6", &[(Stat::InventoryNormal, Diff, 6.0)]),
        ("EnlargeSlot", "amount=6 type=STORAGE_PRIVATE", &[(Stat::StoragePrivate, Diff, 6.0)]),
        ("EnlargeSlot", "amount=6 type=TRADE_BUY", &[(Stat::TradeBuy, Diff, 6.0)]),
        ("EnlargeSlot", "amount=6 type=TRADE_SELL", &[(Stat::TradeSell, Diff, 6.0)]),
        ("EnlargeSlot", "amount=6 type=RECIPE_DWARVEN", &[(Stat::RecipeDwarven, Diff, 6.0)]),
        ("EnlargeSlot", "amount=6 type=RECIPE_COMMON", &[(Stat::RecipeCommon, Diff, 6.0)]),
        ("AttackAttribute", "amount=20", &[(Stat::FirePower, Diff, 20.0)]),
        ("AttackAttribute", "amount=20 attribute=HOLY mode=PER", &[(Stat::HolyPower, Diff, 20.0)]),
        ("DefenceAttribute", "amount=-50 attribute=WATER,WIND", &[(Stat::WaterRes, Diff, -50.0), (Stat::WindRes, Diff, -50.0)]),
        ("DamageByAttack", "amount=5 type=PK", &[(Stat::PvpDamageTaken, Diff, 5.0)]),
        ("DamageByAttack", "amount=5 type=ENEMY_ALL", &[(Stat::PveDamageTaken, Diff, 5.0)]),
        ("DamageByAttack", "amount=5 type=MOB", &[(Stat::PveDamageTakenMonster, Diff, 5.0)]),
        ("DamageByAttack", "amount=5 type=BOSS", &[(Stat::PveDamageTakenRaid, Diff, 5.0)]),
        ("StatUp", "amount=1", &[(Stat::StatStr, Diff, 1.0)]),
        ("StatUp", "amount=1 stat=INT,MEN mode=PER", &[(Stat::StatInt, Diff, 1.0), (Stat::StatMen, Diff, 1.0)]),
        // The amount is Java's `BaseStat.ordinal()`, DEX (2) by default…
        ("StatBonusSkillCritical", "", &[(Stat::StatBonusSkillCritical, Diff, 2.0)]),
        ("StatBonusSkillCritical", "stat=STR", &[(Stat::StatBonusSkillCritical, Diff, 0.0)]),
        ("StatBonusSpeed", "stat=INT", &[(Stat::StatBonusSpeed, Diff, 1.0)]),
        // …but this port's own ordinal here (INT is 3), STR by default.
        ("SkillMastery", "", &[(Stat::SkillMastery, Diff, 0.0)]),
        ("SkillMastery", "stat=INT", &[(Stat::SkillMastery, Diff, 3.0)]),
    ];
    for &(name, params, want) in rows {
        let (built, gaps) = build(name, params);
        assert_eq!(modifiers(&built), plain(want), "{name} [{params}]");
        assert!(gaps.effects.is_empty(), "{name} [{params}]");
    }
}

fn plain(rows: &[(Stat, StatModifierType, f64)]) -> Vec<StatModifierEffect> {
    rows.iter()
        .map(|&(stat, mode, amount)| StatModifierEffect {
            stat,
            mode,
            amount,
            ..Default::default()
        })
        .collect()
}

/// The effects as stat modifiers; anything else among them fails the test.
fn modifiers(effects: &[SkillEffect]) -> Vec<StatModifierEffect> {
    effects
        .iter()
        .map(|e| match e {
            SkillEffect::StatModifier(m) => *m,
            other => panic!("not a stat modifier: {other:?}"),
        })
        .collect()
}

/// What narrows a modifier: the worn armor, the held weapon, the HP left, the
/// way the creature moves, the side it is hit from.
#[test]
fn stat_effects_carry_their_conditions() {
    let one = |stat, mode, amount| StatModifierEffect {
        stat,
        mode,
        amount,
        ..Default::default()
    };
    let positioned = |stat, amount, position| StatModifierEffect {
        qualifier: Some(StatQualifier::Position(position)),
        ..one(stat, Per, amount)
    };
    // `WeaponType::mask_bit`: SWORD 1, BLUNT 2, BOW 8. `ArmorType`: LIGHT 2, HEAVY 4.
    let two_handed = |weapon_condition, stat, mode, amount| StatModifierEffect {
        weapon_condition,
        two_handed: true,
        ..one(stat, mode, amount)
    };
    #[rustfmt::skip]
    let rows = [
        (
            "PhysicalAttackRange",
            "amount=-50 mode=PER weaponType=<item>BOW</item><item>SWORD</item>",
            vec![StatModifierEffect { weapon_condition: 9, ..one(Stat::PhysicalAttackRange, Per, -50.0) }],
        ),
        (
            "DefenceCriticalRate",
            "amount=-30 mode=PER armorType=<item>HEAVY</item><item>LIGHT</item>",
            vec![StatModifierEffect { armor_condition: 6, ..one(Stat::DefenceCriticalRate, Per, -30.0) }],
        ),
        (
            "StatBonusSpeed",
            "stat=STR armorType=<item>HEAVY</item>",
            vec![StatModifierEffect { armor_condition: 4, ..one(Stat::StatBonusSpeed, Diff, 0.0) }],
        ),
        (
            "PhysicalDefence",
            "amount=30 hpPercent=60",
            vec![StatModifierEffect { hp_percent: 60, ..one(Stat::PhysicalDefence, Diff, 30.0) }],
        ),
        (
            "StatByMoveType",
            "stat=REGENERATE_HP_RATE type=RUNNING value=1.9 mode=PER",
            vec![StatModifierEffect {
                qualifier: Some(StatQualifier::MoveType(MoveType::Running)),
                ..one(Stat::RegenerateHpRate, Diff, 1.9)
            }],
        ),
        ("CriticalDamagePosition", "amount=30", vec![positioned(Stat::CriticalDamage, 30.0, Position::Front)]),
        ("CriticalDamagePosition", "amount=30 position=BACK", vec![positioned(Stat::CriticalDamage, 30.0, Position::Back)]),
        ("CriticalRatePositionBonus", "amount=30 position=SIDE", vec![positioned(Stat::CriticalRate, 30.0, Position::Side)]),
        // Each pair only when its amount is not zero.
        (
            "TwoHandedBluntBonus",
            "pAtkAmount=10 pAtkMode=PER mAtkAmount=0 pAccuracyAmount=4",
            vec![two_handed(2, Stat::PhysicalAttack, Per, 10.0), two_handed(2, Stat::AccuracyCombat, Diff, 4.0)],
        ),
        ("TwoHandedBluntBonus", "pAtkAmount=0", vec![]),
        // Critical damage has a stat for each mode.
        (
            "TwoHandedSwordBonus",
            "pAtkSpeedAmount=5 pAtkSpeedMode=PER pCritRateAmount=54.4 pCritDamageAmount=340 mCritDamageAmount=7 mCritDamageMode=PER",
            vec![
                two_handed(1, Stat::PhysicalAttackSpeed, Per, 5.0),
                two_handed(1, Stat::CriticalRate, Diff, 54.4),
                two_handed(1, Stat::CriticalDamageAdd, Diff, 340.0),
                two_handed(1, Stat::MagicCriticalDamage, Per, 7.0),
            ],
        ),
        // One candidate per element; the fold keeps the strongest.
        (
            "AttackAttributeAdd",
            "amount=10",
            Element::ALL
                .into_iter()
                .map(|el| StatModifierEffect {
                    qualifier: Some(StatQualifier::StrongestAttackAttribute(el)),
                    ..one(el.attribute_stat(false), Diff, 10.0)
                })
                .collect(),
        ),
    ];
    for (name, params, want) in rows {
        let (built, _) = build(name, params);
        assert_eq!(modifiers(&built), want, "{name} [{params}]");
    }
}

/// The effects that pump a stat *and* do something else, and the markers
/// [`Skill::stat_modifier_effects`](crate::model::skill::Skill::stat_modifier_effects)
/// turns into stats itself.
#[test]
fn some_effects_pump_a_stat_beside_their_own_work() {
    #[rustfmt::skip]
    let rows: &[(&str, &str, &str, Stats)] = &[
        ("MaxHp", "amount=20", "", &[(Stat::MaxHp, Diff, 20.0)]),
        ("MaxHp", "amount=20 mode=PER heal=true", "MaxVitalHeal { stat: MaxHp, per: true, amount: 20.0 }", &[(Stat::MaxHp, Per, 20.0)]),
        ("MaxCp", "amount=300 heal=true", "MaxVitalHeal { stat: MaxCp, per: false, amount: 300.0 }", &[(Stat::MaxCp, Diff, 300.0)]),
        // `heal` belongs to the three maximums.
        ("HpRegen", "amount=3 heal=true", "", &[(Stat::RegenerateHpRate, Diff, 3.0)]),
        ("SoulEating", "expNeeded=9000 maxSouls=5", "SoulEating { exp_needed: 9000 }", &[(Stat::MaxSouls, Diff, 5.0)]),
        ("SoulEating", "expNeeded=9000", "SoulEating { exp_needed: 9000 }", &[]),
        ("TransferDamageToPlayer", "amount=10", "TransferDamageToPlayer", &[(Stat::TransferDamageToPlayer, Diff, 10.0)]),
        ("VampiricAttack", "amount=6 chance=80", "VampiricAttack { amount: 6.0, chance: 80.0 }", &[(Stat::AbsorbDamagePercent, Diff, 0.06), (Stat::VampiricSum, Diff, 480.0)]),
        ("DamageShield", "amount=20", "DamageShield { amount: 20.0 }", &[(Stat::ReflectDamagePercent, Diff, 20.0)]),
        ("SphericBarrier", "amount=300", "SphericBarrier { amount: 300.0 }", &[(Stat::SphericBarrierRange, Diff, 300.0)]),
        ("ReflectSkill", "amount=30", "ReflectSkill { magic: false, amount: 30.0 }", &[(Stat::ReflectSkillPhysic, Diff, 30.0)]),
        ("ReflectSkill", "amount=30 type=MAGIC", "ReflectSkill { magic: true, amount: 30.0 }", &[(Stat::ReflectSkillMagic, Diff, 30.0)]),
        ("PolearmSingleTarget", "", "PolearmSingleTarget", &[(Stat::PhysicalPolearmTargetSingle, Diff, 1.0)]),
        ("ReduceDropPenalty", "exp=-50 deathPenalty=-100 type=RAID", "ReduceDropPenalty { exp_mul: 0.5, death_penalty_mul: 0.0, kind: Raid }", &[(Stat::ReduceExpLostByRaid, Per, -50.0), (Stat::ReduceDeathPenaltyByRaid, Per, -100.0)]),
        // Night only, so the ordinary fold leaves it out.
        ("NightStatModify", "stat=ACCURACY_COMBAT amount=3", "NightStatModify { stat: AccuracyCombat, amount: 3.0, mode: Diff }", &[]),
    ];
    for &(name, params, marker, stats) in rows {
        let s = one_skill(&format!("<effects>{}</effects>", effect_xml(name, params)));
        let markers: Vec<String> = s
            .effects
            .iter()
            .filter(|e| !matches!(e, SkillEffect::StatModifier(_)))
            .map(|e| format!("{e:?}"))
            .collect();
        assert_eq!(markers.join("; "), marker, "{name} [{params}]");
        assert_eq!(s.stat_modifier_effects(), plain(stats), "{name} [{params}]");
    }
}

/// The four damage triggers read the same `DamageTrigger` half; what differs is
/// the default target and the fields around it.
#[test]
fn damage_triggers_read_their_shared_half() {
    let base = || DamageTrigger {
        min_attacker_level: 1,
        max_attacker_level: i32::MAX,
        min_damage: 1,
        chance: 100,
        skill_id: 9,
        skill_level: 1,
        target_type: TargetType::Self_,
        attacker_type: AttackerType::Creature,
        skill_level_scale_to: 0,
        trigger_skills: Vec::new(),
    };
    const FULL: &str = "skillId=9 skillLevel=2 chance=15 minDamage=50 minAttackerLevel=10 \
        maxAttackerLevel=90 attackerType=Playable targetType=ENEMY skillLevelScaleTo=4 \
        triggerSkills=5,1;6,2";
    let full = || DamageTrigger {
        min_attacker_level: 10,
        max_attacker_level: 90,
        min_damage: 50,
        chance: 15,
        skill_level: 2,
        target_type: TargetType::Enemy,
        attacker_type: AttackerType::Playable,
        skill_level_scale_to: 4,
        trigger_skills: vec![(5, 1), (6, 2)],
        ..base()
    };
    let on_target = || DamageTrigger {
        target_type: TargetType::Target,
        ..base()
    };
    // (name, params, the shared half, the rest as `Debug` text)
    #[rustfmt::skip]
    let rows = [
        ("TriggerSkillByDamageReceived", "skillId=9".to_string(), base(), "hp 100"),
        ("TriggerSkillByDamageReceived", format!("{FULL} hpPercent=30"), full(), "hp 30"),
        ("TriggerSkillByDeathBlow", "skillId=9".to_string(), base(), ""),
        ("TriggerSkillByDeathBlow", FULL.to_string(), full(), ""),
        // Aims at the target by default and reads no `triggerSkills`.
        ("TriggerSkillBySkillDamage", "skillId=9 attackSkillId=5".to_string(), on_target(), "by 5"),
        ("TriggerSkillBySkillDamage", FULL.to_string(), DamageTrigger { trigger_skills: Vec::new(), ..full() }, "by 0"),
        ("TriggerSkillByDamageDealt", "skillId=9".to_string(), base(), "crit false normal true skill false reflect false weapons 0"),
        ("TriggerSkillByDamageDealt", "skillId=9 allowWeapons=ALL".to_string(), base(), "crit false normal true skill false reflect false weapons 0"),
        // SWORD 1 | BOW 8.
        ("TriggerSkillByDamageDealt", format!("{FULL} isCritical=true allowNormalAttack=false allowSkillAttack=true allowReflect=true allowWeapons=SWORD,BOW"), full(), "crit true normal false skill true reflect true weapons 9"),
    ];
    for (name, params, want, rest) in rows {
        let (built, gaps) = build(name, &params);
        let got = match built.as_slice() {
            [
                SkillEffect::TriggerSkillByDamageReceived {
                    trigger,
                    hp_percent,
                },
            ] => (trigger, format!("hp {hp_percent}")),
            [SkillEffect::TriggerSkillByDeathBlow { trigger }] => (trigger, String::new()),
            [
                SkillEffect::TriggerSkillBySkillDamage {
                    attack_skill_id,
                    trigger,
                },
            ] => (trigger, format!("by {attack_skill_id}")),
            [
                SkillEffect::TriggerSkillByDamageDealt {
                    trigger,
                    is_critical,
                    allow_normal_attack,
                    allow_skill_attack,
                    allow_reflect,
                    allow_weapons,
                },
            ] => (
                trigger,
                format!(
                    "crit {is_critical} normal {allow_normal_attack} skill {allow_skill_attack} \
                     reflect {allow_reflect} weapons {allow_weapons}"
                ),
            ),
            other => panic!("{name} [{params}] builds {other:?}"),
        };
        assert_eq!(got, (&want, rest.to_string()), "{name} [{params}]");
        assert!(gaps.effects.is_empty(), "{name}");
    }
}

/// `getEffectFlags()`: the state bits a landed effect holds its bearer in.
#[test]
fn state_effects_set_their_flags() {
    #[rustfmt::skip]
    let rows = [
        ("BlockActions", "", effect_flag::BLOCK_ACTIONS),
        ("KnockBack", "knockDown=true", effect_flag::BLOCK_ACTIONS),
        ("KnockBack", "", 0),
        ("Root", "", effect_flag::ROOTED),
        ("Mute", "", effect_flag::MUTED),
        ("PhysicalMute", "", effect_flag::PHYSICAL_MUTED),
        ("PhysicalDamageMute", "", effect_flag::PSYCHICAL_ATTACK_MUTED),
        ("DebuffBlock", "", effect_flag::DEBUFF_BLOCK),
        ("BuffBlock", "", effect_flag::BUFF_BLOCK),
        ("BlockControl", "", effect_flag::BLOCK_CONTROL),
        ("Fear", "", effect_flag::FEAR),
        ("Confuse", "", effect_flag::CONFUSED),
        ("BlockMove", "", effect_flag::IMMOBILIZED),
        ("ImmobilePetBuff", "", effect_flag::IMMOBILIZED),
        ("Betray", "", effect_flag::BETRAYED),
        ("BlockChat", "", effect_flag::CHAT_BLOCK),
        ("Disarm", "", effect_flag::DISARMED),
        ("Faceoff", "", effect_flag::FACEOFF),
        ("DuelistFury", "", effect_flag::DUELIST_FURY),
        ("IgnoreDeath", "", effect_flag::IGNORE_DEATH),
        ("BlockLifeDrain", "", effect_flag::BLOCK_LIFE_DRAIN),
        ("CheapShot", "", effect_flag::CHEAPSHOT),
        ("HpCpHealCritical", "", effect_flag::HPCPHEAL_CRITICAL),
        ("ProtectDeathPenalty", "", effect_flag::PROTECT_DEATH_PENALTY),
        ("ResurrectionSpecial", "", effect_flag::RESURRECTION_SPECIAL),
        ("SilentMove", "", effect_flag::SILENT_MOVE),
        ("ChameleonRest", "power=3 ticks=2", effect_flag::SILENT_MOVE),
        ("FakeDeath", "", effect_flag::FAKE_DEATH),
        ("NoblesseBless", "", effect_flag::NOBLESS_BLESSING),
        ("PhysicalShieldAngleAll", "", effect_flag::PHYSICAL_SHIELD_ANGLE_ALL),
        ("Passive", "", effect_flag::PASSIVE),
        ("Untargetable", "", effect_flag::UNTARGETABLE),
        ("DisableTargeting", "", effect_flag::TARGETING_DISABLED),
        ("BlockResurrection", "", effect_flag::BLOCK_RESURRECTION),
        ("BlockEscape", "", effect_flag::CANNOT_ESCAPE),
        ("AbnormalShield", "", effect_flag::ABNORMAL_SHIELD),
        ("DamageBlock", "type=BLOCK_HP", effect_flag::HP_BLOCK),
        ("DamageBlock", "type=BLOCK_MP", effect_flag::MP_BLOCK),
        ("Heal", "power=5", 0),
    ];
    for (name, params, flag) in rows {
        let s = one_skill(&format!("<effects>{}</effects>", effect_xml(name, params)));
        assert_eq!(s.effect_flags(), flag, "{name} [{params}]");
    }

    let both = one_skill(
        r#"<effects><effect name="Root" /><effect name="Mute" />
            <effect name="BlockAbnormalSlot"><slot>STUN;SLEEP</slot></effect>
            <effect name="BlockAbnormalSlot"><slot>ROOT</slot></effect></effects>"#,
    );
    assert_eq!(
        both.effect_flags(),
        effect_flag::ROOTED | effect_flag::MUTED,
        "the flags of every effect together"
    );
    assert_eq!(both.blocked_abnormals(), ["STUN", "SLEEP", "ROOT"]);
}

//! `ExUserViewInfoParameter` (0xFE:0x2B0): the character window's detailed
//! stat sheet, which `Player.updateUserInfo` sends after every `UserInfo`.

use crate::data::item_data::kinds::{CrystalType, ItemKind};
use crate::game_loop::helpers::{get_value, stat_value};
use crate::model::ShotType;
use crate::model::inventory::{Inventory, PaperdollSlot};
use crate::model::skill::traits::TraitType;
use crate::model::stats::Stat;
use crate::world::World;

/// Java's parameter count. The packet then writes 196 rows; the client reads
/// what Java sends, so both numbers are kept as written.
pub(crate) const PARAMETER_COUNT: i32 = 185;

/// The rows in Java's order, `None` for an object that is not a player.
///
/// Java's casts are kept: `(int) (getValue(stat, 100) - 100) * 100`
/// truncates before the multiply, and a trait is truncated to a whole number
/// before it is scaled, so a 1.3 attack trait shows as 0.
pub(crate) fn values(world: &World, oid: i32) -> Option<Vec<i32>> {
    use crate::model::components::stats::{
        AttackTraits, CombatStats, DefenceTraits, Speeds, StatModifiers,
    };
    let combat = world.objects.get_component::<CombatStats>(&oid)?;
    world.objects.get_component::<crate::model::Player>(&oid)?;
    let pct = |stat: Stat| (stat_value(world, oid, stat, 100.0) - 100.0) as i32 * 100;
    let val = |stat: Stat| get_value(world, oid, stat).unwrap_or(0.0) as i32;
    let atk = |name: &str| {
        world
            .objects
            .get_component::<AttackTraits>(&oid)
            .and_then(|t| t.values.get(&TraitType::from_xml(name)).copied())
            .unwrap_or(1.0) as i32
    };
    let def = |name: &str| {
        world
            .objects
            .get_component::<DefenceTraits>(&oid)
            .and_then(|t| t.resist.get(&TraitType::from_xml(name)).copied())
            .unwrap_or(0.0) as i32
    };
    let skill_evasion = |magic_type: i32| {
        world
            .objects
            .get_component::<StatModifiers>(&oid)
            .and_then(|m| m.skill_evasion.get(&magic_type).copied())
            .unwrap_or(0.0) as i32
    };
    let reuse = |magic_type: i32| {
        crate::game_loop::skills::effects::reuse_type_value(world, oid, magic_type) as i32
    };
    let mp_consume = |magic_type: i32| {
        crate::game_loop::skills::effects::mp_consume_type_value(world, oid, magic_type) as i32
    };
    let charged = |shot: ShotType| crate::game_loop::combat::charged::is_charged(world, oid, shot);
    // `(int) getActiveRubyJewel().getBonus() * 1000`: the bonus is truncated
    // first, so a fractional jewel bonus adds nothing.
    let soulshot = if charged(ShotType::BlessedSoulshots) || charged(ShotType::Soulshots) {
        10000
            + crate::game_loop::items::active_ruby(world, oid).map_or(0, |j| j.bonus as i32 * 1000)
    } else {
        0
    };
    let spiritshot = if charged(ShotType::BlessedSpiritshots) || charged(ShotType::Spiritshots) {
        30000
            + crate::game_loop::items::active_sapphire(world, oid)
                .map_or(0, |j| j.bonus as i32 * 1000)
    } else {
        0
    };
    // Soulshot/Spiritshot damage from an enchanted weapon: enchant × the
    // grade's factor (S 1.6, A 1.4, B 0.7, C and D 0.4) × 100.
    let enchant_bonus = world
        .objects
        .get_component::<Inventory>(&oid)
        .and_then(|inv| inv.paperdoll_item(PaperdollSlot::RHand))
        .filter(|item| item.enchant_level > 0)
        .and_then(|item| {
            let t = world.data.item_data.get(item.item_id)?;
            (t.kind == ItemKind::Weapon).then_some((item.enchant_level, t.crystal_type))
        })
        .map_or(0, |(enchant, grade)| {
            let factor = match grade {
                CrystalType::S | CrystalType::S80 | CrystalType::S84 => 1.6,
                CrystalType::A => 1.4,
                CrystalType::B => 0.7,
                CrystalType::C | CrystalType::D => 0.4,
                _ => 0.0,
            };
            (f64::from(enchant) * factor * 100.0) as i32
        });
    // `getShldDef()`: `getValue(SHIELD_DEFENCE)` over the shield's own sDef.
    let shield_base = world
        .objects
        .get_component::<Inventory>(&oid)
        .and_then(|inv| inv.paperdoll_item(PaperdollSlot::LHand))
        .and_then(|it| world.data.item_data.item_stats(it.item_id))
        .and_then(|s| s.shield_def)
        .unwrap_or(0);
    let shield_def = stat_value(world, oid, Stat::ShieldDefence, f64::from(shield_base)) as i32;
    let (evasion_rate, magic_evasion_rate) = (combat.evasion, combat.magic_evasion);
    let speeds = world.objects.get_component::<Speeds>(&oid);
    let move_speed = speeds.map_or(0, |s| s.move_speed() as i32);
    // Java reads `isRunning()` alone for the running rows — the run flag, not
    // whether the player is moving.
    let running = speeds.is_some_and(|s| s.running);
    let moving = world
        .objects
        .has_component::<crate::model::components::space::Movement>(&oid);
    let sitting = crate::game_loop::character::sit_stand::is_sitting(world, oid);
    let (hp_regen, mp_regen, cp_regen) = crate::game_loop::stats::regen::player_regen(world, oid)
        .map_or((0, 0, 0), |(hp, mp, cp)| (hp as i32, mp as i32, cp as i32));
    Some(vec![
        // ATTACK
        // P. Atk. (%)
        0,
        // P. Atk. (num.)
        val(Stat::PhysicalAttack),
        // M. Atk. (%)
        0,
        // M. Atk. (num)
        val(Stat::MagicalAttack),
        // Soulshot Damage - Activation
        soulshot,
        // Spiritshot Damage - Activation
        spiritshot,
        // Soulshot Damage - Enchanted Weapons
        enchant_bonus,
        // Spiritshot Damage - Enchanted Weapons
        enchant_bonus,
        // Soulshot Damage - Misc.
        pct(Stat::ShotsBonus),
        // Spiritshot Damage - Misc.
        pct(Stat::ShotsBonus),
        // Basic PvP Damage
        pct(Stat::PvpPhysicalAttackDamage),
        // P. Skill Damage in PvP
        pct(Stat::PvpPhysicalSkillDamage),
        // M. Skill Damage in PvP
        pct(Stat::PvpMagicalSkillDamage),
        // Inflicted PvP Damage
        0,
        // PvP Damage Decrease Ignore
        0,
        // Basic PvE Damage
        pct(Stat::PvePhysicalAttackDamage),
        // P. Skill Damage in PvE
        pct(Stat::PvePhysicalSkillDamage),
        // M. Skill Damage in PvE
        pct(Stat::PveMagicalSkillDamage),
        // PvE Damage
        pct(Stat::PveDamageTaken),
        // PvE Damage Decrease Ignore
        0,
        // Basic Power
        0,
        // P. Skill Power
        pct(Stat::PhysicalSkillPower),
        // M. Skill Power
        pct(Stat::MagicalSkillPower),
        // AoE Skill Damage
        pct(Stat::AreaOfEffectDamageModify),
        // Damage Bonus - Sword
        atk("SWORD") * 10000 - 10000,
        // Damage Bonus - Sword Two hand
        atk("SWORD") * 10000 - 10000,
        // Damage Bonus - Magic Sword
        atk("SWORD") * 10000 - 10000,
        // Damage Bonus - Ancient Sword
        atk("ANCIENTSWORD") * 10000 - 10000,
        // Damage Bonus - Dagger
        atk("DAGGER") * 10000 - 10000,
        // Damage Bonus - Rapier
        atk("RAPIER") * 10000 - 10000,
        // Damage Bonus - Blunt Weapon (one hand)
        atk("BLUNT") * 10000 - 10000,
        // Damage Bonus - Blunt Weapon (two hand)
        atk("BLUNT") * 10000 - 10000,
        // Damage Bonus - Magic Blunt Weapon (one hand)
        atk("BLUNT") * 10000 - 10000,
        // Damage Bonus - Magic Blunt Weapon (two hand)
        atk("BLUNT") * 10000 - 10000,
        // Damage Bonus - Spear
        atk("POLE") * 10000 - 10000,
        // Damage Bonus - Fists
        atk("DUALFIST") * 10000 - 10000,
        // Damage Bonus - Dual Swords
        atk("DUAL") * 10000 - 10000,
        // Damage Bonus - Bow
        atk("BOW") * 10000 - 10000,
        // Damage Bonus - Firearms
        atk("PISTOLS") * 10000 - 10000,
        // DEFENCE
        // P. Def. (%)
        0,
        // P. Def. (num.)
        val(Stat::PhysicalDefence),
        // M. Def. (%)
        0,
        // M. Def. (num.)
        val(Stat::MagicalDefence),
        // Soulshot Damage Resistance
        pct(Stat::SoulshotResistance),
        // Spiritshot Damage Resistance
        pct(Stat::SpiritshotResistance),
        // Received basic PvP Damage
        -pct(Stat::PvpPhysicalAttackDefence),
        // Received P. Skill Damage in PvP
        -pct(Stat::PvpPhysicalSkillDefence),
        // Received M. Skill Damage in PvP
        -pct(Stat::PvpMagicalSkillDefence),
        // Received PvP Damage
        pct(Stat::PvpDamageTaken),
        // PvP Damage Decrease
        0,
        // Received basic PvE Damage
        -pct(Stat::PvePhysicalAttackDefence),
        // Received P. Skill Damage in PvE
        -pct(Stat::PvePhysicalSkillDefence),
        // Received M. Skill Damage in PvE
        -pct(Stat::PveMagicalSkillDefence),
        // Received PvE Damage
        pct(Stat::PveDamageTaken),
        // PvE Damage Decrease
        0,
        // Received basic damage power
        0,
        // P. Skill Power when hit
        0,
        // M. Skill Power when hit
        0,
        // Received AoE Skill Damage
        pct(Stat::AreaOfEffectDamageDefence),
        // Damage Resistance Bonus - One hand Sword
        def("SWORD") * 100,
        // Damage Resistance Bonus - Two hand Sword
        def("SWORD") * 100,
        // Damage Resistance Bonus - Magic Sword
        def("SWORD") * 100,
        // Damage Resistance Bonus - Ancient Sword
        def("ANCIENTSWORD") * 100,
        // Damage Resistance Bonus - Dagger
        def("DAGGER") * 100,
        // Damage Resistance Bonus - Rapier
        def("RAPIER") * 100,
        // Damage Resistance Bonus - Blunt Weapon one hand
        def("BLUNT") * 100,
        // Damage Resistance Bonus - Blunt Weapon two hand
        def("BLUNT") * 100,
        // Damage Resistance Bonus - Magic Blunt Weapon (one hand)
        def("BLUNT") * 100,
        // Damage Resistance Bonus - Magic Blunt Weapon (two hand)
        def("BLUNT") * 100,
        // Damage Resistance Bonus - Spear
        def("POLE") * 100,
        // Damage Resistance Bonus - Fists
        def("FIST") * 100,
        // Damage Resistance Bonus - Dual Swords
        def("DUAL") * 100,
        // Damage Resistance Bonus - Bow
        def("BOW") * 100,
        // Damage Resistance Bonus - Firearms
        def("PISTOLS") * 100,
        // Shield Defense (%)
        0,
        // Shield Defence (num.)
        shield_def,
        // Shield Defence Rate
        pct(Stat::ShieldDefenceRate),
        // M. Damage Resistance (%)
        pct(Stat::MagicSuccessRes),
        // M. Damage Resistance (num.)
        0,
        // M. Damage Reflection (%)
        pct(Stat::VengeanceSkillMagicDamage),
        // M. Damage Reflection Resistance
        0,
        // Received Fixed Damage (%)
        pct(Stat::RealDamageResist),
        // Casting Interruption Rate (%)
        pct(Stat::AttackCancel),
        // Casting Interruption Rate (num.)
        0,
        // ACCURACY
        // P. Accuracy (%)
        0,
        // P. Accuracy (num.)
        val(Stat::AccuracyCombat),
        // M. Accuracy (%)
        0,
        // M. Accuracy (num.)
        val(Stat::AccuracyMagic),
        // Vital Point Attack Rate (%)
        pct(Stat::BlowRate),
        // Vital Point Attack Rate (num.)
        0,
        // EVASION
        // P. Evasion (%)
        0,
        // P. Evasion (num.)
        evasion_rate,
        // M. Evasion (%)
        0,
        // M. Evasion (num.)
        magic_evasion_rate,
        // Received Vital Point Attack Rate (%)
        pct(Stat::BlowRateDefence),
        // Received Vital Point Attack Rate (num.)
        0,
        // P. Skill Evasion (%)
        skill_evasion(0) * 100,
        // M. Skill Evasion (%)
        skill_evasion(1) * 100,
        // SPEED
        // Atk. Spd. (%)
        0,
        // Atk. Spd. (num.)
        val(Stat::PhysicalAttackSpeed),
        // Casting Spd. (%)
        0,
        // Casting Spd. (num.)
        val(Stat::MagicAttackSpeed),
        // Speed (%)
        0,
        // Speed (num.)
        move_speed,
        // CRITICAL RATE
        // Basic Critical Rate (%)
        val(Stat::CriticalRate) * 10,
        // Basic Critical Rate (num.)
        val(Stat::CriticalRate),
        // P. Skill Critical Rate (%)
        val(Stat::CriticalRateSkill) * 10,
        // P. Skill Critical Rate (num.)
        val(Stat::CriticalRateSkill),
        // M. Skill Critical Rate (%)
        val(Stat::MagicCriticalRate) * 10,
        // M. Skill Critical Rate (num.)
        val(Stat::MagicCriticalRate),
        // Received basic Critical Rate (%)
        -pct(Stat::DefenceCriticalRate),
        // Received basic Critical Rate (num.)
        val(Stat::DefenceCriticalRateAdd),
        // Received P. Skill Critical Rate (%)
        -pct(Stat::DefencePhysicalSkillCriticalRate),
        // Received P. Skill Critical Rate (num.)
        val(Stat::DefencePhysicalSkillCriticalRateAdd),
        // Received M. Skill Critical Rate (%)
        -pct(Stat::DefenceMagicCriticalRate),
        // Received M. Skill Critical Rate (num.)
        val(Stat::DefenceMagicCriticalRateAdd),
        // CRITICAL DAMAGE
        // Basic Critical Damage (%)
        pct(Stat::CriticalDamage),
        // Basic Critical Damage (num.)
        stat_value(world, oid, Stat::CriticalDamage, 0.0) as i32,
        // P. Skill Critical Damage (%)
        pct(Stat::PhysicalSkillCriticalDamage),
        // P. Skill Critical Damage (num.)
        val(Stat::PhysicalSkillCriticalDamageAdd),
        // M. Skill Critical Damage (%)
        pct(Stat::MagicCriticalDamage),
        // M. Skill Critical Damage (num.)
        val(Stat::MagicCriticalDamageAdd),
        // Received Basic Critical Damage (%)
        -pct(Stat::DefenceCriticalDamage),
        // Received Basic Critical Damage (num.)
        val(Stat::DefenceCriticalDamageAdd),
        // Received P. Skill Critical Damage (%)
        -pct(Stat::DefencePhysicalSkillCriticalDamage),
        // Received P. Skill Critical Damage (num.)
        val(Stat::DefencePhysicalSkillCriticalDamageAdd),
        // Received M. Skill Critical Damage (%)
        -pct(Stat::DefenceMagicCriticalDamage),
        // Received M. Skill Critical Damage (num.)
        val(Stat::DefenceMagicCriticalDamageAdd),
        // RECOVERY
        // HP ReCovery Potions' Effect (%)
        pct(Stat::AdditionalPotionHpPer),
        // HP Recovery Potions' Effect (num.)
        val(Stat::AdditionalPotionHp),
        // MP Recovery Potions' Effect (%)
        pct(Stat::AdditionalPotionMpPer),
        // MP Recovery Potions' Effect (num.)
        val(Stat::AdditionalPotionMp),
        // HP Recovery Rate (%)
        0,
        // HP Recovery Rate (num.)
        hp_regen,
        // HP Recovery Rate while standing (%)
        0,
        // HP Recovery Rate while standing (num.)
        if moving { 0 } else { hp_regen },
        // HP Recovery Rate while sitting (%)
        0,
        // HP Recovery Rate while sitting (num.)
        if sitting { hp_regen } else { 0 },
        // HP Recovery Rate while walking (%)
        0,
        // HP Recovery Rate while walking (num.)
        if moving && !running { hp_regen } else { 0 },
        // HP Recovery Rate while running (%)
        0,
        // HP Recovery Rate while running (num.)
        if running { hp_regen } else { 0 },
        // MP Recovery Rate (%)
        0,
        // MP Recovery Rate (num.)
        mp_regen,
        // MP Recovery Rate while standing (%)
        0,
        // MP Recovery Rate while standing (num.)
        if moving { 0 } else { mp_regen },
        // MP Recovery Rate while sitting (%)
        0,
        // MP Recovery Rate while sitting (num.)
        if sitting { mp_regen } else { 0 },
        // MP Recovery Rate while walking (%)
        0,
        // MP Recovery Rate while walking (num.)
        if moving && !running { mp_regen } else { 0 },
        // MP Recovery Rate while running (%)
        0,
        // MP Recovery Rate while running (num.)
        if running { mp_regen } else { 0 },
        // CP Recovery Rate (%)
        0,
        // CP Recovery Rate (num.)
        cp_regen,
        // CP Recovery Rate while standing (%)
        0,
        // CP Recovery Rate while standing (num.)
        if moving { 0 } else { cp_regen },
        // CP Recovery Rate while sitting (%)
        0,
        // CP Recovery Rate while sitting (num.)
        if sitting { cp_regen } else { 0 },
        // CP Recovery Rate while walking (%)
        0,
        // CP Recovery Rate while walking (num.)
        if moving && !running { cp_regen } else { 0 },
        // CP Recovery Rate while running (%)
        0,
        // CP Recovery Rate while running (num.)
        if running { cp_regen } else { 0 },
        // SKILL COOLDOWN
        // P. Skill Cooldown (%)
        reuse(0) * 10000,
        // M. Skill Cooldown (%)
        reuse(1) * 10000,
        // Song/ Dance Cooldown (%)
        reuse(3) * 10000,
        // MP CONSUMPTION
        // P. Skill MP Consumption Decrease (%)
        mp_consume(0) * 10000,
        // M. Skill MP Consumption Decrease (%)
        mp_consume(1) * 10000,
        // Song/ Dance MP Consumption Decrease (%)
        mp_consume(3) * 10000,
        // P. Skill MP Consumption Decrease (num.)
        0,
        // M. Skill MP Consumption Decrease (num.)
        0,
        // Song/ Dance MP Consumption Decrease (num.)
        0,
        // ANOMALIES
        // Buff Cancel Resistance Bonus (%)
        pct(Stat::ResistDispelBuff),
        // Debuff/ Anomaly Resistance Bonus (%)
        pct(Stat::ResistAbnormalDebuff),
        // Unequip Resistance (%)
        0,
        // Paralysis Atk. Rate (%)
        atk("PARALYZE") * 100,
        // Shock Atk. Rate (%)
        atk("SHOCK") * 100,
        // Knockback Atk. Rate (%)
        atk("KNOCKBACK") * 100,
        // Sleep Atk. Rate (%)
        atk("SLEEP") * 100,
        // Imprisonment Atk. Rate (%)
        atk("IMPRISON") * 100,
        // Pull Atk. Rate (%)
        atk("PULL") * 100,
        // Fear Atk. Rate (%)
        atk("FEAR") * 100,
        // Silence Atk. Rate (%)
        atk("SILENCE") * 100,
        // Hold Atk. Rate (%)
        atk("HOLD") * 100,
        // Suppression Atk. Rate (%)
        atk("SUPPRESSION") * 100,
        // Infection Atk. Rate (%)
        atk("INFECTION") * 100,
        // Paralysis Resistance (%)
        def("PARALYZE") * 100,
        // Shock Resistance (%)
        def("SHOCK") * 100,
        // Knockback Resistance (%)
        def("KNOCKBACK") * 100,
        // Sleep Resistance (%)
        def("SLEEP") * 100,
        // Imprisonment Resistance (%)
        def("IMPRISON") * 100,
        // Pull Resistance (%)
        def("PULL") * 100,
        // Fear Resistance (%)
        def("FEAR") * 100,
        // Silence Resistance (%)
        def("SLEEP") * 100,
        // Hold Resistance (%)
        def("HOLD") * 100,
        // Suppresion Resistance (%)
        def("SUPPRESSION") * 100,
        // Infection Resistance (%)
        def("INFECTION") * 100,
    ])
}

use super::calc_general_trait_bonus;
use super::calc_weakness_bonus;
use super::calc_weapon_trait_bonus;
use super::creature_name;
use super::player_or_npc_level;
use super::pvp_pve_bonus;
use super::roll_physical_skill_crit;
use super::skill_power_add;
use super::skill_power_mul;
use crate::game_loop::{helpers, npc, skills};
use crate::model::components;
use crate::model::components::stats::Vitals;

use crate::model::formulas;
use crate::model::skill::Skill;
use crate::model::skill::active_buff::ActiveBuff;
use crate::model::skill::effects::SkillEffect;
use crate::network::server_packets;
use crate::scheduler::ScheduledTask;
use crate::world::World;

/// `calcShldUse` applied to a **skill's** defence term (Java's
/// `PhysicalAttack`/`EnergyAttack`/`calcBlowDamage` all share this shape).
///
/// Returns `None` on a **perfect block**, which the callers turn into a flat
/// **1** damage — Java expresses it as `defence = -1` and then skips the whole
/// damage branch, or `return 1` in `calcBlowDamage`. Otherwise the (possibly
/// shield-augmented) defence.
///
/// The two rolls are consumed even when the target has no shield, matching
/// `calc_shield_use`'s own early return — it is the *rate* that is zero, not
/// the roll that is skipped.
pub(crate) fn defence_after_shield(
    world: &mut World,
    attacker_oid: i32,
    target_oid: i32,
    base_defence: f64,
    ignore_shield_defence: bool,
) -> Option<f64> {
    if ignore_shield_defence {
        return Some(base_defence);
    }
    match roll_shield(world, attacker_oid, target_oid) {
        (formulas::physical::SHIELD_PERFECT, _) => None,
        (formulas::physical::SHIELD_SUCCEED, shield_def) => Some(base_defence + shield_def),
        _ => Some(base_defence),
    }
}

/// `Formulas.calcShldUse` plus its message: the shield outcome and the
/// target's shield defence.
fn roll_shield(world: &mut World, attacker_oid: i32, target_oid: i32) -> (u8, f64) {
    let (shield_def, shield_rate, con_bonus) =
        crate::game_loop::combat::shield_stats(world, target_oid);
    // `calcShldUse` reads the *attacker's* weapon: a bow raises the block rate
    // by 30 %, on skills exactly as on plain swings — Java takes the flag off
    // `attacker.getAttackType()` with no skill involved either way.
    let ranged = crate::game_loop::combat::ranged::attacker_is_ranged(world, attacker_oid);
    let (rate_roll, perfect_roll) = (world.roll(100), world.roll(100));
    let shield = formulas::physical::calc_shield_use(
        shield_rate,
        con_bonus,
        ranged,
        crate::game_loop::combat::attack::outside_shield_arc(world, attacker_oid, target_oid),
        rate_roll,
        perfect_roll,
    );
    crate::game_loop::combat::send_shield_message(world, target_oid, shield);
    (shield, shield_def)
}

/// Essence's defence block in the `PhysicalDamage` family (`PhysicalDamage`,
/// `PhysicalSoulDamage`, `EnergyDamage`): the target's `DEFENCE_IGNORE_REMOVAL`
/// claws back part of the `pDefMod` the skill ignores, capped at the full
/// P.Def (`min(1, removal − 1 + pDefMod)`), less `…_ADD` flat. An
/// `ignoreShieldDefence` skill still rolls the shield when the target has
/// `SHIELD_DEFENCE_IGNORE_REMOVAL` above 1 or an `…_ADD`, and then keeps that
/// share of the shield defence. `None` on a perfect block.
pub(crate) fn defence_with_removal(
    world: &mut World,
    attacker_oid: i32,
    target_oid: i32,
    p_def_mod: f64,
    ignore_shield_defence: bool,
) -> Option<f64> {
    use crate::game_loop::helpers::stat_value;
    use crate::model::stats::Stat;
    let removal = stat_value(world, target_oid, Stat::DefenceIgnoreRemoval, 1.0);
    let removal_add = stat_value(world, target_oid, Stat::DefenceIgnoreRemovalAdd, 0.0);
    let p_def_mod = (removal - 1.0 + p_def_mod).min(1.0);
    let p_def = target_p_def(world, target_oid);
    let mut ignored = p_def - p_def * p_def_mod;
    if ignored > 0.0 {
        ignored = (ignored - removal_add).max(0.0);
    }
    let defence = p_def - ignored;

    let shield_removal = stat_value(world, target_oid, Stat::ShieldDefenceIgnoreRemoval, 1.0);
    let shield_removal_add =
        stat_value(world, target_oid, Stat::ShieldDefenceIgnoreRemovalAdd, 0.0);
    if ignore_shield_defence && shield_removal <= 1.0 && shield_removal_add <= 0.0 {
        return Some(defence);
    }
    match roll_shield(world, attacker_oid, target_oid) {
        (formulas::physical::SHIELD_PERFECT, _) => None,
        (formulas::physical::SHIELD_SUCCEED, shield_def) if ignore_shield_defence => {
            let shield_def_mod = (shield_removal - 1.0).max(0.0);
            let mut ignored_shield = shield_def - shield_def * shield_def_mod;
            if ignored_shield > 0.0 {
                ignored_shield = (ignored_shield - shield_removal_add).max(0.0);
            }
            Some(defence + shield_def - ignored_shield)
        }
        (formulas::physical::SHIELD_SUCCEED, shield_def) => Some(defence + shield_def),
        _ => Some(defence),
    }
}

/// The target-side `mDef` for the magic damage formula — players through
/// their stat pipeline, NPCs through the `MDefenseFinalizer` shape
/// (base × MEN bonus × level mod).
pub(crate) fn target_p_def(world: &World, target_oid: i32) -> f64 {
    if let Some(cs) = world
        .objects
        .get_component::<components::stats::CombatStats>(&target_oid)
    {
        return cs.p_def;
    }
    world
        .objects
        .get_component::<crate::model::door::Door>(&target_oid)
        .and_then(|d| world.data.door_data.get(d.door_id))
        .map(|t| (t.p_def as f64).max(1.0))
        .unwrap_or(1.0)
}

/// The trait term every damage formula multiplies in, as one call.
///
/// Java spells it out per handler as three separate factors —
/// `weaponTraitMod · (generalTraitMod == 0 ? 1 : generalTraitMod) · weaknessMod`
/// — and the **`== 0 ? 1`** guard is not decoration: an invulnerable trait
/// zeroes `calcGeneralTraitBonus`, and the damage formulas deliberately treat
/// that as "no modifier" rather than "no damage" (the landing roll is where
/// invulnerability actually bites). `physical` picks whether the weapon term
/// applies: the magic formulas (`calcMagicDam`) have no weapon trait at all.
pub(crate) fn skill_trait_mod(
    world: &World,
    caster_oid: i32,
    target_oid: i32,
    skill: &Skill,
    physical: bool,
) -> f64 {
    let weapon = if physical {
        calc_weapon_trait_bonus(world, caster_oid, target_oid)
    } else {
        1.0
    };
    let general = calc_general_trait_bonus(world, caster_oid, target_oid, skill.trait_type, true);
    let general = if general == 0.0 { 1.0 } else { general };
    weapon * general * calc_weakness_bonus(world, caster_oid, target_oid, skill.trait_type)
}

/// [`skill_trait_mod`]'s physical form **without** the `== 0 ? 1` guard —
/// `weaponTraitMod · generalTraitMod · weaknessMod` as `calcBlowDamage`,
/// `EnergyDamage`, `PhysicalDamageHpLink` and `PhysicalSoulDamage` multiply
/// it, so an invulnerable trait zeroes their damage.
pub(crate) fn skill_trait_mod_raw(
    world: &World,
    caster_oid: i32,
    target_oid: i32,
    skill: &Skill,
) -> f64 {
    calc_weapon_trait_bonus(world, caster_oid, target_oid)
        * calc_general_trait_bonus(world, caster_oid, target_oid, skill.trait_type, true)
        * calc_weakness_bonus(world, caster_oid, target_oid, skill.trait_type)
}

/// `Formulas.calcAttributeBonus(attacker, target, skill)` — the elemental
/// damage/land-rate multiplier (PLAN_G19_ATTRIBUTES.md). With a skill element
/// (Volcano FIRE 20): attacker's matching POWER stat + the skill's value vs
/// the target's matching RES. Without one, the attacker's **strongest POWER
/// stat elects the element** (Java `CreatureStat.getAttackElement`'s "temp
/// fix" scan) — which is how Holy Weapon colors an attribute-less skill holy.
/// Nothing elected (both sides bare) → 1.0.
pub(crate) fn attribute_mod(world: &World, caster_oid: i32, target_oid: i32, skill: &Skill) -> f64 {
    attribute_mod_of(
        world,
        caster_oid,
        target_oid,
        skill
            .attribute_type
            .map(|el| (el, skill.attribute_value as f64)),
    )
}

/// `calcAttributeBonus(attacker, target, **null**)` — the same election with
/// no skill to name an element, which is what an **auto-attack** passes. It is
/// not a degenerate case: with no skill element the attacker's strongest
/// POWER stat elects one, so a Holy Weapon buff colours plain swings too.
pub(crate) fn attribute_mod_no_skill(world: &World, caster_oid: i32, target_oid: i32) -> f64 {
    attribute_mod_of(world, caster_oid, target_oid, None)
}

fn attribute_mod_of(
    world: &World,
    caster_oid: i32,
    target_oid: i32,
    skill_element: Option<(crate::model::stats::Element, f64)>,
) -> f64 {
    // Java reads every side as `int` (`getAttackElementValue`), the skill's
    // own `attributeValue` included.
    let (attack, defence) =
        match skill_element.or_else(|| attack_element(world, caster_oid).map(|el| (el, 0.0))) {
            Some((el, value)) => (
                element_value(world, caster_oid, el, false) + value as i32,
                element_value(world, target_oid, el, true),
            ),
            // `getAttackElementValue(NONE)`: 0 on both sides.
            None => (0, 0),
        };
    formulas::land_rate::calc_attribute_bonus(f64::from(attack), f64::from(defence))
}

/// `CreatureStat.getAttackElementValue` / `getDefenseElementValue`: the
/// element stat cut to `int`.
pub(crate) fn element_value(
    world: &World,
    oid: i32,
    element: crate::model::stats::Element,
    defence: bool,
) -> i32 {
    element_stat(world, oid, element, defence) as i32
}

/// `CreatureStat.getAttackElement`: the active weapon's attack attribute
/// first; otherwise the first element whose `(int)` power beats every earlier
/// one, `NONE` when all are 0.
pub(crate) fn attack_element(world: &World, oid: i32) -> Option<crate::model::stats::Element> {
    if let Some(weapon) = world
        .objects
        .get_component::<crate::model::inventory::Inventory>(&oid)
        .and_then(|inv| inv.paperdoll_item(crate::model::inventory::PaperdollSlot::RHand))
        && let Some((el, _)) = world
            .data
            .item_data
            .get(weapon.item_id)
            .and_then(|t| weapon.attack_attribute(t))
    {
        return Some(el);
    }
    let mut best = None;
    let mut best_value = 0;
    for el in crate::model::stats::Element::ALL {
        let v = element_value(world, oid, el, false);
        if v > best_value {
            best = Some(el);
            best_value = v;
        }
    }
    best
}

/// One element stat (`*_POWER` / `*_RES`) read the `AttributeFinalizer` way:
/// template base (NPCs — players have none), plus for a creature with an
/// inventory the active weapon's own and template attribute of the element
/// (power), or every worn armor's (res); then the merged modifiers.
/// Players read their rebuilt `StatModifiers`; NPCs keep none, so their
/// active buffs are folded on read (the abnormal-flags pattern) — which is
/// what lets Day of Doom's −50s bite a mob.
pub(crate) fn element_stat(
    world: &World,
    oid: i32,
    element: crate::model::stats::Element,
    defence: bool,
) -> f64 {
    let stat = element.attribute_stat(defence);
    let base = npc::npc_template(world, oid)
        .map(|t| {
            if defence {
                t.base_element_res[element.index()] as f64
            } else {
                match t.base_attack_element {
                    Some((el, v)) if el == element => v as f64,
                    _ => 0.0,
                }
            }
        })
        .unwrap_or(0.0)
        + f64::from(equipment_attribute(world, oid, element, defence));
    if let Some(mods) = world
        .objects
        .get_component::<components::stats::StatModifiers>(&oid)
    {
        return base * mods.mul.get(&stat).copied().unwrap_or(1.0)
            + mods.add.get(&stat).copied().unwrap_or(0.0);
    }
    // NPC: fold the active buffs' stat modifiers for this stat.
    let (mut add, mut mul) = (0.0, 1.0);
    if let Some(buffs) = world
        .objects
        .get_component::<components::skills::Buffs>(&oid)
    {
        for b in &buffs.0 {
            for m in &b.effects {
                if m.stat == stat {
                    match m.mode {
                        crate::model::stats::StatModifierType::Diff => add += m.amount,
                        crate::model::stats::StatModifierType::Per => mul *= 1.0 + m.amount / 100.0,
                    }
                }
            }
        }
    }
    base * mul + add
}

/// `AttributeFinalizer`'s playable term: the item's own value of the element
/// plus its template's, summed over the active weapon for power and over the
/// worn armor for res. Neither side checks the other's kind, as in Java.
fn equipment_attribute(
    world: &World,
    oid: i32,
    element: crate::model::stats::Element,
    defence: bool,
) -> i32 {
    use crate::model::inventory::{Inventory, ItemInstance, PaperdollSlot};
    let Some(inv) = world.objects.get_component::<Inventory>(&oid) else {
        return 0;
    };
    let data = &world.data.item_data;
    let held = |item: &ItemInstance| {
        item.elementals.get(element).unwrap_or(0)
            + data
                .get(item.item_id)
                .and_then(|t| t.attributes.get(element))
                .unwrap_or(0)
    };
    if !defence {
        return inv.paperdoll_item(PaperdollSlot::RHand).map_or(0, held);
    }
    inv.equipped_items()
        .into_iter()
        .filter(|item| {
            data.get(item.item_id)
                .is_some_and(|t| t.kind == crate::data::item_data::kinds::ItemKind::Armor)
        })
        .map(held)
        .sum()
}

/// The caster's magic attack — the `mAtk` term of every magic formula
/// (`calcMagicDam`, `calcMagicAffected`, `calcHeal`).
///
/// `0.0` for an object with no `CombatStats`, which is what the formulas want:
/// a caster that has left the world contributes nothing rather than panicking
/// mid-cast. The [`target_m_def`] counterpart.
pub(crate) fn caster_m_atk(world: &World, caster_oid: i32) -> f64 {
    world
        .objects
        .get_component::<components::stats::CombatStats>(&caster_oid)
        .map(|c| c.m_atk)
        .unwrap_or(0.0)
}

pub(crate) fn target_m_def(world: &World, target_oid: i32) -> f64 {
    if let Some(cs) = world
        .objects
        .get_component::<components::stats::CombatStats>(&target_oid)
    {
        // Players + NPCs: memoized at spawn through the MDefenseFinalizer shape.
        return cs.m_def;
    }
    // Siege doors carry no `CombatStats` — their mDef is a flat template value.
    if let Some(m_def) = world
        .objects
        .get_component::<crate::model::door::Door>(&target_oid)
        .and_then(|d| world.data.door_data.get(d.door_id))
        .map(|t| (t.m_def as f64).max(1.0))
    {
        return m_def;
    }
    1.0
}

/// `Formulas.calcCounterAttack` — Shield of Revenge (439) and Counterattack
/// (447), whose `CounterPhysicalSkill` effect grants a **chance** (20 % / 90 %),
/// not a multiplier.
///
/// Two guards decide whether it can fire at all, and both are easy to drop:
/// **only melee skills are counterable** (`skill.isMagic() ||
/// skill.getCastRange() > 40` bails), and the counter is skipped for a dead
/// target and for DoT ticks. The counter damage itself is
/// `target.pAtk * 873 / attacker.pDef`, scaled by the weapon/general trait and
/// attribute bonuses.
///
/// **The bonuses are read in Java's orientation, which is not the damage's.**
/// Java passes `(attacker, target)` to all three — the *attacker* being the one
/// about to take the counter — so the weapon term reads the attacker's weapon
/// against the counter-attacker's resistances even though the damage flows the
/// other way. It is written that way in `Formulas.calcCounterAttack` and the
/// port follows it rather than the orientation that would make physical sense.
/// Note too that this path multiplies **only** the weapon and general trait
/// terms: no `calcWeaknessBonus`, and no `generalTraitMod == 0 ? 1` guard —
/// both of those belong to the `PhysicalAttack` handler family, so the shared
/// `skill_trait_mod` helper is deliberately not used here.
pub(crate) fn calc_counter_attack(
    world: &mut World,
    attacker_oid: i32,
    target_oid: i32,
    skill_id: i32,
    skill_level: i32,
    is_dot: bool,
) {
    /// Java `Formulas.MELEE_ATTACK_RANGE`.
    const MELEE_ATTACK_RANGE: i32 = 40;
    if is_dot {
        return;
    }
    let Some(skill) = skills::skill_by_id(world, skill_id, skill_level) else {
        return;
    };
    if skill.magic_type == 1 || skill.cast_range > MELEE_ATTACK_RANGE {
        return;
    }
    if helpers::is_dead(world, target_oid) {
        return;
    }
    let chance = helpers::stat_add(
        world,
        target_oid,
        crate::model::stats::Stat::VengeanceSkillPhysicalDamage,
    );
    if chance <= 0.0 || (world.roll(100) as f64) >= chance {
        return;
    }
    let (target_p_atk, attacker_p_def) = (
        world
            .objects
            .get_component::<components::stats::CombatStats>(&target_oid)
            .map(|c| c.p_atk)
            .unwrap_or(0.0),
        world
            .objects
            .get_component::<components::stats::CombatStats>(&attacker_oid)
            .map(|c| c.p_def)
            .unwrap_or(0.0)
            .max(1.0),
    );
    let counter = (target_p_atk * 873.0 / attacker_p_def)
        * calc_weapon_trait_bonus(world, attacker_oid, target_oid)
        * calc_general_trait_bonus(world, attacker_oid, target_oid, skill.trait_type, true)
        * attribute_mod(world, attacker_oid, target_oid, &skill);
    let (attacker_name, target_name) = (
        creature_name(world, attacker_oid),
        creature_name(world, target_oid),
    );
    helpers::send_sm_to_player(
        world,
        target_oid,
        server_packets::sm_ids::YOU_COUNTERED_C1_S_ATTACK,
        &[server_packets::SmParam::Text(attacker_name)],
    );
    helpers::send_sm_to_player(
        world,
        attacker_oid,
        server_packets::sm_ids::C1_IS_PERFORMING_A_COUNTERATTACK,
        &[server_packets::SmParam::Text(target_name)],
    );
    // `attacker.reduceCurrentHp(counterdmg, target, skill)`.
    crate::game_loop::combat::apply_physical_damage(
        world,
        target_oid,
        attacker_oid,
        counter,
        crate::game_loop::combat::DamageHit {
            magic: skill.magic_type == 1,
            physical: skill.magic_type == 0,
            cast_range: skill.cast_range,
            skill_id: skill.id,
            skill_level: skill.level,
            skill_sub_level: skill.sub_level,
            ..crate::game_loop::combat::DamageHit::SKILL
        },
    );
}

/// The per-hit half of [`apply_skill_damage`]'s arguments.
///
/// Four of them are booleans standing next to each other, which at a call site
/// reads `true, true, skill.over_hit, false` — impossible to
/// check by eye and easy to transpose. Naming them costs nothing, and
/// `..Default::default()` lets each site mention only what it actually varies.
#[derive(Default)]
pub(crate) struct SkillHit {
    /// Damage before the receiver's own reductions.
    pub damage: f64,
    /// The hit rolled a critical — `mcrit` for magic, `crit` for physical.
    pub crit: bool,
    pub is_magic: bool,
    /// `skill.isPhysical()` — the crit popup's type.
    pub physical: bool,
    /// Java `AttackableStatus.reduceHp` consults the skill's `<overHit>` here.
    /// Passed explicitly rather than re-read, because the damage value this
    /// needs only exists at the call site.
    pub over_hit: bool,
    /// `CreatureStatus.reduceHp`'s `isDOT` — a DoT tick (and only a DoT tick)
    /// still applies through `HP_BLOCK` (`isHpBlocked() && !(isDOT || …)`).
    /// Every instant-effect call site leaves this `false`; only
    /// `handle_dam_over_time_tick` sets it.
    pub is_dot: bool,
    /// The skill driving this hit, surfaced to quest `onAttack` handlers so they
    /// can distinguish a skill from a melee swing (Java's `onAttack(..., Skill)`).
    pub skill_id: i32,
    /// The skill's level and enchant sub-level, for the Damage Meter's rows.
    pub skill_level: i32,
    pub skill_sub_level: i32,
    /// The skill's cast range — `reduceCurrentHp` zeroes a hit on a player the
    /// caster cannot see when it is positive.
    pub cast_range: i32,
    /// `doAttack`'s `directlyToHp`: the hit skips a player's CP (Backstab).
    pub ignore_cp: bool,
}

/// Port of `Creature.doAttack` → `reduceCurrentHp` for instant skill damage
/// (magic and physical): the victim-side application (CP soak, death, NPC
/// hate/AI wake) is shared with the auto-attack path in
/// `combat::apply_physical_damage`'s per-kind receivers, which also send the
/// caster's `sendDamageMessage`.
pub(crate) fn apply_skill_damage(
    world: &mut World,
    caster_oid: i32,
    target_oid: i32,
    hit: SkillHit,
) {
    let SkillHit {
        damage,
        crit,
        is_magic,
        physical,
        over_hit,
        is_dot,
        skill_id,
        skill_level,
        skill_sub_level,
        cast_range,
        ignore_cp,
    } = hit;
    let damage = crate::game_loop::combat::do_attack_multipliers(
        world, caster_oid, target_oid, damage, is_dot,
    );
    record_overhit(world, caster_oid, target_oid, damage, over_hit);
    // `Formulas.calcCounterAttack`, which Java runs from `reduceCurrentHp`
    // *before* the damage lands ("Counterattacks happen before damage
    // received") whenever a skill is involved (G34 S4).
    calc_counter_attack(world, caster_oid, target_oid, skill_id, skill_level, is_dot);
    // "Shield Deflect Magic: Reflect all damage on caster." — a magic skill
    // the target rolls under its `VENGEANCE_SKILL_MAGIC_DAMAGE` (`ReflectMagic`)
    // for lands on the caster instead, through `reduceCurrentHp` with the
    // reflect flag, and the target takes nothing. `skill.isMagic()` is the
    // skill's own `magicType == 1`, not this hit's `is_magic`.
    let skill_is_magic = skills::skill_by_id(world, skill_id, 1).is_some_and(|s| s.magic_type == 1);
    if !is_dot && skill_is_magic && !helpers::is_dead(world, target_oid) {
        let chance = helpers::stat_value(
            world,
            target_oid,
            crate::model::stats::Stat::VengeanceSkillMagicDamage,
            0.0,
        );
        if chance > 0.0 && chance > f64::from(world.roll(100)) {
            crate::game_loop::combat::apply_physical_damage(
                world,
                target_oid,
                caster_oid,
                damage,
                crate::game_loop::combat::DamageHit {
                    dot: false,
                    skill: true,
                    magic: true,
                    physical,
                    critical: crit,
                    reflect: true,
                    cast_range,
                    skill_id,
                    skill_level,
                    skill_sub_level,
                    ignore_cp: false,
                },
            );
            return;
        }
    }

    // A siege door: route the hit straight to the gate's HP (no CP/hate/AI
    // receivers) and refresh its HP bar.
    if world
        .objects
        .has_component::<crate::model::door::Door>(&target_oid)
    {
        crate::game_loop::combat::apply_door_damage(
            world,
            caster_oid,
            target_oid,
            damage as i32,
            crate::game_loop::combat::DamageHit {
                dot: is_dot,
                skill: true,
                magic: is_magic,
                physical,
                critical: crit,
                reflect: false,
                cast_range,
                skill_id,
                skill_level,
                skill_sub_level,
                ignore_cp,
            },
        );
        return;
    }
    if !world
        .objects
        .has_component::<crate::model::Player>(&target_oid)
        && npc::npc_template(world, target_oid).is_none()
    {
        return;
    }

    // Victim-side application: CP soak/HP/death/cast-break for players
    // (including the C1_HAS_RECEIVED message), hate + AI wake + death for
    // NPCs — the same receivers the auto-attack hits go through. The skill id
    // rides on the world for the duration of the hit so quest `onAttack` can
    // read it (Java threads `Skill` straight into the notification).
    world.quest_attack_skill = Some(skill_id);
    world.attack_skill_level = (skill_level, skill_sub_level);
    world.attack_ignore_cp = ignore_cp;
    crate::game_loop::combat::apply_attack_damage(
        world,
        caster_oid,
        target_oid,
        damage,
        is_dot,
        crit,
        Some(is_magic),
        physical,
        cast_range,
    );
    world.quest_attack_skill = None;
    world.attack_skill_level = (0, 0);
    world.attack_ignore_cp = false;
}

/// Land a buff on an NPC: store it (a re-cast of the same skill replaces the
/// old instance, like `EffectList`'s per-skill slot), recompute its stats, and
/// refresh the buff row in the target window of anyone watching it.
pub(crate) fn apply_buff_to_npc(
    world: &mut World,
    target_oid: i32,
    buff: ActiveBuff,
    skill_id: i32,
) {
    let before = crate::game_loop::abnormal::visual_effects(world, target_oid);
    match world
        .objects
        .get_component_mut::<components::skills::Buffs>(&target_oid)
    {
        Some(b) => {
            b.0.retain(|x| x.skill_id != skill_id);
            b.0.push(buff);
        }
        None => return,
    }
    recompute_npc_buffed_stats(world, target_oid);
    crate::game_loop::npc::on_effect_list_update(world, target_oid, &before);
    broadcast_target_buffs(world, target_oid);
    refresh_summon_info(world, target_oid);
}

/// A **summon** whose stats just changed has to tell the client, or a buff the
/// player cast deliberately appears to do nothing.
///
/// A generic mob doesn't get this: the port never re-broadcasts `NpcInfo` on a
/// buff, so a buffed mob's speed change only shows after respawn. That is
/// tolerable for a mob nobody is watching closely and wrong for a servitor —
/// Servitor Haste (attack speed) and Servitor Wind Walk (movement speed) both
/// land in fields `PetInfo`/`SummonInfo` carry, and both are cast by the owner
/// *expecting* to see the difference.
pub(crate) fn refresh_summon_info(world: &mut World, target_oid: i32) {
    crate::game_loop::servitor::on_status_update(world, target_oid);
}

/// `EffectList.add`/`remove` ending in `updateEffectIcons(false)`: the icon
/// update is scheduled 300 ms out and folded into one while it is pending. A
/// *passive* skill or option landing or leaving asks for it too, though it
/// has no icon of its own — which is how an equipped item's skill makes the
/// client's buff bar and target window refresh.
pub(crate) fn schedule_effect_icons(world: &mut World, object_id: i32) {
    use components::stats::EffectIconsPending;
    if world
        .objects
        .has_component::<EffectIconsPending>(&object_id)
    {
        return;
    }
    world.objects.add_components(&object_id, EffectIconsPending);
    world.scheduler.schedule(
        world.tick + crate::scheduler::ms_to_ticks(300),
        crate::scheduler::ScheduledTask::EffectIcons { object_id },
    );
}

/// The task body: the self bar, then everyone targeting the player.
pub(crate) fn run_effect_icons(world: &mut World, object_id: i32) {
    world
        .objects
        .remove_component::<components::stats::EffectIconsPending>(&object_id);
    send_effect_icons(world, object_id);
    broadcast_target_buffs(world, object_id);
}

/// The player half of `EffectList.updateEffectIcons`: the healing-potion slot
/// (`ShortBuffStatusUpdate`), the self buff bar (`AbnormalStatusUpdate`), the
/// party window row (`PartySpelled`, only in a party), and for a started
/// olympiad fighter the same set to the stadium's observers
/// (`ExOlympiadSpelledInfo`).
///
/// Java sends `RESET_SHORT_BUFF` the moment the shown potion buff stops; here
/// the reset goes out on the icon refresh that follows every removal, when
/// the slot's buff is no longer on the list.
pub(crate) fn send_effect_icons(world: &mut World, object_id: i32) {
    if world
        .objects
        .get_component::<crate::model::Player>(&object_id)
        .is_none()
    {
        return;
    }
    let Some(buffs) = world
        .objects
        .get_component::<components::skills::Buffs>(&object_id)
    else {
        return;
    };
    let now = world.tick;
    let potion = buffs
        .0
        .iter()
        .rfind(|b| b.is_healing_potion())
        .map(|b| (b.skill_id, b.skill_level, b.time(now)));
    let asu = crate::network::enter_world::abnormal_status_update(buffs, now);
    let party = crate::game_loop::party::command_channel::party_id_of(world, object_id);
    let ps = party.map(|_| party_spelled(world, object_id, 0, buffs));
    let shown = world
        .objects
        .get_component::<components::skills::ShortBuff>(&object_id)
        .map(|s| s.0);
    match potion {
        Some((id, level, time)) => {
            world
                .objects
                .add_components(&object_id, components::skills::ShortBuff(id));
            helpers::send_to_player(
                world,
                object_id,
                crate::network::enter_world::short_buff_status_update(id, level, 0, time),
            );
        }
        None if shown.is_some() => {
            world
                .objects
                .remove_component::<components::skills::ShortBuff>(&object_id);
            helpers::send_to_player(
                world,
                object_id,
                crate::network::enter_world::short_buff_status_update(0, 0, 0, 0),
            );
        }
        None => {}
    }
    helpers::send_to_player(world, object_id, asu);
    if let (Some(party), Some(ps)) = (party, ps) {
        crate::game_loop::party::broadcast_to_party(world, party, &ps, None);
    }
    if let Some(buffs) = world
        .objects
        .get_component::<components::skills::Buffs>(&object_id)
    {
        crate::game_loop::olympiad::matches::broadcast_spelled_info(world, object_id, buffs);
    }
}

/// Java's `PartySpelled` row: the in-use, displayed, non-toggle buffs that are
/// not a healing potion.
fn party_spelled(
    world: &World,
    object_id: i32,
    kind: i32,
    buffs: &components::skills::Buffs,
) -> Vec<u8> {
    let rows: Vec<_> = buffs
        .0
        .iter()
        .filter(|b| !b.passive && b.in_use && b.displayed && !b.is_healing_potion() && !b.toggle)
        .collect();
    crate::network::server_packets::party_spelled(kind, object_id, &rows, world.tick)
}

/// The summon half of `updateEffectIcons`: a summon's `PartySpelled` goes to
/// its owner's party, or to the owner alone outside one. Java builds it for
/// every summon, so the owner always sees the pet's buffs.
fn send_summon_party_spelled(world: &World, summon_oid: i32) {
    let Some(owner) = crate::game_loop::servitor::owner_of(world, summon_oid) else {
        return;
    };
    let Some(buffs) = world
        .objects
        .get_component::<components::skills::Buffs>(&summon_oid)
    else {
        return;
    };
    let kind = if crate::game_loop::servitor::is_pet(world, summon_oid) {
        1
    } else {
        2
    };
    let ps = party_spelled(world, summon_oid, kind, buffs);
    match crate::game_loop::party::command_channel::party_id_of(world, owner) {
        Some(party) => crate::game_loop::party::broadcast_to_party(world, party, &ps, None),
        None => helpers::send_to_player(world, owner, ps),
    }
}

/// Push a creature's current buffs to every player who has it targeted (Java
/// `EffectList.updateEffectIcons` → `ExAbnormalStatusUpdateFromTarget` to the
/// status listeners) — this is what draws the buff icons under a target's HP
/// bar. Used for NPC targets; players get their own self bar separately.
pub(crate) fn broadcast_target_buffs(world: &mut World, target_oid: i32) {
    send_summon_party_spelled(world, target_oid);
    let now = world.tick;
    let pkt = match world
        .objects
        .get_component::<components::skills::Buffs>(&target_oid)
    {
        Some(buffs) => crate::network::enter_world::ex_abnormal_status_update_from_target(
            target_oid, buffs, now,
        ),
        None => return,
    };
    let mut observers: Vec<i32> = Vec::new();
    world.objects.for_each_mut::<(
        &crate::model::Player,
        &crate::model::components::combat::TargetRef,
    )>(|(p, t)| {
        if t.0 == Some(target_oid) {
            observers.push(p.object_id);
        }
    });
    for oid in observers {
        helpers::send_to_player(world, oid, pkt.clone());
    }
}

/// Rebuild an NPC's combat stats from its template + current buffs (see
/// `model::npc_stats::recompute_npc_stats_from_buffs`). `world.data` and `world.objects`
/// are disjoint fields, so the template ref and the mutable component borrow
/// coexist.
pub(crate) fn recompute_npc_buffed_stats(world: &mut World, target_oid: i32) {
    let Some(npc_id) = npc::npc_id_of(world, target_oid) else {
        return;
    };
    let Some(t) = world.data.npc_data.get(npc_id) else {
        return;
    };
    // Read the champion flag out before the multi-borrow below: a champion's
    // recomputed stats must keep their multipliers, or the first buff cast on
    // one would quietly strip them back to the ordinary template values.
    // Same for the raid flag: a raid boss (or a raid boss's minion) recomputing
    // after a buff must keep its raid multipliers.
    let champion_mods = crate::model::npc_stats::NpcStatMods {
        playable: crate::game_loop::helpers::is_playable(world, target_oid),
        ..crate::model::npc_stats::NpcStatMods::of(
            &world.cfg,
            world
                .objects
                .get_component::<crate::model::npc::Npc>(&target_oid)
                .is_some_and(|n| n.champion),
            t.is_raid() || crate::game_loop::npc::minions::is_raid_minion(world, target_oid),
        )
    };
    let extra = crate::game_loop::servitor::ability_change_pump(world, target_oid)
        .into_iter()
        .chain(crate::game_loop::servitor::shared_passive_pumps(
            world, target_oid,
        ))
        .chain(crate::game_loop::servitor::essence::learned_passive_pumps(
            world, target_oid,
        ))
        .collect();
    crate::game_loop::npc::recompute_npc_stats(
        &mut world.objects,
        &world.data,
        target_oid,
        t,
        champion_mods,
        extra,
    );
}

/// Recompute a player's max HP/MP/CP from base + CON/MEN + gear + the current
/// buff modifier maps — Java's `Max{Hp,Mp,Cp}Finalizer`, which run inside the
/// same `recalculateStats`. The player's `recalculate_stats` only covers
/// combat/speed stats, so this must be called alongside any buff apply/remove
/// (clan skills, Clan Advent, GM buffs, …) or the HP/MP/CP stat modifiers those
/// carry never move the bar. Current values are only clamped *down* (Java
/// doesn't heal on a max increase). Callers already broadcast UserInfo.
pub(crate) fn recompute_max_vitals(world: &mut World, oid: i32) {
    use crate::model::components::stats::{PlayerVitals, StatModifiers, Vitals};
    use crate::model::inventory::Inventory;
    let Some(p) = world.objects.get_component::<crate::model::Player>(&oid) else {
        return;
    };
    let (level, class_id, base_class_id) = (p.level, p.class_id, p.base_class_id);
    let t = world
        .data
        .player_templates
        .get_or_base(class_id, base_class_id)
        .cloned()
        .unwrap_or_default();
    let (max_hp, max_mp, max_cp) = {
        let Some(mods) = world.objects.get_component::<StatModifiers>(&oid) else {
            return;
        };
        let Some(base) = world
            .objects
            .get_component::<crate::model::components::stats::BaseStats>(&oid)
        else {
            return;
        };
        let inv = world.objects.get_component::<Inventory>(&oid);
        (
            crate::model::max_vitals::calc_max_hp(&world.data, &t, base, level, inv, mods),
            crate::model::max_vitals::calc_max_mp(&world.data, &t, base, level, inv, mods),
            crate::model::max_vitals::calc_max_cp(&world.data, &t, base, level, mods),
        )
    };
    if let Some(v) = world.objects.get_component_mut::<Vitals>(&oid) {
        v.max_hp = max_hp as i32;
        v.max_mp = max_mp as i32;
        if v.cur_hp > max_hp {
            v.cur_hp = max_hp;
        }
        if v.cur_mp > max_mp {
            v.cur_mp = max_mp;
        }
    }
    if let Some(pv) = world.objects.get_component_mut::<PlayerVitals>(&oid) {
        pv.max_cp = max_cp as i32;
        if pv.cur_cp > max_cp {
            pv.cur_cp = max_cp;
        }
    }
}

/// `effect.getTicks() * EFFECT_TICK_RATIO` expressed in whole game ticks
/// (`game_loop::TICK` = 100 ms): both the delay to the first DoT tick and the
/// interval between ticks (Java `scheduleAtFixedRate(task, period, period)`).
/// `0` when `ticks <= 0`, which suppresses scheduling.
pub(crate) fn dot_interval_ticks(ticks: i32, ratio_ms: i64) -> u64 {
    if ticks <= 0 || ratio_ms <= 0 {
        return 0;
    }
    (ticks as u64 * ratio_ms as u64) / crate::game_loop::TICK.as_millis() as u64
}

/// Damage per DoT tick: `power * getTicksMultiplier()`, where
/// `getTicksMultiplier() = ticks * EFFECT_TICK_RATIO / 1000`
/// (`AbstractEffect`). Curse Poison lvl 1 (power 11, ticks 5) → `11 * 5 * 666 /
/// 1000 ≈ 36.6` every `5 * 666 = 3330 ms`.
pub(crate) fn dot_tick_damage(power: f64, ticks: i32, ratio_ms: i64) -> f64 {
    power * (ticks as f64 * ratio_ms as f64) / 1000.0
}

/// Arm the first `DamOverTimeTick` for a skill carrying a `DamOverTime` effect
/// (Java `BuffInfo.scheduleEffects`). One recurring task per skill drives all
/// its DoT effects; the cadence comes from the first such effect (Interlude
/// poison/bleed skills carry exactly one). A no-op for skills without a DoT.
pub(crate) fn schedule_dam_over_time(
    world: &mut World,
    caster_oid: i32,
    target_oid: i32,
    skill: &Skill,
) {
    let interval = skill
        .effects
        .iter()
        .find_map(|e| match e {
            SkillEffect::DamOverTime { ticks, .. }
            | SkillEffect::DamOverTimePercent { ticks, .. }
            | SkillEffect::HealOverTime { ticks, .. }
            | SkillEffect::ManaDamOverTime { ticks, .. }
            | SkillEffect::MpConsumePerLevel { ticks, .. }
            | SkillEffect::Relax { ticks, .. }
            | SkillEffect::ChameleonRest { ticks, .. }
            | SkillEffect::ManaHealOverTime { ticks, .. }
            | SkillEffect::CpHealOverTime { ticks, .. }
            | SkillEffect::Fear { ticks }
            | SkillEffect::FakeDeath { ticks, .. }
            | SkillEffect::CallSkillOnActionTime { ticks, .. }
            | SkillEffect::Synergy { ticks, .. }
            | SkillEffect::SkillTurningOverTime { ticks, .. }
                if *ticks > 0 =>
            {
                Some(dot_interval_ticks(
                    *ticks,
                    world.cfg.character.effect_tick_ratio_ms,
                ))
            }
            _ => None,
        })
        .unwrap_or(0);
    if interval == 0 {
        return;
    }
    world.scheduler.schedule(
        world.tick + interval,
        ScheduledTask::DamOverTimeTick {
            caster: caster_oid,
            target: target_oid,
            skill_id: skill.id,
            skill_level: skill.level,
        },
    );
}

pub(crate) fn broadcast_vitals(world: &World, target_oid: i32) {
    if let Some(v) = world
        .objects
        .get_component::<components::stats::Vitals>(&target_oid)
        .copied()
    {
        helpers::send_to_player(
            world,
            target_oid,
            server_packets::status_update(
                target_oid,
                &[
                    (server_packets::status_update_type::CUR_HP, v.cur_hp as i32),
                    (server_packets::status_update_type::CUR_MP, v.cur_mp as i32),
                ],
            ),
        );
    }
    crate::game_loop::party::notify_party_vitals(world, target_oid);
}

/// Which of the three physical-skill handlers [`physical_attack`] is running —
/// they share Java's `77·((pAtk·pAtkMod)·levelMod + power + rangedBonus) /
/// defence` core and differ only in the terms around it.
pub(crate) enum PhysicalSkill<'a> {
    /// `PhysicalDamage`: the abnormal power/damage mods, the guarded
    /// `generalTraitMod`, the race mod, then `+critPSkillAdd` and `max(1, …)`.
    Damage {
        abnormals: &'a [String],
        abnormal_damage_mod: f64,
        abnormal_power_mod: f64,
        races: &'a [crate::enums::Race],
        race_modifier: f64,
        repeat_count: i32,
        chance_to_repeat: i32,
    },
    /// `PhysicalDamageByTargets`: `Damage`'s terms with the crowd power
    /// multiplier, the shield rolled per repeat, no crit add, the AoE term
    /// floored at 1 and no closing `max(1, …)`.
    ByTargets {
        abnormals: &'a [String],
        abnormal_damage_mod: f64,
        abnormal_power_mod: f64,
        races: &'a [crate::enums::Race],
        race_modifier: f64,
        repeat_count: i32,
        chance_to_repeat: i32,
        target_multiplier: f64,
        max_target_multiplier: i32,
    },
    /// `PhysicalDamageHpLink`: a raw `generalTraitMod`, then
    /// `−(curHp·2 / maxHp) + 2` keyed on the **caster's** missing HP — at full
    /// health that is 0, so Fatal Counter fired by a healthy archer does
    /// nothing at all.
    HpLink,
    /// `PhysicalSoulDamage`: a raw `generalTraitMod` and `1 + souls·0.048`.
    Soul { souls: i32 },
}

/// `PhysicalDamage.instant()` and its two siblings (see [`PhysicalSkill`]).
/// Crit is rolled here (per-effect in Java), not the once-per-cast magic roll.
/// A perfect shield block skips the whole damage block, leaving Java's
/// `damage = 1` — no kind's tail applies to it.
#[allow(clippy::too_many_arguments)]
pub(crate) fn physical_attack(
    world: &mut World,
    caster_oid: i32,
    target_oid: i32,
    skill: &Skill,
    ss: formulas::physical::Soulshot,
    power: f64,
    p_atk_mod: f64,
    p_def_mod: f64,
    critical_chance: f64,
    ignore_shield_defence: bool,
    kind: PhysicalSkill<'_>,
) {
    let (p_atk, level, random_dmg) = {
        let cs = world
            .objects
            .get_component::<components::stats::CombatStats>(&caster_oid);
        let p_atk = cs.map(|c| c.p_atk).unwrap_or(0.0);
        let random_dmg = cs.map(|c| c.random_dmg).unwrap_or(0);
        (p_atk, player_or_npc_level(world, caster_oid), random_dmg)
    };
    // Java folds `pDefMod` in *before* the shield add, so the shield's own
    // sDef is never scaled by it. `PhysicalDamageHpLink` keeps the plain
    // `pDef × pDefMod`; the other two read the removal stats.
    let defence_roll = |world: &mut World| match kind {
        PhysicalSkill::HpLink => {
            let base_defence = target_p_def(world, target_oid) * p_def_mod;
            defence_after_shield(
                world,
                caster_oid,
                target_oid,
                base_defence,
                ignore_shield_defence,
            )
        }
        _ => defence_with_removal(
            world,
            caster_oid,
            target_oid,
            p_def_mod,
            ignore_shield_defence,
        ),
    };
    // `repeatCount`: for `PhysicalDamage` the defence and shield roll hold
    // for every hit; `PhysicalDamageByTargets` rolls them again per hit. Each
    // repeat past the first needs a `chanceToRepeat`% roll when set.
    let by_targets = matches!(kind, PhysicalSkill::ByTargets { .. });
    let (repeat_count, chance_to_repeat) = match kind {
        PhysicalSkill::Damage {
            repeat_count,
            chance_to_repeat,
            ..
        }
        | PhysicalSkill::ByTargets {
            repeat_count,
            chance_to_repeat,
            ..
        } => (repeat_count, chance_to_repeat),
        _ => (1, 0),
    };
    let mut defence = if by_targets {
        None
    } else {
        defence_roll(world)
    };
    for i in 0..repeat_count {
        if i > 0 && chance_to_repeat > 0 && world.roll(100) >= chance_to_repeat {
            break;
        }
        if by_targets {
            defence = defence_roll(world);
        }
        let crit = roll_physical_skill_crit(world, caster_oid, target_oid, critical_chance);
        let rand_roll = if random_dmg > 0 {
            world.roll(2 * random_dmg + 1) - random_dmg
        } else {
            0
        };
        let damage = match defence {
            None => 1.0,
            Some(defence) => {
                let abnormal_hit = match kind {
                    PhysicalSkill::Damage { abnormals, .. }
                    | PhysicalSkill::ByTargets { abnormals, .. } => {
                        has_any_abnormal(world, target_oid, abnormals)
                    }
                    _ => false,
                };
                // `PhysicalDamageByTargets`' crowd multiplier, ahead of the
                // abnormal power mod.
                let power = match kind {
                    PhysicalSkill::ByTargets {
                        target_multiplier,
                        max_target_multiplier,
                        ..
                    } => {
                        let hit = crowd_around(world, target_oid).min(max_target_multiplier);
                        if hit > 2 {
                            power * (1.0 - hit as f64 * target_multiplier)
                        } else {
                            power * 1.25
                        }
                    }
                    _ => power,
                };
                let (power, abnormal_damage) = match kind {
                    PhysicalSkill::Damage {
                        abnormal_damage_mod,
                        abnormal_power_mod,
                        ..
                    }
                    | PhysicalSkill::ByTargets {
                        abnormal_damage_mod,
                        abnormal_power_mod,
                        ..
                    } if abnormal_hit => (power * abnormal_power_mod, abnormal_damage_mod),
                    _ => (power, 1.0),
                };
                // `+ SKILL_POWER_ADD`, after the abnormal power mod.
                let power = power + skill_power_add(world, caster_oid);
                // `weaponMod` is **70 with a `+pAtk+power` bonus term** for a
                // ranged weapon, 77 for melee — the difference between an
                // archer's skill and a swordsman's.
                let ranged = crate::data::item_data::kinds::WeaponType::is_ranged(
                    crate::game_loop::combat::ranged::equipped_weapon_type(world, caster_oid)
                        .unwrap_or_default(),
                );
                let traits = match kind {
                    PhysicalSkill::Damage { .. } | PhysicalSkill::ByTargets { .. } => {
                        skill_trait_mod(world, caster_oid, target_oid, skill, true)
                    }
                    PhysicalSkill::HpLink | PhysicalSkill::Soul { .. } => {
                        skill_trait_mod_raw(world, caster_oid, target_oid, skill)
                    }
                };
                let damage = formulas::physical::calc_physical_skill_damage(
                    p_atk,
                    p_atk_mod,
                    defence,
                    1.0, // already folded into `defence` above
                    power,
                    formulas::physical::level_mod(level),
                    formulas::physical::random_damage_multiplier(rand_roll),
                    crit,
                    crate::game_loop::combat::crit_damage_skill(
                        world, caster_oid, target_oid, false,
                    ),
                    formulas::physical::skill_ss_mod(
                        ss,
                        crate::game_loop::combat::shots_bonus_of(world, caster_oid),
                        crate::game_loop::combat::soulshot_resistance_of(world, target_oid),
                    ),
                    ranged,
                ) * abnormal_damage
                    * attribute_mod(world, caster_oid, target_oid, skill)
                    * traits
                    * skill_power_mul(world, caster_oid, false)
                    * pvp_pve_bonus(world, caster_oid, target_oid, Some(skill));
                match kind {
                    PhysicalSkill::Damage {
                        races,
                        race_modifier,
                        ..
                    } => {
                        let damage =
                            if crate::game_loop::skills::conditions::race_of(world, target_oid)
                                .is_some_and(|r| races.contains(&r))
                            {
                                damage * race_modifier
                            } else {
                                damage
                            };
                        let crit_add = if crit {
                            crate::game_loop::combat::crit_damage_add_skill(
                                world, caster_oid, target_oid, false,
                            )
                        } else {
                            0.0
                        };
                        // Essence's AoE term, after the crit add.
                        super::aoe_damage(world, caster_oid, target_oid, skill, damage + crit_add)
                    }
                    PhysicalSkill::ByTargets {
                        races,
                        race_modifier,
                        ..
                    } => {
                        let damage =
                            if crate::game_loop::skills::conditions::race_of(world, target_oid)
                                .is_some_and(|r| races.contains(&r))
                            {
                                damage * race_modifier
                            } else {
                                damage
                            };
                        // Its AoE branch floors at 1 inside; outside it there
                        // is no floor at all.
                        if skill.is_bad() && skill.affect_limit(|n| world.roll(n)) > 0 {
                            super::aoe_damage(world, caster_oid, target_oid, skill, damage).max(1.0)
                        } else {
                            damage
                        }
                    }
                    PhysicalSkill::HpLink => {
                        let v = world
                            .objects
                            .get_component::<components::stats::Vitals>(&caster_oid)
                            .copied();
                        match v {
                            Some(v) if v.max_hp > 0 => {
                                damage * (-((v.cur_hp * 2.0) / v.max_hp as f64) + 2.0)
                            }
                            _ => damage,
                        }
                    }
                    PhysicalSkill::Soul { souls } => damage * (1.0 + souls as f64 * 0.048),
                }
            }
        };
        // `PhysicalDamage` alone hands `doAttack` a `Math.max(1, damage)`.
        let damage = match kind {
            PhysicalSkill::Damage { .. } => damage.max(1.0),
            _ => damage,
        };
        apply_skill_damage(
            world,
            caster_oid,
            target_oid,
            SkillHit {
                damage,
                physical: skill.magic_type == 0,
                crit,
                over_hit: skill.over_hit,
                skill_id: skill.id,
                skill_level: skill.level,
                skill_sub_level: skill.sub_level,
                cast_range: skill.cast_range,
                ..Default::default()
            },
        );
    }
}

/// `RealDamage.instant`: HP off the top — no CP soak, no damage events, no
/// modifiers — then `doDie` below 0.5 HP (never inside an Olympiad match),
/// and the caster's damage message.
pub(crate) fn real_damage(
    world: &mut World,
    caster_oid: i32,
    target_oid: i32,
    skill: &Skill,
    power: f64,
    per: bool,
) {
    use crate::game_loop::combat::is_npc_oid;
    if helpers::is_dead(world, target_oid)
        || world
            .objects
            .has_component::<crate::model::door::Door>(&target_oid)
        || crate::game_loop::npc::is_raid_npc(world, target_oid)
    {
        return;
    }
    if crate::game_loop::abnormal::is_hp_blocked(world, target_oid)
        || crate::game_loop::combat::damage_message::is_invul(world, target_oid)
    {
        return;
    }
    // `isNpc() && !isAttackable()`: a summon is not an `Npc`, a peaceful
    // Folk is not an `Attackable`.
    if is_npc_oid(target_oid)
        && crate::game_loop::servitor::owner_of(world, target_oid).is_none()
        && !crate::game_loop::npc::npc_template(world, target_oid)
            .is_some_and(|t| t.is_attackable_class())
    {
        return;
    }
    if !world.cfg.fake_players.aggro_fpc
        && crate::game_loop::npc::fake_player::is_fake_player(world, caster_oid)
        && crate::game_loop::npc::fake_player::is_fake_player(world, target_oid)
    {
        return;
    }
    let cur_hp = world
        .objects
        .get_component::<Vitals>(&target_oid)
        .map_or(0.0, |v| v.cur_hp);
    let damage = if per {
        let gap =
            (player_or_npc_level(world, caster_oid) - player_or_npc_level(world, target_oid)).abs();
        if gap >= 6 {
            return;
        }
        if gap >= 3 {
            ((cur_hp * power) / 100.0) / gap as f64
        } else {
            (cur_hp * power) / 100.0
        }
    } else {
        let resist = helpers::stat_mul(
            world,
            target_oid,
            crate::model::stats::Stat::RealDamageResist,
        );
        power - (power * (resist.min(1.8) - 1.0))
    };
    if damage > 0.0 {
        let undying = world
            .objects
            .get_component::<crate::model::components::player::AdminFlags>(&target_oid)
            .is_some_and(|f| f.undying);
        let new_hp = (cur_hp - damage).max(if undying { 1.0 } else { 0.0 });
        if let Some(v) = world.objects.get_component_mut::<Vitals>(&target_oid) {
            v.cur_hp = new_hp;
        }
        broadcast_vitals(world, target_oid);
        let is_player = world
            .objects
            .has_component::<crate::model::Player>(&target_oid);
        if new_hp < 0.5 {
            if is_player {
                if !crate::game_loop::olympiad::matches::olympiad_death(world, target_oid) {
                    crate::game_loop::death::player_do_die(world, target_oid, caster_oid);
                }
            } else {
                crate::game_loop::npc::npc_do_die(world, target_oid, caster_oid);
            }
        }
    }
    if world
        .objects
        .has_component::<crate::model::Player>(&caster_oid)
    {
        crate::game_loop::combat::damage_message::send_damage_message(
            world,
            caster_oid,
            target_oid,
            damage as i32,
            crate::game_loop::combat::DamageHit {
                skill: true,
                magic: skill.magic_type == 1,
                physical: skill.magic_type == 0,
                cast_range: skill.cast_range,
                skill_id: skill.id,
                skill_level: skill.level,
                skill_sub_level: skill.sub_level,
                ..Default::default()
            },
            Default::default(),
        );
    }
}

/// `PhysicalDamageByTargets`' crowd count: every object of
/// `World.getVisibleObjects()` strictly within 550 (3D) of `target`, the
/// target itself included (its own distance is 0). Java walks the whole
/// world; the 3×3×3 regions around the target hold everything that close.
fn crowd_around(world: &World, target: i32) -> i32 {
    let Some(p) = crate::game_loop::space::position::maybe_position(world, target) else {
        return 0;
    };
    let region = crate::world::region_of(p.x, p.y, p.z);
    let mut objects: Vec<i32> = world.players_visible_from(region).collect();
    objects.extend(world.npcs_visible_from(region));
    objects.extend(world.ground_items_visible_from(region));
    objects.extend(world.doors_visible_from(region));
    objects.extend(world.statics_visible_from(region));
    objects.sort_unstable();
    objects.dedup();
    objects
        .into_iter()
        .filter(|&oid| crate::geo::distance::inside_radius_3d(world, target, oid, 550.0))
        .count() as i32
}

/// `effected.hasAbnormalType(t)` for any `t` in `abnormals` — the check
/// `PhysicalDamage` and `FatalBlow` gate their abnormal bonus on.
pub(crate) fn has_any_abnormal(world: &World, target_oid: i32, abnormals: &[String]) -> bool {
    !abnormals.is_empty()
        && world
            .objects
            .get_component::<components::skills::Buffs>(&target_oid)
            .is_some_and(|b| b.0.iter().any(|e| abnormals.contains(&e.abnormal_type)))
}

/// Java `AttackableStatus.reduceHp` + `Attackable.setOverhitValues`: bank the
/// *excess* damage of a killing `<overHit>` blow, so the kill reward can pay a
/// bonus for it.
///
/// `excess = damage - currentHp`. A blow that fails to kill (negative excess)
/// **disarms** the state — as does any damage from a non-overhit skill — so the
/// record only ever survives on a corpse, and only from the blow that made it
/// one.
pub(crate) fn record_overhit(
    world: &mut World,
    caster_oid: i32,
    target_oid: i32,
    damage: f64,
    over_hit: bool,
) {
    use crate::model::components::combat::Overhit;
    if damage <= 0.0 {
        return;
    }
    let cur_hp = world
        .objects
        .get_component::<Vitals>(&target_oid)
        .map(|v| v.cur_hp)
        .unwrap_or(0.0);
    let excess = damage - cur_hp;
    if !over_hit || excess < 0.0 {
        world.objects.remove_component::<Overhit>(&target_oid);
        return;
    }
    world.objects.add_components(
        &target_oid,
        Overhit {
            damage: excess,
            attacker: caster_oid,
        },
    );
}

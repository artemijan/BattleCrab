use super::calc_general_trait_bonus;
use super::calc_weakness_bonus;
use super::calc_weapon_trait_bonus;
use super::creature_name;
use super::level_mod_of;
use super::pvp_pve_bonus;
use super::roll_physical_skill_crit;
use super::rolls::skill_power_add;
use super::rolls::skill_power_mul;
use crate::game_loop::{helpers, npc, skills};
use commons::number::ToNumber;
use data::model::components;
use data::model::components::stats::{CombatStats, Vitals};

use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::world::World;
use data::model::formulas;
use data::model::skill::Skill;
use data::model::skill::active_buff::ActiveBuff;
use data::model::skill::effects::SkillEffect;
use network::server_packets;

/// `calcShldUse` applied to a **skill's** defence term (Java's
/// `PhysicalAttack`/`EnergyAttack`/`calcBlowDamage` all share this shape).
///
/// Returns `None` on a **perfect block**, which the callers turn into a flat
/// **1** damage — Java expresses it as `defence = -1` and then skips the whole
/// damage branch, or `return 1` in `calcBlowDamage`. Otherwise the (possibly
/// shield-augmented) defence.
///
/// The roll is [`crate::game_loop::combat::roll_shield_use`]: two rolls even
/// when the target has no shield, no block from behind (round 7: this path
/// used to block from every angle), and the shielding player's message.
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
    let (shield_def, _, _, _) = crate::game_loop::combat::shield_stats(world, target_oid);
    match crate::game_loop::combat::roll_shield_use(world, attacker_oid, target_oid) {
        formulas::physical::SHIELD_PERFECT => None,
        formulas::physical::SHIELD_SUCCEED => Some(base_defence + shield_def),
        _ => Some(base_defence),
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
        .get_component::<data::model::door::Door>(&target_oid)
        .and_then(|d| world.data.door_data.get(d.door_id))
        .map_or(1.0, |t| f64::from(t.p_def).max(1.0))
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
/// damage/land-rate multiplier (`PLAN_G19_ATTRIBUTES.md`). With a skill element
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
            .map(|el| (el, f64::from(skill.attribute_value))),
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
    skill_element: Option<(data::model::stats::Element, f64)>,
) -> f64 {
    let (attack, element) = match skill_element {
        Some((el, value)) => (element_stat(world, caster_oid, el, false) + value, el),
        None => match attack_element(world, caster_oid) {
            Some(el) => (element_stat(world, caster_oid, el, false), el),
            None => return 1.0,
        },
    };
    let defence = element_stat(world, target_oid, element, true);
    formulas::land_rate::calc_attribute_bonus(attack, defence)
}

/// `Servitor.getAttack/DefenseElementValue` and `getAttackElement`: a
/// servitor answers with its owner's.
fn element_holder(world: &World, oid: i32) -> i32 {
    crate::game_loop::servitor::owner_of(world, oid).unwrap_or(oid)
}

/// `getAttackElement`: the weapon's attribute, else the strongest attack.
fn attack_element(world: &World, oid: i32) -> Option<data::model::stats::Element> {
    let oid = element_holder(world, oid);
    if let Some(mods) = world
        .objects
        .get_component::<components::stats::StatModifiers>(&oid)
    {
        return data::model::attributes::attack_element(mods);
    }
    data::model::attributes::strongest_attack(|el| element_stat(world, oid, el, false).to_i32())
}

/// What the NPC info pages print: `getAttackElement().name()`, its
/// `getAttackElementValue`, and the six `getDefenseElementValue`s in
/// [`Element::ALL`](data::model::stats::Element::ALL) order.
pub(crate) fn element_readout(world: &World, oid: i32) -> (&'static str, i32, [i32; 6]) {
    use data::model::stats::Element;
    let attack = attack_element(world, oid);
    let defence = Element::ALL.map(|el| element_stat(world, oid, el, true).to_i32());
    (
        attack.map_or("NONE", |el| el.into_str()),
        attack.map_or(0, |el| element_stat(world, oid, el, false).to_i32()),
        defence,
    )
}

/// One element stat (`*_POWER` / `*_RES`) read the `AttributeFinalizer` way,
/// as Java's `(int) getValue(stat)`: template base (NPCs) plus the worn gear
/// (players), then the merged modifiers. Players read their rebuilt
/// `StatModifiers`; NPCs keep none, so their active buffs are folded on read
/// (the abnormal-flags pattern), which is what lets Day of Doom's −50s bite a
/// mob.
fn element_stat(
    world: &World,
    oid: i32,
    element: data::model::stats::Element,
    defence: bool,
) -> f64 {
    let oid = element_holder(world, oid);
    let stat = element.attribute_stat(defence);
    let base = npc::npc_template(world, oid).map_or(0.0, |t| {
        if defence {
            f64::from(t.base_element_res[element.index()])
        } else {
            match t.base_attack_element {
                Some((el, v)) if el == element => f64::from(v),
                _ => 0.0,
            }
        }
    });
    if let Some(mods) = world
        .objects
        .get_component::<components::stats::StatModifiers>(&oid)
    {
        return f64::from(data::model::attributes::element_value(
            mods, element, defence, base,
        ));
    }
    let (add, mul) = npc_buff_stat(world, oid, stat);
    f64::from((base * mul + add).to_i32())
}

/// One stat's `(add, mul)` folded from an NPC's or a summon's active buffs —
/// they keep no `StatModifiers`, so what a buff puts on them is read here.
pub(crate) fn npc_buff_stat(world: &World, oid: i32, stat: data::model::stats::Stat) -> (f64, f64) {
    let (mut add, mut mul) = (0.0, 1.0);
    if let Some(buffs) = world
        .objects
        .get_component::<components::skills::Buffs>(&oid)
    {
        for b in &buffs.0 {
            for m in &b.effects {
                if m.stat == stat {
                    match m.mode {
                        data::model::stats::StatModifierType::Diff => add += m.amount,
                        data::model::stats::StatModifierType::Per => mul *= 1.0 + m.amount / 100.0,
                    }
                }
            }
        }
    }
    (add, mul)
}

/// The caster's magic attack — the `mAtk` term of every magic formula
/// (`calcMagicDam`, `calcMagicAffected`, `calcHeal`).
///
/// `0.0` for an object with no `CombatStats`, which is what the formulas want:
/// a caster that has left the world contributes nothing rather than panicking
/// mid-cast. The [`target_m_def`] counterpart.
pub(crate) fn caster_m_atk(world: &World, caster_oid: i32) -> f64 {
    world.comp_or(caster_oid, 0.0, |c: &CombatStats| c.m_atk)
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
        .get_component::<data::model::door::Door>(&target_oid)
        .and_then(|d| world.data.door_data.get(d.door_id))
        .map(|t| f64::from(t.m_def).max(1.0))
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
/// target and for `DoT` ticks. The counter damage itself is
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
    is_dot: bool,
) {
    /// Java `Formulas.MELEE_ATTACK_RANGE`.
    const MELEE_ATTACK_RANGE: i32 = 40;
    if is_dot {
        return;
    }
    let Some(skill) = skills::skill_by_id(world, skill_id, 1) else {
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
        data::model::stats::Stat::VengeanceSkillPhysicalDamage,
    );
    // Java rolls even when the chance is 0 (round 23: RNG shape).
    if f64::from(world.roll(100)) >= chance {
        return;
    }
    let (target_p_atk, attacker_p_def) = (
        world
            .objects
            .get_component::<components::stats::CombatStats>(&target_oid)
            .map_or(0.0, |c| c.p_atk),
        world
            .objects
            .get_component::<components::stats::CombatStats>(&attacker_oid)
            .map_or(0.0, |c| c.p_def)
            .max(1.0),
    );
    let counter = (target_p_atk * 873.0 / attacker_p_def)
        * calc_weapon_trait_bonus(world, attacker_oid, target_oid)
        * calc_general_trait_bonus(world, attacker_oid, target_oid, skill.trait_type, true)
        * attribute_mod(world, attacker_oid, target_oid, &skill);
    if counter <= 0.0 {
        return;
    }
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
            cast_range: skill.cast_range,
            skill_id: skill.id,
            overload: true,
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
#[derive(Clone, Copy, Default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "independent facts of one hit, named so that call sites cannot transpose them"
)]
pub(crate) struct SkillHit {
    /// Damage before the receiver's own reductions.
    pub damage: f64,
    /// The hit rolled a critical — `mcrit` for magic, `crit` for physical.
    pub crit: bool,
    pub is_magic: bool,
    /// Java `AttackableStatus.reduceHp` consults the skill's `<overHit>` here.
    /// Passed explicitly rather than re-read, because the damage value this
    /// needs only exists at the call site.
    pub over_hit: bool,
    /// `CreatureStatus.reduceHp`'s `isDOT` — a `DoT` tick (and only a `DoT` tick)
    /// still applies through `HP_BLOCK` (`isHpBlocked() && !(isDOT || …)`).
    /// Every instant-effect call site leaves this `false`; only
    /// `handle_dam_over_time_tick` sets it.
    pub is_dot: bool,
    /// The skill driving this hit, surfaced to quest `onAttack` handlers so they
    /// can distinguish a skill from a melee swing (Java's `onAttack(..., Skill)`).
    pub skill_id: i32,
    /// The skill's cast range — `reduceCurrentHp` zeroes a hit on a player the
    /// caster cannot see when it is positive.
    pub cast_range: i32,
    /// `doAttack`'s `directlyToHp` — Backstab's hit skips a player's CP.
    pub direct_to_hp: bool,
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
        over_hit,
        is_dot,
        skill_id,
        cast_range,
        direct_to_hp,
    } = hit;
    // The `doAttack` context every receiver below is handed.
    let hit = crate::game_loop::combat::DamageHit {
        dot: is_dot,
        skill: true,
        magic: is_magic,
        critical: crit,
        reflect: false,
        cast_range,
        skill_id,
        overload: false,
        direct_to_hp,
    };
    let damage = crate::game_loop::combat::do_attack_multipliers(
        world, caster_oid, target_oid, damage, is_dot,
    );
    record_overhit(world, caster_oid, target_oid, over_hit);
    // `Creature.doAttack` opens with "Check if fake players should aggro each
    // other": nothing below runs, the counter included.
    if crate::game_loop::npc::fake_player::spares(world, caster_oid, target_oid) {
        return;
    }
    // `Formulas.calcCounterAttack`, which Java runs from `reduceCurrentHp`
    // *before* the damage lands ("Counterattacks happen before damage
    // received") whenever a skill is involved (G34 S4).
    calc_counter_attack(world, caster_oid, target_oid, skill_id, is_dot);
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
            data::model::stats::Stat::VengeanceSkillMagicDamage,
            0.0,
        );
        // Rolled even at a 0 chance, as Java (round 23: RNG shape).
        if chance > f64::from(world.roll(100)) {
            crate::game_loop::combat::apply_physical_damage(
                world,
                target_oid,
                caster_oid,
                damage,
                crate::game_loop::combat::DamageHit {
                    magic: true,
                    reflect: true,
                    ..hit
                },
            );
            return;
        }
    }

    // A siege door: route the hit straight to the gate's HP (no CP/hate/AI
    // receivers) and refresh its HP bar.
    if world
        .objects
        .has_component::<data::model::door::Door>(&target_oid)
    {
        crate::game_loop::combat::apply_door_damage(
            world,
            caster_oid,
            target_oid,
            damage.to_i32(),
            hit,
        );
        return;
    }
    if !world
        .objects
        .has_component::<data::model::Player>(&target_oid)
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
    crate::game_loop::combat::apply_attack_hit(world, caster_oid, target_oid, damage, hit);
    world.quest_attack_skill = None;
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
    let has_visuals = !buff.abnormal_visuals.is_empty();
    match world
        .objects
        .get_component_mut::<components::skills::Buffs>(&target_oid)
    {
        Some(b) => {
            // `EffectList.addActive`'s stacking, the same verdict a player's
            // list takes: replace what it overrides, park an herb's victim
            // hidden, land hidden behind a stronger irreplaceable buff. The
            // caller already turned a refusal away.
            let verdict = data::model::player_buffs::stacking_verdict(
                &world.data,
                b,
                skill_id,
                buff.skill_level,
                &buff.abnormal_type,
                buff.abnormal_level,
                buff.effector_oid,
            );
            let mut buff = buff;
            match verdict {
                Some(v) => {
                    if v.lands_hidden {
                        buff.in_use = false;
                    }
                    for &idx in &v.hidden {
                        b.0[idx].in_use = false;
                    }
                    for &idx in v.removed.iter().rev() {
                        b.0.remove(idx);
                    }
                }
                None => b.0.retain(|x| x.skill_id != skill_id),
            }
            b.0.push(buff);
            data::model::player_buffs::unhide_buffs(b);
        }
        None => return,
    }
    refresh_after_npc_buff(world, target_oid, has_visuals);
}

/// What follows a buff landing on an NPC or coming off it: the stats are
/// recomputed, and the clients shown what changed. Without the last step a mob
/// or summon would keep the buffed speed on screen after the buff is gone.
pub(super) fn refresh_after_npc_buff(world: &mut World, target_oid: i32, has_visuals: bool) {
    let changed = recompute_npc_buffed_stats(world, target_oid);
    // `updateEffectList(true)`: a changed visual set goes out
    // (`updateAbnormalVisualEffects`), then the icons (a summon's
    // `PartySpelled`).
    if has_visuals {
        crate::game_loop::npc::object_info::update_abnormal_visual_effects(world, target_oid);
    }
    super::icons::update_effect_icons(world, target_oid);
    broadcast_target_buffs(world, target_oid);
    if changed {
        broadcast_npc_modified_stats(world, target_oid);
    }
}

/// Java `Creature.broadcastModifiedStats` for an NPC or a summon whose stats
/// a buff just moved: a creature that can no longer move stops (`isMoving()
/// && getMoveSpeed() <= 0` → `stopMove`), then every viewer gets its info
/// again — `NpcInfo` (a slowed or hasted mob would otherwise rubber-band
/// until it respawned), `ServerObjectInfo` at run speed 0, or for a summon
/// its owner's `PetInfo` and everyone's `SummonInfo`.
pub(crate) fn broadcast_npc_modified_stats(world: &mut World, oid: i32) {
    crate::game_loop::space::position::stop_if_halted(world, oid);
    npc::introduce_npc(world, oid);
}

/// A **summon** whose stats just changed has to tell the client, or a buff the
/// player cast deliberately appears to do nothing: Servitor Haste (attack
/// speed) and Servitor Wind Walk (movement speed) both land in fields
/// `PetInfo`/`SummonInfo` carry. The owner's `ABILITY_CHANGE` recompute sends
/// it unconditionally; a buff on the summon itself goes through
/// [`broadcast_npc_modified_stats`].
pub(crate) fn refresh_summon_info(world: &mut World, target_oid: i32) {
    let Some(owner) = crate::game_loop::servitor::owner_of(world, target_oid) else {
        return;
    };
    crate::game_loop::servitor::show_summon(world, owner, target_oid);
}

/// Push a creature's current buffs to every player who has it targeted (Java
/// `EffectList.updateEffectIcons` → `ExAbnormalStatusUpdateFromTarget` to the
/// status listeners) — this is what draws the buff icons under a target's HP
/// bar. Used for NPC targets; players get their own self bar separately.
pub(crate) fn broadcast_target_buffs(world: &mut World, target_oid: i32) {
    let now = world.tick;
    let pkt = match world
        .objects
        .get_component::<components::skills::Buffs>(&target_oid)
    {
        Some(buffs) => network::enter_world::ex_abnormal_status_update_from_target(
            target_oid,
            buffs,
            &world.data.skill_data,
            now,
        ),
        None => return,
    };
    for oid in crate::game_loop::combat::target::players_targeting(world, target_oid) {
        helpers::send_to_player(world, oid, pkt.clone());
    }
}

/// Rebuild an NPC's combat stats from its template + current buffs (see
/// `model::npc_stats::recompute_npc_stats_from_buffs`). `world.data` and `world.objects`
/// are disjoint fields, so the template ref and the mutable component borrow
/// coexist.
/// Returns whether a stat the client is shown moved (Java's non-empty
/// `changed` set, as far as `NpcInfo` / `PetInfo` carry it).
pub(crate) fn recompute_npc_buffed_stats(world: &mut World, target_oid: i32) -> bool {
    let Some(npc_id) = npc::npc_id_of(world, target_oid) else {
        return false;
    };
    let Some(t) = world.data.npc_data.get(npc_id) else {
        return false;
    };
    let shown = |world: &World| {
        let c = world
            .objects
            .get_component::<components::stats::CombatStats>(&target_oid)
            .copied()
            .unwrap_or_default();
        let s = world
            .objects
            .get_component::<components::stats::Speeds>(&target_oid)
            .map(|s| {
                [
                    s.run_spd,
                    s.walk_spd,
                    s.swim_run_spd,
                    s.swim_walk_spd,
                    s.move_multiplier,
                ]
            });
        let v = world
            .objects
            .get_component::<Vitals>(&target_oid)
            .map(|v| (v.max_hp, v.max_mp));
        (
            [c.p_atk, c.m_atk, c.p_def, c.m_def, c.crit_hit, c.m_crit_hit],
            [
                c.p_atk_spd,
                c.m_atk_spd,
                c.evasion,
                c.accuracy,
                c.magic_evasion,
                c.magic_accuracy,
            ],
            s,
            v,
        )
    };
    let before = shown(world);
    // Read the champion flag out before the multi-borrow below: a champion's
    // recomputed stats must keep their multipliers, or the first buff cast on
    // one would quietly strip them back to the ordinary template values.
    // Same for the raid flag: a raid boss (or a raid boss's minion) recomputing
    // after a buff must keep its raid multipliers.
    let champion_mods = data::model::npc_stats::NpcStatMods::of(
        &world.cfg,
        world
            .objects
            .get_component::<data::model::npc::Npc>(&target_oid)
            .is_some_and(|n| n.champion),
        t.is_raid() || crate::game_loop::npc::minions::is_raid_minion(world, target_oid),
    );
    let shared = crate::game_loop::servitor::ability_change_pump(world, target_oid);
    // A transformed NPC runs over the form's base values and level mod.
    let transformed =
        crate::game_loop::admin::transforms::npc_transformed_template(world, target_oid, t);
    let (t, champion_mods) = match &transformed {
        Some((form, level_mod)) => (
            form,
            data::model::npc_stats::NpcStatMods {
                level_mod: *level_mod,
                ..champion_mods
            },
        ),
        None => (t, champion_mods),
    };
    crate::game_loop::npc::recompute_npc_stats(
        &mut world.objects,
        &world.data,
        target_oid,
        t,
        champion_mods,
        shared,
    );
    shown(world) != before
}

/// Recompute a player's max HP/MP/CP from base + CON/MEN + gear + the current
/// buff modifier maps — Java's `Max{Hp,Mp,Cp}Finalizer`, which run inside the
/// same `recalculateStats`. The player's `recalculate_stats` only covers
/// combat/speed stats, so this must be called alongside any buff apply/remove
/// (clan skills, Clan Advent, GM buffs, …) or the HP/MP/CP stat modifiers those
/// carry never move the bar. Current values are only clamped *down* (Java
/// doesn't heal on a max increase). Callers already broadcast `UserInfo`.
pub(crate) fn recompute_max_vitals(world: &mut World, oid: i32) {
    use data::model::components::stats::{PlayerVitals, StatModifiers, Vitals};
    use data::model::inventory::Inventory;
    let Some(p) = world.objects.get_component::<data::model::Player>(&oid) else {
        return;
    };
    let (level, class_id, base_class_id) = (p.level, p.class_id, p.base_class_id);
    let t = world
        .data
        .player_templates
        .get_or_base(class_id, base_class_id)
        .cloned()
        .unwrap_or_default();
    let (max_hp, max_mana, max_combat) = {
        let Some(mods) = world.objects.get_component::<StatModifiers>(&oid) else {
            return;
        };
        let Some(base) = world
            .objects
            .get_component::<data::model::components::stats::BaseStats>(&oid)
        else {
            return;
        };
        let inv = world.objects.get_component::<Inventory>(&oid);
        (
            data::model::max_vitals::calc_max_hp(&world.data, &t, base, level, inv, mods),
            data::model::max_vitals::calc_max_mp(&world.data, &t, base, level, inv, mods),
            data::model::max_vitals::calc_max_cp(&world.data, &t, base, level, mods),
        )
    };
    if let Some(v) = world.objects.get_component_mut::<Vitals>(&oid) {
        v.max_hp = max_hp.to_i32();
        v.max_mp = max_mana.to_i32();
        if v.cur_hp > max_hp {
            v.cur_hp = max_hp;
        }
        if v.cur_mp > max_mana {
            v.cur_mp = max_mana;
        }
    }
    if let Some(pv) = world.objects.get_component_mut::<PlayerVitals>(&oid) {
        pv.max_cp = max_combat.to_i32();
        if pv.cur_cp > max_combat {
            pv.cur_cp = max_combat;
        }
    }
}

/// `effect.getTicks() * EFFECT_TICK_RATIO` expressed in whole game ticks
/// (`game_loop::TICK` = 100 ms): both the delay to the first `DoT` tick and the
/// interval between ticks (Java `scheduleAtFixedRate(task, period, period)`).
/// `0` when `ticks <= 0`, which suppresses scheduling.
pub(crate) fn dot_interval_ticks(ticks: i32, ratio_ms: i64) -> u64 {
    if ticks <= 0 || ratio_ms <= 0 {
        return 0;
    }
    (ticks.to_u64() * ratio_ms.to_u64()) / crate::game_loop::TICK.as_millis().to_u64()
}

/// Damage per `DoT` tick: `power * getTicksMultiplier()`, where
/// `getTicksMultiplier() = ticks * EFFECT_TICK_RATIO / 1000`
/// (`AbstractEffect`). Curse Poison lvl 1 (power 11, ticks 5) → `11 * 5 * 666 /
/// 1000 ≈ 36.6` every `5 * 666 = 3330 ms`.
pub(crate) fn dot_tick_damage(power: f64, ticks: i32, ratio_ms: i64) -> f64 {
    power * (f64::from(ticks) * ratio_ms.to_f64()) / 1000.0
}

/// Arm the first `DamOverTimeTick` for a skill carrying a `DamOverTime` effect
/// (Java `BuffInfo.scheduleEffects`). One recurring task per skill drives all
/// its `DoT` effects; the cadence comes from the first such effect (the one skill
/// with two, 1244 Freezing Flame, gives both the same ticks). A no-op for skills without a `DoT`.
pub(crate) fn schedule_dam_over_time(
    world: &mut World,
    caster_oid: i32,
    target_oid: i32,
    skill: &Skill,
    chain: u64,
) {
    let interval = skill
        .effects
        .iter()
        .find_map(|e| match e {
            SkillEffect::DamOverTime { ticks, .. }
            | SkillEffect::DamOverTimePercent { ticks, .. }
            | SkillEffect::MagicalDamageOverTime { ticks, .. }
            | SkillEffect::HealOverTime { ticks, .. }
            | SkillEffect::ManaDamOverTime { ticks, .. }
            | SkillEffect::MpConsumePerLevel { ticks, .. }
            | SkillEffect::Relax { ticks, .. }
            | SkillEffect::ChameleonRest { ticks, .. }
            | SkillEffect::ManaHealOverTime { ticks, .. }
            | SkillEffect::RecoverVitalityInPeaceZone { ticks, .. }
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
            chain,
        },
    );
}

/// A new tick chain for the `BuffInfo` `effector_oid` lands of `skill_id` on
/// `target_oid`: the older one of that key, if any, ends at its next tick.
pub(crate) fn new_tick_chain(
    world: &mut World,
    target_oid: i32,
    skill_id: i32,
    effector_oid: i32,
) -> u64 {
    use data::model::components::skills::TickChains;
    if !world.objects.has_component::<TickChains>(&target_oid) {
        world
            .objects
            .add_components(&target_oid, TickChains::default());
    }
    world
        .objects
        .get_component_mut::<TickChains>(&target_oid)
        .map_or(0, |c| {
            c.next += 1;
            c.live.insert((skill_id, effector_oid), c.next);
            c.next
        })
}

/// The latest tick chain armed for `skill_id` on `target_oid`, whoever cast
/// it; 0 before it has landed through the effect pipeline.
#[cfg(test)]
pub(crate) fn tick_chain(world: &World, target_oid: i32, skill_id: i32) -> u64 {
    world
        .objects
        .get_component::<data::model::components::skills::TickChains>(&target_oid)
        .and_then(|c| {
            c.live
                .iter()
                .filter(|((id, _), _)| *id == skill_id)
                .map(|(_, v)| *v)
                .max()
        })
        .unwrap_or(0)
}

/// The effector of the `BuffInfo` whose current tick chain is `chain` — `None`
/// once that buff is gone or has landed again since (a stale chain).
pub(crate) fn tick_chain_owner(
    world: &World,
    target_oid: i32,
    skill_id: i32,
    chain: u64,
) -> Option<i32> {
    let effector = world
        .objects
        .get_component::<data::model::components::skills::TickChains>(&target_oid)?
        .live
        .iter()
        .find(|((id, _), v)| *id == skill_id && **v == chain)
        .map(|((_, effector), _)| *effector)?;
    world
        .objects
        .get_component::<components::skills::Buffs>(&target_oid)?
        .0
        .iter()
        .any(|b| b.skill_id == skill_id && b.effector_oid == effector)
        .then_some(effector)
}

/// Whether a tick armed under `chain` is still its buff's current one.
pub(crate) fn tick_chain_live(world: &World, target_oid: i32, skill_id: i32, chain: u64) -> bool {
    tick_chain_owner(world, target_oid, skill_id, chain).is_some()
}

/// Java's stolen `BuffInfo` names the victim as its effector: move the
/// `effector`'s copy of `skill_id` on `object_id` — its entry, tick chain and
/// finish task — to `to`.
pub(crate) fn restamp_effector(
    world: &mut World,
    object_id: i32,
    skill_id: i32,
    from: i32,
    to: i32,
) {
    let Some(expires_at_tick) = world
        .objects
        .get_component_mut::<components::skills::Buffs>(&object_id)
        .and_then(|b| {
            b.0.iter_mut()
                .find(|x| x.skill_id == skill_id && x.effector_oid == from)
        })
        .map(|entry| {
            entry.effector_oid = to;
            entry.expires_at_tick
        })
    else {
        return;
    };
    if let Some(c) = world
        .objects
        .get_component_mut::<data::model::components::skills::TickChains>(&object_id)
        && let Some(chain) = c.live.remove(&(skill_id, from))
    {
        c.live.insert((skill_id, to), chain);
    }
    if expires_at_tick != u64::MAX {
        world.scheduler.schedule(
            expires_at_tick,
            ScheduledTask::BuffExpire {
                player_object_id: object_id,
                skill_id,
                effector_oid: to,
            },
        );
    }
}

pub(crate) fn broadcast_vitals(world: &mut World, target_oid: i32) {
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
                true,
                0,
                &[
                    (
                        server_packets::status_update_type::CUR_HP,
                        v.cur_hp.to_i32(),
                    ),
                    (
                        server_packets::status_update_type::CUR_MP,
                        v.cur_mp.to_i32(),
                    ),
                ],
            ),
        );
    }
    crate::game_loop::party::notify_party_vitals(world, target_oid);
}

/// Which of the three physical-skill handlers [`physical_attack`] is running —
/// they share Java's `77·((pAtk·pAtkMod)·levelMod + power + rangedBonus) /
/// defence` core and differ only in the terms around it.
#[derive(Clone, Copy)]
pub(crate) enum PhysicalSkill<'a> {
    /// `PhysicalDamage`: the abnormal power/damage mods, the guarded
    /// `generalTraitMod`, the race mod, then `+critPSkillAdd` and `max(1, …)`.
    Damage {
        abnormals: &'a [String],
        abnormal_damage_mod: f64,
        abnormal_power_mod: f64,
        races: &'a [data::enums::Race],
        race_modifier: f64,
    },
    /// `PhysicalDamageHpLink`: a raw `generalTraitMod`, then
    /// `−(curHp·2 / maxHp) + 2` keyed on the **caster's** missing HP — at full
    /// health that is 0, so Fatal Counter fired by a healthy archer does
    /// nothing at all.
    HpLink,
    /// `PhysicalSoulDamage`: a raw `generalTraitMod` and `1 + souls·0.048`.
    Soul { souls: i32 },
    /// `PhysicalDamageWeaponBonus`: the guarded `generalTraitMod` and the
    /// bonus for the caster's attack type, already looked up.
    WeaponBonus { bonus: f64 },
    /// `PhysicalDamageSaveHp`: a raw `generalTraitMod`, then the cut that
    /// leaves the target `save_hp` percent of its max HP.
    SaveHp { save_hp: f64 },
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
    ss: bool,
    power: f64,
    p_atk_mod: f64,
    p_def_mod: f64,
    critical_chance: f64,
    ignore_shield_defence: bool,
    kind: PhysicalSkill<'_>,
) {
    let (p_atk, level_mod, random_dmg) = {
        let cs = world
            .objects
            .get_component::<components::stats::CombatStats>(&caster_oid);
        let p_atk = cs.map_or(0.0, |c| c.p_atk);
        let random_dmg = cs.map_or(0, |c| c.random_dmg);
        (p_atk, level_mod_of(world, caster_oid), random_dmg)
    };
    // Java folds `pDefMod` in *before* the shield add, so the shield's own
    // sDef is never scaled by it.
    let base_defence = target_p_def(world, target_oid) * p_def_mod;
    let defence = defence_after_shield(
        world,
        caster_oid,
        target_oid,
        base_defence,
        ignore_shield_defence,
    );
    let crit = roll_physical_skill_crit(world, caster_oid, critical_chance);
    let rand_roll = if random_dmg > 0 {
        world.roll(2 * random_dmg + 1) - random_dmg
    } else {
        0
    };
    let damage = match defence {
        None => 1.0,
        Some(defence) => {
            let abnormal_hit = match kind {
                PhysicalSkill::Damage { abnormals, .. } => {
                    has_any_abnormal(world, target_oid, abnormals)
                }
                _ => false,
            };
            let (power, abnormal_damage) = match kind {
                PhysicalSkill::Damage {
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
            // archer's skill and a swordsman's. `getAttackType()`, so an NPC
            // archer's template `BOW` counts too (round 7).
            let ranged = crate::game_loop::combat::ranged::is_ranged(
                crate::game_loop::combat::ranged::attack_type(world, caster_oid),
            );
            let traits = match kind {
                PhysicalSkill::Damage { .. } | PhysicalSkill::WeaponBonus { .. } => {
                    skill_trait_mod(world, caster_oid, target_oid, skill, true)
                }
                PhysicalSkill::HpLink
                | PhysicalSkill::Soul { .. }
                | PhysicalSkill::SaveHp { .. } => {
                    skill_trait_mod_raw(world, caster_oid, target_oid, skill)
                }
            };
            let damage = formulas::physical::calc_physical_skill_damage(
                p_atk,
                p_atk_mod,
                defence,
                1.0, // already folded into `defence` above
                power,
                level_mod,
                formulas::physical::random_damage_multiplier(rand_roll),
                crit,
                crate::game_loop::combat::crit_damage_skill(world, caster_oid, target_oid, false),
                formulas::physical::skill_ss_mod(
                    ss,
                    crate::game_loop::combat::shots_bonus_of(world, caster_oid),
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
                        if crate::game_loop::skills::conditions::state::race_of(world, target_oid)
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
                    damage + crit_add
                }
                PhysicalSkill::HpLink => {
                    let v = world
                        .objects
                        .get_component::<components::stats::Vitals>(&caster_oid)
                        .copied();
                    match v {
                        Some(v) if v.max_hp > 0 => {
                            damage * (-((v.cur_hp * 2.0) / f64::from(v.max_hp)) + 2.0)
                        }
                        _ => damage,
                    }
                }
                PhysicalSkill::Soul { souls } => damage * (1.0 + f64::from(souls) * 0.048),
                PhysicalSkill::WeaponBonus { bonus } => damage * bonus,
                PhysicalSkill::SaveHp { .. } => damage,
            }
        }
    };
    // `PhysicalDamage` alone hands `doAttack` a `Math.max(1, damage)`.
    // `PhysicalDamageSaveHp` cuts its damage — a perfect block's 1 included —
    // so `curHp - damage` stays at or above `maxHp · saveHp / 100`.
    //
    // F33: a target already under that line makes Java's cut negative, and
    // `PlayerStatus.reduceHp` takes `curHp - damage`, so the "damage" heals a
    // player (an NPC's `reduceHp` skips a value ≤ 0). The port floors it at 0.
    let damage = match kind {
        PhysicalSkill::Damage { .. } => damage.max(1.0),
        PhysicalSkill::SaveHp { save_hp } => {
            match world
                .objects
                .get_component::<components::stats::Vitals>(&target_oid)
            {
                Some(v) => {
                    let min_hp = f64::from(v.max_hp) * save_hp / 100.0;
                    if v.cur_hp - damage < min_hp {
                        (v.cur_hp - min_hp).max(0.0)
                    } else {
                        damage
                    }
                }
                None => damage,
            }
        }
        _ => damage,
    };
    apply_skill_damage(
        world,
        caster_oid,
        target_oid,
        SkillHit {
            damage,
            crit,
            over_hit: skill.over_hit,
            skill_id: skill.id,
            cast_range: skill.cast_range,
            ..Default::default()
        },
    );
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

/// The damage handlers' `if (_overHit && effected.isAttackable())
/// effected.asAttackable().overhitEnabled(true)`: arm the over-hit on a mob.
/// The excess and the attacker are settled where `AttackableStatus.reduceHp`
/// puts them, at the HP cut (`combat::npc_receive_damage`), from the value
/// that actually lands; a blow that fails to kill disarms it there.
pub(crate) fn record_overhit(world: &mut World, caster_oid: i32, target_oid: i32, over_hit: bool) {
    use data::model::components::combat::Overhit;
    if !over_hit
        || !crate::game_loop::npc::npc_template(world, target_oid)
            .is_some_and(data::npc_data::NpcTemplate::is_attackable_class)
    {
        return;
    }
    world.objects.add_components(
        &target_oid,
        Overhit {
            damage: 0.0,
            attacker: caster_oid,
        },
    );
}

/// `RealDamage.instant`: HP off the top — no CP soak, no damage events, no
/// modifiers — then `doDie` below 0.5 HP (never for a player in an Olympiad
/// match, who is left at 0), and the caster's damage message. Salvation's
/// `PER` has none of Essence's level-gap scaling. The fake-player gate has
/// nothing to gate: there are no fake players on this branch.
pub(crate) fn real_damage(
    world: &mut World,
    caster_oid: i32,
    target_oid: i32,
    skill: &Skill,
    power: f64,
    per: bool,
) {
    use crate::game_loop::combat::is_npc_oid;
    use data::model::components::stats::Vitals;
    if helpers::is_dead(world, target_oid)
        || world
            .objects
            .has_component::<data::model::door::Door>(&target_oid)
        || npc::is_raid_npc(world, target_oid)
    {
        return;
    }
    // `isHpBlocked() || isInvul()`.
    if crate::game_loop::skills::abnormal::is_hp_blocked(world, target_oid)
        || crate::game_loop::combat::damage_message::is_invul(world, target_oid)
    {
        return;
    }
    // `isNpc() && !isAttackable()`: a summon is not an `Npc`, a peaceful
    // Folk is not an `Attackable`.
    if is_npc_oid(target_oid)
        && crate::game_loop::servitor::owner_of(world, target_oid).is_none()
        && !npc::npc_template(world, target_oid)
            .is_some_and(data::npc_data::NpcTemplate::is_attackable_class)
    {
        return;
    }
    // "Check if fake players should aggro each other."
    if crate::game_loop::npc::fake_player::spares(world, caster_oid, target_oid) {
        return;
    }
    let cur_hp = world
        .objects
        .get_component::<Vitals>(&target_oid)
        .map_or(0.0, |v| v.cur_hp);
    let damage = if per {
        (cur_hp * power) / 100.0
    } else {
        let resist = helpers::stat_mul(
            world,
            target_oid,
            data::model::stats::Stat::RealDamageResist,
        );
        power - (power * (resist.min(1.8) - 1.0))
    };
    if damage > 0.0 {
        let undying = crate::game_loop::combat::damage_message::is_undying(world, target_oid);
        let new_hp = (cur_hp - damage).max(if undying { 1.0 } else { 0.0 });
        if let Some(v) = world.objects.get_component_mut::<Vitals>(&target_oid) {
            v.cur_hp = new_hp;
        }
        super::broadcast_vitals(world, target_oid);
        let is_player = world
            .objects
            .has_component::<data::model::Player>(&target_oid);
        if new_hp < 0.5 {
            // `!effected.isPlayer() || !isInOlympiadMode()`: a player in a
            // match stays standing at 0 HP.
            if is_player {
                // Java skips `doDie` for an Olympiad fighter but, having set the
                // HP directly, never reaches `PlayerStatus.reduceHp`'s fall, so
                // the fighter stands at 0 HP (J, fixed): `player_do_die` makes
                // them fall as the match means.
                crate::game_loop::death::player_do_die(world, target_oid, caster_oid);
            } else {
                npc::death::npc_do_die(world, target_oid, caster_oid);
            }
        }
    }
    if world
        .objects
        .has_component::<data::model::Player>(&caster_oid)
    {
        crate::game_loop::combat::send_damage_message(
            world,
            caster_oid,
            target_oid,
            damage.to_i32(),
            crate::game_loop::combat::DamageHit {
                magic: skill.magic_type == 1,
                cast_range: skill.cast_range,
                skill_id: skill.id,
                ..crate::game_loop::combat::DamageHit::SKILL
            },
        );
        crate::game_loop::olympiad::matches::add_damage(
            world,
            caster_oid,
            target_oid,
            damage.to_i32(),
        );
    }
}

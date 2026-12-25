//! Physical skill hits: `FatalBlow` (blow), `Lethal` and `EnergyAttack`.

use super::CastCtx;
use crate::game_loop::skills::effects;
use crate::game_loop::world::World;
use crate::game_loop::{helpers, npc};
use data::model::components::stats::{CombatStats, Vitals};
use data::model::formulas;
use data::model::skill::Skill;
use network::server_packets::{SmParam, sm_ids};

pub(in crate::game_loop::skills) fn blow(
    world: &mut World,
    ctx: &CastCtx,
    skill: &Skill,
    power: f64,
    chance_boost: f64,
    critical_chance: Option<f64>,
    backstab: bool,
) {
    let CastCtx {
        caster_oid,
        target_oid,
        ss,
        ..
    } = *ctx;
    use data::model::components::space::Position as PosComp;
    // Attacker position relative to the target's facing (for the
    // land roll's positional bonus, the blow's back/side damage
    // bonus, and Backstab's flank requirement).
    let (Some(a), Some(t)) = (
        world.objects.get_component::<PosComp>(&caster_oid).copied(),
        world.objects.get_component::<PosComp>(&target_oid).copied(),
    ) else {
        return;
    };
    let position = data::model::movement::get_position(a.x, a.y, t.x, t.y, t.heading);

    // Backstab must land from outside the target's front arc
    // (`!isInFrontOf`). A front Backstab silently fails, like Java's
    // `calcSuccess == false` — no `doAttack`, no message.
    if backstab && position == data::model::movement::Position::Front {
        return;
    }

    let (p_atk, random_dmg, blow_rate_mod) = {
        let cs = world.objects.get_component::<CombatStats>(&caster_oid);
        let p_atk = cs.map(|c| c.p_atk).unwrap_or(0.0);
        let random_dmg = cs.map(|c| c.random_dmg).unwrap_or(0);
        // `Stat.BLOW_RATE` (`FatalBlowRate` — Focus Death, Critical
        // Blow, Mortal Strike, Assassination), default 1.0.
        let blow_rate_mod =
            helpers::stat_mul(world, caster_oid, data::model::stats::Stat::BlowRate);
        (p_atk, random_dmg, blow_rate_mod)
    };
    // Java `calcBlowSuccess` reads `weaponCritical` — the active weapon's raw
    // `critRate` stat (no DEX bonus, no ×10 finalize). A bare-handed player's
    // `getActiveWeaponItem()` is their fist template (`findFistsWeaponItem`
    // of the login class: critRate 6, the Orc Shaman Fist 8); NPC casters use
    // their template's `baseCritRate`.
    let weapon_crit = {
        // A pet's is its own weapon (`Pet.getActiveWeaponItem`).
        let rhand = crate::game_loop::combat::attack::active_weapon_id(world, caster_oid);
        let rhand = match world
            .objects
            .get_component::<data::model::Player>(&caster_oid)
        {
            Some(p) if rhand == 0 => p.fists_item_id(),
            _ => rhand,
        };
        let from_weapon = (rhand != 0)
            .then(|| world.data.item_data.item_stats(rhand))
            .flatten()
            .and_then(|st| {
                st.bonuses
                    .iter()
                    .find(|(s, _)| *s == data::model::stats::Stat::CriticalRate)
                    .map(|(_, v)| *v)
            });
        from_weapon.unwrap_or_else(|| {
            if let Some(p) = world
                .objects
                .get_component::<data::model::Player>(&caster_oid)
            {
                world
                    .data
                    .player_templates
                    .get(p.class_id)
                    .map_or(4.0, |t| t.base_crit_rate as f64)
            } else {
                npc::npc_template(world, caster_oid).map_or(4.0, |t| t.base_crit_rate)
            }
        })
    };

    // `calcBlowSuccess`: does the blow land? A miss is silent
    // (Java's `calcSuccess == false` skips the whole effect).
    let landed = formulas::physical::calc_blow_success(
        weapon_crit,
        position,
        crate::game_loop::combat::crit_rate_position_mul(world, caster_oid, position),
        a.z,
        t.z,
        chance_boost,
        blow_rate_mod,
        world.cfg.character.blow_rate_chance_limit,
        world.roll(100),
    );
    if !landed {
        return;
    }
    // `effector.isAlikeDead()` — `instant`'s first line, past `calcSuccess`.
    if helpers::is_alike_dead(world, caster_oid) {
        return;
    }

    // `calcBlowDamage` opens on the shield switch: a normal block
    // adds the shield's sDef, a perfect one `return 1` outright.
    // Blows carry no `ignoreShieldDefence` — the parameter does not
    // exist on this formula, so the roll always happens.
    let defence = effects::defence_after_shield(
        world,
        caster_oid,
        target_oid,
        effects::target_p_def(world, target_oid),
        false,
    );
    let rand_roll = if random_dmg > 0 {
        world.roll(2 * random_dmg + 1) - random_dmg
    } else {
        0
    };
    let mut damage = match defence {
        None => 1.0,
        Some(defence) => {
            let mut d = formulas::physical::calc_blow_damage(
                p_atk,
                // `skillPower = power + SKILL_POWER_ADD`.
                power + effects::rolls::skill_power_add(world, caster_oid),
                defence,
                position,
                formulas::physical::random_damage_multiplier(rand_roll),
                ss,
                // `Stat.SHOTS_BONUS` — the enchant-scaled shot multiplier
                // (`ShotsBonusFinalizer`), read live off the attacker.
                crate::game_loop::combat::shots_bonus_of(world, caster_oid),
                // `cdMult` and `cdPatk` — the crit-damage block a dagger
                // scales with. Without them Death Whisper and its family did
                // nothing to a blow while working on ordinary swings.
                crate::game_loop::combat::blow_crit_damage(world, caster_oid, target_oid, position),
            );
            // `calcBlowDamage`'s `attributeMod` + trait terms.
            d *= effects::attribute_mod(world, caster_oid, target_oid, skill);
            d *= effects::skill_trait_mod_raw(world, caster_oid, target_oid, skill);
            d *= effects::pvp_pve_bonus(world, caster_oid, target_oid, Some(skill));
            d
        }
    };
    // FatalBlow/Backstab double on a `calcCrit` roll; SoulBlow
    // (`critical_chance == None`) doesn't. The roll sits in the handler,
    // after `calcBlowDamage` has returned — so a perfect block's 1 doubles
    // to 2 like any other result (round 7: the port left it at 1).
    if let Some(cc) = critical_chance
        && effects::roll_physical_skill_crit(world, caster_oid, cc)
    {
        damage *= 2.0;
    }
    // `SoulBlow`'s boost: `1 + min(souls, soulMaxConsumeCount)·0.048` for a
    // player caster. The cast already spent its souls at `finishSkill`, so
    // this reads what is left — Java's order. Applied to the perfect-block 1
    // too, as Java multiplies whatever `calcBlowDamage` returned.
    if critical_chance.is_none()
        && skill.soul_max_consume_count > 0
        && world
            .objects
            .has_component::<data::model::Player>(&caster_oid)
    {
        let souls =
            effects::souls::charged_souls(world, caster_oid).min(skill.soul_max_consume_count);
        damage *= 1.0 + f64::from(souls) * 0.048;
    }
    // Java passes `critical = true` to `doAttack` for every blow, so
    // it always shows as a critical hit; Backstab alone passes
    // `directlyToHp = true`, so a player's CP does not soak it.
    effects::apply_skill_damage(
        world,
        caster_oid,
        target_oid,
        effects::SkillHit {
            damage,
            crit: true,
            direct_to_hp: backstab,
            over_hit: skill.over_hit,
            skill_id: skill.id,
            cast_range: skill.cast_range,
            ..Default::default()
        },
    );
}

pub(in crate::game_loop::skills) fn lethal(
    world: &mut World,
    ctx: &CastCtx,
    skill: &Skill,
    full_lethal: f64,
    half_lethal: f64,
) {
    let CastCtx {
        caster_oid,
        target_oid,
        ..
    } = *ctx;
    // `effector.isPlayer() && !getAccessLevel().canGiveDamage()`.
    if world
        .objects
        .get_component::<data::model::Player>(&caster_oid)
        .is_some_and(|p| !p.access_level_def(&world.data).give_damage)
    {
        return;
    }
    // `skill.getMagicLevel() < effected.getLevel() - 6`: silently
    // refused against a target too far above the skill's level.
    let target_level = effects::creature_level(world, target_oid);
    if skill.magic_level < target_level - 6 {
        return;
    }
    // `isLethalable()` is false for four things in Java, and all four are
    // covered here: `Door` and `RaidBoss` and `GrandBoss` set it in their
    // constructors, and the `NonLethalableNpcs` script sets it on the siege
    // Headquarters. `is_raid()` matches the `GrandBoss` type name as well as
    // `RaidBoss`, so the grand bosses need no separate test.
    let is_raid = npc::is_raid_npc(world, target_oid);
    if is_raid
        || world
            .objects
            .has_component::<data::model::door::Door>(&target_oid)
        || world
            .objects
            .has_component::<data::model::components::combat::NotLethalable>(&target_oid)
    {
        return;
    }
    // `isHpBlocked()` (Celestial Shield, …): a landed `DamageBlock`
    // refuses this too, now that it's modeled.
    if crate::game_loop::skills::abnormal::is_hp_blocked(world, target_oid) {
        return;
    }
    if crate::game_loop::skills::abnormal::duelist_fury_shields(world, caster_oid, target_oid) {
        return;
    }
    // None of the four outcome messages below take parameters
    // (`"Lethal Strike!"`, `"Half-Kill!"`, …).
    // `effector.sendPacket`: a summon forwards it to its owner.
    let caster_client = helpers::client_for_player(world, caster_oid).or_else(|| {
        crate::game_loop::servitor::owner_of(world, caster_oid)
            .and_then(|owner| helpers::client_for_player(world, owner))
    });
    let is_player_target = world
        .objects
        .get_component::<data::model::Player>(&target_oid)
        .is_some();
    // `effected.isMonster() || effected.isSummon()` — the only non-players
    // whose HP a lethal touches; a guard or other plain `Attackable` keeps it
    // (the caster still hears the strike).
    let hp_target = !is_player_target
        && (npc::npc_template(world, target_oid).is_some_and(|t| t.is_monster())
            || crate::game_loop::servitor::owner_of(world, target_oid).is_some());
    // `Lethal.instant`'s `chanceMultiplier` — **both** halves:
    // `calcAttributeBonus * calcGeneralTraitBonus(…, false)`. It
    // scales the full- and half-kill chances alike, so a victim
    // resisting the skill's element or trait is correspondingly
    // harder to execute.
    let lethal_amod = effects::attribute_mod(world, caster_oid, target_oid, skill)
        * effects::calc_general_trait_bonus(world, caster_oid, target_oid, skill.trait_type, false);
    // "Calculate instant kill resistance first": `Rnd.get(100) <
    // getValue(INSTANT_KILL_RESIST, 0)` (base 0, so the flat add) evades the
    // whole execution. Both lines go through `sendPacket`, which a summon
    // forwards to its owner and an NPC drops.
    let resist = helpers::stat_add(
        world,
        target_oid,
        data::model::stats::Stat::InstantKillResist,
    );
    if f64::from(world.roll(100)) < resist {
        let recipient = |oid: i32| {
            if world.objects.has_component::<data::model::Player>(&oid) {
                Some(oid)
            } else {
                crate::game_loop::servitor::owner_of(world, oid)
            }
        };
        let (target_name, caster_name) = (
            effects::creature_name(world, target_oid),
            effects::creature_name(world, caster_oid),
        );
        if let Some(to) = recipient(target_oid) {
            helpers::send_sm_to_player(
                world,
                to,
                sm_ids::C1_HAS_EVADED_C2_S_ATTACK,
                &[
                    SmParam::Text(target_name),
                    SmParam::Text(caster_name.clone()),
                ],
            );
        }
        if let Some(to) = recipient(caster_oid) {
            helpers::send_sm_to_player(
                world,
                to,
                sm_ids::C1_S_ATTACK_WENT_ASTRAY,
                &[SmParam::Text(caster_name)],
            );
        }
        return;
    }
    // `Rnd.get(100) < chance` against the unrounded `double` (round 7: the
    // port truncated the chance first, so 5.5 % lost the roll of 5).
    if f64::from(world.roll(100)) < full_lethal * lethal_amod {
        if is_player_target {
            if let Some(v) = world
                .objects
                .get_component_mut::<data::model::components::stats::PlayerVitals>(&target_oid)
            {
                v.cur_cp = 1.0;
            }
            if let Some(v) = world.objects.get_component_mut::<Vitals>(&target_oid) {
                v.cur_hp = 1.0;
            }
            helpers::send_sm_bare_to_player(world, target_oid, sm_ids::LETHAL_STRIKE);
        } else if hp_target && let Some(v) = world.objects.get_component_mut::<Vitals>(&target_oid)
        {
            v.cur_hp = 1.0;
        }
        effects::broadcast_vitals(world, target_oid);
        if let Some(client_id) = caster_client {
            helpers::send_sm_bare_to_client(world, client_id, sm_ids::HIT_WITH_LETHAL_STRIKE);
        }
    } else if f64::from(world.roll(100)) < half_lethal * lethal_amod {
        if is_player_target {
            if let Some(v) = world
                .objects
                .get_component_mut::<data::model::components::stats::PlayerVitals>(&target_oid)
            {
                v.cur_cp = 1.0;
            }
            helpers::send_sm_bare_to_player(world, target_oid, sm_ids::HALF_KILL);
            helpers::send_sm_bare_to_player(
                world,
                target_oid,
                sm_ids::YOUR_CP_WAS_DRAINED_BECAUSE_YOU_WERE_HIT_WITH_A_HALF_KILL_SKILL,
            );
        } else if hp_target && let Some(v) = world.objects.get_component_mut::<Vitals>(&target_oid)
        {
            v.cur_hp *= 0.5;
        }
        effects::broadcast_vitals(world, target_oid);
        if let Some(client_id) = caster_client {
            helpers::send_sm_bare_to_client(world, client_id, sm_ids::HALF_KILL);
        }
    }
    // "No matter if lethal succeeded or not, its reflected." — Java's own
    // comment. The counter sits *outside* the if/else chain, so a lethal that
    // rolled nothing still bounces off a Vengeance.
    //
    // This is Java's **second** counter roll for the same cast, not a
    // duplicate: `reduceCurrentHp` already ran one for the skill's damage
    // effect, and `Lethal.instant` adds another. Java has exactly those two
    // call sites, so every reachable lethal carrier on this dist — all of them
    // pair Lethal with FatalBlow/Backstab/PhysicalAttack — counters twice
    // there as well. Suppressing the second would be the deviation.
    crate::game_loop::skills::effects::damage::calc_counter_attack(
        world, caster_oid, target_oid, skill.id, false,
    );
}

pub(in crate::game_loop::skills) fn energy_attack(
    world: &mut World,
    ctx: &CastCtx,
    skill: &Skill,
    power: f64,
    critical_chance: f64,
    p_def_mod: f64,
    charge_consume: i32,
    ignore_shield_defence: bool,
) {
    let CastCtx {
        caster_oid,
        target_oid,
        ss,
        ..
    } = *ctx;
    // Player casters only. `charge = min(chargeConsume, player.charges)` —
    // pre-clamped, so Java's `decreaseCharges` (which only fails when asked
    // to remove more than the player has) never actually refuses here.
    let Some(cur) = world
        .objects
        .get_component::<data::model::Player>(&caster_oid)
        .map(|p| p.charges)
    else {
        return;
    };
    let charge = charge_consume.min(cur);
    effects::charges::decrease_charges(world, caster_oid, charge);
    let p_atk = world
        .objects
        .get_component::<CombatStats>(&caster_oid)
        .map(|c| c.p_atk)
        .unwrap_or(0.0);
    let level_mod = effects::level_mod_of(world, caster_oid);
    let base_defence = effects::target_p_def(world, target_oid) * p_def_mod;
    let defence = effects::defence_after_shield(
        world,
        caster_oid,
        target_oid,
        base_defence,
        ignore_shield_defence,
    );
    let crit = effects::roll_physical_skill_crit(world, caster_oid, critical_chance);
    // `energyChargesBoost = 1 + (charge * 0.1)` — 10% bonus damage
    // per charge spent, the whole point of building Force first.
    let energy_charges_boost = 1.0 + charge as f64 * 0.1;
    let damage = match defence {
        None => 1.0,
        Some(defence) => {
            formulas::physical::calc_physical_skill_damage(
                p_atk,
                1.0, // no separate pAtkMod term in Java's EnergyAttack formula
                defence,
                1.0, // already folded into `defence` above
                power + effects::rolls::skill_power_add(world, caster_oid),
                level_mod,
                1.0, // no random-damage term in Java's EnergyAttack formula
                crit,
                crate::game_loop::combat::crit_damage_skill(world, caster_oid, target_oid, false),
                formulas::physical::skill_ss_mod(
                    ss,
                    crate::game_loop::combat::shots_bonus_of(world, caster_oid),
                ),
                // Java's EnergyDamage has no ranged branch at all —
                // its `weaponMod` is a flat 77.
                false,
            ) * energy_charges_boost
                // `EnergyDamage.instant`'s `attributeMod` + raw trait terms.
                * effects::attribute_mod(world, caster_oid, target_oid, skill)
                * effects::skill_trait_mod_raw(world, caster_oid, target_oid, skill)
                * effects::pvp_pve_bonus(world, caster_oid, target_oid, Some(skill))
        }
    };
    // `Math.max(0, damage · PHYSICAL_SKILL_POWER)` — outside the shield
    // branch, so a perfect block's 1 is scaled too.
    let damage = (damage * effects::rolls::skill_power_mul(world, caster_oid, false)).max(0.0);
    effects::apply_skill_damage(
        world,
        caster_oid,
        target_oid,
        effects::SkillHit {
            damage,
            crit,
            over_hit: skill.over_hit,
            skill_id: skill.id,
            cast_range: skill.cast_range,
            ..Default::default()
        },
    );
}

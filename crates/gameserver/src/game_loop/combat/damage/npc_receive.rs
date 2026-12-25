//! An NPC taking damage (`Attackable.reduceCurrentHp` and its overrides): HP,
//! hate, overhit, quest attack events and waking the attacked NPC's AI.

use super::player_receive::transfer_damage_to_player;
use super::{DamageHit, damage_taken, fire_damage_events, gm_cannot_give_damage};
use crate::game_loop::combat::attacker_display_name;
use crate::game_loop::net::broadcast;
use crate::game_loop::quests::DamageReturn;
use crate::game_loop::space::position;
use crate::game_loop::world::World;
use crate::game_loop::{helpers, npc};
use data::model::components::stats::Speeds;
use data::model::components::stats::Vitals;
use data::model::npc::NpcAi;
use data::model::npc::NpcIntention;
use data::model::npc::{AggroList, Npc};
use network::server_packets;
use network::server_packets::SmParam;
use network::server_packets::sm_ids;

/// `Attackable.reduceCurrentHp` → `addDamage`/`addDamageHate` + the
/// `onEvtAttacked` AI reaction, then `super.reduceCurrentHp` — the damage
/// events, the HP cut and `doDie`. Returns the amount `sendDamageMessage`
/// reports, `None` where Java would not reach it.
pub(crate) fn npc_receive_damage(
    world: &mut World,
    npc_oid: i32,
    attacker_oid: i32,
    damage: f64,
    hit: DamageHit,
) -> Option<f64> {
    if helpers::is_dead(world, npc_oid) {
        return None;
    }
    // `UCTower.reduceCurrentHp` overrides the whole call (round 51): see
    // `uc_tower_reduce_current_hp`. No damage message follows.
    if crate::game_loop::events::underground_coliseum::is_tower(world, npc_oid) {
        uc_tower_reduce_current_hp(world, npc_oid, attacker_oid, damage);
        return None;
    }
    // `Artefact.reduceCurrentHp`: both overloads are empty — no events, no HP
    // cut, no damage message (round 51).
    if crate::game_loop::skills::cast::target::is_artefact(world, npc_oid) {
        return None;
    }
    // `skill == null` — the auto-attack discriminator `Attackable` uses to
    // decide whether `HATE_ATTACK` applies (G34 S4).
    let auto_attack = !hit.skill;
    // `Summon.isInvul()` (its owner's spawn protection) is part of the
    // `isHpBlocked` gate below, after the events, as in `reduceHp`.
    // A trap is `setInvul(true)`: the hit is blocked the same way.
    if crate::game_loop::skills::trap::is_trap(world, npc_oid) {
        return Some(damage);
    }
    // `ai/others/Servitors/SinEater`'s `ON_CREATURE_ATTACKED` bark (a no-op for
    // every other NPC).
    (world.script_hooks.on_npc_attacked)(world, npc_oid);
    crate::game_loop::fort::commander_was_hit(world, npc_oid, attacker_oid);
    let (level, folk) = world
        .objects
        .get_component::<Npc>(&npc_oid)?
        .template(&world.data)
        .map_or((1, false), |t| (t.level, t.has_folk_status()));
    // `NpcStatus.reduceHp` / `SummonStatus.reduceHp`: a duellist who hits
    // something outside the duel has interrupted it. `FolkStatus` overrides
    // the whole method and interrupts nothing.
    if !folk {
        crate::game_loop::combat::duel::interrupt_on_npc_hit(world, npc_oid, attacker_oid);
    }
    let now = world.tick;
    // Resolved before the component borrow below. `CHAMPION_HP == 0` disables
    // the division in Java (the `!= 0` guard), so it maps to a ×1 divisor.
    //
    // `SiegeFlagStatus.reduceHp` — an advanced HQ takes half, at the HP cut
    // only: the events, the cap and the damage message see the whole hit.
    // Java omits an `else` and applies `value/2` *and* `value` for 1.5x;
    // fixed (plan F16, see `AdvancedHeadquarter`).
    let hp_divisor = hp_divisor(world, npc_oid);

    // `Attackable.reduceCurrentHp` opens with the loot-privilege block: a
    // big-enough command channel claims (or refreshes) raid looting rights
    // with this hit.
    crate::game_loop::party::command_channel::on_raid_attacked_loot_rights(
        world,
        npc_oid,
        attacker_oid,
    );

    let hate_attack_mul = if auto_attack {
        helpers::stat_mul(world, attacker_oid, data::model::stats::Stat::HateAttack)
    } else {
        1.0
    };
    let mut became_running = false;
    let mut think_now = false;
    let mut attacked_reflex = false;
    let core_ai_disabled = world
        .objects
        .has_component::<data::model::components::combat::CoreAiDisabled>(&npc_oid);
    let mut died = false;
    // `SummonAI.onActionAttacked` — an **owned summon** is not an `Attackable`
    // in Java: no hate, no fight-back reflex of its own. It reacts only
    // through `SummonAI`, once the hit has landed below: the `ServitorMode`
    // "defending" stance (`_isDefending`, action 1104) sends the owner's
    // defending servitors after the attacker (`allServitorsDefend`), the
    // passive stance sidesteps (`avoidAttack`).
    let summon_retaliates = !world
        .objects
        .has_component::<data::model::components::summons::ServitorOf>(&npc_oid);
    // `FriendlyNpc.addDamage`: a playable's or another friendly's blow never
    // reaches the hate list, and `FriendlyNpcAI.onActionAttacked` is empty, so
    // even a monster's blow only adds damage and hate — no fight-back reflex.
    let friendly_victim = world
        .objects
        .get_component::<Npc>(&npc_oid)
        .is_some_and(|n| n.friendly_ai(&world.data));
    let attacker_ignored = friendly_victim
        && (helpers::is_playable(world, attacker_oid)
            || world
                .objects
                .get_component::<Npc>(&attacker_oid)
                .is_some_and(|n| n.friendly_ai(&world.data)));
    let trap_hit = crate::game_loop::skills::trap::is_triggered_trap(world, attacker_oid);
    // `addDamage` → `notifyAction(ATTACKED)` → `AttackableAI.onActionAttacked`'s
    // faction call, ahead of this blow's hate and of `NpcStatus` putting the
    // attacker on the attack-by list. An owned summon (`SummonAI`) and a
    // friendly (`FriendlyNpcAI`'s empty handler) call nobody.
    let summon_victim = world
        .objects
        .has_component::<data::model::components::summons::ServitorOf>(&npc_oid);
    // A `Folk` is no `Attackable`: no `addDamage`, so no faction call, no
    // hate and no AI reaction.
    if !folk && !friendly_victim && !summon_victim && attacker_oid != npc_oid {
        npc::ai::faction::faction_call_on_attacked(world, npc_oid, attacker_oid, false);
    }
    // `addDamageHate`: an untargetable NPC a player summoned (a symbol
    // totem) hands the hate and the damage to that player.
    let holder = npc::ai::hate::hate_holder(world, attacker_oid);
    // `addDamageHate`: `if (attacker == this) return;`. A monster whose own
    // poison ticked on it turned on itself.
    // `addDamage(attacker, (int) value, skill)`: hate is
    // `(long) damage * 100 / (getLevel() + 7)`, integer division.
    //
    // `Attackable.reduceCurrentHp` then scales it by the attacker's
    // `HATE_ATTACK` — but **only when `skill == null`**, i.e. for an
    // auto-attack. A skill's hate is deliberately not amplified, which is
    // why Sword/Blunt Weapon Mastery (217) helps a tank hold aggro through
    // ordinary swings and does nothing for their taunts. `hateValue *=`
    // on a `long` and the `(int)` cast truncate the product.
    let hate = ((damage as i64 * 100 / i64::from(level + 7)) as f64 * hate_attack_mul).trunc();
    // "traps does not cause aggro" — damage is tallied, hate is not.
    // Any other blow whose hate comes to 0 still adds 1 (`addDamageHate`'s
    // two `aggro == 0` arms).
    let hate = if trap_hit {
        0.0
    } else if hate == 0.0 {
        1.0
    } else {
        hate
    };
    // `Defender.addDamageHate` refuses the hate (and the damage tally) of
    // another `Defender`, and a field defender's zero-damage touch. Only the
    // two `addDamageHate` calls are refused: `addDamage` still notifies
    // ATTACKED, so the reflex (intention, run, stance) runs, and with no hate
    // the next think goes back to ACTIVE.
    // `Attackable.addDamageHate` also refuses a fake player's hate on a fake
    // player without `FakePlayerAggroFPC`.
    let spared = crate::game_loop::npc::fake_player::spares(world, npc_oid, attacker_oid);
    let refuse_fresh = spared
        || crate::game_loop::siege::defender_refuses_hate(world, npc_oid, attacker_oid, 0.0, 1.0);
    // `addDamage`: "If monster is on walk - stop it", before the AI hears of
    // the blow.
    if !folk && !attacker_ignored && attacker_oid != npc_oid {
        crate::game_loop::npc::walkers::stop_by_attack(world, npc_oid);
    }
    let refuse_blow = spared
        || crate::game_loop::siege::defender_refuses_hate(
            world,
            npc_oid,
            attacker_oid,
            damage.trunc(),
            hate,
        );
    if !folk && !attacker_ignored && attacker_oid != npc_oid {
        let (mut aggro, mut ai, speeds) = world
            .objects
            .get_many_mut::<(&mut AggroList, &mut NpcAi, &Speeds)>(&npc_oid)?;
        // `onActionAttacked`, ahead of the blow's own hate: "Add the attacker
        // to the _aggroList of the actor if not present" —
        // `addDamageHate(attacker, 0, 1)`. Keyed on the attacker itself, as
        // `isInAggroList(attacker)` is (a totem never is: its hate goes on).
        let fresh = !aggro.0.contains_key(&attacker_oid);
        let reflex = !friendly_victim && summon_retaliates && !trap_hit;
        if reflex && fresh && !refuse_fresh {
            aggro.0.entry(holder).or_default().hate += 1.0;
        }
        // `me.getMostHated() != getTarget()`, read after that touch and
        // before the blow's own hate.
        let most_hated = aggro.most_hated();
        // The damage tally is kept either way — it is what `doDie` reads to
        // decide who gets the kill credit, and that is true of a summon that
        // never fought back. `AggroInfo` sums whole damage.
        if !refuse_blow {
            let entry = aggro.0.entry(holder).or_default();
            entry.damage += damage.trunc();
            if friendly_victim || reflex {
                entry.hate += hate;
            }
        }
        if reflex {
            // `onEvtAttacked`: reset the calm-after-spawn counter, arm the
            // attack timeout, run.
            if ai.global_aggro < 0 {
                ai.global_aggro = 0;
            }
            ai.attack_timeout_tick = now + ATTACK_TIMEOUT_TICKS;
            became_running = !speeds.running;
            // `if (!me.isCoreAIDisabled())`: `setIntention(ATTACK, attacker)`
            // when the intention was not ATTACK, or when the most-hated is not
            // the AI's target. `CreatureAI.onIntentionAttack` then thinks at
            // once (`notifyAction(THINK)`) rather than on the next 1 s tick —
            // on a change of intention, or of target (`getTarget() !=
            // attacker`).
            if !core_ai_disabled {
                think_now = attack_intention_on_attacked(&mut ai, attacker_oid, most_hated);
            }
            attacked_reflex = true;
        }
    }
    // `setRunning()` broadcasts its ChangeMoveType and NpcInfo at once, ahead
    // of the think's chase.
    if became_running {
        npc::ai::set_running(world, npc_oid);
    }
    if think_now {
        npc::ai::on_npc_attacked_think(world, npc_oid);
    }

    guards_follow(world, npc_oid, attacker_oid, folk);
    defenders_follow(world, npc_oid, attacker_oid);

    // `onActionAttacked`'s minion call: an `Attackable` that fights back pulls
    // its pack in.
    let is_monster = npc::npc_template(world, npc_oid).is_some_and(|t| t.is_monster());
    if is_monster {
        npc::minions::on_assist(world, npc_oid, attacker_oid);
    }
    // `onActionAttacked` ends in `CreatureAI.onActionAttacked` →
    // `clientStartAutoAttack`: the struck attackable enters combat stance
    // (`isInCombat`) on the first blow, not only on its own first swing.
    if attacked_reflex {
        crate::game_loop::combat::npc_client_start_auto_attack(world, npc_oid);
    }
    // `Attackable.reduceCurrentHp`'s raid curse, after `addDamage` ("In retail
    // you deal damage to raid before curse"): the hit that earns the curse
    // still lands.
    crate::game_loop::npc::bosses::raid_curse::on_raid_attacked(world, npc_oid, attacker_oid);
    // Then its own minion call, ahead of `super.reduceCurrentHp`.
    if is_monster {
        npc::minions::on_assist(world, npc_oid, attacker_oid);
    }

    // `super.reduceCurrentHp`: the damage events fire after `addDamage`, so a
    // trigger already sees the hate this hit generated. What lands is what is
    // left after the cap and the damage-taken stats. A listener's `terminate`
    // ends the call here, ahead of the HP cut and the damage message.
    let damage = match fire_damage_events(world, attacker_oid, npc_oid, damage, hit) {
        Some(DamageReturn::Terminate) => {
            // `addDamage` already queued the async `OnAttackableAttack`.
            notify_quest_attack(world, npc_oid, attacker_oid, damage);
            return None;
        }
        Some(DamageReturn::Override(d)) => d,
        None => damage,
    };
    let hp_damage = damage_taken(world, attacker_oid, npc_oid, damage, hit);
    // `CreatureStatus.reduceHp`: a creature a trigger just killed takes
    // nothing more, and an HP-blocked one keeps its HP — though, unlike the
    // dead, it has still been *attacked* (hate, scripts, AI). Neither does a
    // GM whose access level gives no damage.
    if helpers::is_dead(world, npc_oid) {
        return Some(hp_damage);
    }
    // `status.reduceHp(amount / CHAMPION_HP, …)`.
    let reduce = hp_damage / hp_divisor;
    // `SummonStatus.reduceHp`: a summon under a `TransferDamageToPlayer` buff
    // (Shield of Faith) sends its share on, ahead of the HP-block test.
    let value = if summon_victim {
        transfer_damage_to_player(world, npc_oid, attacker_oid, reduce)
    } else {
        reduce
    };
    // `FolkStatus.reduceHp` is empty: a merchant or gatekeeper forced-attacked
    // under `AltAttackableNpcs` keeps its HP and shrugs nothing off.
    let blocked = folk
        || (!hit.dot && crate::game_loop::skills::abnormal::is_hp_blocked(world, npc_oid))
        || gm_cannot_give_damage(world, attacker_oid);
    // `if (!isDOT && !isHPConsumption) { if (awake) stopEffectsOnDamage(); …
    // calcStunBreak … calcRealTargetBreak }` — a slept mob wakes on the first
    // blow, but a DoT tick alone will not rouse it. Java's `awake` is
    // `(skill == null) || !skill.isToggle()`; no ported damage source is a
    // toggle (the toggles that cost HP drain `Vitals` directly as
    // `isHPConsumption`), so it is always true here.
    if !hit.dot && !blocked {
        crate::game_loop::skills::effects::stop_effects_on_damage(world, npc_oid);
        crate::game_loop::skills::effects::try_break_stun(world, npc_oid);
        crate::game_loop::skills::effects::try_break_real_target(world, npc_oid);
    }
    // `setCurrentHp(max(cur - value, isUndying() ? 1 : 0))`.
    let undying = crate::game_loop::combat::damage_message::is_undying(world, npc_oid);
    let hp_before = {
        let Some(vitals) = world.objects.get_component_mut::<Vitals>(&npc_oid) else {
            return Some(hp_damage);
        };
        let hp_before = vitals.cur_hp;
        // `Creature.reduceCurrentHp`'s champion arm: the hit is divided by
        // `ChampionHp` — Java models a champion's bulk as damage reduction,
        // **not** as a bigger HP pool, so the health bar still reads 100 % and
        // the mob simply takes ten times as many swings to fall. Hate above is
        // deliberately computed from the *undivided* damage, as in Java, where
        // `Attackable.reduceCurrentHp` calls `addDamageHate` before delegating
        // the HP cut to `super`.
        if !blocked {
            let floor = if undying { 1.0 } else { 0.0 };
            vitals.cur_hp = (vitals.cur_hp - value).max(floor);
            // `if (getCurrentHp() < 0.5) doDie()`.
            if vitals.cur_hp < 0.5 {
                vitals.cur_hp = 0.0;
                died = true;
            }
        }
        hp_before
    };
    settle_overhit(world, npc_oid, attacker_oid, value, hp_before, died);
    // `PetStatus.reduceHp`, after the cut: the owner hears of every blow but a
    // DoT tick, the amount as the pet's status was handed it.
    if !hit.dot {
        pet_damage_notice(world, npc_oid, attacker_oid, reduce);
    }
    // `SummonAI.avoidAttack`: a passive summon steps aside on the next
    // 100 ms avoid-task run, which skips a summon this hit killed.
    if !died
        && world
            .objects
            .get_component::<data::model::components::summons::ServitorOf>(&npc_oid)
            .is_some_and(|l| !l.defending)
    {
        crate::game_loop::servitor::avoid_attack(world, npc_oid, attacker_oid);
    }
    // `SummonAI.allServitorsDefend`: a defending summon calls its owner's
    // defending servitors on the attacker. A servitor hears `ATTACKED` from
    // `Creature.doAttack`, which a DoT tick does not go through; a pet hears
    // it from `PetStatus.reduceHp` on every blow, ticks included.
    if !died
        && world
            .objects
            .get_component::<data::model::components::summons::ServitorOf>(&npc_oid)
            .is_some_and(|l| l.defending)
        && (!hit.dot
            || world
                .objects
                .has_component::<data::model::components::summons::PetOf>(&npc_oid))
    {
        crate::game_loop::servitor::all_servitors_defend(world, npc_oid, attacker_oid);
    }
    // Orfen's `onAttack`: the half-HP relocation and the mid-range drag. Both
    // react to a hit that has already landed, so they sit alongside the raid
    // curse below. No-op for every other NPC.
    if let Some(npc_id) = npc::npc_id_of(world, npc_oid) {
        if npc_id == crate::game_loop::npc::bosses::core_boss::CORE {
            crate::game_loop::npc::bosses::core_boss::on_core_attacked(world, npc_oid);
        }
        if npc_id == crate::game_loop::npc::bosses::baium::BAIUM {
            npc::bosses::combat::anti_strider(world, npc_oid, attacker_oid);
            // Only a hit with no skill is Java's `skill == null` branch, the
            // ×1000 melee weighting; a skill goes by the HP ladder.
            crate::game_loop::npc::bosses::baium::on_baium_damage(
                world,
                npc_oid,
                attacker_oid,
                damage as i32,
                auto_attack,
            );
        }
        if npc_id == crate::game_loop::npc::bosses::antharas::ANTHARAS {
            // Same table and same order as Baium's.
            crate::game_loop::npc::bosses::antharas::on_antharas_damage(
                world,
                npc_oid,
                attacker_oid,
                damage as i32,
                auto_attack,
            );
        }
        if npc_id == crate::game_loop::npc::bosses::valakas::VALAKAS {
            crate::game_loop::npc::bosses::valakas::on_valakas_attacked(
                world,
                npc_oid,
                attacker_oid,
            );
        }
        // Sailren's `onAttack`: a blow on one of the fight's mobs.
        if world
            .objects
            .has_component::<data::model::components::summons::SailrenWaveMob>(&npc_oid)
        {
            let player = crate::game_loop::combat::pvp::acting_player(world, attacker_oid);
            crate::game_loop::npc::bosses::sailren::on_wave_mob_attacked(world, player);
        }
        if npc_id == crate::game_loop::npc::bosses::orfen::ORFEN {
            crate::game_loop::npc::bosses::orfen::on_orfen_attacked(world, npc_oid, attacker_oid);
        } else if npc_id == crate::game_loop::npc::bosses::orfen::RIBA_IREN {
            crate::game_loop::npc::bosses::orfen::on_riba_iren_attacked(world, npc_oid);
        }
    }

    // `OnAttackableAttack` comes out of `Attackable.addDamage`, which a
    // `Folk` never reaches — so in Java a script's `addAttackId` on a
    // Folk-typed NPC never fires, and the Steam Corridor traps (19011/19012,
    // `type="Folk"`) can never arm. Fixed as the script means it: a Folk
    // still takes no HP or hate, but the scripts that asked to hear it
    // being struck do.
    notify_quest_attack(world, npc_oid, attacker_oid, damage);
    let Some(region) = position::region_cell_of(world, npc_oid) else {
        return Some(hp_damage);
    };

    if died {
        npc::death::npc_do_die(world, npc_oid, attacker_oid);
        return Some(hp_damage);
    }
    if blocked {
        return Some(hp_damage);
    }
    // `broadcastStatusUpdate` — the HP bar for everyone targeting it, and
    // the MP pair when it changed since the last one.
    let updates = crate::game_loop::stats::regen::npc_status_updates(world, npc_oid);
    broadcast::broadcast_near_region_in(
        world,
        region,
        helpers::instance_of(world, npc_oid),
        &server_packets::status_update(npc_oid, helpers::is_playable(world, npc_oid), 0, &updates),
    );
    Some(hp_damage)
}

/// The divisor `NpcStatus.reduceHp` applies at the HP cut: a champion's
/// `CHAMPION_HP`, an advanced HQ's 2, otherwise 1.
fn hp_divisor(world: &World, npc_oid: i32) -> f64 {
    let cfg = &world.cfg.champion;
    let is_champion = cfg.enable
        && world
            .objects
            .get_component::<Npc>(&npc_oid)
            .is_some_and(|n| n.champion);
    if is_champion && cfg.hp != 0 {
        cfg.hp as f64
    } else if world
        .objects
        .has_component::<data::model::components::player::AdvancedHeadquarter>(&npc_oid)
    {
        2.0
    } else {
        1.0
    }
}

/// `Guard.addDamage`: after `super.addDamage`, the struck guard follows the
/// attacker with `addDamageHate(attacker, 0, 10)`, and so does every other
/// guard within 500 — a town guard hit by anyone brings the post with it.
fn guards_follow(world: &mut World, npc_oid: i32, attacker_oid: i32, folk: bool) {
    if !folk
        && attacker_oid != npc_oid
        && world
            .objects
            .get_component::<Npc>(&npc_oid)
            .is_some_and(|n| n.is_guard(&world.data))
    {
        let mut guards = vec![npc_oid];
        if let (Some(region), Some(pos)) = (
            crate::game_loop::space::position::region_cell_of(world, npc_oid),
            crate::game_loop::space::position::maybe_position(world, npc_oid),
        ) {
            guards.extend(npc::ai::perception::guards_in_range(
                world,
                npc_oid,
                region,
                (pos.x, pos.y, pos.z),
                Npc::is_guard,
            ));
        }
        for guard in guards {
            npc::minions::add_hate(world, guard, attacker_oid, 10.0);
        }
    }
}

/// `Defender.addDamage`: after `super.addDamage`, every other `Defender`
/// (a siege guard or a fortress commander) within 500 takes
/// `addDamageHate(attacker, 0, 10)` — a struck siege guard brings the
/// guards around it. `Defender.addDamageHate` ignores a `Defender`
/// attacker. The port gave the struck guard its blow's hate only.
fn defenders_follow(world: &mut World, npc_oid: i32, attacker_oid: i32) {
    let is_defender = |world: &World, oid: i32| {
        world
            .objects
            .get_component::<Npc>(&oid)
            .is_some_and(|n| n.is_defender(&world.data))
    };
    if attacker_oid != npc_oid && is_defender(world, npc_oid) && !is_defender(world, attacker_oid) {
        let defenders = match (
            crate::game_loop::space::position::region_cell_of(world, npc_oid),
            crate::game_loop::space::position::maybe_position(world, npc_oid),
        ) {
            (Some(region), Some(pos)) => npc::ai::perception::guards_in_range(
                world,
                npc_oid,
                region,
                (pos.x, pos.y, pos.z),
                Npc::is_defender,
            ),
            _ => Vec::new(),
        };
        for defender in defenders {
            npc::minions::add_hate(world, defender, attacker_oid, 10.0);
        }
    }
}

/// `UCTower.reduceCurrentHp`, which replaces all of `Creature.reduceCurrentHp`:
/// a hit from the tower's own team does nothing; otherwise a hit smaller than
/// the tower's HP takes it off (`setCurrentHp`, which broadcasts the HP bar
/// when it moved), and any other kills it (`doDie`). No damage events, no
/// cap or damage-taken stats, no hate or AI reaction, no HP-block, GM or
/// undying test, no wake-up or stun break, no damage message. The amount is
/// the raw one the call was handed. Round 51: the port ran the team gate and
/// then the generic NPC path.
fn uc_tower_reduce_current_hp(world: &mut World, npc_oid: i32, attacker_oid: i32, amount: f64) {
    if crate::game_loop::events::underground_coliseum::tower_refuses_hit(
        world,
        npc_oid,
        attacker_oid,
    ) {
        return;
    }
    let changed = {
        let Some(vitals) = world.objects.get_component_mut::<Vitals>(&npc_oid) else {
            return;
        };
        // `setCurrentHp` and `doDie` both refuse the dead.
        if vitals.dead {
            return;
        }
        if amount < vitals.cur_hp {
            // `final int oldHp = (int) _currentHp; … oldHp != _currentHp`, the
            // new HP clamped at the maximum (`newHp >= maxHp`).
            let old_hp = vitals.cur_hp.trunc();
            vitals.cur_hp = (vitals.cur_hp - amount).min(f64::from(vitals.max_hp));
            Some(old_hp != vitals.cur_hp)
        } else {
            // `Creature.doDie`: `setCurrentHp(0); setDead(true)`.
            vitals.cur_hp = 0.0;
            None
        }
    };
    match changed {
        None => npc::death::npc_do_die(world, npc_oid, attacker_oid),
        Some(true) => {
            let Some(region) = position::region_cell_of(world, npc_oid) else {
                return;
            };
            let updates = crate::game_loop::stats::regen::npc_status_updates(world, npc_oid);
            broadcast::broadcast_near_region_in(
                world,
                region,
                helpers::instance_of(world, npc_oid),
                &server_packets::status_update(npc_oid, false, 0, &updates),
            );
        }
        Some(false) => {}
    }
}

/// `AttackableStatus.reduceHp`: an over-hit armed on the mob (by an
/// `<overHit>` skill's handler, or left armed by a blow that never reached
/// here) takes this blow's attacker and its excess over the HP the blow found
/// (`setOverhitValues`). A blow with nothing to cut, no excess, or a mob still
/// standing afterwards disarms it. `value` is what the status was handed:
/// after the damage-taken stats and the champion division.
fn settle_overhit(
    world: &mut World,
    npc_oid: i32,
    attacker_oid: i32,
    value: f64,
    hp_before: f64,
    died: bool,
) {
    use data::model::components::combat::Overhit;
    if !world.objects.has_component::<Overhit>(&npc_oid) {
        return;
    }
    let excess = value - hp_before;
    if died && value > 0.0 && excess >= 0.0 {
        world.objects.add_components(
            &npc_oid,
            Overhit {
                damage: excess,
                attacker: attacker_oid,
            },
        );
    } else {
        world.objects.remove_component::<Overhit>(&npc_oid);
    }
}

/// `PetStatus.reduceHp`'s notice to the owner: YOUR_PET_RECEIVED_S2_DAMAGE_BY_C1
/// with the attacker's name and `(int) value`. A no-op for anything but a pet.
fn pet_damage_notice(world: &World, npc_oid: i32, attacker_oid: i32, value: f64) {
    if !world
        .objects
        .has_component::<data::model::components::summons::PetOf>(&npc_oid)
    {
        return;
    }
    let Some(client_id) = crate::game_loop::servitor::owner_of(world, npc_oid)
        .and_then(|owner| helpers::client_for_player(world, owner))
    else {
        return;
    };
    helpers::send_to_client(
        world,
        client_id,
        server_packets::system_message_with(
            sm_ids::YOUR_PET_RECEIVED_S2_DAMAGE_BY_C1,
            &[
                attacker_display_name(world, attacker_oid),
                SmParam::Int(value as i32),
            ],
        ),
    );
}

/// Quest `onAttack` (Java `addAttackId` scripts: `addDamage` queues the async
/// `OnAttackableAttack`, so it runs once the hit is over, and it runs even
/// when a damage listener terminated the hit). The acting player is the
/// attacker itself, or — for a servitor/pet blow, Java's `isSummon` branch —
/// its owner.
fn notify_quest_attack(world: &mut World, npc_oid: i32, attacker_oid: i32, damage: f64) {
    let quest_attacker = if world
        .objects
        .has_component::<data::model::Player>(&attacker_oid)
    {
        Some((attacker_oid, false))
    } else {
        crate::game_loop::servitor::owner_of(world, attacker_oid).map(|owner| (owner, true))
    };
    if let Some((player_oid, is_summon)) = quest_attacker {
        let npc_id = npc::npc_id_of(world, npc_oid).unwrap_or(0);
        let skill_id = world.quest_attack_skill;
        crate::game_loop::quests::notify_attack(
            world, player_oid, npc_oid, npc_id, skill_id, is_summon, damage,
        );
    }
}

/// `AttackableAI.onActionAttacked`'s intention step with the core AI on:
/// `setIntention(ATTACK, attacker)` when the intention is not ATTACK, or when
/// the most-hated is not the AI's target. `CreatureAI.onIntentionAttack`
/// then sets the target and thinks on a change of intention, and on a change
/// of target only (`getTarget() != attacker`); the same target is a no-op
/// (`clientActionFailed`, which reaches no client from an NPC). Returns
/// whether the NPC thinks now.
fn attack_intention_on_attacked(
    ai: &mut NpcAi,
    attacker_oid: i32,
    most_hated: Option<i32>,
) -> bool {
    if ai.intention != NpcIntention::Attack {
        ai.intention = NpcIntention::Attack;
        ai.target = attacker_oid;
        return true;
    }
    if most_hated != Some(ai.target) && ai.target != attacker_oid {
        ai.target = attacker_oid;
        return true;
    }
    false
}

/// `AttackableAI.MAX_ATTACK_TIMEOUT`: 1200 game ticks (120 s) without combat
/// activity against the target ends the chase.
pub(crate) const ATTACK_TIMEOUT_TICKS: u64 = 1200;

/// `AI.notifyEvent(EVT_ATTACKED, attacker)` → `AttackableAI.onEvtAttacked`
/// with no HP change: the aggro/wake half of `npc_receive_damage`, used by
/// non-damaging offensive effects (Spoil). `addDamageHate(attacker, 0, 1)`
/// (hate += 1), reset the calm-after-spawn counter, arm the timeout, run, and
/// switch to the attack intention. No StatusUpdate — HP didn't move.
pub(crate) fn npc_wake_on_attacked(world: &mut World, npc_oid: i32, attacker_oid: i32) {
    if helpers::is_dead(world, npc_oid) || npc_oid == attacker_oid {
        return;
    }
    let now = world.tick;
    // `addDamageHate`'s trap clause covers this `+1` too.
    let hate = if crate::game_loop::skills::trap::is_triggered_trap(world, attacker_oid) {
        0.0
    } else {
        1.0
    };
    // `Defender.addDamageHate` refuses this `(0, 1)` from another defender
    // and from a defender of the field.
    let refused =
        crate::game_loop::siege::defender_refuses_hate(world, npc_oid, attacker_oid, 0.0, hate);
    let core_ai_disabled = world
        .objects
        .has_component::<data::model::components::combat::CoreAiDisabled>(&npc_oid);
    let holder = npc::ai::hate::hate_holder(world, attacker_oid);
    let think_now = {
        let Some((mut aggro, mut ai)) = world
            .objects
            .get_many_mut::<(&mut AggroList, &mut NpcAi)>(&npc_oid)
        else {
            return;
        };
        // "Add the attacker to the _aggroList of the actor if not present."
        if !refused && !aggro.0.contains_key(&attacker_oid) {
            aggro.0.entry(holder).or_default().hate += hate;
        }
        if ai.global_aggro < 0 {
            ai.global_aggro = 0;
        }
        ai.attack_timeout_tick = now + ATTACK_TIMEOUT_TICKS;
        // `if (!me.isCoreAIDisabled())`: the ATTACK intention, and with a
        // change of intention or of target the think at once.
        let most_hated = aggro.most_hated();
        !core_ai_disabled && attack_intention_on_attacked(&mut ai, attacker_oid, most_hated)
    };
    npc::ai::set_running(world, npc_oid);
    if think_now {
        npc::ai::on_npc_attacked_think(world, npc_oid);
    }
    // `MinionList.onAssist`: hitting one member of a pack pulls in the leader
    // and the rest of the escort; then `clientStartAutoAttack`.
    npc::minions::on_assist(world, npc_oid, attacker_oid);
    crate::game_loop::combat::npc_client_start_auto_attack(world, npc_oid);
}

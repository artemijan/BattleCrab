//! The scheduled cast phases: launch, finish (per-target effects, witnesses,
//! shot consume) and the cool-down end with its queued-action replay.

use super::apply_cast_consequences;
use super::calc_buff_debuff_reflection;
use super::caster_has_player;
use super::in_cast_range;
use super::matchup_effects;
use super::stop_casting;
use super::target_state;
use crate::game_loop::character::inventory;
use crate::game_loop::net::broadcast;
use crate::game_loop::npc::bosses::common::maybe_distance_too_far;
use crate::game_loop::space::position::maybe_position;
use crate::game_loop::{helpers, npc};

use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::skills::effects::apply_skill_effects;
use crate::game_loop::space::position;
use crate::game_loop::world::World;
use data::model::Player;
use data::model::components::combat::Casting;
use data::model::components::space::Position;
use data::model::components::stats::Vitals;
use data::model::skill::Skill;
use data::model::ticks::ms_to_ticks;
use network::server_packets;

/// A cast task's `CastState` if it's still the live one (seq matches);
/// stale/aborted tasks resolve to `None` and no-op.
pub(crate) fn live_cast(
    world: &World,
    player_object_id: i32,
    cast_seq: u64,
) -> Option<data::model::CastState> {
    world
        .objects
        .get_component::<Casting>(&player_object_id)
        .map(|c| c.0.clone())
        .filter(|c| c.seq == cast_seq)
}

/// [`live_cast`] plus the skill row it names — the prologue every scheduled
/// cast phase (channeling tick, launch, finish) opens with. Both halves are
/// stale guards: the phase belongs to one cast generation, and a skill whose
/// row vanished under a reload has nothing left to resolve.
pub(super) fn live_cast_skill(
    world: &World,
    player_object_id: i32,
    cast_seq: u64,
) -> Option<(data::model::CastState, Skill)> {
    let cast = live_cast(world, player_object_id, cast_seq)?;
    let skill = world
        .data
        .skill_data
        .get_enchanted(cast.skill_id, cast.skill_level, cast.skill_sub_level)
        .cloned()?;
    Some((cast, skill))
}

/// What `callSkill`'s skill-see scan found: the player behind the cast, whether
/// a summon cast it, and the NPCs within 1000 of the player.
pub(crate) struct SkillSeeScan {
    player: i32,
    caster_is_summon: bool,
    witnesses: Vec<i32>,
}

/// `callSkill`'s `final Player player = caster.asPlayer(); if (player != null)`
/// and its `forEachVisibleObjectInRange(player, Npc.class, 1000, …)`. Only a
/// cast with a player behind it is seen — the player's own, their summon's,
/// or that of a decoy, symbol totem, trap or Incarnation they summoned
/// ([`caster_has_player`]); `None` otherwise (an NPC that cast a beneficial
/// skill on itself came to hate itself here once). Java scans **every NPC
/// within 1000 of the player** — not of the summon, totem or trap that cast,
/// and not just the skill's targets: a mob can react to a spell aimed at
/// something else. This narrowed to the target set until 2026-08-05, which
/// happened to satisfy quest 350 (a single-target cast on the mob it watches)
/// and so looked correct.
pub(crate) fn skill_see_scan(world: &World, caster: i32) -> Option<SkillSeeScan> {
    const SKILL_SEE_RANGE: f64 = 1000.0;
    if !caster_has_player(world, caster) {
        return None;
    }
    let player = crate::game_loop::combat::pvp::acting_player(world, caster);
    // `caster.isSummon()`: a pet or a servitor — what `OnNpcSkillSee` is told,
    // and who the support hate goes to.
    let caster_is_summon = crate::game_loop::servitor::owner_of(world, caster).is_some();
    let witnesses = match (
        maybe_position(world, player),
        position::region_cell_of(world, player),
    ) {
        (Some(pos), Some(region)) => world
            .npcs_visible_from(region)
            .into_iter()
            .filter(|oid| {
                world
                    .objects
                    .get_component::<Position>(oid)
                    .is_some_and(|p| pos.distance_2d(p) <= SKILL_SEE_RANGE)
            })
            .collect(),
        _ => Vec::new(),
    };
    Some(SkillSeeScan {
        player,
        caster_is_summon,
        witnesses,
    })
}

/// The body of the skill-see scan, after the effects: `OnNpcSkillSee` for each
/// witness, the support hate, then the raid curse.
pub(crate) fn skill_see_react(
    world: &mut World,
    caster: i32,
    scan: SkillSeeScan,
    skill: &Skill,
    affected: &[i32],
) {
    let SkillSeeScan {
        player,
        caster_is_summon,
        witnesses,
    } = scan;
    for witness in witnesses {
        if let Some(npc_id) = npc::npc_id_of(world, witness) {
            // `new OnNpcSkillSee(npc, player, skill, caster.isSummon(), targets)`.
            crate::game_loop::quests::notify_skill_see(
                world,
                player,
                witness,
                npc_id,
                skill.id,
                skill.level,
                affected,
                caster_is_summon,
            );
        }
        // Java's "On Skill See logic", in the same loop: a *beneficial* skill
        // (`effectPoint > 0`) cast near an attackable that is already fighting
        // draws hate onto the caster — the reason healing the tank pulls the
        // mob onto the healer. It fires when the mob's current target is one of
        // the skill's targets, or when the mob is itself a target.
        //
        // Hate is `effectPoint * 150 / (level + 7)`, and the *caster* credited
        // is the summon when a summon cast it, otherwise the player
        // (`caster.isSummon() ? caster : player`) — the player behind a
        // totem, trap, decoy or Incarnation.
        // `npcMob.isAttackable() && attackable.getAI().getIntention() ==
        // AI_INTENTION_ATTACK`. The port has no `TargetRef` on NPCs — the aggro
        // list *is* the target, and `npc_ai` already documents `most_hated` as
        // standing in for `getTarget()`.
        let fighting = world
            .objects
            .get_component::<data::model::npc::NpcAi>(&witness)
            .is_some_and(|ai| ai.intention == data::model::npc::NpcIntention::Attack)
            && npc::npc_template(world, witness).is_some_and(|tpl| tpl.is_auto_attackable())
            // `npc.isAttackable() && !npc.isFakePlayer()`.
            && !crate::game_loop::npc::fake_player::is_fake(world, witness);
        if skill.effect_point > 0 && fighting {
            let npc_target = world
                .objects
                .get_component::<data::model::npc::AggroList>(&witness)
                .and_then(|a| a.most_hated());
            let relevant = affected
                .iter()
                .any(|&t| Some(t) == npc_target || t == witness);
            if relevant {
                let level = npc::npc_template(world, witness).map_or(1, |tpl| tpl.level);
                let hate = f64::from(skill.effect_point) * 150.0 / f64::from(level + 7);
                let credited = if caster_is_summon { caster } else { player };
                crate::game_loop::npc::minions::add_hate(world, witness, credited, hate);
            }
        }
    }
    // The scan's raid curse: an over-levelled player casting near a raid boss
    // that is fighting. Java's scan curses `player`, so a summon's, totem's or
    // trap's cast curses the player behind it, by their level.
    crate::game_loop::npc::bosses::raid_curse::on_skill_cast_near_raid(
        world,
        player,
        skill.is_bad(),
    );
}

/// Port of `SkillCaster.launchSkill` (phase 1): re-check `effectRange`
/// (failure → SM 748 + a *quiet* stop, `stopCasting(false)` — Java only
/// sends `MagicSkillCanceled` on explicit aborts), broadcast
/// `MagicSkillLaunched`, mark the cast unabortable, schedule the finish.
pub(crate) fn handle_skill_launch(world: &mut World, player_object_id: i32, cast_seq: u64) {
    let Some((cast, skill)) = live_cast_skill(world, player_object_id, cast_seq) else {
        return;
    };

    // Target gone (logged off / decayed) → quiet stop, like Java's dead-ref
    // return. A target that left out of the caster's view is still the
    // caster's (`removeVisibleObject` did not abort the cast), frozen at its
    // last spot: Java's `effectRange` check still runs on it (SM 748 + the
    // stop), and in range the skill lands on the gone object. J, fixed: in
    // range it stops quietly.
    if target_state(world, cast.target_object_id).is_none() {
        if skill.effect_range > 0
            && let Some(spot) = crate::game_loop::combat::gone_target_spot(
                world,
                player_object_id,
                cast.target_object_id,
            )
            && let Some(caster_pos) = maybe_position(world, player_object_id)
        {
            let caster_radius = world
                .objects
                .get_component::<data::model::components::space::Collision>(&player_object_id)
                .map_or(0.0, |c| c.radius);
            let (dx, dy, dz) = (
                f64::from(spot.x - caster_pos.x),
                f64::from(spot.y - caster_pos.y),
                f64::from(spot.z - caster_pos.z),
            );
            let reach = f64::from(skill.effect_range) + caster_radius + spot.collision_radius;
            if dx * dx + dy * dy + dz * dz > reach * reach {
                maybe_distance_too_far(world, player_object_id);
            }
        }
        stop_casting(world, player_object_id);
        return;
    }

    if skill.effect_range > 0 && cast.target_object_id != player_object_id {
        let Some(caster_pos) = maybe_position(world, player_object_id) else {
            return;
        };
        if !in_cast_range(
            world,
            player_object_id,
            &caster_pos,
            cast.target_object_id,
            skill.effect_range,
            true,
        ) {
            maybe_distance_too_far(world, player_object_id);
            stop_casting(world, player_object_id);
            return;
        }
    }

    // "Gather list of affected targets by this skill." — `launchSkill` picks
    // them here, names them all in `MagicSkillLaunched`, and `finishSkill`
    // lands on this list: a mob that walks into an AoE during the cancel
    // window is not hit, one that walks out still is.
    let targets = crate::game_loop::skills::affect::targets_affected(
        world,
        player_object_id,
        cast.target_object_id,
        &skill,
    );

    // "Finish flying by setting the target location after picking targets.
    // Packet is sent before MagicSkillLaunched."
    if let Some(fly) = skill.fly {
        super::fly::handle_skill_fly(world, player_object_id, cast.target_object_id, &skill, fly);
    }

    if !skill.not_broadcastable {
        broadcast::broadcast_including_self(
            world,
            player_object_id,
            &server_packets::magic_skill_launched(
                player_object_id,
                skill.id,
                skill.level,
                &targets,
            ),
        );
    }

    if let Some(c) = world
        .objects
        .get_component_mut::<Casting>(&player_object_id)
    {
        c.0.launched = true;
        c.0.targets = Some(targets);
    }
    world.scheduler.schedule(
        world.tick + ms_to_ticks(cast.cancel_ms),
        ScheduledTask::SkillFinish {
            player_object_id,
            cast_seq,
        },
    );
}

/// Port of `SkillCaster.finishSkill` + `callSkill` (phase 2): re-check and
/// consume MP/HP (failure → SM + quiet stop, no cancel packet), apply the
/// skill's effects, then either free the cast slot or hold it for
/// `_coolTime`.
pub(crate) fn handle_skill_finish(world: &mut World, player_object_id: i32, cast_seq: u64) {
    use server_packets::sm_ids;

    let Some((cast, skill)) = live_cast_skill(world, player_object_id, cast_seq) else {
        return;
    };
    let client_id = helpers::client_for_player(world, player_object_id);

    // MP, then HP, re-checked and spent at landing (no refund of the initial
    // consume). Java spends the MP before it looks at the HP, so a cast the
    // HP check stops has still paid its MP.
    let scaled_mp_consume =
        crate::game_loop::skills::effects::mp_consume_for(world, player_object_id, &skill);
    let mut updates = Vec::new();
    let mut refusal = None;
    if let Some(vitals) = world.objects.get_component_mut::<Vitals>(&player_object_id) {
        // Java keys the branch off the *raw* cost (`_skill.getMpConsume() > 0
        // ? getStat().getMpConsume(_skill) : 0`), so a skill that costs
        // nothing stays free however the rates move.
        if skill.mp_consume > 0 && scaled_mp_consume > 0 {
            if vitals.cur_mp < scaled_mp_consume as f64 {
                refusal = Some(sm_ids::NOT_ENOUGH_MP);
            } else {
                vitals.cur_mp = (vitals.cur_mp - scaled_mp_consume as f64).max(0.0);
                updates.push((
                    server_packets::status_update_type::CUR_MP,
                    vitals.cur_mp as i32,
                ));
            }
        }
        if refusal.is_none() && skill.hp_consume > 0 {
            if vitals.cur_hp <= skill.hp_consume as f64 {
                refusal = Some(sm_ids::NOT_ENOUGH_HP);
            } else {
                vitals.cur_hp = (vitals.cur_hp - skill.hp_consume as f64).max(0.0);
                updates.push((
                    server_packets::status_update_type::CUR_HP,
                    vitals.cur_hp as i32,
                ));
            }
        }
    } else {
        return;
    }
    if let Some(sm) = refusal {
        // Java returns before its `StatusUpdate`; the MP already spent shows
        // with the next update. Only the line: the `stopCasting(false)` that
        // follows sends no `ActionFailed` (that is the aborted arm's).
        if let Some(client_id) = client_id {
            helpers::send_sm_to_client(world, client_id, sm, &[]);
        }
        stop_casting(world, player_object_id);
        return;
    }
    if !updates.is_empty() {
        if let Some(client_id) = client_id {
            helpers::send_to_client(
                world,
                client_id,
                server_packets::status_update(player_object_id, true, 0, &updates),
            );
        }
        crate::game_loop::party::notify_party_vitals(world, player_object_id);
    }

    // `finishSkill`'s soul and charge spend, after the MP/HP one. Souls never
    // refuse (`decreaseSouls` floors at 0); a short charge pool aborts the cast
    // with nothing landed.
    if skill.soul_max_consume_count > 0 {
        crate::game_loop::skills::effects::souls::decrease_souls(
            world,
            player_object_id,
            skill.soul_max_consume_count,
        );
    }
    if skill.charge_consume_count > 0
        && !crate::game_loop::skills::effects::charges::decrease_charges(
            world,
            player_object_id,
            skill.charge_consume_count,
        )
    {
        stop_casting(world, player_object_id);
        return;
    }

    // Java `SkillCaster.finishSkill`'s item consume, between the MP/HP spend and
    // the effects: a `SKILL_REDUCE_ON_SKILL_SUCCESS` item is spent *here*, and
    // a failed spend (someone dropped/traded it mid-cast) aborts the cast with
    // no effects at all — Java's `return false`.
    if cast.trigger_item_object_id != 0 && skill.item_consume_id > 0 && skill.item_consume_count > 0
    {
        let taken = world
            .objects
            .get_component_mut::<data::model::inventory::Inventory>(&player_object_id)
            .and_then(|inv| {
                inv.remove_by_object_id(
                    cast.trigger_item_object_id,
                    i64::from(skill.item_consume_count),
                )
            });
        let Some(change) = taken else {
            stop_casting(world, player_object_id);
            return;
        };
        inventory::send_inventory_update(world, player_object_id, vec![change]);
    }

    // `Skill.forEachTargetAffected` — expand the primary target through the
    // skill's affect scope, then run `callSkill` per affected creature. A
    // single-target skill resolves to exactly the primary target, so this is
    // the old path with one extra element in the loop.
    // The list `launchSkill` picked; a cast that never launched (a test
    // driving the finish alone) picks it now.
    let affected = if target_state(world, cast.target_object_id).is_none() {
        Vec::new()
    } else if let Some(targets) = cast.targets.clone() {
        targets
    } else {
        crate::game_loop::skills::affect::targets_affected(
            world,
            player_object_id,
            cast.target_object_id,
            &skill,
        )
    };
    // `callSkill`'s skill-see scan (`Npc.onSkillSee` and the support hate),
    // taken before the effects land; `None` without a player behind the cast.
    let skill_see = skill_see_scan(world, player_object_id);
    // The skill's target list, kept for the support-aggro test below (the
    // effect loop consumes `affected`).
    let affected_for_hate = affected.clone();

    // Java `OnCreatureSkillFinishCast` — the event `TriggerSkillByMagicType`
    // listens on. `finishSkill` fires it once the costs are paid and *before*
    // `callSkill` lands any effect, carrying the cast's own `_target`.
    crate::game_loop::skills::effects::fire_magic_type_triggers(
        world,
        player_object_id,
        cast.target_object_id,
        &skill,
    );
    // The same event sends the caster's Incarnations at an offensive
    // skill's target (`ai/others/Incarnation`).
    if skill.is_bad() {
        crate::game_loop::npc::doppelganger::on_summoner_offense(
            world,
            player_object_id,
            cast.target_object_id,
        );
    }

    // `callSkill`'s initial-checks loop, ahead of `activateSkill`: first the
    // raid curse of a raid boss the skill is aimed at.
    for &target_oid in &affected {
        crate::game_loop::npc::bosses::raid_curse::on_skill_target(
            world,
            player_object_id,
            target_oid,
            skill.is_bad(),
        );
    }
    // Then, per affected target, the weapon's `ON_MAGIC_SKILL` procs on a live target,
    // then the augment-option procs, `MAGIC` on a magic cast and `ATTACK` on a
    // physical one. A static skill fires neither, and only a single-target
    // cast fires either (F136).
    if skill.procs_weapon_skills() {
        for &target_oid in &affected {
            if !skill.is_static() && !crate::game_loop::helpers::is_dead(world, target_oid) {
                crate::game_loop::items::item_skills::apply_conditional_skills(
                    world,
                    player_object_id,
                    target_oid,
                    Some(&skill),
                    data::item_data::template::ItemSkillType::OnMagicSkill,
                );
            }
            crate::game_loop::skills::effects::fire_option_cast_triggers(
                world,
                player_object_id,
                target_oid,
                skill.magic_type,
            );
        }
    }

    // The cast's `_item`, for the heal handlers' potion bonus.
    world.skill_item_potion = cast.item_potion;
    // `final Player player = caster.asPlayer(); if (player != null)`: the
    // hate/PvP consequences below are a player's (or a summon's, …) only.
    let consequences = skill_see.is_some();
    for target_oid in affected {
        // Each target is re-checked: an AoE's effects on an early target can
        // kill or despawn a later one (Java re-resolves through the world too).
        if target_state(world, target_oid).is_none() {
            continue;
        }
        activate_on_target(world, player_object_id, target_oid, &skill);
        // The hate/PvP consequences are unconditional: the caster still *cast*
        // a bad skill at this target, reflected or not.
        if consequences {
            apply_cast_consequences(world, player_object_id, target_oid, &skill);
        }
    }
    world.skill_item_potion = false;
    // `callSkill`'s `else if (caster.isFakePlayer() && !AUTO_ATTACKABLE)`:
    // a fake player's skill aimed at a playable or a fake player puts it in
    // combat.
    crate::game_loop::npc::fake_player::flag_on_strike(
        world,
        player_object_id,
        cast.target_object_id,
    );

    // `Npc.onSkillSee` for each NPC that saw the cast, the support-aggro rule
    // and the raid curse that share Java's scan.
    if let Some(scan) = skill_see {
        skill_see_react(world, player_object_id, scan, &skill, &affected_for_hate);
    }

    apply_self_effects(world, player_object_id, &skill);
    // The tail of `Skill.activateSkill`: the shot is spent once per cast,
    // after every target and the self effects.
    crate::game_loop::skills::effects::shots::uncharge_cast_shot(world, player_object_id, &skill);
    // `if (_isSuicideAttack) caster.doDie(caster)`, the very last line of
    // `activateSkill`: a bomber dies by its own blast. Only NPCs carry such
    // skills (the Death Bombs of the Imperial Tomb's suicidal soldiers and
    // their kind).
    if skill.is_suicide_attack && crate::game_loop::combat::is_npc_oid(player_object_id) {
        npc::death::npc_do_die(world, player_object_id, player_object_id);
    }

    // Start attack stance (`finishSkill`, right after `callSkill`): a bad skill
    // with an action draws the weapon and starts the 15 s combat timer, so
    // `canLogout` refuses a relogin. Not for a `withoutAction` skill, nor one
    // aimed with `DOOR_TREASURE` (opening a chest or a door is no fight).
    // Caster-scoped, so once per cast rather than per affected target.
    if skill.is_bad()
        && !skill.without_action
        && skill.target_type != data::model::skill::target::TargetType::DoorTreasure
    {
        crate::game_loop::combat::refresh_attack_stance(world, player_object_id);
    }

    // `finishSkill`'s "Notify DP Scripts" (`notifyQuestEventSkillFinished`):
    // script `onSpellFinished` for an NPC caster, right after the effects
    // and before the cool phase. It used to fire at the cast's end, after
    // the cool time, and not at all for a skill without one.
    if let Some(npc_id) = npc::npc_id_of(world, player_object_id) {
        crate::game_loop::quests::notify_spell_finished(
            world,
            player_object_id,
            npc_id,
            cast.skill_id,
            cast.target_object_id,
        );
        // `Valakas.addSpellFinishedId` — his script is not a quest script here.
        if npc_id == crate::game_loop::npc::bosses::valakas::VALAKAS {
            crate::game_loop::npc::bosses::valakas::on_spell_finished(world, player_object_id);
        }
    }

    // `finishSkill`'s last line, "On each repeat recharge shots before cast":
    // `caster.rechargeShots(useSoulShot(), useSpiritShot(), false)`. Ahead of
    // the cool phase, so a queued or repeated cast starts charged and reads
    // the spiritshot cast-speed bonus.
    crate::game_loop::skills::effects::shots::recharge_cast_shots(world, player_object_id, &skill);

    // Hold the cast slot for the cool phase (`stopCasting(false)` after
    // `_coolTime`), freeing inline when there's nothing to wait out.
    let cool_ticks = ms_to_ticks(cast.cool_ms);
    if cool_ticks == 0 {
        stop_casting(world, player_object_id);
    } else {
        world.scheduler.schedule(
            world.tick + cool_ticks,
            ScheduledTask::CastEnd {
                player_object_id,
                cast_seq,
            },
        );
    }
}

/// One target's leg of `Skill.activateSkill` — shared by a finished cast and a
/// trigger cast (`SkillCaster.triggerCast`).
pub(crate) fn activate_on_target(
    world: &mut World,
    caster_oid: i32,
    target_oid: i32,
    skill: &Skill,
) {
    // `Skill.activateSkill`'s reflection branch: a debuff can be bounced back
    // onto its own caster by the target's `ReflectSkill` chance. "If skill is
    // reflected instant effects should be casted on target and continuous
    // effects on caster": the continuous half lands on the caster with the
    // target as effector, and the instant half (the damage) still hits the
    // target. Java's `applyEffects(target, caster, false, 0)` also runs the
    // instant half on the caster — so a reflected nuke hit both — against its
    // own comment; the port does what the comment says.
    let reflected = calc_buff_debuff_reflection(world, target_oid, skill);
    if reflected {
        if !crate::game_loop::skills::effects::triggers::listeners::is_ignoring_skill_effects(
            world,
            caster_oid,
            skill.id,
            skill.level,
        ) {
            crate::game_loop::skills::effects::apply_continuous_half(
                world, target_oid, caster_oid, skill,
            );
        }
        crate::game_loop::skills::effects::apply_instant_effects(
            world, caster_oid, target_oid, skill,
        );
    } else {
        apply_skill_effects(world, caster_oid, target_oid, skill);
    }
    // `EffectScope.PVE`/`PVP` — applied to the same target as GENERAL, but
    // only for the matching matchup:
    //   playable → attackable  ⇒ PVE
    //   playable → playable    ⇒ PVP
    //   otherwise              ⇒ neither
    if let Some(extra) = matchup_effects(world, caster_oid, target_oid, skill)
        && !extra.is_empty()
    {
        let scoped = Skill {
            self_continuous: false,
            effects: extra,
            ..skill.clone()
        };
        // Reflected: only the scope's instant part, on the target.
        if reflected {
            crate::game_loop::skills::effects::apply_instant_effects(
                world, caster_oid, target_oid, &scoped,
            );
        } else {
            apply_skill_effects(world, caster_oid, target_oid, &scoped);
        }
    }
}

/// `Skill.activateSkill`'s `EffectScope.SELF` — a separate
/// `applyEffects(caster, caster, …)` after the target loop, so a skill can buff
/// its caster while debuffing its target (Blinding Blow 321, Critical Blow 409,
/// Vengeance 368, …). A copy of the skill the caster already holds is taken
/// off first (`stopSkillEffects(REMOVED, id)`), so the self part always lands
/// fresh rather than being weighed against itself by the stacking.
pub(crate) fn apply_self_effects(world: &mut World, caster_oid: i32, skill: &Skill) {
    if skill.self_effects.is_empty() {
        return;
    }
    if crate::game_loop::skills::abnormal::has_buff(world, caster_oid, skill.id) {
        crate::game_loop::skills::effects::handle_buff_expire(world, caster_oid, skill.id);
    }
    let self_skill = Skill {
        self_continuous: false,
        effects: skill.self_effects.clone(),
        ..skill.clone()
    };
    apply_skill_effects(world, caster_oid, caster_oid, &self_skill);
}

/// `SkillCaster.run`'s terminal `stopCasting(false)` — the cool phase ended.
pub(crate) fn handle_cast_end(world: &mut World, player_object_id: i32, cast_seq: u64) {
    let Some(cast) = live_cast(world, player_object_id, cast_seq) else {
        return;
    };
    let (skill_id, target, shift) = (cast.skill_id, cast.target_object_id, cast.shift);
    let (skill_level, skill_sub_level) = (cast.skill_level, cast.skill_sub_level);
    // `caster.getAI().getNextIntention() == null`: whatever the player asked
    // for during the cast runs from `stop_casting` and is not overridden.
    let next_intention = world
        .objects
        .has_component::<data::model::components::combat::QueuedAction>(&player_object_id);
    stop_casting(world, player_object_id);
    // `SkillCaster.finishSkill`'s "Attack target after skill use" block, which
    // is why a Power Strike leaves you swinging rather than standing still,
    // and an Elemental Spike keeps being cast.
    if next_intention {
        return;
    }
    resume_action_after_cast(
        world,
        player_object_id,
        target,
        skill_id,
        skill_level,
        skill_sub_level,
        shift,
    );
}

/// Test hook for [`resume_action_after_cast`], private to this module.
#[cfg(test)]
pub(crate) fn resume_action_after_cast_for_test(
    world: &mut World,
    caster_oid: i32,
    target_oid: i32,
    skill_id: i32,
    skill_level: i32,
    skill_sub_level: i32,
    shift: bool,
) {
    resume_action_after_cast(
        world,
        caster_oid,
        target_oid,
        skill_id,
        skill_level,
        skill_sub_level,
        shift,
    );
}

/// `SkillCaster.finishSkill`'s next-action block — see the call site. The
/// skill is the finished cast's own instance (`_skill`): its id, level and
/// enchant sub-level.
fn resume_action_after_cast(
    world: &mut World,
    caster_oid: i32,
    target_oid: i32,
    skill_id: i32,
    skill_level: i32,
    skill_sub_level: i32,
    shift: bool,
) {
    use data::model::skill::NextAction;

    let Some(skill) = world
        .data
        .skill_data
        .get_enchanted(skill_id, skill_level, skill_sub_level)
        .or_else(|| world.data.skill_data.get(skill_id, skill_level))
        .cloned()
    else {
        return;
    };
    let next = skill.next_action;
    if next == NextAction::None {
        return;
    }
    // Players only: an NPC's post-cast behaviour is its own AI's business
    // (`npc_ai` re-thinks every tick), and Java routes NPCs through the same
    // `setIntention` this port expresses as `Intent`.
    if !world.objects.has_component::<Player>(&caster_oid) {
        return;
    }
    // `(target != null) && (target != caster) && target.isAutoAttackable(caster)`.
    if target_oid == caster_oid || target_oid == 0 {
        return;
    }
    if target_state(world, target_oid).is_none() {
        return;
    }
    if !crate::game_loop::combat::target::attackable::is_auto_attackable(
        world, caster_oid, target_oid,
    ) {
        return;
    }
    match next {
        // "Auto play handles the attacking." A shift-cast (`_shiftPressed`)
        // does not start the attack at all.
        NextAction::Attack => {
            if !shift && !crate::game_loop::automation::play::is_auto_playing(world, caster_oid) {
                crate::game_loop::combat::resume_attack_intent(world, caster_oid, target_oid);
            }
        }
        // `setIntention(CAST, skill, target, item, false, false)`: the same
        // skill again, on the same target, with neither ctrl nor shift — the
        // Feoh's Elemental Spike and the Tyrr's Hydro Attack repeat until the
        // target dies, the reuse or the MP runs out, or the player does
        // something else. No `useMagic`: the intention goes straight to the
        // think, which walks or runs `doCast`, so a refusal there is
        // `castSkill`'s (bare `ActionFailed` for the reuse, then IDLE). The
        // skill is the cast's own instance (`_skill`) — a stance variant and
        // an enchant included, even one changed during the cast.
        NextAction::Cast => {
            if let Some(client_id) = helpers::client_for_player(world, caster_oid) {
                super::request::set_cast_intention(
                    world, client_id, caster_oid, &skill, target_oid, false, false,
                );
            }
        }
        NextAction::None => {}
    }
}

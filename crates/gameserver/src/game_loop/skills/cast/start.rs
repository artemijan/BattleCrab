//! Phase 0: `SkillCaster.startCasting` — and `stop_casting`, where every
//! cast-stop path funnels.

use super::set_skill_reuse;
use super::stop_channelizing;
use super::target_state;
use crate::game_loop::character::inventory;
use crate::game_loop::combat::run_queued_action;
use crate::game_loop::helpers;
use crate::game_loop::net::broadcast;
use crate::game_loop::space::position;
use crate::model::Player;
use crate::model::components::combat::Casting;
use crate::model::components::combat::QueuedAction;
use crate::model::components::space::Position;
use crate::model::components::stats::Vitals;
use crate::model::formulas;
use crate::model::skill::Skill;
use crate::model::skill::target::OperateType;
use crate::network::server_packets;
use crate::scheduler::ScheduledTask;
use crate::scheduler::ms_to_ticks;
use crate::world::World;
/// Port of `SkillCaster.startCasting` (phase 0). Narrowing: no skill mastery,
/// no `MAGIC_REUSE_RATE` stat (reuse = the skill's `reuseDelay`), no fame/
/// clan-rep consumes (item reagents ARE consumed — see below), no
/// `stopEffectsOnAction`, no `MoveToPawn` cosmetic (only `ExRotation` for
/// target facing).
pub(crate) fn start_casting(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    skill: &Skill,
    target_oid: i32,
) {
    use server_packets::{SmParam, sm_ids};

    // `SkillCaster.castSkill`: "Prevent players from attacking before the
    // Olympiad countdown ends." A null caster makes `doCast` answer
    // `ActionFailed` and idle the AI.
    if skill.is_bad() && crate::game_loop::olympiad::matches::waiting_for_start(world, object_id) {
        crate::game_loop::helpers::send_action_failed(world, client_id);
        world
            .objects
            .remove_component::<crate::model::components::combat::Intent>(&object_id);
        return;
    }

    let Some(player) = world.objects.get_component::<Player>(&object_id) else {
        return;
    };
    let Some(base) = world
        .objects
        .get_component::<crate::model::components::stats::BaseStats>(&object_id)
    else {
        return;
    };
    let Some(mods) = world
        .objects
        .get_component::<crate::model::components::stats::StatModifiers>(&object_id)
    else {
        return;
    };
    let Some(combat) = world
        .objects
        .get_component::<crate::model::components::stats::CombatStats>(&object_id)
    else {
        return;
    };
    // `calcSkillTimeFactor`'s `spiritshotHitTime`: a charged mage casts at
    // ×1.4. Java recharges at the end of a cast (`finishSkill`), so this reads
    // the shot the previous cast left charged.
    let spiritshot_charged = player.is_charged_shot(crate::model::ShotType::Spiritshots)
        || player.is_charged_shot(crate::model::ShotType::BlessedSpiritshots);
    // `calcAtkSpdMultiplier` reads `Stat.weaponBaseValue(PHYSICAL_ATTACK_SPEED)`
    // — the equipped weapon's speed, not the class base — so a physical skill
    // swung with a dagger casts faster than the same skill bare-handed.
    let weapon_p_atk_spd = world
        .objects
        .get_component::<crate::model::inventory::Inventory>(&object_id)
        .and_then(|inv| {
            crate::model::stat_finalize::weapon_base_stat(
                inv,
                &world.data,
                crate::model::stats::Stat::PhysicalAttackSpeed,
            )
        });
    let (hit_ms, cancel_ms, cool_ms) = formulas::timing::calc_cast_times(
        player,
        base,
        mods,
        combat,
        &world.data,
        skill,
        spiritshot_charged,
        weapon_p_atk_spd,
    );
    let displayed_cast_time = hit_ms + cancel_ms;

    // Register the reuse (skipped when trivially short, like Java's `> 10`),
    // under the shared group id when the skill has one. `MagicSkillUse`
    // carries the delay as computed here.
    let reuse_delay = set_skill_reuse(world, object_id, skill);

    // The post-cast raid-curse scan (Java runs it at the tail of the cast, so
    // the skill itself goes off first). Catches a high-level player *helping*
    // a low-level raid party from outside the fight, which the damage-side
    // check never sees.
    crate::game_loop::raid_curse::on_skill_cast_near_raid(world, object_id, skill);

    // A new cast wipes the queue slot — Java clears `_queuedSkill` on every
    // successful `useMagic`, `changeIntention` drops `_nextIntention` for
    // offensive skills, and `setIntention(CAST)` cancels a pending equip.
    world.objects.remove_component::<QueuedAction>(&object_id);

    // Stop movement (`clientStopMoving`) — the client freezes on its own; the
    // broadcast pins the position for everyone else. The interrupted manual
    // move is NOT resumed: `PlayerAI.changeIntention` does save the MOVE_TO
    // as `_nextIntention` when a good-skill CAST comes in, but
    // `startCasting` immediately follows with `setIntention(IDLE)`, whose
    // `changeIntention(IDLE)` wipes `_nextIntention` ("Also replace other
    // intentions with idle. (Mainly done for AI_INTENTION_MOVE_TO)"). An
    // attack loop's chase leg is different: the surviving `Intent` component
    // resumes the loop (and its chase) by itself.
    position::stop_movement(world, object_id);

    // Face the target (Java: `setHeading` + broadcast `ExRotation`).
    if target_oid != object_id {
        let Some((tx, ty, _, _)) = target_state(world, target_oid) else {
            return;
        };
        let heading = {
            let Some(pos) = world.objects.get_component::<Position>(&object_id) else {
                return;
            };
            crate::model::movement::calculate_heading((tx - pos.x) as f64, (ty - pos.y) as f64)
        };
        if let Some(pos) = world.objects.get_component_mut::<Position>(&object_id) {
            pos.heading = heading;
        }
        broadcast::broadcast_including_self(
            world,
            object_id,
            &crate::network::enter_world::ex_rotation(object_id, heading),
        );
    }

    // Initial MP consume + StatusUpdate (re-checked here in Java too).
    let mut mp_update = None;
    if skill.mp_initial_consume > 0 {
        let Some(vitals) = world.objects.get_component_mut::<Vitals>(&object_id) else {
            return;
        };
        if vitals.cur_mp < skill.mp_initial_consume as f64 {
            helpers::send_sm_and_action_failed(world, client_id, sm_ids::NOT_ENOUGH_MP, &[]);
            return;
        }
        vitals.cur_mp -= skill.mp_initial_consume as f64;
        mp_update = Some(vitals.cur_mp as i32);
    }
    if let Some(mp) = mp_update {
        helpers::send_to_client(
            world,
            client_id,
            server_packets::status_update(
                object_id,
                &[(server_packets::status_update_type::CUR_MP, mp)],
            ),
        );
        crate::game_loop::party::notify_party_vitals(world, object_id);
    }

    // Broadcast the cast start — unless `isNotBroadcastable()` — then the
    // caster-only YOU_USE_S1 + cast bar.
    {
        let Some((tx, ty, tz, _)) = target_state(world, target_oid) else {
            return;
        };
        let caster = &world
            .objects
            .get_component::<Player>(&object_id)
            .expect("player");
        let Some(caster_pos) = world.objects.get_component::<Position>(&object_id) else {
            return;
        };
        if !skill.not_broadcastable {
            broadcast::broadcast_including_self(
                world,
                object_id,
                &server_packets::magic_skill_use(
                    caster,
                    caster_pos,
                    (target_oid, tx, ty, tz),
                    skill.id,
                    skill.level,
                    displayed_cast_time,
                    skill.reuse_delay_group,
                    reuse_delay,
                ),
            );
            // A `GROUND`/`FAN_PB` cast also shows its aimed spot, 100 ms on.
            if skill.target_type == crate::model::skill::target::TargetType::Ground
                && skill.affect_scope == crate::model::skill::target::AffectScope::FanPointBlank
                && let Some(spot) = world
                    .objects
                    .get_component::<crate::model::components::space::GroundSkillTarget>(&object_id)
            {
                let task = ScheduledTask::MagicSkillUseGround {
                    object_id,
                    skill_id: skill.id,
                    x: spot.x,
                    y: spot.y,
                    z: spot.z,
                };
                world
                    .scheduler
                    .schedule(world.tick + ms_to_ticks(100), task);
            }
        }
    }
    helpers::send_sm_to_client(
        world,
        client_id,
        sm_ids::YOU_USE_S1,
        &[SmParam::SkillName {
            id: skill.id,
            level: skill.level,
        }],
    );
    helpers::send_to_client(
        world,
        client_id,
        server_packets::setup_gauge(object_id, 0, displayed_cast_time),
    );

    // Reagent consume (`SkillCaster.startCasting`): bad skills and pure
    // reagents (Java `defaultAction == NONE`, which an item without the key gets
    // too — `ActionType::None`, plus this port's `Other`, which covers values `checkConsume` never branches on) pay at cast
    // start; usable items pay in their own handler, so scrolls don't consume
    // twice. Volcano's Magic Symbol 8876 lands here.
    if skill.item_consume_id > 0 && skill.item_consume_count > 0 {
        let is_reagent = skill.is_bad()
            || world
                .data
                .item_data
                .get(skill.item_consume_id)
                .is_none_or(|t| {
                    use crate::data::item_data::kinds::ActionType;
                    matches!(t.default_action, ActionType::None | ActionType::Other)
                });
        if is_reagent {
            inventory::take_items(
                world,
                client_id,
                object_id,
                skill.item_consume_id,
                skill.item_consume_count as i64,
            );
        }
    }

    // "Tempfix for the delayed TriggerSkillByDualRange effect skill": past the
    // consumes and the cast broadcast, the carrier hands over to its close or
    // range skill and its own cast ends (`return false` → `stopCasting`).
    if let Some(effect) = crate::game_loop::skills::effects::dual_range_effect(skill).cloned() {
        crate::game_loop::skills::effects::dual_range(world, object_id, target_oid, skill, &effect);
        return;
    }
    // `applyEffectScope(EffectScope.START, …)` on the target. Only the
    // scope's own list, so the skill's other scopes are not applied twice.
    if !skill.start_effects.is_empty() {
        let start = crate::model::skill::Skill {
            id: skill.id,
            level: skill.level,
            effects: skill.start_effects.clone(),
            ..Default::default()
        };
        crate::game_loop::skills::effects::apply_skill_effects(
            world, object_id, target_oid, &start,
        );
    }

    let cast_seq = {
        let Some(player) = world.objects.get_component_mut::<Player>(&object_id) else {
            return;
        };
        player.cast_seq += 1;
        player.cast_seq
    };
    begin_cast(
        world, object_id, target_oid, skill, cast_seq, hit_ms, cancel_ms, cool_ms,
    );

    // `SkillCaster.startCasting`'s channeling hook: the `SkillChannelizer`
    // fixed-rate task — first fire after `channelingStart`, then every
    // `channelingTickInterval` (the tick handler re-schedules itself while
    // the cast lives; `stop_casting` removing `Casting` is Java's
    // `stopChanneling`, on completion and abort alike).
    if skill.operate_type == OperateType::Channeling && skill.channeling_tick_ms > 0 {
        world.scheduler.schedule(
            world.tick + ms_to_ticks(skill.channeling_start_ms),
            ScheduledTask::ChannelingTick {
                player_object_id: object_id,
                cast_seq,
            },
        );
    }
}

/// The shared arm of `SkillCaster.startCasting`, player and NPC caster alike:
/// occupy the `Casting` slot and arm the `SkillLaunch` timer `hit_ms` out.
/// Everything caster-specific stays with the callers — the cast-time formulas
/// differ deliberately (DEX/WIT for a player, raw `atkSpd/333` for an NPC),
/// and the sequence counter lives on `Player` for one and `NpcAi` for the
/// other. `trigger_item_object_id` starts 0 for both; the item-skill path
/// stamps it right after via [`set_cast_trigger_item`].
#[allow(clippy::too_many_arguments)]
pub(crate) fn begin_cast(
    world: &mut World,
    caster_oid: i32,
    target_oid: i32,
    skill: &Skill,
    seq: u64,
    hit_ms: i32,
    cancel_ms: i32,
    cool_ms: i32,
) {
    world.objects.add_components(
        &caster_oid,
        Casting(crate::model::CastState {
            skill_id: skill.id,
            skill_level: skill.level,
            skill_sub_level: skill.sub_level,
            target_object_id: target_oid,
            seq,
            launched: false,
            cancel_ms,
            cool_ms,
            trigger_item_object_id: 0,
            from_item: false,
            item_potion: false,
        }),
    );
    world.scheduler.schedule(
        world.tick + ms_to_ticks(hit_ms),
        ScheduledTask::SkillLaunch {
            player_object_id: caster_oid,
            cast_seq: seq,
        },
    );
}

/// Every cast-stop path funnels here — Java `SkillCaster.stopCasting`: free
/// the casting slot, then fire whatever the cast held back (the queued skill
/// `useMagic` replay, or `EVT_FINISH_CASTING` → the saved MOVE_TO / pending
/// equip). The dead don't replay (guarded in `run_queued_action`; the slot is
/// also cleared in `player_do_die`).
pub(crate) fn stop_casting(world: &mut World, object_id: i32) {
    world.objects.remove_component::<Casting>(&object_id);
    // Java `stopChanneling()` runs off the same stop path.
    stop_channelizing(world, object_id);
    run_queued_action(world, object_id);
}

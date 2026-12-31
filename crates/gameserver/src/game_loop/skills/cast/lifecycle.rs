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
use commons::number::ToNumber;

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

pub(super) fn live_cast_skill(
    world: &World,
    player_object_id: i32,
    cast_seq: u64,
) -> Option<(data::model::CastState, Skill)> {
    let cast = live_cast(world, player_object_id, cast_seq)?;
    let skill = crate::game_loop::skills::skill_variant(
        world,
        cast.skill_id,
        cast.skill_level,
        cast.skill_sub_level,
    )
    .cloned()?;
    Some((cast, skill))
}

pub(crate) struct SkillSeeScan {
    player: i32,
    caster_is_summon: bool,
    witnesses: Vec<i32>,
}

/// Scans every NPC within 1000 of the player (not of the summon or trap that
/// cast), not just the skill's targets.
pub(crate) fn skill_see_scan(world: &World, caster: i32) -> Option<SkillSeeScan> {
    const SKILL_SEE_RANGE: f64 = 1000.0;
    if !caster_has_player(world, caster) {
        return None;
    }
    let player = crate::game_loop::combat::pvp::acting_player(world, caster);
    let caster_is_summon = crate::game_loop::servitor::owner_of(world, caster).is_some();
    let witnesses = match (
        maybe_position(world, player),
        position::region_cell_of(world, player),
    ) {
        (Some(pos), Some(region)) => world
            .npcs_visible_from(region)
            .into_iter()
            .filter(|oid| {
                world.comp_is::<Position>(*oid, |p| pos.distance_2d(p) <= SKILL_SEE_RANGE)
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
        // A beneficial skill near a fighting mob draws `effectPoint * 150 /
        // (level + 7)` hate to the summon that cast it, else the player.
        let fighting = world
            .objects
            .get_component::<data::model::npc::NpcAi>(&witness)
            .is_some_and(|ai| ai.intention == data::model::npc::NpcIntention::Attack)
            && npc::npc_template(world, witness)
                .is_some_and(data::npc_data::NpcTemplate::is_auto_attackable)
            && !crate::game_loop::npc::fake_player::is_fake(world, witness);
        if skill.effect_point > 0 && fighting {
            let npc_target = world
                .objects
                .get_component::<data::model::npc::AggroList>(&witness)
                .and_then(data::model::npc::AggroList::most_hated);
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
    // The curse goes to the player behind the cast, by their level.
    crate::game_loop::npc::bosses::raid_curse::on_skill_cast_near_raid(
        world,
        player,
        skill.is_bad(),
    );
}

pub(crate) fn handle_skill_launch(world: &mut World, player_object_id: i32, cast_seq: u64) {
    let Some((cast, skill)) = live_cast_skill(world, player_object_id, cast_seq) else {
        return;
    };

    // A target out of view is still checked for range at its last spot; in
    // range the cast stops quietly.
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
            let reach = f64::from(skill.effect_range) + caster_radius + spot.collision_radius;
            if spot.position().distance_3d(&caster_pos) > reach {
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

    // Targets are picked at launch: a mob entering the area afterwards is not
    // hit, one leaving still is.
    let targets = crate::game_loop::skills::affect::targets_affected(
        world,
        player_object_id,
        cast.target_object_id,
        &skill,
    );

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

pub(crate) fn handle_skill_finish(world: &mut World, player_object_id: i32, cast_seq: u64) {
    use server_packets::sm_ids;

    let Some((cast, skill)) = live_cast_skill(world, player_object_id, cast_seq) else {
        return;
    };
    let client_id = helpers::client_for_player(world, player_object_id);

    // MP is spent before HP is checked, so a cast the HP check stops has still
    // paid its MP.
    let scaled_mp_consume =
        crate::game_loop::skills::effects::mp_consume_for(world, player_object_id, &skill);
    let mut updates = Vec::new();
    let mut refusal = None;
    if let Some(vitals) = world.objects.get_component_mut::<Vitals>(&player_object_id) {
        // Branch on the raw cost, so a free skill stays free however the rates
        // move.
        if skill.mp_consume > 0 && scaled_mp_consume > 0 {
            if vitals.cur_mp < f64::from(scaled_mp_consume) {
                refusal = Some(sm_ids::NOT_ENOUGH_MP);
            } else {
                vitals.cur_mp = (vitals.cur_mp - f64::from(scaled_mp_consume)).max(0.0);
                updates.push((
                    server_packets::status_update_type::CUR_MP,
                    vitals.cur_mp.to_i32(),
                ));
            }
        }
        if refusal.is_none() && skill.hp_consume > 0 {
            if vitals.cur_hp <= f64::from(skill.hp_consume) {
                refusal = Some(sm_ids::NOT_ENOUGH_HP);
            } else {
                vitals.cur_hp = (vitals.cur_hp - f64::from(skill.hp_consume)).max(0.0);
                updates.push((
                    server_packets::status_update_type::CUR_HP,
                    vitals.cur_hp.to_i32(),
                ));
            }
        }
    } else {
        return;
    }
    if let Some(sm) = refusal {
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

    // Souls never refuse; a short charge pool aborts the cast with nothing
    // landed.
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
        inventory::send_inventory_update(world, player_object_id, &[change]);
    }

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
    let skill_see = skill_see_scan(world, player_object_id);
    let affected_for_hate = affected.clone();

    // Fires after the costs are paid and before any effect lands.
    crate::game_loop::skills::effects::fire_magic_type_triggers(
        world,
        player_object_id,
        cast.target_object_id,
        &skill,
    );
    if skill.is_bad() {
        crate::game_loop::npc::doppelganger::on_summoner_offense(
            world,
            player_object_id,
            cast.target_object_id,
        );
    }

    for &target_oid in &affected {
        crate::game_loop::npc::bosses::raid_curse::on_skill_target(
            world,
            player_object_id,
            target_oid,
            skill.is_bad(),
        );
    }
    // Only single-target, non-static casts fire the weapon and augment procs.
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

    world.skill_item_potion = cast.item_potion;
    let consequences = skill_see.is_some();
    for target_oid in affected {
        // An AoE's effects on an earlier target can kill or despawn a later
        // one.
        if target_state(world, target_oid).is_none() {
            continue;
        }
        activate_on_target(world, player_object_id, target_oid, &skill);
        if consequences {
            apply_cast_consequences(world, player_object_id, target_oid, &skill);
        }
    }
    world.skill_item_potion = false;
    crate::game_loop::npc::fake_player::flag_on_strike(
        world,
        player_object_id,
        cast.target_object_id,
    );

    if let Some(scan) = skill_see {
        skill_see_react(world, player_object_id, scan, &skill, &affected_for_hate);
    }

    apply_self_effects(world, player_object_id, &skill);
    // The shot is spent once per cast, after every target and the self effects.
    crate::game_loop::skills::effects::shots::uncharge_cast_shot(world, player_object_id, &skill);
    if skill.is_suicide_attack && crate::game_loop::combat::is_npc_oid(player_object_id) {
        npc::death::npc_do_die(world, player_object_id, player_object_id);
    }

    // A bad skill starts the 15 s combat stance, except with `withoutAction` or
    // `DOOR_TREASURE`. Once per cast.
    if skill.is_bad()
        && !skill.without_action
        && skill.target_type != data::model::skill::target::TargetType::DoorTreasure
    {
        crate::game_loop::combat::refresh_attack_stance(world, player_object_id);
    }

    if let Some(npc_id) = npc::npc_id_of(world, player_object_id) {
        crate::game_loop::quests::notify_spell_finished(
            world,
            player_object_id,
            npc_id,
            cast.skill_id,
            cast.target_object_id,
        );
        if npc_id == crate::game_loop::npc::bosses::valakas::VALAKAS {
            crate::game_loop::npc::bosses::valakas::on_spell_finished(world, player_object_id);
        }
    }

    // Before the cool phase, so a queued or repeated cast starts charged and
    // gets the spiritshot cast-speed bonus.
    crate::game_loop::skills::effects::shots::recharge_cast_shots(world, player_object_id, &skill);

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

pub(crate) fn activate_on_target(
    world: &mut World,
    caster_oid: i32,
    target_oid: i32,
    skill: &Skill,
) {
    // A reflected debuff puts the continuous effects on the caster; the instant
    // ones still hit only the target.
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
    if let Some(extra) = matchup_effects(world, caster_oid, target_oid, skill)
        && !extra.is_empty()
    {
        let scoped = Skill {
            self_continuous: false,
            effects: extra,
            ..skill.clone()
        };
        if reflected {
            crate::game_loop::skills::effects::apply_instant_effects(
                world, caster_oid, target_oid, &scoped,
            );
        } else {
            apply_skill_effects(world, caster_oid, target_oid, &scoped);
        }
    }
}

/// A copy the caster already holds is removed first, so the self part always
/// lands fresh.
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

pub(crate) fn handle_cast_end(world: &mut World, player_object_id: i32, cast_seq: u64) {
    let Some(cast) = live_cast(world, player_object_id, cast_seq) else {
        return;
    };
    let (skill_id, target, shift) = (cast.skill_id, cast.target_object_id, cast.shift);
    let (skill_level, skill_sub_level) = (cast.skill_level, cast.skill_sub_level);
    let next_intention = world
        .objects
        .has_component::<data::model::components::combat::QueuedAction>(&player_object_id);
    stop_casting(world, player_object_id);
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

    let Some(skill) =
        crate::game_loop::skills::skill_as_known(world, skill_id, skill_level, skill_sub_level)
    else {
        return;
    };
    let next = skill.next_action;
    if next == NextAction::None {
        return;
    }
    if !world.objects.has_component::<Player>(&caster_oid) {
        return;
    }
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
        // A shift-cast does not start the attack.
        NextAction::Attack => {
            if !shift && !crate::game_loop::automation::play::is_auto_playing(world, caster_oid) {
                crate::game_loop::combat::resume_attack_intent(world, caster_oid, target_oid);
            }
        }
        // The same skill on the same target again, keeping the cast's own
        // instance (stance variant and enchant).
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

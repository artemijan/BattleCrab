use super::set_skill_reuse;
use super::stop_channelizing;
use super::target_state;
use crate::game_loop::character::inventory;
use crate::game_loop::combat::run_queued_action;
use crate::game_loop::helpers;
use crate::game_loop::net::broadcast;
use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::space::position;
use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::model::Player;
use data::model::components::combat::Casting;
use data::model::components::combat::QueuedAction;
use data::model::components::space::Position;
use data::model::components::stats::Vitals;
use data::model::formulas;
use data::model::skill::Skill;
use data::model::skill::target::OperateType;
use data::model::ticks::ms_to_ticks;
use network::server_packets;
const SUMMON_PET: i32 = 2046;

pub(crate) fn start_casting(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    skill: &Skill,
    target_oid: i32,
) {
    use server_packets::sm_ids;

    // Recharged ahead of the cast-time read, so the spiritshot bonus applies to
    // the first cast after login too.
    {
        let (physical, magic) = (
            crate::game_loop::skills::effects::shots::uses_soulshot(skill),
            skill.magic_type == 1,
        );
        if physical || magic {
            crate::game_loop::items::recharge_shots(world, object_id, physical, magic, false);
        }
    }

    let Some(player) = world.objects.get_component::<Player>(&object_id) else {
        return;
    };
    let Some(base) = world
        .objects
        .get_component::<data::model::components::stats::BaseStats>(&object_id)
    else {
        return;
    };
    let Some(mods) = world
        .objects
        .get_component::<data::model::components::stats::StatModifiers>(&object_id)
    else {
        return;
    };
    let Some(combat) = world
        .objects
        .get_component::<data::model::components::stats::CombatStats>(&object_id)
    else {
        return;
    };
    let spiritshot_charged = player.is_charged_shot(data::model::ShotType::Spiritshots)
        || player.is_charged_shot(data::model::ShotType::BlessedSpiritshots);
    let weapon_p_atk_spd = world
        .objects
        .get_component::<data::model::inventory::Inventory>(&object_id)
        .and_then(|inv| {
            data::model::stat_finalize::weapon_base_stat(
                inv,
                &world.data,
                data::model::stats::Stat::PhysicalAttackSpeed,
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

    let reuse_delay = set_skill_reuse(world, object_id, skill);

    world.objects.remove_component::<QueuedAction>(&object_id);

    // The cast takes over the intention, so the attack loop does not resume by
    // itself. A `withoutAction` skill leaves it alone.
    if !skill.without_action {
        world
            .objects
            .remove_component::<data::model::components::combat::Intent>(&object_id);
    }

    // The interrupted manual move is not resumed; an attack's chase resumes by
    // itself.
    position::stop_movement(world, object_id);

    if target_oid != object_id {
        let Some((tx, ty, _, _)) = target_state(world, target_oid) else {
            return;
        };
        let heading = {
            let Some(pos) = world.objects.get_component::<Position>(&object_id) else {
                return;
            };
            data::model::movement::calculate_heading(f64::from(tx - pos.x), f64::from(ty - pos.y))
        };
        position::turn(world, object_id, heading);
    }

    // Effects are stopped before the cast bar and the mana.
    if !skill.without_action {
        crate::game_loop::skills::effects::stop_effects_on_action(world, object_id);
    }

    let mut mp_update = None;
    if skill.mp_initial_consume > 0 {
        let Some(vitals) = world.objects.get_component_mut::<Vitals>(&object_id) else {
            return;
        };
        if vitals.cur_mp < f64::from(skill.mp_initial_consume) {
            helpers::send_sm_and_action_failed(world, client_id, sm_ids::NOT_ENOUGH_MP, &[]);
            return;
        }
        vitals.cur_mp -= f64::from(skill.mp_initial_consume);
        mp_update = Some(vitals.cur_mp.to_i32());
    }
    if let Some(mp) = mp_update {
        helpers::send_to_client(
            world,
            client_id,
            server_packets::status_update(
                object_id,
                true,
                0,
                &[(server_packets::status_update_type::CUR_MP, mp)],
            ),
        );
        crate::game_loop::party::notify_party_vitals(world, object_id);
    }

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
                    world
                        .objects
                        .get_component::<data::model::components::space::GroundSkillTarget>(
                            &object_id,
                        )
                        .map(|g| (g.x, g.y, g.z)),
                    skill.id,
                    skill.level,
                    displayed_cast_time,
                    skill.reuse_delay_group,
                    reuse_delay,
                ),
            );
        }
    }
    if !skill.hiding_messages {
        if skill.id == SUMMON_PET {
            helpers::send_sm_to_client(world, client_id, sm_ids::SUMMONING_YOUR_PET, &[]);
        } else {
            helpers::send_sm_to_client(world, client_id, sm_ids::YOU_USE_S1, &[skill.name_param()]);
        }
    }
    helpers::send_to_client(
        world,
        client_id,
        server_packets::setup_gauge(object_id, 0, displayed_cast_time),
    );

    // Bad skills and pure reagents pay here; usable items pay in their own
    // handler, so scrolls do not consume twice.
    if skill.item_consume_id > 0 && skill.item_consume_count > 0 {
        let is_reagent = skill.is_bad()
            || world
                .data
                .item_data
                .get(skill.item_consume_id)
                .is_none_or(|t| t.default_action == data::item_data::kinds::ActionType::None);
        if is_reagent {
            inventory::take_items(
                world,
                client_id,
                object_id,
                skill.item_consume_id,
                i64::from(skill.item_consume_count),
            );
        }
    }

    if !pay_fame_and_clan_reputation(world, client_id, object_id, skill) {
        return;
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
        Casting(data::model::CastState {
            skill_id: skill.id,
            skill_level: skill.level,
            skill_sub_level: skill.sub_level,
            target_object_id: target_oid,
            seq,
            launched: false,
            cancel_ms,
            cool_ms,
            trigger_item_object_id: 0,
            item_potion: false,
            targets: None,
            shift: false,
        }),
    );
    world.scheduler.schedule(
        world.tick + ms_to_ticks(hit_ms),
        ScheduledTask::SkillLaunch {
            player_object_id: caster_oid,
            cast_seq: seq,
        },
    );
    if !skill.start_effects.is_empty() && crate::game_loop::npc::is_creature(world, target_oid) {
        let started = Skill {
            effects: skill.start_effects.clone(),
            self_continuous: false,
            ..skill.clone()
        };
        crate::game_loop::skills::effects::apply_skill_effects(
            world, caster_oid, target_oid, &started,
        );
    }
}

pub(crate) fn stop_casting(world: &mut World, object_id: i32) {
    world.objects.remove_component::<Casting>(&object_id);
    stop_channelizing(world, object_id);
    run_queued_action(world, object_id, true);
    crate::game_loop::social::couple_action::on_next_action(world, object_id, true);
}

/// Returns `false` (the cast does not start) when fame or clan reputation ran
/// short since the use check; a fame shortfall is answered with the clan
/// reputation line.
fn pay_fame_and_clan_reputation(
    world: &mut World,
    client_id: u32,
    object_id: i32,
    skill: &Skill,
) -> bool {
    use server_packets::{SmParam, sm_ids};
    if skill.fame_point_consume > 0 {
        let fame = world
            .objects
            .get_component::<Player>(&object_id)
            .map_or(0, |p| p.fame);
        if fame < skill.fame_point_consume {
            helpers::send_sm_to_client(
                world,
                client_id,
                sm_ids::YOU_DON_T_HAVE_ENOUGH_CLAN_REPUTATION_POINTS_TO_DO_THAT,
                &[],
            );
            return false;
        }
        crate::game_loop::siege::set_fame_clamped(world, object_id, |f| {
            f - skill.fame_point_consume
        });
        helpers::send_sm_to_client(
            world,
            client_id,
            sm_ids::S1_FAME_HAS_BEEN_CONSUMED,
            &[SmParam::Int(skill.fame_point_consume)],
        );
    }
    if skill.clan_rep_consume > 0 {
        let clan_id = world
            .objects
            .get_component::<Player>(&object_id)
            .map_or(0, |p| p.clan_id);
        let score = world.clans.get(&clan_id).map(|c| c.reputation_score);
        if score.is_none_or(|s| s < skill.clan_rep_consume) {
            helpers::send_sm_to_client(
                world,
                client_id,
                sm_ids::THE_CLAN_REPUTATION_IS_TOO_LOW,
                &[],
            );
            return false;
        }
        crate::game_loop::clans::add_clan_reputation(world, clan_id, -skill.clan_rep_consume);
        helpers::send_sm_to_client(
            world,
            client_id,
            sm_ids::S1_CLAN_REPUTATION_HAS_BEEN_CONSUMED,
            &[SmParam::Int(skill.clan_rep_consume)],
        );
    }
    true
}

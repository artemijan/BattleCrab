use super::set_attack_intention;
use super::set_running;
use crate::game_loop::combat::ATTACK_TIMEOUT_TICKS;
use crate::game_loop::combat::pvp;
use crate::game_loop::helpers::hp_pair;
use crate::game_loop::helpers::is_dead;
use crate::game_loop::helpers::is_playable;
use crate::game_loop::npc::npc_id_of;
use crate::game_loop::space::position::maybe_position;
use crate::game_loop::space::position::region_cell_of;
use crate::game_loop::world::World;
use data::model::components::combat::Casting;
use data::model::npc::AggroList;
use data::model::npc::NpcAi;
use data::model::npc::NpcIntention;
/// Runs on the blow, not the think, and only if the attacker is already on the
/// attack-by list, so the first auto-attack blow calls nobody. `just_listed`
/// marks a skill caster listed just now.
pub(crate) fn faction_call_on_attacked(
    world: &mut World,
    npc_oid: i32,
    attacker_oid: i32,
    just_listed: bool,
) {
    let Some((help_range, collision)) = npc_id_of(world, npc_oid).and_then(|id| {
        world
            .data
            .npc_data
            .get(id)
            .filter(|t| !t.clans.is_empty())
            .map(|t| (t.clan_help_range, t.collision_radius))
    }) else {
        return;
    };
    let entry = world
        .objects
        .get_component::<AggroList>(&npc_oid)
        .and_then(|a| a.0.get(&attacker_oid).copied());
    if !just_listed && !entry.is_some_and(|info| info.damage > 0.0) {
        return;
    }
    let caller_hate = entry.map_or(0.0, |info| info.hate).max(1.0);
    let attacker_playable = is_playable(world, attacker_oid);
    let Some(target_pos) = maybe_position(world, attacker_oid) else {
        return;
    };

    for other in faction_recruits(
        world,
        npc_oid,
        f64::from(help_range) + collision,
        target_pos.z,
        true,
    ) {
        let sees = maybe_position(world, other).is_some_and(|p| {
            crate::game_loop::space::position::can_see_object(
                world,
                other,
                &p,
                attacker_oid,
                &target_pos,
            )
        });
        if attacker_playable {
            if sees {
                recruit_to_attack(world, other, attacker_oid, 1.0);
            }
            let attacker = pvp::acting_player(world, attacker_oid);
            on_faction_call_script(world, other, npc_oid, attacker);
        } else if sees {
            if let Some(aggro) = world.objects.get_component_mut::<AggroList>(&other) {
                aggro.0.entry(attacker_oid).or_default().hate += caller_hate;
            }
            set_attack_intention(world, other);
        }
    }
}

/// The only call that fires when a monster is one-shot. Unlike the call on a
/// hit: non-GM playable killer only, no collision radius in the range,
/// `ignoreClanNpcIds` not consulted.
pub(crate) fn faction_call_on_kill(world: &mut World, npc_oid: i32, killer_oid: i32) {
    if !is_playable(world, killer_oid) {
        return;
    }
    let actor = pvp::acting_player(world, killer_oid);
    if world
        .objects
        .get_component::<data::model::Player>(&actor)
        .is_some_and(|p| p.is_gm(&world.data))
    {
        return;
    }

    let Some(help_range) = npc_id_of(world, npc_oid)
        .and_then(|id| world.data.npc_data.get(id))
        .filter(|t| !t.clans.is_empty())
        .map(|t| t.clan_help_range)
    else {
        return;
    };
    if help_range <= 0 {
        return;
    }

    let Some(killer_pos) = maybe_position(world, killer_oid) else {
        return;
    };

    for other in faction_recruits(world, npc_oid, f64::from(help_range), killer_pos.z, false) {
        recruit_to_attack(world, other, killer_oid, 1.0);
        let attacker = pvp::acting_player(world, killer_oid);
        on_faction_call_script(world, other, npc_oid, attacker);
    }
}

/// Only idle or active clan-mates answer. `honor_ignore_list` applies
/// `ignoreClanNpcIds`.
fn faction_recruits(
    world: &World,
    caller_oid: i32,
    range: f64,
    target_z: i32,
    honor_ignore_list: bool,
) -> Vec<i32> {
    let (Some(caller_template), Some(pos), Some(region)) = (
        npc_id_of(world, caller_oid),
        maybe_position(world, caller_oid),
        region_cell_of(world, caller_oid),
    ) else {
        return Vec::new();
    };

    let nearby: Vec<i32> = world
        .npcs_visible_from(region)
        .into_iter()
        .filter(|&other| other != caller_oid)
        .collect();

    let mut recruits: Vec<i32> = Vec::new();
    for other in nearby {
        let Some(opos) = maybe_position(world, other) else {
            continue;
        };
        if is_dead(world, other) {
            continue;
        }
        // 3D range around the caller, plus ±600 z against the target: a helper
        // on another floor never answers.
        let dist_sq = f64::from(opos.x - pos.x).powi(2)
            + f64::from(opos.y - pos.y).powi(2)
            + f64::from(opos.z - pos.z).powi(2);
        if dist_sq > range * range || (opos.z - target_z).abs() > 600 {
            continue;
        }
        if world
            .objects
            .get_component::<NpcAi>(&other)
            .is_none_or(|ai| ai.intention == NpcIntention::Attack)
        {
            continue;
        }
        let Some(other_id) = npc_id_of(world, other) else {
            continue;
        };
        let (Some(mine), Some(theirs)) = (
            world.data.npc_data.get(caller_template),
            world.data.npc_data.get(other_id),
        ) else {
            continue;
        };
        if !mine.shares_clan_with(theirs)
            || (honor_ignore_list && theirs.ignore_clan_npc_ids.contains(&caller_template))
        {
            continue;
        }
        recruits.push(other);
    }
    recruits
}

pub(crate) fn on_faction_call_script(
    world: &mut World,
    recruit_oid: i32,
    caller_oid: i32,
    attacker_oid: i32,
) {
    const NURSE: i32 = 29003;
    const RAIKEL_LEOS: i32 = 29016;
    const ORFEN_HEAL: (i32, i32) = (4516, 1);
    const QA_HEAL: (i32, i32) = (4020, 1);
    const BLOW: (i32, i32) = (4067, 4);

    let recruit_template = npc_id_of(world, recruit_oid);
    let riba = crate::game_loop::npc::bosses::orfen::RIBA_IREN;
    let Some(recruit_template) = recruit_template else {
        return;
    };
    if (world.script_hooks.on_faction_call)(world, recruit_template, recruit_oid, attacker_oid) {
        return;
    }
    if !(recruit_template == NURSE || recruit_template == RAIKEL_LEOS || recruit_template == riba) {
        return;
    }
    if world.objects.has_component::<Casting>(&recruit_oid) {
        return;
    }
    let caller_hp = hp_pair(world, caller_oid);
    let cast = |world: &mut World, target: i32, (id, lvl): (i32, i32)| {
        crate::game_loop::npc::cast::cast_skill(world, recruit_oid, target, id, lvl);
    };
    match recruit_template {
        NURSE => {
            if caller_hp.is_some_and(|(cur, max)| cur < max) {
                cast(world, caller_oid, QA_HEAL);
            }
        }
        RAIKEL_LEOS => {
            if world.roll(20) == 0 {
                cast(world, attacker_oid, BLOW);
            }
        }
        id if id == riba => {
            let caller_template = npc_id_of(world, caller_oid);
            let chance = if caller_template == Some(crate::game_loop::npc::bosses::orfen::ORFEN) {
                9
            } else {
                1
            };
            if caller_template != Some(riba)
                && caller_hp.is_some_and(|(cur, max)| cur < max / 2.0)
                && world.roll(10) < chance
            {
                cast(world, caller_oid, ORFEN_HEAL);
            }
        }
        _ => {}
    }
}

fn recruit_to_attack(world: &mut World, recruit_oid: i32, target_oid: i32, hate: f64) {
    if let Some(aggro) = world.objects.get_component_mut::<AggroList>(&recruit_oid) {
        let entry = aggro.0.entry(target_oid).or_default();
        entry.hate += hate;
    }
    let engaged = world
        .objects
        .get_component::<NpcAi>(&recruit_oid)
        .is_some_and(|ai| ai.intention == NpcIntention::Attack);
    if !engaged {
        // Must run before switching to the attack intention.
        set_running(world, recruit_oid);
        if let Some(ai) = world.objects.get_component_mut::<NpcAi>(&recruit_oid) {
            ai.intention = NpcIntention::Attack;
            ai.attack_timeout_tick = world.tick + ATTACK_TIMEOUT_TICKS;
        }
    }
    if crate::game_loop::npc::npc_template(world, recruit_oid)
        .is_some_and(data::npc_data::NpcTemplate::is_monster)
    {
        crate::game_loop::npc::minions::on_assist(world, recruit_oid, target_oid);
    }
}

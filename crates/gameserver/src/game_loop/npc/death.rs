use super::spawn::{announce_boss, spawn_line_npc};
use super::{
    ai, fake_player, introduce_npc, minions, mp_reward, npc_id_of, npc_template, spawn_scripts,
};
use crate::game_loop::combat::death::calculate_rewards;
use crate::game_loop::combat::{pvp, target};
use crate::game_loop::helpers::instance_of;
use crate::game_loop::net::broadcast;
use crate::game_loop::npc::bosses::antharas::ANTHARAS;
use crate::game_loop::npc::bosses::core_boss::CORE;
use crate::game_loop::npc::bosses::valakas::VALAKAS;
use crate::game_loop::npc::bosses::{
    antharas, boss_respawn, core_boss, grand_boss, sailren, valakas,
};
use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::space::position::{maybe_position, region_cell_of};
use crate::game_loop::world::World;
use crate::game_loop::{quests, servitor, siege};
use commons::number::ToNumber;
use data::model::components::space::{Movement, RegionCell};
use data::model::components::stats::Vitals;
use data::model::npc::Npc;
use network::server_packets;

pub(crate) fn npc_do_die(world: &mut World, npc_oid: i32, killer_oid: i32) {
    if crate::game_loop::events::block_checker::is_block(world, npc_oid) {
        return;
    }
    crate::game_loop::events::underground_coliseum::on_npc_death(world, npc_oid);
    // Must run before anything else touches the summon's effects.
    servitor::store_effects_on_death(world, npc_oid);
    let corpse_secs = {
        let Some((npc, mut vitals)) = world
            .objects
            .get_many_mut::<(&mut Npc, &mut Vitals)>(&npc_oid)
        else {
            return;
        };
        if vitals.dead {
            return;
        }
        vitals.dead = true;
        vitals.cur_hp = 0.0;
        let template_id = npc.npc_id;
        // A spoiled or seeded corpse lingers longer, for the sweeper or
        // harvester.
        let extended = npc.spoiler_object_id != 0 || npc.seeded;
        world.objects.remove_component::<Movement>(&npc_oid);
        let mut corpse_secs = world
            .data
            .npc_data
            .get(template_id)
            .and_then(|t| t.corpse_time)
            .unwrap_or(world.cfg.npc.default_corpse_time);
        if extended {
            corpse_secs += world.cfg.npc.spoiled_corpse_extend_time;
        }
        corpse_secs
    };
    crate::game_loop::events::block_checker::on_girl_death(world, npc_oid);
    if let Some(npc_id) = npc_id_of(world, npc_oid) {
        crate::game_loop::quests::dispatch::notify_creature_death(
            world, npc_oid, npc_id, killer_oid,
        );
    }
    crate::game_loop::skills::effects::fire_kill_triggers(world, killer_oid, npc_oid);
    let Some(region) = region_cell_of(world, npc_oid) else {
        return;
    };
    let instance = instance_of(world, npc_oid);

    if let Some(npc) = world.objects.get_component::<Npc>(&npc_oid) {
        let template_id = npc.npc_id;
        grand_boss::on_grand_boss_killed(world, template_id);
        if template_id == CORE {
            core_boss::say_death_lines(world, npc_oid);
            core_boss::on_core_killed(world);
        } else if core_boss::is_core_minion(template_id) {
            core_boss::on_minion_killed(world, npc_oid, template_id);
        }
        if template_id == crate::game_loop::npc::bosses::orfen::ORFEN {
            crate::game_loop::npc::bosses::orfen::on_orfen_killed(world);
        } else if template_id == crate::game_loop::npc::bosses::orfen::RAIKEL_LEOS {
            crate::game_loop::npc::bosses::orfen::on_guard_killed(world, npc_oid);
        }
        if world
            .objects
            .has_component::<data::model::components::summons::SailrenWaveMob>(&npc_oid)
        {
            let killer = pvp::acting_player(world, killer_oid);
            sailren::on_wave_kill(world, killer, template_id);
        }
        if template_id == ANTHARAS {
            antharas::on_antharas_killed(world, npc_oid);
        }
        if template_id == antharas::BEHEMOTH {
            antharas::on_behemoth_killed(world, killer_oid);
        }
        if template_id == VALAKAS {
            valakas::on_valakas_killed(world, npc_oid);
        }
    }

    servitor::pet_do_die(world, npc_oid);
    servitor::hand_hate_to_owner(world, npc_oid);
    crate::game_loop::combat::pvp::on_kill_update_pvp_reputation(world, killer_oid, npc_oid);
    fake_player::on_killed(world, npc_oid, killer_oid);

    siege::killed_control_tower(world, npc_oid);
    siege::flame_tower_gone(world, npc_oid);
    siege::killed_siege_flag(world, npc_oid);
    crate::game_loop::fort::killed_commander(world, npc_oid);

    calculate_rewards(world, npc_oid, killer_oid);
    mp_reward::on_npc_death(world, npc_oid, killer_oid);
    boss_respawn::on_boss_death(world, npc_oid);

    if !crate::game_loop::helpers::is_playable(world, npc_oid) {
        if npc_template(world, npc_oid)
            .is_some_and(data::npc_data::NpcTemplate::is_attackable_class)
        {
            crate::game_loop::skills::effects::expire_active_buffs(world, npc_oid);
        } else {
            crate::game_loop::skills::effects::stop_effects_on_death(world, npc_oid, 0);
        }
    }

    ai::faction_call_on_kill(world, npc_oid, killer_oid);

    crate::game_loop::moderation::captcha::on_monster_killed(world, killer_oid, npc_oid);

    // Announced while a minion still carries `MinionOf`; the minion
    // notifications below drop it.
    announce_boss(world, npc_oid, true);
    minions::on_minion_die(world, npc_oid);
    minions::on_master_die(world, npc_oid);

    {
        let template_id = npc_id_of(world, npc_oid);
        if let Some(npc_id) = template_id {
            let quest_killer = pvp::acting_player(world, killer_oid);
            let is_summon = quest_killer != killer_oid;
            quests::notify_kill(world, quest_killer, npc_oid, npc_id, is_summon);
            quests::notify_monster_kill(world, quest_killer, npc_oid);
            crate::game_loop::character::monster_book::on_kill(world, quest_killer, npc_id);
            world
                .objects
                .remove_component::<data::model::components::combat::Overhit>(&npc_oid);
            crate::game_loop::clans::mission::on_attackable_kill(world, quest_killer, npc_oid);
        }
    }

    if let Some(pos) = maybe_position(world, npc_oid) {
        broadcast::broadcast_near_region_in(
            world,
            region,
            instance,
            &server_packets::stop_move(npc_oid, pos.x, pos.y, pos.z, pos.heading),
        );
    }

    // The final HP update goes before `Die`, or the target window keeps the
    // last non-zero HP.
    let updates = crate::game_loop::stats::regen::npc_status_updates(world, npc_oid);
    broadcast::broadcast_near_region_in(
        world,
        region,
        instance,
        &server_packets::status_update(
            npc_oid,
            crate::game_loop::helpers::is_playable(world, npc_oid),
            0,
            &updates,
        ),
    );
    let sweepable = world
        .objects
        .get_component::<Npc>(&npc_oid)
        .is_some_and(|n| n.sweep_items.is_some());
    broadcast::broadcast_near_region_in(
        world,
        region,
        instance,
        &server_packets::die(
            npc_oid,
            server_packets::DieOptions {
                sweepable,
                ..Default::default()
            },
        ),
    );
    if !crate::game_loop::helpers::is_playable(world, npc_oid)
        && !fake_player::is_fake(world, npc_oid)
    {
        ai::set_walking(world, npc_oid);
    }

    // The corpse stays selected until it decays, so corpse actions can act on
    // it.
    let decay_at = world.tick + corpse_secs.to_u64() * 10;
    if let Some(npc) = world.objects.get_component_mut::<Npc>(&npc_oid) {
        npc.decay_at_tick = decay_at;
    }
    world.scheduler.schedule(
        decay_at,
        ScheduledTask::NpcDecay {
            npc_object_id: npc_oid,
        },
    );
}

pub(crate) const NO_DECAY: u64 = u64::MAX;

pub(crate) fn handle_npc_decay(world: &mut World, npc_oid: i32) {
    // A corpse revived in the meantime makes the pending decay a no-op.
    if world
        .objects
        .get_component::<Vitals>(&npc_oid)
        .is_some_and(|v| !v.dead)
        || world
            .objects
            .get_component::<Npc>(&npc_oid)
            .is_some_and(|n| n.decay_at_tick == NO_DECAY)
    {
        return;
    }
    on_decay(world, npc_oid);
}

pub(crate) fn on_decay(world: &mut World, npc_oid: i32) {
    // A pet's corpse decaying destroys the pet permanently; handled before the
    // despawn, which drops its components.
    if world
        .objects
        .has_component::<data::model::components::summons::PetOf>(&npc_oid)
    {
        servitor::pet_decay(world, npc_oid);
    }

    let Some(region) = region_cell_of(world, npc_oid) else {
        return;
    };
    let Some(npc) = world.objects.get_component::<Npc>(&npc_oid).cloned() else {
        return;
    };
    // A `dbSave` boss's respawn was set at its death, and one deleted alive
    // does not return.
    let db_saved = boss_respawn::is_db_saved(world, npc.spawn_ref);
    let runtime_spawn = world
        .objects
        .get_component::<data::model::npc::RuntimeSpawn>(&npc_oid)
        .copied();
    if minions::respawn_pending(world, npc_oid) {
        withdraw_npc(world, npc_oid, region);
        return;
    }
    crate::game_loop::space::instances::schedule_respawn(world, npc_oid);
    crate::game_loop::fort::schedule_respawn(world, npc_oid);
    siege::schedule_guard_respawn(world, npc_oid);
    despawn_npc(world, npc_oid, region);

    if npc.respawn_secs > 0 && !db_saved {
        let window = respawn_window_secs(npc.respawn_secs, npc.respawn_random_secs);
        schedule_line_respawn(world, npc.spawn_ref, window, Some(npc_oid));
    }
    if let Some(spawn) = runtime_spawn.filter(|s| s.respawn_secs > 0) {
        let (delay, _) = respawn_window_secs(spawn.respawn_secs, 0);
        world.scheduler.schedule(
            world.tick + data::model::ticks::ms_to_ticks(delay.to_u64() * 1000),
            ScheduledTask::RuntimeSpawnRespawn {
                spawn,
                object_id: npc_oid,
            },
        );
    }
}

/// A leader takes its live escort with it and a minion leaves the roster
/// without respawn; a decaying corpse does neither.
pub(crate) fn delete_me(world: &mut World, npc_oid: i32) {
    for minion in minions::live_pack(world, npc_oid) {
        world.objects.remove_component::<minions::MinionOf>(&minion);
        delete_me(world, minion);
    }
    minions::cancel_respawn(world, npc_oid);
    on_decay(world, npc_oid);
}

pub(crate) fn respawn_window_secs(delay: i32, random: i32) -> (i32, i32) {
    ((delay - random).max(1), (delay + random).max(1))
}

pub(crate) fn schedule_line_respawn(
    world: &mut World,
    (spawn_idx, group_idx, npc_idx): (usize, usize, usize),
    (min, max): (i32, i32),
    object_id: Option<i32>,
) -> i32 {
    let delay_secs = if max > min {
        min + world.roll(max - min + 1)
    } else {
        min
    };
    let epoch = world
        .respawn_epochs
        .get(&(spawn_idx, group_idx))
        .copied()
        .unwrap_or(0);
    world.scheduler.schedule(
        world.tick + delay_secs.to_u64() * 10,
        ScheduledTask::NpcRespawn {
            spawn_idx,
            group_idx,
            npc_idx,
            epoch,
            object_id,
        },
    );
    delay_secs
}

/// Players around the region get `TargetUnselected`, or the client keeps the
/// deleted target locked.
pub(crate) fn despawn_npc(world: &mut World, npc_oid: i32, region: data::model::region::RegionKey) {
    withdraw_npc(world, npc_oid, region);
    world.objects.despawn(&npc_oid);
}

/// Takes the NPC out of the world but keeps the entity (without `RegionCell`):
/// the caller despawns it or keeps it for a minion respawn.
pub(crate) fn withdraw_npc(
    world: &mut World,
    npc_oid: i32,
    region: data::model::region::RegionKey,
) {
    // The instance must be read while the component is there, or `DeleteObject`
    // misses the instanced players.
    let instance = instance_of(world, npc_oid);
    let template_id = npc_id_of(world, npc_oid);
    crate::game_loop::quests::timers::stop_quest_timers(world, npc_oid);
    crate::game_loop::quests::timers::stop_timer_holders(world, npc_oid);
    world.objects.remove_component::<RegionCell>(&npc_oid);
    world.objects.remove_component::<Movement>(&npc_oid);
    if let Some(npc_id) = template_id
        && let Some(ids) = world.npcs_by_id.get_mut(&npc_id)
    {
        ids.retain(|&id| id != npc_oid);
    }
    world.unindex_npc(region, npc_oid);
    crate::game_loop::combat::players_forget_object(world, npc_oid, region);
    ai::hate::npcs_forget_object(world, npc_oid, region, None);
    target::release_target_holders_around(world, npc_oid, region);
    broadcast::broadcast_near_region_in(
        world,
        region,
        instance,
        &server_packets::delete_object(npc_oid),
    );
}

pub(crate) fn despawn_npc_by_oid(world: &mut World, npc_oid: i32) {
    if let Some(region) = region_cell_of(world, npc_oid) {
        despawn_npc(world, npc_oid, region);
    }
}

pub(crate) fn despawn_npcs(world: &mut World, npcs: impl IntoIterator<Item = i32>) {
    for npc in npcs {
        despawn_npc_by_oid(world, npc);
    }
}

pub(crate) fn handle_npc_respawn(
    world: &mut World,
    spawn_idx: usize,
    group_idx: usize,
    npc_idx: usize,
    object_id: Option<i32>,
) {
    // A day/night mob killed near the end of its phase must not respawn in the
    // other phase.
    if !spawn_scripts::respawn_is_in_phase(world, spawn_idx, group_idx) {
        return;
    }
    let Some(object_id) = spawn_line_npc(world, (spawn_idx, group_idx, npc_idx), object_id) else {
        return;
    };
    introduce_npc(world, object_id);
}

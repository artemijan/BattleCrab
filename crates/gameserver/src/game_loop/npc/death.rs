//! NPC death, corpse decay, respawn scheduling and despawn.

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

/// `Npc/Attackable.doDie`: mark dead, hand out rewards, broadcast `Die`,
/// schedule the decay task.
pub(crate) fn npc_do_die(world: &mut World, npc_oid: i32, killer_oid: i32) {
    // `Block.doDie`: a Block Checker block never dies.
    if crate::game_loop::events::block_checker::is_block(world, npc_oid) {
        return;
    }
    crate::game_loop::events::underground_coliseum::on_npc_death(world, npc_oid);
    // `Summon.doDie`: what a dying summon is remembered with is settled before
    // anything else touches its effects. No-op for every other NPC.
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
        // `DecayTaskManager.add`: a corpse someone spoiled or seeded lingers
        // `SpoiledCorpseExtendTime` seconds longer, so the sweeper/harvester
        // has time to walk to it. Read here, before the borrows drop.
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
    // `Creature.doDie`: the `ON_CREATURE_DEATH` listeners run right after the
    // dead flag is set, ahead of the rewards and the kill notifications.
    if let Some(npc_id) = npc_id_of(world, npc_oid) {
        crate::game_loop::quests::dispatch::notify_creature_death(
            world, npc_oid, npc_id, killer_oid,
        );
    }
    // Then the killer's `ON_CREATURE_KILLED` listeners.
    crate::game_loop::skills::effects::fire_kill_triggers(world, killer_oid, npc_oid);
    let Some(region) = region_cell_of(world, npc_oid) else {
        return;
    };
    // Scope the death packets to the corpse's instance (G27).
    let instance = instance_of(world, npc_oid);

    // A grand boss dying: mark it dead, roll and persist its respawn window,
    // arm the timer. No-op for every other NPC.
    if let Some(npc) = world.objects.get_component::<Npc>(&npc_oid) {
        let template_id = npc.npc_id;
        grand_boss::on_grand_boss_killed(world, template_id);
        // Core's script-spawned minions: respawn one, or clear them all when
        // Core itself falls.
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
        // Sailren's wave ladder — only *tagged* mobs advance it (the same
        // dinosaurs also roam the open world).
        if world
            .objects
            .has_component::<data::model::components::summons::SailrenWaveMob>(&npc_oid)
        {
            let killer = pvp::acting_player(world, killer_oid);
            sailren::on_wave_kill(world, killer, template_id);
        }
        // Antharas's `onKill` tail: despawn the adds, drop the exit cube, and
        // arm the 15-minute lair clear (the respawn window is already set
        // above). Without it players are stranded in the lair after the kill.
        if template_id == ANTHARAS {
            antharas::on_antharas_killed(world, npc_oid);
        }
        if template_id == antharas::BEHEMOTH {
            antharas::on_behemoth_killed(world, killer_oid);
        }
        // Valakas's `onKill` tail: the death cinematic, the exit cubes, and the
        // 15-minute lair clear — the symmetric counterpart to Antharas's.
        if template_id == VALAKAS {
            valakas::on_valakas_killed(world, npc_oid);
        }
    }

    // `Pet.doDie`: the exp penalty, the owner's warning and the state capture.
    // No-op for every NPC that is not a pet.
    servitor::pet_do_die(world, npc_oid);
    // `Summon.doDie`: the monsters it was fighting turn on its owner.
    servitor::hand_hate_to_owner(world, npc_oid);
    // `Playable.doDie` → `onPlayerKill`: a slain servitor or pet costs its
    // killer what a kill costs. Returns by itself for every other NPC.
    crate::game_loop::combat::pvp::on_kill_update_pvp_reputation(world, killer_oid, npc_oid);
    // `Npc.doDie`'s fake-player arm: karma and a PK, or a PvP kill.
    fake_player::on_killed(world, npc_oid, killer_oid);

    // `ControlTower.onDeath` → `Siege.killedCT`: a felled control tower weakens
    // the defenders (no-op for every other NPC).
    siege::killed_control_tower(world, npc_oid);
    // `FlameTower.doDie` → `enableZones(false)`.
    siege::flame_tower_gone(world, npc_oid);
    // `SiegeFlag.doDie` → `Siege.killedFlag`: a destroyed HQ flag stops being an
    // attacker respawn point.
    siege::killed_siege_flag(world, npc_oid);
    crate::game_loop::fort::killed_commander(world, npc_oid);

    calculate_rewards(world, npc_oid, killer_oid);
    mp_reward::on_npc_death(world, npc_oid, killer_oid);
    // `Npc.doDie`'s last line: `DatabaseSpawnManager.updateStatus(this, true)`.
    boss_respawn::on_boss_death(world, npc_oid);

    // `Creature.doDie`'s effect stop: an `Attackable` drops every active
    // effect (`stopAllEffects` with a respawn, `stopAllEffectsWithoutExclusions`
    // without; the port has no irreplaceable buffs, so the two agree), any
    // other NPC all but those that last through death. A pet or servitor is
    // `Playable.doDie`'s (`store_effects_on_death` above).
    if !crate::game_loop::helpers::is_playable(world, npc_oid) {
        if npc_template(world, npc_oid)
            .is_some_and(data::npc_data::NpcTemplate::is_attackable_class)
        {
            crate::game_loop::skills::effects::expire_active_buffs(world, npc_oid);
        } else {
            crate::game_loop::skills::effects::stop_effects_on_death(world, npc_oid, 0);
        }
    }

    // `Creature.doDie`'s "Clan help range aggro on kill": the dying monster
    // calls its faction onto the killer. Java's *other* faction call runs from
    // the AI think tick, so this is the only one that fires when a mob is
    // one-shot — without it `[G]` packs never retaliate for a mob that dropped
    // before it could think.
    ai::faction_call_on_kill(world, npc_oid, killer_oid);

    // `CaptchaManager`'s `ON_CREATURE_KILLED` listener.
    crate::game_loop::moderation::captcha::on_monster_killed(world, killer_oid, npc_oid);

    // `Attackable.doDie`'s minion notifications, in Java's order: tell this
    // NPC's leader it lost a minion, then (if it led a pack itself) clear its
    // own escort.
    // `Creature.doDie`'s closing boss announcement, read while a minion still
    // carries its `MinionOf` tag (the minion notifications below drop it).
    announce_boss(world, npc_oid, true);
    minions::on_minion_die(world, npc_oid);
    minions::on_master_die(world, npc_oid);

    // `OnAttackableKill` listeners (Java fires them async off the death
    // path; here it's an ordinary call after rewards — same tick, no
    // component borrow held). Killer-only: party quest sharing is deferred.
    {
        let template_id = npc_id_of(world, npc_oid);
        if let Some(npc_id) = template_id {
            // Quest kill credit also follows the acting player: a pet's kill
            // has to advance its owner's quest.
            let quest_killer = pvp::acting_player(world, killer_oid);
            // Java's `isSummon`: the blow came from a pet/servitor, not the
            // player themselves.
            let is_summon = quest_killer != killer_oid;
            quests::notify_kill(world, quest_killer, npc_oid, npc_id, is_summon);
            quests::notify_monster_kill(world, quest_killer, npc_oid);
            crate::game_loop::character::monster_book::on_kill(world, quest_killer, npc_id);
            world
                .objects
                .remove_component::<data::model::components::combat::Overhit>(&npc_oid);
            // `BossDailyMissionHandler`, on `Containers.Monsters()`.
            crate::game_loop::clans::mission::on_attackable_kill(world, quest_killer, npc_oid);
        }
    }

    // `Creature.doDie` → `stopMove(null)`: freeze the corpse at the death
    // spot on every client (Java broadcasts `StopMove` unconditionally, before
    // the StatusUpdate/Die below). A mob killed mid-chase otherwise keeps
    // sliding toward its last `MoveToPawn` destination client-side, since the
    // client never learns the movement ended.
    if let Some(pos) = maybe_position(world, npc_oid) {
        broadcast::broadcast_near_region_in(
            world,
            region,
            instance,
            &server_packets::stop_move(npc_oid, pos.x, pos.y, pos.z, pos.heading),
        );
    }

    // `setCurrentHp(0)` broadcasts the final StatusUpdate before `Die` —
    // without it the target window keeps the last non-zero HP.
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
    // `_isSweepable = isAttackable() && isSweepActive()` — a corpse with
    // spoil loot rolled (`_sweepItems != null`) tells the client it can be
    // swept. A spoil that rolled nothing, or a plundered mob, cannot.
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
    // `CreatureAI.onActionDeath`, after `clientNotifyDead`'s `Die`: `if
    // (!isPlayable() && !isFakePlayer()) setWalking()` — a corpse that was
    // running walks (`ChangeMoveType` and its info again to each viewer).
    if !crate::game_loop::helpers::is_playable(world, npc_oid)
        && !fake_player::is_fake(world, npc_oid)
    {
        ai::set_walking(world, npc_oid);
    }

    // The mob stays *selected* while its corpse lasts — a player keeps it in
    // target so corpse actions (sweep/spoil, looting) can act on it. The
    // selection is dropped only when the corpse decays; see `handle_npc_decay`.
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

/// `Npc::decay_at_tick` of a corpse whose decay a script called off.
pub(crate) const NO_DECAY: u64 = u64::MAX;

/// `DecayTaskManager` firing → `Npc.onDecay` + `Spawn.decreaseCount`: remove
/// the corpse from the world and schedule the respawn.
pub(crate) fn handle_npc_decay(world: &mut World, npc_oid: i32) {
    // A corpse revived in the meantime (admin `//res_monster`) is alive again;
    // its pending decay task is a no-op, mirroring Java `DecayTaskManager.cancel`
    // on revive.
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

/// `Npc.onDecay`: remove the NPC from the world and, through
/// `Spawn.decreaseCount`, schedule its spawn line's respawn. Reached by a
/// corpse decaying, and through [`delete_me`] by `npc.deleteMe()`.
pub(crate) fn on_decay(world: &mut World, npc_oid: i32) {
    // `Summon.onDecay` → `unSummon` + `Pet.deleteMe`: a pet's corpse decaying
    // **destroys the pet permanently**. Handled before the generic despawn
    // because it needs the pet's components, which drop with the entity.
    if world
        .objects
        .has_component::<data::model::components::summons::PetOf>(&npc_oid)
    {
        servitor::pet_decay(world, npc_oid);
    }

    let Some(region) = region_cell_of(world, npc_oid) else {
        return;
    };
    // Gather the respawn bookkeeping before despawn (components drop with
    // the entity).
    let Some(npc) = world.objects.get_component::<Npc>(&npc_oid).cloned() else {
        return;
    };
    // `Npc.onDecay` calls `decreaseCount` only for an NPC `DatabaseSpawnManager`
    // does not define: a `dbSave` boss's respawn was set at its death
    // (`boss_respawn::on_boss_death`), and one deleted alive does not return.
    let db_saved = boss_respawn::is_db_saved(world, npc.spawn_ref);
    let runtime_spawn = world
        .objects
        .get_component::<data::model::npc::RuntimeSpawn>(&npc_oid)
        .copied();
    // A minion whose `MinionRespawnTask` is pending decays out of the world
    // and keeps its object for the revival.
    if minions::respawn_pending(world, npc_oid) {
        withdraw_npc(world, npc_oid, region);
        return;
    }
    crate::game_loop::space::instances::schedule_respawn(world, npc_oid);
    crate::game_loop::fort::schedule_respawn(world, npc_oid);
    siege::schedule_guard_respawn(world, npc_oid);
    despawn_npc(world, npc_oid, region);

    // `Spawn.decreaseCount`: respawn only when the spawn line asked for it
    // (`_doRespawn = respawnMinDelay > 0`), with the ± random spread.
    if npc.respawn_secs > 0 && !db_saved {
        let window = respawn_window_secs(npc.respawn_secs, npc.respawn_random_secs);
        schedule_line_respawn(world, npc.spawn_ref, window, Some(npc_oid));
    }
    // A GM runtime spawn: `setRespawnDelay(delay)`, no random spread.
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

/// `Npc.deleteMe()`: `Monster.deleteMe` first — a leader takes its live
/// escort with it (`onMasterDie(true)`, raid or not, each minion unlinked and
/// deleted in turn), and a minion leaves its leader's roster with no respawn
/// (`onMinionDie(this, 0)`; the roster drops a despawned entry on read and no
/// respawn is scheduled from here) — then `onDecay`. A corpse decaying is
/// [`on_decay`] alone: an ordinary leader's escort outlives its body.
pub(crate) fn delete_me(world: &mut World, npc_oid: i32) {
    for minion in minions::live_pack(world, npc_oid) {
        world.objects.remove_component::<minions::MinionOf>(&minion);
        delete_me(world, minion);
    }
    // `onMinionDie(this, 0)` → `setLeader(null)`: a deleted minion is not
    // revived by a respawn task from an earlier death.
    minions::cancel_respawn(world, npc_oid);
    on_decay(world, npc_oid);
}

/// `Spawn.setRespawnDelay(delay, randomInterval)`: the window
/// `[delay − random, delay + random]`, each end at least 1 s.
pub(crate) fn respawn_window_secs(delay: i32, random: i32) -> (i32, i32) {
    ((delay - random).max(1), (delay + random).max(1))
}

/// Roll a delay in `(min, max)` seconds (`Rnd.get(min, max)`, or `min` when
/// they agree) and schedule the spawn line's respawn after it. Returns the
/// delay.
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

/// Remove an NPC from the world: despawn the entity, drop it from the region
/// index, broadcast `DeleteObject`, and clear it as a target for every player
/// around its region still holding it (each gets its own `TargetUnselected`
/// so the selection ring clears — our client keeps a deleted target locked
/// otherwise; one out of view keeps it, as in Java). Shared by corpse decay
/// and the admin `//delete` path.
pub(crate) fn despawn_npc(world: &mut World, npc_oid: i32, region: data::model::region::RegionKey) {
    withdraw_npc(world, npc_oid, region);
    world.objects.despawn(&npc_oid);
}

/// [`despawn_npc`] without dropping the entity: Java `Npc.onDecay` →
/// `decayMe`, which takes the object out of the world (region index, id
/// index, onlookers' screens and selections) and leaves the object itself.
/// The caller either despawns the entity next, or keeps it outside the
/// world as Java keeps a decayed minion for its `MinionRespawnTask`; such an
/// entity has no `RegionCell`, which is the port's `!isSpawned()`.
pub(crate) fn withdraw_npc(
    world: &mut World,
    npc_oid: i32,
    region: data::model::region::RegionKey,
) {
    // Read the instance while the `InstanceId` component is there, or the
    // DeleteObject would fall back to the overworld and never reach the
    // instanced players who can see the NPC (G27).
    let instance = instance_of(world, npc_oid);
    let template_id = npc_id_of(world, npc_oid);
    // `Npc.onDecay` → `stopQuestTimers`, `stopTimerHolders`.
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
    // `removeVisibleObject`: `notifyAction(FORGET_OBJECT)` at every onlooker's
    // AI, then `setTarget(null)`. A holder out of view keeps its last spot
    // instead.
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

/// [`despawn_npc`] for callers that hold only the object id: look the region
/// cell up first, and do nothing if the NPC is already out of the world.
pub(crate) fn despawn_npc_by_oid(world: &mut World, npc_oid: i32) {
    if let Some(region) = region_cell_of(world, npc_oid) {
        despawn_npc(world, npc_oid, region);
    }
}

/// [`despawn_npc_by_oid`] for each of `npcs`.
pub(crate) fn despawn_npcs(world: &mut World, npcs: impl IntoIterator<Item = i32>) {
    for npc in npcs {
        despawn_npc_by_oid(world, npc);
    }
}

/// `RespawnTaskManager` firing → `Spawn.respawnNpc(oldNpc)`: re-run the spawn
/// line under the decayed NPC's `object_id` (see [`spawn_line_npc`]) and
/// introduce it to nearby players.
pub(crate) fn handle_npc_respawn(
    world: &mut World,
    spawn_idx: usize,
    group_idx: usize,
    npc_idx: usize,
    object_id: Option<i32>,
) {
    // A `dayTime`/`nightTime` mob killed near the end of its phase must not
    // climb back out during the other half of the day (Java's `despawnAll`
    // stops the spawn outright; here the scheduled task outlives the despawn).
    if !spawn_scripts::respawn_is_in_phase(world, spawn_idx, group_idx) {
        return;
    }
    let Some(object_id) = spawn_line_npc(world, (spawn_idx, group_idx, npc_idx), object_id) else {
        return;
    };
    introduce_npc(world, object_id);
}

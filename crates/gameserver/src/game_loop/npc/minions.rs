//! Minions — port of `util/MinionList`.
//!
//! 460 NPCs on this dist declare an escort (962 `<minions><npc>` entries).
//! The parser skipped them entirely, so every "boss with a pack" — raid bosses
//! and ordinary leaders alike — stood alone.
//!
//! Lifecycle:
//! - **Leader spawns** → [`spawn_minions`] tops the escort up to each entry's
//!   `count`, scattered in a ring around the leader.
//! - **Minion dies** → [`on_minion_die`] schedules its return, but only if the
//!   leader is still alive and the respawn delay resolves to something > 0.
//!   The corpse then decays out of the world with its object kept, and
//!   [`handle_minion_respawn`] revives that same minion.
//! - **Leader dies** → [`on_master_die`] despawns the surviving escort, but
//!   **only for a raid boss** (or when `ForceDeleteMinions` is set). An
//!   ordinary leader's minions outlive it — that's Java's default and it's
//!   deliberately not "tidied".
//! - **Either is attacked** → [`on_assist`] spreads aggro across the pack.

use crate::game_loop;
use crate::game_loop::helpers::{is_alike_dead, is_dead};
use crate::game_loop::npc::ai::set_attack_intention;
use crate::game_loop::npc::is_raid_npc;
use crate::game_loop::npc::npc_id_of;
use crate::game_loop::npc::npc_template;
use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::space::position::{maybe_position, region_cell_of};
use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::model::components::stats::Vitals;
use data::model::npc;
use data::model::ticks::ms_to_ticks;

/// `MinionList.initializeNpc`: minions land in a ring around the leader,
/// `offset` out, no closer than the leader's collision radius + 30.
const SPAWN_OFFSET: i32 = 200;

/// Top the leader's escort up to the declared counts (`MinionList.spawnMinions`
/// — it spawns `count - alreadyAlive`, so it doubles as the respawn top-up).
/// Returns how many minions were actually placed, so callers that keep a
/// spawn tally (`spawn_all`) stay consistent with the world's NPC count.
///
/// Only the default `"Privates"` group spawns here — that is the group Java's
/// generic escort path asks for by name. Named groups (the Ragna Orc leaders'
/// `Privates1`/`2`/`3`) are chosen by their scripts via
/// [`spawn_minion_group`]; spawning them all would over-escort the leader.
///
/// `Spawn.initializeNpc` asks `isMonster()` and `getMasterMonsterIDs()`: no
/// other NPC brings one, nor a monster with a `SummonPrivateRate`, whose script
/// calls them in one by one.
pub(crate) fn spawn_minions(world: &mut World, master_oid: i32) -> usize {
    if !npc_template(world, master_oid)
        .is_some_and(|t| t.is_monster() && !t.ai_params.contains_key("SummonPrivateRate"))
    {
        return 0;
    }
    spawn_minion_group(world, master_oid, "Privates")
}

/// `spawnMinions(npc, "<group>")` — top up one named `<minions>` group.
pub(crate) fn spawn_minion_group(world: &mut World, master_oid: i32, group: &str) -> usize {
    if is_dead(world, master_oid) {
        return 0;
    }
    let Some(master_npc_id) = npc_id_of(world, master_oid) else {
        return 0;
    };
    let Some(entries) = world.data.npc_data.get(master_npc_id).map(|t| {
        t.minions
            .iter()
            .filter(|m| m.group == group)
            .cloned()
            .collect::<Vec<_>>()
    }) else {
        return 0;
    };
    if entries.is_empty() {
        return 0;
    }

    let wanted = entries.iter().map(|m| (m.npc_id, m.count));
    fill_escort(world, master_oid, wanted)
}

/// Bring a leader's escort up to each `(npc_id, count)` of `wanted`, less the
/// ones of that id already alive. Returns how many were placed.
fn fill_escort(
    world: &mut World,
    master_oid: i32,
    wanted: impl Iterator<Item = (i32, i32)>,
) -> usize {
    let mut placed = 0;
    for (npc_id, count) in wanted {
        let alive = count_alive_minions(world, master_oid, npc_id);
        for _ in alive..count.max(0) {
            if spawn_one_minion(world, master_oid, npc_id) {
                placed += 1;
            }
        }
    }
    // Every escort spawn lands in the boot tally here — including the ones a
    // leader's `onSpawn` script places (which `spawn_one`'s own call cannot
    // see); `spawn_all` folds and resets the counter once boot placement ends.
    world.minions_placed += placed;
    placed
}

/// `MinionList.addMinion(master, npcId)` — place **one** extra minion of the
/// given id beside its leader, ignoring the `<minions>` count cap. The
/// on-attack "call for help" scripts (Timak Orc Troop Leader) summon one at a
/// time instead of topping a whole group up.
pub(crate) fn add_minion(world: &mut World, master_oid: i32, npc_id: i32) -> bool {
    if is_dead(world, master_oid) {
        return false;
    }
    let placed = spawn_one_minion(world, master_oid, npc_id);
    world.minions_placed += usize::from(placed);
    placed
}

/// `MinionList.countSpawnedMinions()` — how much of the leader's escort is
/// alive right now.
pub(crate) fn count_spawned_minions(world: &World, master_oid: i32) -> usize {
    live_pack(world, master_oid).len()
}

/// Whether a minion of `npc_id` is currently out with this leader — Java's
/// `for (Monster minion : getSpawnedMinions()) if (minion.getId() == id)` scan.
pub(crate) fn minion_of_id_alive(world: &World, master_oid: i32, npc_id: i32) -> bool {
    count_alive_minions(world, master_oid, npc_id) > 0
}

/// `MinionList.countSpawnedMinionsById`, over the leader's own roster.
///
/// **Not** a world scan: this runs once per minion spawned, and a full
/// `for_each` over ~39k NPCs here made boot take long enough that the game
/// server missed its login-server registration window. Java keeps the same
/// per-master `_spawnedMinions` list for the same reason.
fn count_alive_minions(world: &World, master_oid: i32, npc_id: i32) -> i32 {
    let Some(roster) = world.objects.get_component::<Minions>(&master_oid) else {
        return 0;
    };
    roster
        .0
        .iter()
        .filter(|&&oid| {
            world
                .objects
                .get_component::<npc::Npc>(&oid)
                .is_some_and(|n| n.npc_id == npc_id)
                && world
                    .objects
                    .get_component::<Vitals>(&oid)
                    .is_some_and(|v| !v.dead)
        })
        .count()
        .to_i32()
}

/// A leader respawned under its old object id (`Spawn.respawnNpc(oldNpc)`):
/// its `MinionList._spawnedMinions` outlived its body (`onMasterDie(false)`
/// keeps a non-raid leader's live escort), so the live minions still led by
/// the id are its roster again, ahead of the `spawnMinions` top-up.
pub(crate) fn readopt_escort(world: &mut World, master_oid: i32) {
    let mut pack: Vec<i32> = Vec::new();
    world.objects.for_each_mut::<(
        &npc::Npc,
        &MinionOf,
        &Vitals,
        &data::model::components::space::RegionCell,
    )>(|(n, leader, v, _)| {
        if leader.0 == master_oid && !v.dead {
            pack.push(n.object_id);
        }
    });
    if !pack.is_empty() {
        pack.sort_unstable();
        world.objects.add_components(&master_oid, Minions(pack));
    }
}

/// Live members of a leader's escort, from its roster.
pub(crate) fn live_pack(world: &World, master_oid: i32) -> Vec<i32> {
    let Some(roster) = world.objects.get_component::<Minions>(&master_oid) else {
        return Vec::new();
    };
    roster
        .0
        .iter()
        .copied()
        .filter(|oid| !is_dead(world, *oid))
        .collect()
}

/// `MinionList.initializeNpc`'s placement, transcribed (and
/// `onMasterTeleported`'s, which is the same): a spot near the leader. The odd
/// `sqrt(newY² - newX²)` shape is Java's own — it biases minions into a band
/// around the leader rather than a uniform disc, and is kept as-is so packs
/// sit the way retail players expect.
pub(crate) fn minion_spot(world: &World, master_oid: i32) -> Option<(i32, i32, i32)> {
    let master_pos = maybe_position(world, master_oid)?;
    let min_radius =
        npc_template(world, master_oid).map_or(30, |t| t.collision_radius.to_i32() + 30);

    let mut new_x = world.draw_range(min_radius * 2, (SPAWN_OFFSET * 2).max(min_radius * 2 + 1));
    let mut new_y = world.draw_range(new_x, (SPAWN_OFFSET * 2).max(new_x + 1));
    new_y = f64::from((new_y * new_y) - (new_x * new_x)).sqrt().to_i32();

    new_x = if new_x > (SPAWN_OFFSET + min_radius) {
        master_pos.x + new_x - SPAWN_OFFSET
    } else {
        master_pos.x - new_x + min_radius
    };
    new_y = if new_y > (SPAWN_OFFSET + min_radius) {
        master_pos.y + new_y - SPAWN_OFFSET
    } else {
        master_pos.y - new_y + min_radius
    };
    Some((new_x, new_y, master_pos.z))
}

/// Where a minion is placed: [`minion_spot`], turned the way its leader is.
fn minion_spot_and_heading(world: &World, master_oid: i32) -> Option<((i32, i32, i32), i32)> {
    let heading = maybe_position(world, master_oid)?.heading;
    Some((minion_spot(world, master_oid)?, heading))
}

fn spawn_one_minion(world: &mut World, master_oid: i32, minion_npc_id: i32) -> bool {
    let Some(((new_x, new_y, z), heading)) = minion_spot_and_heading(world, master_oid) else {
        return false;
    };

    match crate::game_loop::npc::spawn::spawn_minion_npc_at(
        world,
        minion_npc_id,
        new_x,
        new_y,
        z,
        heading,
        None,
    ) {
        Some(oid) => {
            world.objects.add_components(&oid, MinionOf(master_oid));
            // `initializeNpc`: in its master's instance.
            let instance = crate::game_loop::helpers::instance_of(world, master_oid);
            if instance != 0 {
                world
                    .objects
                    .add_components(&oid, data::model::components::space::InstanceId(instance));
                world.instances.record_npc(instance, oid);
                crate::game_loop::npc::introduce_npc(world, oid);
            }
            clear_champion_for_raid_minion(world, master_oid, oid);
            // Keep the leader's roster in step (Java `onMinionSpawn`).
            match world.objects.get_component_mut::<Minions>(&master_oid) {
                Some(roster) => roster.0.push(oid),
                None => world
                    .objects
                    .add_components(&master_oid, Minions(vec![oid])),
            }
            true
        }
        None => false,
    }
}

/// Java `MinionList.initializeNpcInstance` sets `minion.setIsRaidMinion(true)`
/// for a raid boss's minions, and `Attackable.onRespawn`'s champion guard
/// chain then rejects on `!_isRaidMinion`. The port has no raid-minion flag —
/// the relationship only exists as the `MinionOf` component written just
/// above — so the roll is undone here instead. Nothing has observed the minion
/// between the two points (it has not been introduced to any client yet), so
/// this is the same outcome, including the team aura the roll would have set.
fn clear_champion_for_raid_minion(world: &mut World, master_oid: i32, minion_oid: i32) {
    let master_is_raid = is_raid_npc(world, master_oid);
    if !master_is_raid {
        return;
    }
    let Some(npc_id) = world
        .objects
        .get_component_mut::<npc::Npc>(&minion_oid)
        .map(|npc| {
            npc.champion = false;
            npc.npc_id
        })
    else {
        return;
    };
    // The spawn already finalized the stats *with* the champion multipliers,
    // so undoing the flag alone would leave a raid minion swinging at
    // `ChampionAtk`× — recompute off the plain template. A just-spawned minion
    // carries no buffs, so this lands back on the template values exactly.
    let Some(t) = world.data.npc_data.get(npc_id).cloned() else {
        return;
    };
    // `setIsRaidMinion(true)` writes Java's `_isRaid`, the same field
    // `isRaid()` reads — so the escort keeps the raid stat multipliers even
    // though the spawn (which only saw the template) gave it none.
    let mods = data::model::npc_stats::NpcStatMods::of(&world.cfg, false, true);
    super::recompute_npc_stats(&mut world.objects, &world.data, minion_oid, &t, mods, None);
}

/// `Attackable.doDie` → `MinionList.onMinionDie`. The delay is Java's ladder:
/// a per-npc `CustomMinionsRespawnTime` override wins outright (so an explicit
/// `0` means "gone for good" even on a raid), otherwise only a **raid** leader
/// brings its escort back.
pub(crate) fn on_minion_die(world: &mut World, minion_oid: i32) {
    let Some(master_oid) = world
        .objects
        .get_component::<MinionOf>(&minion_oid)
        .map(|m| m.0)
    else {
        return;
    };
    let Some(minion_npc_id) = npc_id_of(world, minion_oid) else {
        return;
    };

    // A dead (or vanished) leader doesn't rebuild its pack.
    if is_dead(world, master_oid) {
        return;
    }
    let master_is_raid = npc_template(world, master_oid)
        .is_some_and(|t| matches!(t.type_name.as_str(), "RaidBoss" | "GrandBoss"));

    let mut delay_ms = match world
        .cfg
        .npc
        .custom_minions_respawn_time
        .get(&minion_npc_id)
    {
        Some(&secs) => secs * 1000,
        None if master_is_raid => world.cfg.npc.raid_minion_respawn_time,
        None => 0,
    };
    // Queen Ant's `onKill` arms a second respawn for her guards and nurses;
    // whichever task fires first brings the minion back.
    if let Some(ms) = crate::game_loop::npc::bosses::queen_ant::minion_respawn_ms(
        world,
        master_oid,
        minion_npc_id,
    ) {
        delay_ms = if delay_ms > 0 { delay_ms.min(ms) } else { ms };
    }
    if delay_ms <= 0 {
        return;
    }

    // `_respawnTasks.add(schedule(new MinionRespawnTask(minion), …))`: the
    // task holds this very minion, whose decay then keeps the object.
    match world
        .objects
        .get_component_mut::<MinionRespawnPending>(&minion_oid)
    {
        Some(p) => p.0 += 1,
        None => world
            .objects
            .add_components(&minion_oid, MinionRespawnPending(1)),
    }
    world.scheduler.schedule(
        world.tick + ms_to_ticks(delay_ms).max(1),
        ScheduledTask::MinionRespawn {
            master_object_id: master_oid,
            minion_object_id: minion_oid,
        },
    );
}

/// Whether a `MinionRespawnTask` holds this minion: its decay takes it out
/// of the world and keeps the object.
pub(crate) fn respawn_pending(world: &World, npc_oid: i32) -> bool {
    world.has::<MinionRespawnPending>(npc_oid)
}

/// `Monster.deleteMe` → `onMinionDie(this, 0)`: the minion is let go, so no
/// pending task brings it back. One already decayed out of the world is
/// dropped here, as nothing else would reach it.
pub(crate) fn cancel_respawn(world: &mut World, npc_oid: i32) {
    if world
        .objects
        .remove_component::<MinionRespawnPending>(&npc_oid)
        .is_some()
        && region_cell_of(world, npc_oid).is_none()
    {
        world.objects.despawn(&npc_oid);
    }
}

/// `MinionRespawnTask.run`: "Minion can be already spawned or deleted." Only
/// while the leader is alive and spawned, and the minion is not, does the
/// very same minion come back (`initializeNpc`, the object id, champion roll
/// and enchant glow kept). A leader in a fight then puts its whole aggro list
/// on it (`getAggroList().putAll`) and sends it after the first entry.
///
/// A task that finds the minion still spawned (its corpse has not decayed
/// yet) does nothing, as Java's does. Java leaves a minion it cannot revive
/// to the garbage collector; the port drops the kept entity once no task
/// holds it any more.
pub(crate) fn handle_minion_respawn(world: &mut World, master_object_id: i32, minion_oid: i32) {
    let still_pending = match world
        .objects
        .get_component_mut::<MinionRespawnPending>(&minion_oid)
    {
        Some(p) if p.0 > 1 => {
            p.0 -= 1;
            true
        }
        Some(_) => {
            world
                .objects
                .remove_component::<MinionRespawnPending>(&minion_oid);
            false
        }
        // Deleted (`cancel_respawn`), or gone with the entity.
        None => return,
    };
    if region_cell_of(world, minion_oid).is_some() {
        return;
    }
    let master_ready = !is_alike_dead(world, master_object_id)
        && region_cell_of(world, master_object_id).is_some();
    if !master_ready {
        if !still_pending {
            world.objects.despawn(&minion_oid);
        }
        return;
    }
    if !revive_minion(world, master_object_id, minion_oid) {
        return;
    }
    let Some(master_aggro) = world
        .objects
        .get_component::<npc::AggroList>(&master_object_id)
        .filter(|a| !a.0.is_empty())
        .map(|a| a.0.clone())
    else {
        return;
    };
    if let Some(aggro) = world
        .objects
        .get_component_mut::<npc::AggroList>(&minion_oid)
    {
        aggro.0.extend(master_aggro.iter().map(|(&k, &v)| (k, v)));
    }
    set_attack_intention(world, minion_oid);
}

/// `MinionList.initializeNpc` on a kept minion, then `spawnMe` (with
/// `Attackable.onSpawn`, `Monster.onSpawn` and `Npc.onSpawn`): effects
/// stopped, alive at full HP/MP, the leader's heading, leader and instance,
/// placed beside the leader at the leader's z, its spoil, seed, harvest and
/// aggro cleared, walking, and back in the region and id indices with its
/// `NpcInfo` sent and its spawn scripts run.
fn revive_minion(world: &mut World, master_oid: i32, minion_oid: i32) -> bool {
    let Some(((x, y, z), heading)) = minion_spot_and_heading(world, master_oid) else {
        return false;
    };
    // `minion.spawnMe(newX, newY, master.getZ())` pulls a point past a map
    // edge back inside.
    let (x, y) = data::model::region::pull_inside_world(x, y);
    let Some(npc_id) = npc_id_of(world, minion_oid) else {
        return false;
    };
    crate::game_loop::skills::effects::expire_active_buffs(world, minion_oid);
    if let Some(v) = world.objects.get_component_mut::<Vitals>(&minion_oid) {
        v.dead = false;
        v.cur_hp = f64::from(v.max_hp);
        v.cur_mp = f64::from(v.max_mp);
    }
    if let Some(n) = world.objects.get_component_mut::<npc::Npc>(&minion_oid) {
        n.decay_at_tick = 0;
        // `Attackable.onSpawn`.
        n.spoiler_object_id = 0;
        n.sweep_items = None;
        n.harvest_item = None;
        n.plundered = false;
        n.seeded = false;
        n.seed_id = 0;
        n.seeder_object_id = 0;
    }
    if let Some(a) = world
        .objects
        .get_component_mut::<npc::AggroList>(&minion_oid)
    {
        a.0.clear();
    }
    world
        .objects
        .remove_component::<data::model::components::combat::Overhit>(&minion_oid);
    // `setIntention(ACTIVE)` with a fresh AI, walking.
    world
        .objects
        .add_components(&minion_oid, npc::NpcAi::default());
    if let Some(sp) = world
        .objects
        .get_component_mut::<data::model::components::stats::Speeds>(&minion_oid)
    {
        sp.running = false;
    }
    world
        .objects
        .add_components(&minion_oid, MinionOf(master_oid));
    let instance = crate::game_loop::helpers::instance_of(world, master_oid);
    if instance != 0 {
        world.objects.add_components(
            &minion_oid,
            data::model::components::space::InstanceId(instance),
        );
        world.instances.record_npc(instance, minion_oid);
    } else {
        world
            .objects
            .remove_component::<data::model::components::space::InstanceId>(&minion_oid);
    }
    let region = data::model::region::region_of(x, y, z);
    world.objects.add_components(
        &minion_oid,
        (
            data::model::components::space::Position { x, y, z, heading },
            data::model::components::space::RegionCell(region),
        ),
    );
    world.npc_regions.insert(region, minion_oid);
    world.npcs_by_id.entry(npc_id).or_default().push(minion_oid);
    crate::game_loop::quests::notify_spawn(world, minion_oid, npc_id);
    crate::game_loop::npc::introduce_npc(world, minion_oid);
    true
}

/// `NpcSpawnTemplate.spawnNpc`: when the spawned npc is a monster and its
/// spawn line declares `<minions>`, `getMinionList().spawnMinions(_minions)`.
/// The list is copied onto the leader so a respawned minion can find it
/// again (runtime spawns carry a placeholder `spawn_ref`).
pub(crate) fn attach_spawn_line_minions(
    world: &mut World,
    master_oid: i32,
    spawn_idx: usize,
    group_idx: usize,
    npc_idx: usize,
) -> usize {
    let Some(list) = world
        .data
        .spawn_data
        .spawns
        .get(spawn_idx)
        .and_then(|s| s.groups.get(group_idx))
        .and_then(|g| g.npcs.get(npc_idx))
        .filter(|d| !d.minions.is_empty())
        .map(|d| d.minions.clone())
    else {
        return 0;
    };
    attach_minions(world, master_oid, list)
}

/// [`attach_spawn_line_minions`] for a list from elsewhere: an instance's
/// spawn line has one too.
pub(crate) fn attach_minions(
    world: &mut World,
    master_oid: i32,
    list: Vec<data::spawn_data::SpawnMinion>,
) -> usize {
    if !npc_template(world, master_oid).is_some_and(data::npc_data::NpcTemplate::is_monster) {
        return 0;
    }
    world
        .objects
        .add_components(&master_oid, SpawnLineMinions(list));
    spawn_line_minions(world, master_oid)
}

/// `MinionList.spawnMinions(list)`: per entry, `count − countSpawnedMinionsById`.
/// Java counts by id across the whole roster, so a second entry for an id the
/// first already filled spawns nothing — Andreas Van Halter's three `29063`
/// rows yield one acolyte, as they do in Java.
fn spawn_line_minions(world: &mut World, master_oid: i32) -> usize {
    if is_dead(world, master_oid) {
        return 0;
    }
    let Some(list) = world
        .objects
        .get_component::<SpawnLineMinions>(&master_oid)
        .map(|l| l.0.clone())
    else {
        return 0;
    };
    let wanted = list.iter().map(|m| (m.npc_id, m.count));
    fill_escort(world, master_oid, wanted)
}

/// `MinionList.onMasterDie`: a **raid** leader takes its escort with it
/// (or any leader when `ForceDeleteMinions` is on). An ordinary leader's
/// minions are left alive — Java's default, and the reason a mob camp doesn't
/// evaporate when you kill the biggest one in it.
pub(crate) fn on_master_die(world: &mut World, master_oid: i32) {
    let is_raid = npc_template(world, master_oid)
        .is_some_and(|t| matches!(t.type_name.as_str(), "RaidBoss" | "GrandBoss"));
    if !is_raid && !world.cfg.npc.force_delete_minions {
        return;
    }

    for oid in live_pack(world, master_oid) {
        game_loop::npc::death::despawn_npc_by_oid(world, oid);
    }
}

/// `MinionList.onAssist`: attacking any member of a pack pulls the rest in.
/// The leader takes 1 hate; the pack takes 10 when the *leader* was the one
/// attacked (versus 1 for a minion), ×10 again for a raid — so hitting the
/// boss aggros its escort far harder than hitting one minion does.
pub(crate) fn on_assist(world: &mut World, victim_oid: i32, attacker_oid: i32) {
    // Resolve the pack's leader from whichever member was hit.
    let (master_oid, caller_is_master) = match world.objects.get_component::<MinionOf>(&victim_oid)
    {
        Some(m) => (m.0, false),
        None => (victim_oid, true),
    };
    // Only packs participate: Java calls `onAssist` only when the leader
    // `hasMinions()` (its minion list exists), so a lone monster gives
    // itself no leader's hate.
    if !world.objects.has_component::<Minions>(&master_oid)
        || (!caller_is_master && world.objects.get_component::<Vitals>(&master_oid).is_none())
    {
        return;
    }

    let master_is_raid = npc_template(world, master_oid)
        .is_some_and(|t| matches!(t.type_name.as_str(), "RaidBoss" | "GrandBoss"));

    // The leader wakes with 1 hate, unless it's already fighting
    // (`isInCombat()`: its attack stance, which outlasts the fight by up to
    // 15 s).
    let master_alive = world
        .objects
        .get_component::<Vitals>(&master_oid)
        .is_some_and(|v| !v.dead);
    let master_engaged = game_loop::combat::has_attack_stance(world, master_oid);
    if master_alive && !master_engaged {
        add_hate(world, master_oid, attacker_oid, 1.0);
    }

    let aggro =
        (if caller_is_master { 10.0 } else { 1.0 }) * if master_is_raid { 10.0 } else { 1.0 };
    for oid in live_pack(world, master_oid) {
        // A minion already in a fight of its own is left alone unless the
        // leader itself was the one struck.
        let engaged = game_loop::combat::has_attack_stance(world, oid);
        if caller_is_master || !engaged {
            add_hate(world, oid, attacker_oid, aggro);
        }
    }
}

/// `addDamageHate(attacker, 0, n)` — hate without damage, plus the AI wake.
pub(crate) fn add_hate(world: &mut World, npc_oid: i32, attacker_oid: i32, hate: f64) {
    // `if (attacker == this) return;`, and "Check if fake players should
    // aggro each other."
    if npc_oid == attacker_oid
        || crate::game_loop::npc::fake_player::spares(world, npc_oid, attacker_oid)
    {
        return;
    }
    // "traps does not cause aggro" (see `trap::is_triggered_trap`).
    let hate = if crate::game_loop::skills::trap::is_triggered_trap(world, attacker_oid) {
        0.0
    } else {
        hate
    };
    let holder = super::ai::hate::hate_holder(world, attacker_oid);
    if let Some(aggro) = world.objects.get_component_mut::<npc::AggroList>(&npc_oid) {
        // `addDamageHate`'s redirect: a player's symbol totem hands it on.
        let entry = aggro.0.entry(holder).or_insert(npc::AggroInfo {
            hate: 0.0,
            damage: 0.0,
        });
        entry.hate += hate;
    }
    // Java's `MinionList.onAssist` only seeds hate; the minion's own
    // `thinkActive` then promotes it to `AI_INTENTION_ATTACK` **and** calls
    // `setRunning()` in the same breath. This helper short-circuits straight to
    // the attack intention, so it has to do the run flip `thinkActive` would
    // otherwise have done — without it an assisting minion walks to the fight.
    if world
        .objects
        .get_component::<npc::NpcAi>(&npc_oid)
        .is_some_and(|ai| ai.intention != npc::NpcIntention::Attack)
    {
        super::ai::set_running(world, npc_oid);
        set_attack_intention(world, npc_oid);
    }
}

/// Marks an NPC as a member of a leader's escort (Java `Monster._master` /
/// `setLeader`). Held on the minion, pointing at the leader's object id.
#[derive(Debug, Clone, Copy, bevy_ecs::component::Component)]
pub struct MinionOf(pub i32);

/// The leader's side of the link (Java `MinionList._spawnedMinions`): the
/// object ids it has spawned. Dead entries are tolerated and filtered on read,
/// so nothing has to prune it from the death path.
#[derive(Debug, Clone, bevy_ecs::component::Component)]
pub struct Minions(pub Vec<i32>);

/// How many `MinionRespawnTask`s hold this dead minion (Java's task keeps
/// the `Monster` object alive past its decay).
#[derive(Debug, Clone, Copy, bevy_ecs::component::Component)]
pub struct MinionRespawnPending(pub u32);

/// The leader's spawn-line `<minions>` (Java `NpcSpawnTemplate._minions`),
/// kept for the respawn top-up.
#[derive(Clone, bevy_ecs::component::Component)]
pub struct SpawnLineMinions(pub Vec<data::spawn_data::SpawnMinion>);

/// `setIsRaidMinion(true)` by a script, on one of a raid's guards that has no
/// master.
#[derive(Clone, Copy, bevy_ecs::component::Component)]
pub struct RaidMinion;

/// Java `Attackable.isRaidMinion()` — a script's [`RaidMinion`], or set by `Monster.onSpawn` as
/// `setIsRaidMinion(_master.isRaid())`, which is "my master is a raid".
///
/// The port has no separate minion NPC type; the link is the `MinionOf`
/// component written when the master spawns its group, which is why this is a
/// lookup rather than a template flag.
pub(crate) fn is_raid_minion(world: &World, npc_oid: i32) -> bool {
    if world.objects.has_component::<RaidMinion>(&npc_oid) {
        return true;
    }
    let Some(MinionOf(master)) = world.objects.get_component::<MinionOf>(&npc_oid).copied() else {
        return false;
    };
    is_raid_npc(world, master)
}

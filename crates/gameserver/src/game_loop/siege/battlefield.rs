//! The battlefield NPCs: control/flame towers, siege guards, siege flags
//! and the advanced headquarter.

use crate::game_loop::helpers::send_sm_bare_to_player;
use crate::game_loop::npc::npc_template;
use crate::game_loop::space::position::maybe_position;
use crate::game_loop::world::World;
use data::model::Player;
use data::model::components::player::AdvancedHeadquarter;
use data::model::components::space::Position;
use data::model::siege::SiegeClanType;
use data::model::siege::SiegeSpawn;
use network::server_packets::sm_ids;
/// The castle or fortress whose siege is **currently running** over
/// `(x, y, z)` — the siege zone lookup plus the `in_progress` test every "is
/// this spot a live battlefield" check needs.
pub(crate) fn active_siege_residence_at(world: &World, x: i32, y: i32, z: i32) -> Option<i32> {
    world
        .data
        .zone_data
        .siege_residences_at(x, y, z)
        .find(|id| world.sieges.get(id).is_some_and(|s| s.in_progress))
}

/// `Tower.isAutoAttackable`: a control or flame tower is open to a player
/// (not a summon) whose clan is registered to attack its castle, while that
/// castle's siege runs. The port let anyone hit it, the defenders included.
pub(crate) fn attackable_siege_tower(world: &World, npc_oid: i32, attacker_oid: i32) -> bool {
    if !npc_template(world, npc_oid)
        .is_some_and(|t| matches!(t.type_name.as_str(), "ControlTower" | "FlameTower"))
    {
        return false;
    }
    let Some(clan_id) = world
        .objects
        .get_component::<Player>(&attacker_oid)
        .map(|p| p.clan_id)
    else {
        return false;
    };
    let Some(pos) = maybe_position(world, npc_oid) else {
        return false;
    };
    clan_id != 0
        && world
            .data
            .zone_data
            .siege_castle_at(pos.x, pos.y, pos.z)
            .and_then(|castle_id| world.sieges.get(&castle_id))
            .is_some_and(|s| s.in_progress && s.is_attacker(clan_id))
}

/// Java `Siege.killedCT` — a control tower fell; decrement its castle's live
/// count. At 0 the defenders lose their castle respawn.
pub(crate) fn killed_control_tower(world: &mut World, npc_oid: i32) {
    let is_ct = npc_template(world, npc_oid).is_some_and(|t| t.type_name == "ControlTower");
    if !is_ct {
        return;
    }
    let Some(pos) = maybe_position(world, npc_oid) else {
        return;
    };
    let Some(castle_id) = world.data.zone_data.siege_castle_at(pos.x, pos.y, pos.z) else {
        return;
    };
    if let Some(siege) = world.sieges.get_mut(&castle_id)
        && siege.in_progress
    {
        siege.control_tower_count = (siege.control_tower_count - 1).max(0);
        // `ControlTower.doDie`: every guard registered to this tower stops
        // respawning (`spawn.stopRespawn()`); the ones standing fight on.
        for g in siege.guards.iter_mut().filter(|g| g.tower_oid == npc_oid) {
            g.do_respawn = false;
            g.tower_oid = 0;
        }
        // The count picks the *rejection message* a normal resurrection gets
        // during a siege — every branch of `ConditionPlayerCanResurrect`
        // refuses, so the count never decides whether the revive happens, only
        // what the caster is told (`death::revive_request`). It does
        // **not** gate the restart-point respawn; the tower consequence that
        // does bite is the mass gatekeeper's 8-minute delay
        // (`scripts::ai::others::castle_services`).
    }
}

/// Java `HeadquarterCreate.HQ_NPC_ID` — the "Headquarters" siege flag NPC.
const HQ_NPC_ID: i32 = 35062;

/// Java `HeadquarterCreate.instant` + `BuildCampSkillCondition`: the leader of an
/// attacker clan plants an HQ flag in the siege zone, becoming the clan's respawn
/// point until a defender destroys it. Returns whether a flag was placed.
pub(crate) fn place_siege_flag(world: &mut World, player_oid: i32, advanced: bool) -> bool {
    let Some(clan_id) = world
        .objects
        .get_component::<Player>(&player_oid)
        .map(|p| p.clan_id)
    else {
        return false;
    };
    let Some((x, y, z, heading)) = world
        .objects
        .get_component::<Position>(&player_oid)
        .map(|p| (p.x, p.y, p.z, p.heading))
    else {
        return false;
    };
    // `HeadquarterCreate`: caster must be a clan leader (leaderId == objectId;
    // a player's object id is its char id).
    if clan_id == 0 || world.clans.get(&clan_id).map(|c| c.leader_id) != Some(player_oid) {
        return false;
    }
    // `BuildCampSkillCondition`: an active siege at this spot where the clan is
    // registered as an attacker.
    let Some(castle_id) = active_siege_residence_at(world, x, y, z) else {
        return false;
    };
    let max_flags = if data::zone_data::is_fort(castle_id) {
        world.data.fort_siege.max_flags
    } else {
        world.data.siege_settings.max_flags
    };
    let ok = world.sieges.get(&castle_id).is_some_and(|s| {
        s.is_attacker(clan_id) && s.flag_count(clan_id) < max_flags // getNumFlags < MaxFlags
    });
    if !ok {
        return false;
    }
    // …and its **last** gate, which is the one with its own message: the camp
    // may only go up inside the battlefield's marked headquarters areas
    // (`isInsideZone(ZoneId.HQ)`, `castle_hq.xml` — 19 patches across the
    // castles). Without it a base camp could be planted in the courtyard.
    if !world.data.zone_data.in_hq_zone(x, y, z) {
        send_sm_bare_to_player(world, player_oid, sm_ids::YOU_CANNOT_SET_UP_A_BASE_HERE);
        return false;
    }
    // Plant it at z+50 (Java `spawnMe(x, y, z + 50)`) and register it.
    let Some(oid) =
        crate::game_loop::npc::spawn::spawn_npc_at(world, HQ_NPC_ID, x, y, z + 50, heading)
    else {
        return false;
    };
    // `flag.setTitle(clan.getName())` — the camp wears its clan's name.
    let clan_name = crate::game_loop::clans::clan_name_or_empty(world, clan_id);
    crate::game_loop::npc::set_npc_title(world, oid, clan_name);
    crate::game_loop::npc::introduce_npc(world, oid);
    // `new SiegeFlag(player, template, isAdvanced)` — skill 326's flag is the
    // same NPC (35062) but takes half damage (plan F16; see
    // `AdvancedHeadquarter`).
    if advanced {
        world.objects.add_components(&oid, AdvancedHeadquarter);
    }
    if let Some(siege) = world.sieges.get_mut(&castle_id) {
        siege.add_flag(clan_id, oid);
        // Tracked for cleanup too, so a flag still standing at siege end is
        // despawned with the rest (`removeFlags`).
        siege.spawned_npcs.push(oid);
    }
    true
}

/// Whether an NPC is a registered HQ flag (Java's `SiegeFlag` instance; its
/// template, 35062, is typed `Monster`).
pub(crate) fn is_siege_flag(world: &World, npc_oid: i32) -> bool {
    world
        .sieges
        .values()
        .any(|s| s.flags.iter().any(|&(_, oid)| oid == npc_oid))
}

/// `SiegeFlag.isAutoAttackable` and `SiegeFlag.canBeAttacked`: `!isInvul()`,
/// for anyone. Round 50: the port answered "its siege is in progress"; a flag
/// lives only while its siege runs (`removeFlags` at the end), so the change
/// is the invul flag and the attackers a monster or summon now find open.
pub(crate) fn attackable_siege_flag(world: &World, npc_oid: i32) -> bool {
    is_siege_flag(world, npc_oid)
        && !crate::game_loop::combat::damage_message::is_invul(world, npc_oid)
}

/// `Tower.canBeAttacked`: a control or flame tower while its castle's siege
/// runs, for anyone (the Ctrl-attack gate; `isAutoAttackable` narrows it to
/// the attackers).
pub(crate) fn siege_tower_can_be_attacked(world: &World, npc_oid: i32) -> bool {
    maybe_position(world, npc_oid).is_some_and(|pos| {
        world
            .data
            .zone_data
            .siege_castle_at(pos.x, pos.y, pos.z)
            .and_then(|castle_id| world.sieges.get(&castle_id))
            .is_some_and(|s| s.in_progress)
    })
}

/// `SiegeFlag.reduceCurrentHp`'s warning: while its siege runs, a struck
/// headquarters tells its clan `YOUR_BASE_IS_BEING_ATTACKED`, then keeps quiet
/// for 20 s (`_canTalk` + `ScheduleTalkTask`). No-op for any other NPC.
///
/// Java overrides only the three-argument `reduceCurrentHp(damage, attacker,
/// skill)`, which only scripts and `//kill` call; every hit in a fight goes
/// through the seven-argument one (`Creature.doAttack`, the skill effects), so
/// the camp never warns in a siege. J, fixed: the port warns on every hit, as
/// the override means. Called after the hit (`super.reduceCurrentHp`, the
/// damage message included), as Java's order is (round 51).
pub(crate) fn siege_flag_was_hit(world: &mut World, npc_oid: i32) {
    let now = world.tick;
    let quiet = data::model::ticks::ms_to_ticks(20_000);
    let clan_id = world.sieges.values_mut().find_map(|s| {
        let clan_id = s.flags.iter().find(|&&(_, oid)| oid == npc_oid)?.0;
        if !s.in_progress || s.flag_quiet_until.get(&npc_oid).is_some_and(|&t| now < t) {
            return None;
        }
        s.flag_quiet_until.insert(npc_oid, now + quiet);
        Some(clan_id)
    });
    if let Some(clan_id) = clan_id {
        let pkt =
            network::server_packets::system_message_with(sm_ids::YOUR_BASE_IS_BEING_ATTACKED, &[]);
        crate::game_loop::clans::broadcast_to_clan(world, clan_id, &pkt);
    }
}

/// Java `Siege.killedFlag` — a defender destroyed an attacker's HQ flag; drop it
/// so the attacker loses that respawn point.
pub(crate) fn killed_siege_flag(world: &mut World, npc_oid: i32) {
    for siege in world.sieges.values_mut() {
        if siege.remove_flag(npc_oid) {
            siege.flag_quiet_until.remove(&npc_oid);
            break;
        }
    }
}

/// Whether `player_oid`'s clan defends `castle_id` — the castle owner or a
/// registered defender clan (Java `Siege.checkIsDefender`, which counts the
/// owner). Non-players and clanless players are never defenders.
pub(crate) fn is_siege_defender(world: &World, castle_id: i32, player_oid: i32) -> bool {
    let Some(clan_id) = world
        .objects
        .get_component::<Player>(&player_oid)
        .map(|p| p.clan_id)
    else {
        return false;
    };
    if clan_id == 0 {
        return false;
    }
    if world
        .clans
        .get(&clan_id)
        .is_some_and(|c| c.castle_id == castle_id)
    {
        return true;
    }
    world.sieges.get(&castle_id).is_some_and(|s| {
        s.clans.iter().any(|c| {
            c.clan_id == clan_id && matches!(c.kind, SiegeClanType::Owner | SiegeClanType::Defender)
        })
    })
}

/// The castle whose active siege a stationed guard (`Defender`) is standing in,
/// if any — the guard's employer.
pub(crate) fn active_siege_guard_residence(world: &World, guard_oid: i32) -> Option<i32> {
    // No siege state anywhere (the overwhelming majority of uptime) answers
    // every guard with one map probe, and the `Defender` type test reads the
    // fact memoized on the `Npc` core instead of the template.
    if world.sieges.is_empty() {
        return None;
    }
    let is_guard = world
        .objects
        .get_component::<data::model::npc::Npc>(&guard_oid)
        .is_some_and(|n| n.is_defender(&world.data));
    if !is_guard {
        return None;
    }
    let pos = world.objects.get_component::<Position>(&guard_oid)?;
    active_siege_residence_at(world, pos.x, pos.y, pos.z)
}

/// Whether a stationed siege guard (`Defender`) is attackable by `attacker_oid`:
/// the guard stands in an active siege zone and the attacker is not one of that
/// castle's defenders (Java `Defender.isAutoAttackable` — attackable during the
/// siege by anyone who isn't a registered defender of this field). The same
/// predicate decides who a guard aggros (its enemies).
///
/// The attacker is a playable, answered for by its player (`asPlayer()`, a
/// summon's owner); a `FortCommander` asks `attacker.isPlayer()`, so a summon
/// cannot open on one. The port let a monster or a defender's summon in.
pub(crate) fn attackable_siege_guard(world: &World, guard_oid: i32, attacker_oid: i32) -> bool {
    let Some(castle_id) = active_siege_guard_residence(world, guard_oid) else {
        return false;
    };
    let commander = npc_template(world, guard_oid).is_some_and(|t| t.type_name == "FortCommander");
    let player = if commander {
        attacker_oid
    } else {
        crate::game_loop::combat::pvp::acting_player(world, attacker_oid)
    };
    world.objects.has_component::<Player>(&player) && !is_siege_defender(world, castle_id, player)
}

/// `Defender.addDamageHate`'s refusals: a siege guard or fortress commander
/// takes no hate (nor damage tally) from another `Defender`, and none from a
/// zero-damage, at-most-1-hate touch by a defender of the field it guards
/// while the siege runs (`getSiegeState() == 2 &&
/// isRegisteredOnThisSiegeField`).
pub(crate) fn defender_refuses_hate(
    world: &World,
    guard_oid: i32,
    attacker_oid: i32,
    damage: f64,
    aggro: f64,
) -> bool {
    let Some(guard) = world
        .objects
        .get_component::<data::model::npc::Npc>(&guard_oid)
    else {
        return false;
    };
    if !guard.is_defender(&world.data) {
        return false;
    }
    if world
        .objects
        .get_component::<data::model::npc::Npc>(&attacker_oid)
        .is_some_and(|n| n.is_defender(&world.data))
    {
        return true;
    }
    if damage != 0.0 || aggro > 1.0 || !crate::game_loop::helpers::is_playable(world, attacker_oid)
    {
        return false;
    }
    let Some(castle_id) = active_siege_guard_residence(world, guard_oid) else {
        return false;
    };
    let player = crate::game_loop::combat::pvp::acting_player(world, attacker_oid);
    world
        .objects
        .get_component::<Player>(&player)
        .is_some_and(|p| p.siege_state == 2)
        && is_siege_defender(world, castle_id, player)
}

// ---------------------------------------------------------------------------
// Towers (`Siege.spawnControlTower` / `spawnFlameTower` / `removeTowers`)
// ---------------------------------------------------------------------------

/// `spawnControlTower()` + `spawnFlameTower()`: the castle's towers from
/// `Siege.ini`. Each flame tower switches on the trap zones its upgrade level
/// pays for (`FlameTower.setZoneList` → `enableZones(true)`): `level × 2` of
/// its zone list. Java indexes the list blindly, so on the eight castles whose
/// towers list only two zones a level-2+ upgrade throws and aborts the rest of
/// the tower spawn; the port switches on the zones that exist.
pub(crate) fn spawn_towers(world: &mut World, castle_id: i32) {
    let towers = world
        .data
        .siege_towers
        .get(&castle_id)
        .cloned()
        .unwrap_or_default();
    let zone_lists = world
        .data
        .flame_tower_zones
        .get(&castle_id)
        .cloned()
        .unwrap_or_default();
    let mut flame_index = 0;
    for s in &towers {
        let Some(oid) =
            crate::game_loop::npc::spawn::spawn_npc_at(world, s.npc_id, s.x, s.y, s.z, s.heading)
        else {
            continue;
        };
        crate::game_loop::npc::introduce_npc(world, oid);
        let type_name = world
            .data
            .npc_data
            .get(s.npc_id)
            .map(|t| t.type_name.clone())
            .unwrap_or_default();
        let mut enabled = Vec::new();
        if type_name == "FlameTower" {
            let level = super::treasury::trap_upgrade_level(world, castle_id, flame_index);
            if let Some(list) = zone_lists.get(flame_index as usize) {
                enabled = list
                    .iter()
                    .copied()
                    .take((level.max(0) * 2) as usize)
                    .collect();
            }
            flame_index += 1;
            for &zone_id in &enabled {
                set_trap_zone_enabled(world, zone_id, true);
            }
        }
        if let Some(siege) = world.sieges.get_mut(&castle_id) {
            siege.spawned_npcs.push(oid);
            match type_name.as_str() {
                "ControlTower" => siege.control_tower_count += 1,
                "FlameTower" => siege.flame_towers.push((oid, enabled)),
                _ => {}
            }
        }
    }
}

/// `ZoneType.setEnabled` on one castle trap zone (`castle_trap.xml` holds
/// damage, swamp and effect zones, all `default_enabled = false`).
fn set_trap_zone_enabled(world: &mut World, zone_id: i32, on: bool) {
    for z in world
        .data
        .zone_data
        .zones
        .iter_mut()
        .filter(|z| z.id == zone_id)
    {
        if let Some(p) = z.damage.as_mut() {
            p.enabled = on;
        }
        if let Some(p) = z.swamp.as_mut() {
            p.enabled = on;
        }
        if let Some(p) = z.effect.as_mut() {
            p.enabled = on;
        }
    }
}

/// `FlameTower.doDie` / `deleteMe` → `enableZones(false)`: the tower's trap
/// zones go dark with it. No-op for anything that is not a live flame tower.
pub(crate) fn flame_tower_gone(world: &mut World, npc_oid: i32) {
    let zones: Vec<i32> = world
        .sieges
        .values_mut()
        .find_map(|s| {
            let at = s.flame_towers.iter().position(|(oid, _)| *oid == npc_oid)?;
            Some(s.flame_towers.remove(at).1)
        })
        .unwrap_or_default();
    for zone_id in zones {
        set_trap_zone_enabled(world, zone_id, false);
    }
}

/// `removeTowers()`: every control and flame tower of the castle goes.
pub(super) fn remove_towers(world: &mut World, castle_id: i32) {
    let towers: Vec<i32> = world
        .sieges
        .get(&castle_id)
        .map(|s| {
            s.spawned_npcs
                .iter()
                .copied()
                .filter(|&oid| {
                    npc_template(world, oid).is_some_and(|t| {
                        matches!(t.type_name.as_str(), "ControlTower" | "FlameTower")
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    for oid in towers {
        flame_tower_gone(world, oid);
        crate::game_loop::npc::death::despawn_npc_by_oid(world, oid);
        if let Some(siege) = world.sieges.get_mut(&castle_id) {
            siege.spawned_npcs.retain(|&o| o != oid);
        }
    }
}

// ---------------------------------------------------------------------------
// Siege guards (`SiegeGuardManager.spawnSiegeGuard` / `unspawnSiegeGuard`,
// `Siege.spawnSiegeGuard`'s control-tower registration)
// ---------------------------------------------------------------------------

/// `Siege.spawnSiegeGuard()`. `SiegeGuardManager.loadSiegeGuard` reads
/// `isHired = (ownerId > 0 ? 1 : 0)`: an NPC castle is held by its stationed
/// garrison, a player castle only by the mercenaries its owner posted. The
/// garrison respawns on each row's `respawnDelay`; a mercenary (or a row with
/// no delay) does not (`stopRespawn`). A guard whose ticket says stationary
/// stands still (`setImmobilized`). Every guard then answers to its nearest
/// control tower, whose fall stops its respawn.
pub(super) fn spawn_siege_guards(world: &mut World, castle_id: i32) {
    let owned = super::owner_clan_id_opt(world, castle_id).is_some();
    let rows: Vec<data::model::siege::StationedGuard> = if owned {
        world
            .mercenaries
            .get(&castle_id)
            .map(|list| {
                list.iter()
                    .map(|m| data::model::siege::StationedGuard {
                        spawn: SiegeSpawn {
                            npc_id: m.npc_id,
                            x: m.x,
                            y: m.y,
                            z: m.z,
                            heading: m.heading,
                        },
                        respawn_delay: 0,
                    })
                    .collect()
            })
            .unwrap_or_default()
    } else {
        world
            .siege_guards
            .get(&castle_id)
            .cloned()
            .unwrap_or_default()
    };
    let towers: Vec<(i32, (i32, i32, i32))> = world
        .sieges
        .get(&castle_id)
        .map(|s| {
            s.spawned_npcs
                .iter()
                .copied()
                .filter(|&oid| {
                    npc_template(world, oid).is_some_and(|t| t.type_name == "ControlTower")
                })
                .filter_map(|oid| maybe_position(world, oid).map(|p| (oid, (p.x, p.y, p.z))))
                .collect()
        })
        .unwrap_or_default();
    for row in rows {
        let s = row.spawn;
        // `ct.calculateDistance3D(spawn)` against the spawn point.
        let tower_oid = towers
            .iter()
            .map(|&(oid, (x, y, z))| {
                let (dx, dy, dz) = ((x - s.x) as f64, (y - s.y) as f64, (z - s.z) as f64);
                (oid, dx * dx + dy * dy + dz * dz)
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map_or(0, |(oid, _)| oid);
        let slot = data::model::siege::GuardSlot {
            spawn: s,
            respawn_delay: row.respawn_delay,
            oid: 0,
            do_respawn: !owned && row.respawn_delay > 0,
            tower_oid,
        };
        let index = match world.sieges.get_mut(&castle_id) {
            Some(siege) => {
                siege.guards.push(slot);
                siege.guards.len() - 1
            }
            None => return,
        };
        spawn_guard(world, castle_id, index, None);
    }
}

/// `Spawn.doSpawn` for one garrison slot, or with `reuse`
/// `Spawn.respawnNpc(oldNpc)`: the decayed guard comes back under its own id.
fn spawn_guard(world: &mut World, castle_id: i32, index: usize, reuse: Option<i32>) {
    let Some(s) = world
        .sieges
        .get(&castle_id)
        .and_then(|siege| siege.guards.get(index))
        .map(|g| g.spawn)
    else {
        return;
    };
    let Some(oid) = crate::game_loop::npc::spawn::place_npc_at(
        world,
        s.npc_id,
        (s.x, s.y, s.z),
        s.heading,
        None,
        reuse,
    ) else {
        return;
    };
    // `spawn.getLastSpawn().setImmobilized(holder.isStationary())`, for an npc
    // a mercenary ticket describes.
    if world
        .data
        .castle_siege_guards
        .by_npc(castle_id, s.npc_id)
        .is_some_and(|h| h.stationary)
    {
        world
            .objects
            .add_components(&oid, data::model::components::combat::Immobilized);
    }
    crate::game_loop::npc::introduce_npc(world, oid);
    if let Some(siege) = world.sieges.get_mut(&castle_id) {
        siege.spawned_npcs.push(oid);
        if let Some(g) = siege.guards.get_mut(index) {
            g.oid = oid;
        }
    }
}

/// `SiegeGuardManager.unspawnSiegeGuard`: every guard of the castle goes, and
/// none of them comes back.
pub(super) fn unspawn_siege_guards(world: &mut World, castle_id: i32) {
    let oids: Vec<i32> = match world.sieges.get_mut(&castle_id) {
        Some(siege) => {
            siege.guard_epoch = siege.guard_epoch.wrapping_add(1);
            std::mem::take(&mut siege.guards)
                .into_iter()
                .map(|g| g.oid)
                .filter(|&oid| oid != 0)
                .collect()
        }
        None => return,
    };
    for oid in oids {
        crate::game_loop::npc::death::despawn_npc_by_oid(world, oid);
        if let Some(siege) = world.sieges.get_mut(&castle_id) {
            siege.spawned_npcs.retain(|&o| o != oid);
        }
    }
}

/// `Spawn.decreaseCount` for a garrison guard whose corpse just decayed: arm
/// its respawn `respawnDelay` seconds out, if its spawn still respawns.
pub(crate) fn schedule_guard_respawn(world: &mut World, npc_oid: i32) {
    let found = world.sieges.iter_mut().find_map(|(&castle_id, siege)| {
        let index = siege.guards.iter().position(|g| g.oid == npc_oid)?;
        let g = &mut siege.guards[index];
        g.oid = 0;
        siege.spawned_npcs.retain(|&o| o != npc_oid);
        g.do_respawn
            .then_some((castle_id, siege.guard_epoch, index, g.respawn_delay))
    });
    if let Some((castle_id, epoch, slot, delay)) = found {
        crate::game_loop::time::schedule_in_ms(
            world,
            i64::from(delay) * 1000,
            crate::game_loop::scheduler::ScheduledTask::SiegeGuardRespawn {
                castle_id,
                epoch,
                slot,
                object_id: npc_oid,
            },
        );
    }
}

/// The respawn [`schedule_guard_respawn`] armed: the guard comes back unless
/// its garrison was unspawned or its control tower fell in the meantime.
pub(crate) fn respawn_guard(
    world: &mut World,
    castle_id: i32,
    epoch: u32,
    slot: usize,
    object_id: i32,
) {
    let due = world.sieges.get(&castle_id).is_some_and(|s| {
        s.guard_epoch == epoch
            && s.guards
                .get(slot)
                .is_some_and(|g| g.do_respawn && g.oid == 0)
    });
    if due {
        spawn_guard(world, castle_id, slot, Some(object_id));
    }
}

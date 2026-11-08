//! The battlefield NPCs: control/flame towers, siege guards, siege flags
//! and the advanced headquarter.

use crate::game_loop::helpers::send_sm_bare_to_player;
use crate::game_loop::npc::npc_template;
use crate::game_loop::space::position::maybe_position;
use crate::model::Player;
use crate::model::components::player::AdvancedHeadquarter;
use crate::model::components::space::Position;
use crate::model::siege::SiegeClanType;
use crate::model::siege::SiegeSpawn;
use crate::network::server_packets::sm_ids;
use crate::world::World;
/// Spawn a set of siege NPCs (the stationed guards / control + flame towers)
/// onto the battlefield, tracking their object ids on the siege for despawn at
/// the end. NPCs carry their template AI, so aggressive guards engage attackers.
pub(super) fn spawn_siege_npcs(world: &mut World, castle_id: i32, spawns: &[SiegeSpawn]) {
    for s in spawns {
        if let Some(oid) =
            crate::game_loop::npc::spawn_npc_at(world, s.npc_id, s.x, s.y, s.z, s.heading)
        {
            crate::game_loop::npc::introduce_npc(world, oid);
            // Java `spawnControlTower` counts the live control towers.
            let is_control_tower = world
                .data
                .npc_data
                .get(s.npc_id)
                .is_some_and(|t| t.type_name == "ControlTower");
            if let Some(siege) = world.sieges.get_mut(&castle_id) {
                siege.spawned_npcs.push(oid);
                if is_control_tower {
                    siege.control_tower_count += 1;
                }
            }
        }
    }
}

/// The castle whose siege is **currently running** over `(x, y, z)` — the siege
/// zone lookup plus the `in_progress` test every "is this spot a live
/// battlefield" check needs.
pub(crate) fn active_siege_castle_at(world: &World, x: i32, y: i32, z: i32) -> Option<i32> {
    let castle_id = world.data.zone_data.siege_castle_at(x, y, z)?;
    world
        .sieges
        .get(&castle_id)
        .filter(|s| s.in_progress)
        .map(|_| castle_id)
}

/// Whether an NPC is a siege tower (control / flame) standing in an active
/// siege zone — attackable so attackers can tear it down.
pub(crate) fn attackable_siege_tower(world: &World, npc_oid: i32) -> bool {
    npc_template(world, npc_oid)
        .is_some_and(|t| matches!(t.type_name.as_str(), "ControlTower" | "FlameTower"))
        && crate::game_loop::combat::pvp::active_siege_castle(world, npc_oid).is_some()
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
    if let Some(siege) = world.sieges.get_mut(&castle_id) {
        siege.control_tower_count = (siege.control_tower_count - 1).max(0);
        // The count picks the *rejection message* a normal resurrection gets
        // during a siege — every branch of `ConditionPlayerCanResurrect`
        // refuses, so the count never decides whether the revive happens, only
        // what the caster is told (`death::siege_resurrect_refusal`). It does
        // **not** gate the restart-point respawn; the tower consequence that
        // does bite is the mass gatekeeper's 8-minute delay
        // (`scripts::castle_services`).
    }
}

/// Siege.ini `MaxFlags` (dist default) — HQ flags a clan may plant at once.
const FLAG_MAX_COUNT: i32 = 1;
/// Java `HeadquarterCreate.HQ_NPC_ID` — the "Headquarters" siege flag NPC.
const HQ_NPC_ID: i32 = 35062;

/// `FortSiege.ini` `MaxFlags`.
const FORT_FLAG_MAX_COUNT: i32 = 1;
/// `SiegeFlag.ScheduleTalkTask`: the warning's silence.
const FLAG_QUIET_MS: i64 = 20_000;

/// Where a headquarters would go: the castle siege at the spot (Java's
/// `SiegeManager.getSiege(x, y, z)`, taken first), else the fortress's.
enum FlagSiege {
    Castle(i32),
    Fort,
}

fn flag_siege_at(world: &World, x: i32, y: i32, z: i32) -> Option<FlagSiege> {
    if let Some(castle_id) = world.data.zone_data.siege_castle_at(x, y, z) {
        return Some(FlagSiege::Castle(castle_id));
    }
    world
        .data
        .zone_data
        .in_fort_siege_zone(super::orc_fortress::ORC_FORTRESS, x, y, z)
        .then_some(FlagSiege::Fort)
        .filter(|_| world.orc_fortress.is_some())
}

/// Java `HeadquarterCreate.instant` + `BuildCampSkillCondition`: the leader of an
/// attacker clan plants an HQ flag in the siege zone — a castle's or the
/// fortress's — becoming the clan's respawn point until a defender destroys
/// it. Returns whether a flag was placed.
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
    // registered as an attacker, under its flag limit.
    let Some(siege) = flag_siege_at(world, x, y, z) else {
        return false;
    };
    let ok = match siege {
        FlagSiege::Castle(castle_id) => world.sieges.get(&castle_id).is_some_and(|s| {
            s.in_progress
                && s.clans
                    .iter()
                    .any(|c| c.clan_id == clan_id && c.kind == SiegeClanType::Attacker)
                && s.flag_count(clan_id) < FLAG_MAX_COUNT // getNumFlags < MaxFlags
        }),
        FlagSiege::Fort => world.orc_fortress.as_ref().is_some_and(|f| {
            f.in_progress
                && f.attackers.contains(&clan_id)
                && (f.flags.iter().filter(|&&(c, _)| c == clan_id).count() as i32)
                    < FORT_FLAG_MAX_COUNT
        }),
    };
    if !ok {
        return false;
    }
    // …and its **last** gate, which is the one with its own message: the camp
    // may only go up inside a marked headquarters area (`isInsideZone(ZoneId.HQ)`
    // — any of the three HQ files' patches; Java's `HqZone` keeps no residence).
    if !world.data.zone_data.in_hq_zone(x, y, z) {
        send_sm_bare_to_player(world, player_oid, sm_ids::YOU_CAN_T_BUILD_HEADQUARTERS_HERE);
        return false;
    }
    // Plant it at z+50 (Java `spawnMe(x, y, z + 50)`) and register it.
    let Some(oid) = crate::game_loop::npc::spawn_npc_at(world, HQ_NPC_ID, x, y, z + 50, heading)
    else {
        return false;
    };
    crate::game_loop::npc::introduce_npc(world, oid);
    // `new SiegeFlag(player, template, isAdvanced)` — skill 326's flag is the
    // same NPC (35062) but takes half damage. See `AdvancedHeadquarter` and
    // docs/CUSTOM_DIST_DEVIATIONS.md for why this halves rather than
    // reproducing Java's arithmetic.
    if advanced {
        world.objects.add_components(&oid, AdvancedHeadquarter);
    }
    match siege {
        FlagSiege::Castle(castle_id) => {
            if let Some(siege) = world.sieges.get_mut(&castle_id) {
                siege.add_flag(clan_id, oid);
                // Tracked for cleanup too, so a flag still standing at siege
                // end is despawned with the rest (`removeFlags`).
                siege.spawned_npcs.push(oid);
            }
        }
        FlagSiege::Fort => {
            if let Some(f) = world.orc_fortress.as_mut() {
                f.flags.push((clan_id, oid));
            }
        }
    }
    true
}

/// Whether an NPC is a registered HQ flag — attackable so defenders can
/// destroy it (Java `SiegeFlag.isAutoAttackable`, which is just `!isInvul()`).
/// A castle's flags only stand while its siege runs; a fortress flag whose
/// clan was cleared off the list outlives the battle.
pub(crate) fn attackable_siege_flag(world: &World, npc_oid: i32) -> bool {
    world
        .sieges
        .values()
        .any(|s| s.in_progress && s.flags.iter().any(|&(_, oid)| oid == npc_oid))
        || world
            .orc_fortress
            .as_ref()
            .is_some_and(|f| f.flags.iter().any(|&(_, oid)| oid == npc_oid))
}

/// Java `SiegeFlag.doDie` → `SiegeClan.removeFlag` — a defender destroyed an
/// attacker's HQ flag; drop it so the attacker loses that respawn point.
pub(crate) fn killed_siege_flag(world: &mut World, npc_oid: i32) {
    for siege in world.sieges.values_mut() {
        if siege.remove_flag(npc_oid) {
            return;
        }
    }
    if let Some(f) = world.orc_fortress.as_mut() {
        f.flags.retain(|&(_, oid)| oid != npc_oid);
    }
}

/// `SiegeFlag.reduceCurrentHp`: while the siege over the flag runs, its clan
/// is warned "Siege Camp is under attack.", then not again for 20 seconds.
/// Sent as the hit lands rather than after the HP cut.
pub(crate) fn on_siege_flag_damaged(world: &mut World, npc_oid: i32) {
    use crate::model::components::player::SiegeFlagQuiet;
    let clan = world
        .sieges
        .values()
        .flat_map(|s| s.flags.iter())
        .chain(world.orc_fortress.iter().flat_map(|f| f.flags.iter()))
        .find(|&&(_, oid)| oid == npc_oid)
        .map(|&(clan, _)| clan);
    let Some(clan_id) = clan else {
        return;
    };
    if world
        .objects
        .get_component::<SiegeFlagQuiet>(&npc_oid)
        .is_some_and(|q| q.0 > world.tick)
    {
        return;
    }
    let Some(pos) = maybe_position(world, npc_oid) else {
        return;
    };
    let running = active_siege_castle_at(world, pos.x, pos.y, pos.z).is_some()
        || super::orc_fortress::in_active_zone(world, pos.x, pos.y, pos.z);
    if !running {
        return;
    }
    crate::game_loop::clans::broadcast_to_clan(
        world,
        clan_id,
        &crate::network::server_packets::system_message_with(
            sm_ids::SIEGE_CAMP_IS_UNDER_ATTACK,
            &[],
        ),
    );
    let until = world.tick + crate::scheduler::ms_to_ticks(FLAG_QUIET_MS);
    world
        .objects
        .add_components(&npc_oid, SiegeFlagQuiet(until));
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
pub(crate) fn active_siege_guard_castle(world: &World, guard_oid: i32) -> Option<i32> {
    // No siege state anywhere (the overwhelming majority of uptime) answers
    // every guard with one map probe, and the `Defender` type test reads the
    // fact memoized on the `Npc` core instead of the template.
    if world.sieges.is_empty() {
        return None;
    }
    let is_guard = world
        .objects
        .get_component::<crate::model::npc::Npc>(&guard_oid)
        .is_some_and(|n| n.is_defender(world));
    if !is_guard {
        return None;
    }
    let pos = world.objects.get_component::<Position>(&guard_oid)?;
    active_siege_castle_at(world, pos.x, pos.y, pos.z)
}

/// Whether a stationed siege guard (`Defender`) is attackable by `attacker_oid`:
/// the guard stands in an active siege zone and the attacker is not one of that
/// castle's defenders (Java `Defender.isAutoAttackable` — attackable during the
/// siege by anyone who isn't a registered defender of this field). The same
/// predicate decides who a guard aggros (its enemies).
pub(crate) fn attackable_siege_guard(world: &World, guard_oid: i32, attacker_oid: i32) -> bool {
    match active_siege_guard_castle(world, guard_oid) {
        Some(castle_id) => !is_siege_defender(world, castle_id, attacker_oid),
        None => false,
    }
}

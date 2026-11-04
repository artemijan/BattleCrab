//! The hourly battle of the `events/BattleWithKeber` script; its NPC half
//! (Bonnie's teleports and the spawn and kill hooks' entry points) lives in
//! `scripts/long_time_events.rs`.
//!
//! On the hour the three fields (Plains of Glory, War-Torn Plains, Silent
//! Valley) fill with minions from the `KEBER_MINIONS` spawn. Past 200 kills
//! a field's minions respawn as elites, past 300 as brainwashed ones. Ten
//! minutes in, respawns stop and each field gets a boss for five minutes: a
//! Keber or his lieutenant, by coin flip. Five minutes later everything goes
//! and the next hour is armed.
//!
//! Java quirks kept:
//! - The script registers only when the event is current at boot; an event
//!   that starts later leaves Bonnie and the battle inert.
//! - The start and end timers run without a player, so the seal-stone glow
//!   and the start/"too weak" banners of those stages never show; only a
//!   boss kill dims the nearest seal stone.
//! - Bonnie checks the fare but never takes it.
//! - A normal minion spawning into a crowd of its kind at the field's line
//!   count is deleted and respawns ten seconds later, over and over.
//! - Brainwashed minions don't count toward the field's kills, but drop like
//!   bosses would: only through the level window, and from the minion table.
//! - Clan XP drops go to the killer's clan as clan experience; a clanless
//!   killer gets the item.
//! - A boss announces itself to the players around it, then attacks the
//!   first of them.
//!
//! Not kept:
//! - The stage times are UTC (the port keeps no time zone).
//! - Each drop table is a `HashSet` in Java, so its roll order is unstable;
//!   here it is the declared order.
//! - Java stops respawning minion by minion; here the stop is the spawn
//!   group's, which every minion of a field shares.
//! - "The first visible player" is the first in this port's region index,
//!   not Java's.

use crate::game_loop::net::broadcast;
use crate::model::npc::Npc;
use crate::network::server_packets as sp;
use crate::scheduler::ScheduledTask;
use crate::world::World;

/// Bonnie.
pub(crate) const BONNIE: i32 = 34216;
/// Keber's Seal Stone.
const KEBER_SEAL_STONE: i32 = 18551;
/// Per field: Keber, his lieutenant, the normal, elite and brainwashed
/// minions, the boss location, the minion group's name, the lieutenant's
/// spawn banner.
const FIELDS: [Field; 3] = [
    Field {
        keber: 18537,
        lieutenant: 18538,
        normal: 18539,
        elite: 18540,
        brainwashed: 18541,
        boss_loc: (132573, 7865, -4300),
        group: "KISHAN",
        lieutenant_msg: 1804182,
    },
    Field {
        keber: 18552,
        lieutenant: 18542,
        normal: 18543,
        elite: 18544,
        brainwashed: 18545,
        boss_loc: (161205, 21680, -3680),
        group: "NOMA",
        lieutenant_msg: 1804183,
    },
    Field {
        keber: 18553,
        lieutenant: 18546,
        normal: 18547,
        elite: 18548,
        brainwashed: 18549,
        boss_loc: (180640, 52824, -6096),
        group: "SPALL",
        lieutenant_msg: 1804184,
    },
];

struct Field {
    keber: i32,
    lieutenant: i32,
    normal: i32,
    elite: i32,
    brainwashed: i32,
    boss_loc: (i32, i32, i32),
    group: &'static str,
    lieutenant_msg: i32,
}

/// Bonnie's teleports: (location, fare).
pub(crate) const TELEPORTS: [((i32, i32, i32), i64); 3] = [
    ((133994, 7136, -4352), 2000),
    ((161658, 21299, -3672), 2500),
    ((181645, 52823, -6112), 3000),
];

/// `AHEM_YOU_DARE_TO_BOTHER_KEBER_YOU_WILL_SEE_NO_MERCY`.
const MSG_KEBER: i32 = 1804181;
/// `AH_YOU_ARE_INDEED_STRONG_S1_I_HAVE_TO_RETREAT_THIS_TIME`.
const MSG_KILL: i32 = 1804180;
/// `YOU_WILL_NOT_BE_FORGIVEN_I_WILL_BE_BACK_AND_YOU_LL_REGRET_IT`.
const MSG_TO_KILLER: i32 = 1804185;
/// `ExShowScreenMessage.TOP_CENTER`.
const TOP_CENTER: i32 = 2;

const ELITE_MONSTER_COUNT: i32 = 200;
const BRAINWASHED_MONSTER_COUNT: i32 = 100;
/// The clan XP item, paid as clan experience.
const CLAN_XP: i32 = 94481;

/// Drop tables: (item, chance %, count).
const KEBER_LOW_DROP: [(i32, i32, i64); 3] =
    [(57, 100, 525000), (91767, 100, 1), (CLAN_XP, 100, 150)];
const KEBER_MIDDLE_DROP: [(i32, i32, i64); 3] =
    [(57, 100, 725000), (91767, 100, 1), (CLAN_XP, 100, 150)];
const KEBER_HIGH_DROP: [(i32, i32, i64); 3] =
    [(57, 100, 925000), (91767, 100, 1), (CLAN_XP, 100, 150)];
const KISHAN_DROP: [(i32, i32, i64); 3] = [(57, 100, 45000), (91767, 100, 1), (CLAN_XP, 100, 50)];
const NOMA_DROP: [(i32, i32, i64); 3] = [(57, 100, 55000), (91767, 100, 1), (CLAN_XP, 100, 50)];
const SPALL_DROP: [(i32, i32, i64); 3] = [(57, 100, 65000), (91767, 100, 1), (CLAN_XP, 100, 50)];
const MINION_DROP: [(i32, i32, i64); 1] = [(91767, 10, 1)];

/// Which timer is armed: Java's `getQuestTimer(...).isActive()` checks.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum KeberStage {
    /// Not registered, or the start threw.
    #[default]
    Off,
    /// `KEBER_EVENT_START` armed.
    Pending,
    /// `KEBER_EVENT_BOSS_STAGE` armed: the minion phase.
    Minions,
    /// `KEBER_EVENT_END` armed: the boss phase.
    Boss,
}

/// The script's state.
#[derive(Debug, Default)]
pub struct Keber {
    /// The script registered its hooks (in period at boot).
    pub registered: bool,
    pub stage: KeberStage,
    /// `MINION_KILL_COUNTER`, per field.
    pub kills: [i32; 3],
    /// `MINION_MAX_COUNT`: each field group's line count.
    pub max_count: Vec<i32>,
}

/// Every NPC id the script listens to.
pub(crate) const KILL_IDS: [i32; 15] = [
    18537, 18552, 18553, 18538, 18542, 18546, //
    18539, 18543, 18547, 18540, 18544, 18548, 18541, 18545, 18549,
];
/// The spawn listeners: bosses, normal and elite minions.
pub(crate) const SPAWN_IDS: [i32; 12] = [
    18537, 18552, 18553, 18538, 18542, 18546, //
    18539, 18543, 18547, 18540, 18544, 18548,
];

const MINUTE: i64 = 60_000;
const HOUR: i64 = 60 * MINUTE;

/// `getMsTimeForEventStage`: 1 = the next whole hour, 2 = ten minutes past
/// the current minute, 3 = five.
pub(crate) fn stage_delay(now: i64, stage: i32) -> i64 {
    let at = match stage {
        1 => now.div_euclid(HOUR) * HOUR + HOUR,
        2 => now.div_euclid(MINUTE) * MINUTE + 10 * MINUTE,
        _ => now.div_euclid(MINUTE) * MINUTE + 5 * MINUTE,
    };
    at - now
}

fn field_of(npc_id: i32) -> Option<usize> {
    FIELDS
        .iter()
        .position(|f| [f.keber, f.lieutenant, f.normal, f.elite, f.brainwashed].contains(&npc_id))
}

fn is_boss(npc_id: i32) -> bool {
    FIELDS
        .iter()
        .any(|f| f.keber == npc_id || f.lieutenant == npc_id)
}

/// The `KEBER_MINIONS` spawn and its three groups.
fn minion_groups(world: &World) -> Option<Vec<(usize, usize)>> {
    let spawns = &world.data.spawn_data.spawns;
    let spawn_idx = spawns
        .iter()
        .position(|s| s.name.as_deref() == Some("KEBER_MINIONS"))?;
    Some(
        (0..spawns[spawn_idx].groups.len())
            .map(|g| (spawn_idx, g))
            .collect(),
    )
}

/// The constructor: in period, arm the first start and read the line counts.
pub(crate) fn init(world: &mut World, now: i64) {
    if !world.long_time_events.is_event_period("BattleWithKeber") {
        return;
    }
    world.keber.registered = true;
    world.keber.stage = KeberStage::Pending;
    crate::game_loop::time::schedule_in_ms(world, stage_delay(now, 1), ScheduledTask::KeberStart);
    if minion_groups(world).is_some() {
        // `getSpawnGroupByName`: the first group of that name in any spawn.
        let counts: Vec<i32> = FIELDS
            .iter()
            .map(|f| {
                world
                    .data
                    .spawn_data
                    .spawns
                    .iter()
                    .flat_map(|s| s.groups.iter())
                    .find(|g| g.name.as_deref() == Some(f.group))
                    .and_then(|g| g.npcs.first())
                    .map_or(0, |n| n.count)
            })
            .collect();
        world.keber.max_count = counts;
    }
}

/// `KEBER_EVENT_START`.
pub(crate) fn handle_start(world: &mut World) {
    world.keber.kills = [0; 3];
    // The start timer has already let go of itself; the boss stage is armed
    // only after the spawn, so the minions spawn into neither phase.
    world.keber.stage = KeberStage::Minions;
    let Some(groups) = minion_groups(world) else {
        // Java's `SPAWN_TEMPLATE.get()` throws here and nothing re-arms.
        world.keber.stage = KeberStage::Off;
        return;
    };
    for (spawn_idx, group_idx) in groups {
        world
            .spawn_respawn_overrides
            .remove(&(spawn_idx, group_idx));
        for oid in crate::game_loop::npc::spawn_scripts::spawn_group(world, spawn_idx, group_idx) {
            crate::game_loop::npc::introduce_npc(world, oid);
        }
    }
    let now = commons::util::now_millis();
    crate::game_loop::time::schedule_in_ms(
        world,
        stage_delay(now, 2),
        ScheduledTask::KeberBossStage,
    );
}

/// `KEBER_EVENT_BOSS_STAGE`.
pub(crate) fn handle_boss_stage(world: &mut World) {
    // `changeNpcSpawn(3, false, false)`: stop every minion's respawn.
    if let Some(groups) = minion_groups(world) {
        for key in groups {
            world.spawn_respawn_overrides.insert(key, (0, 0));
        }
    }
    for field in &FIELDS {
        let id = if world.roll(2) == 0 {
            field.keber
        } else {
            field.lieutenant
        };
        let (x, y, z) = field.boss_loc;
        if let Some(oid) = crate::game_loop::npc::spawn_npc_at(world, id, x, y, z, 0) {
            crate::game_loop::npc::introduce_npc(world, oid);
            crate::game_loop::time::schedule_in_ms(
                world,
                5 * MINUTE,
                ScheduledTask::DespawnNpc { npc_oid: oid },
            );
        }
    }
    world.keber.stage = KeberStage::Boss;
    let now = commons::util::now_millis();
    crate::game_loop::time::schedule_in_ms(world, stage_delay(now, 3), ScheduledTask::KeberEnd);
}

/// `KEBER_EVENT_END`.
pub(crate) fn handle_end(world: &mut World) {
    world.keber.stage = KeberStage::Pending;
    let now = commons::util::now_millis();
    crate::game_loop::time::schedule_in_ms(world, stage_delay(now, 1), ScheduledTask::KeberStart);
    // `changeNpcSpawn(3, true, true)`: the groups go, then every elite and
    // brainwashed minion, dead or alive, and every living boss.
    if let Some(groups) = minion_groups(world) {
        for (spawn_idx, group_idx) in groups {
            crate::game_loop::npc::spawn_scripts::despawn_group(world, spawn_idx, group_idx);
        }
    }
    let mut victims = Vec::new();
    for f in &FIELDS {
        for (id, minion) in [
            (f.elite, true),
            (f.brainwashed, true),
            (f.keber, false),
            (f.lieutenant, false),
        ] {
            for &oid in world.npcs_by_id.get(&id).into_iter().flatten() {
                victims.push((oid, minion));
            }
        }
    }
    for (oid, minion) in victims {
        if minion || !crate::game_loop::helpers::is_alike_dead(world, oid) {
            crate::game_loop::npc::despawn_npc_by_oid(world, oid);
        }
    }
}

/// `Npc.deleteMe` on a spawn-line NPC whose respawn still runs:
/// `Spawn.decreaseCount` re-arms the line.
fn delete_and_respawn(world: &mut World, oid: i32) {
    let Some(npc) = world.objects.get_component::<Npc>(&oid).cloned() else {
        return;
    };
    crate::game_loop::npc::despawn_npc_by_oid(world, oid);
    if npc.respawn_secs <= 0 {
        return;
    }
    let min = (npc.respawn_secs - npc.respawn_random_secs).max(0);
    let max = npc.respawn_secs + npc.respawn_random_secs;
    let delay_secs = if max > min {
        min + world.roll(max - min + 1)
    } else {
        min
    };
    let (spawn_idx, group_idx, npc_idx) = npc.spawn_ref;
    crate::game_loop::time::schedule_in_ms(
        world,
        i64::from(delay_secs) * 1000,
        ScheduledTask::NpcRespawn {
            spawn_idx,
            group_idx,
            npc_idx,
        },
    );
}

/// `onSpawn`.
pub(crate) fn on_spawn(world: &mut World, oid: i32, npc_id: i32) {
    if !world.keber.registered {
        return;
    }
    let Some(field) = field_of(npc_id) else {
        return;
    };
    let f = &FIELDS[field];
    if npc_id == f.normal {
        if matches!(world.keber.stage, KeberStage::Pending | KeberStage::Boss) {
            // `stopRespawn` + `deleteMe`.
            crate::game_loop::npc::despawn_npc_by_oid(world, oid);
            return;
        }
        let Some(region) = crate::game_loop::space::position::region_cell_of(world, oid) else {
            return;
        };
        let instance = crate::game_loop::helpers::instance_of(world, oid);
        let kin = [f.normal, f.elite, f.brainwashed];
        let nearby = world
            .npcs_visible_from(region)
            .into_iter()
            .filter(|&o| o != oid && crate::game_loop::helpers::instance_of(world, o) == instance)
            .filter(|&o| {
                crate::game_loop::npc::npc_id_of(world, o).is_some_and(|id| kin.contains(&id))
            })
            .count() as i32;
        let max = world.keber.max_count.get(field).copied().unwrap_or(0);
        if nearby >= max {
            delete_and_respawn(world, oid);
            return;
        }
        let killed = world.keber.kills[field];
        let replacement = if killed >= ELITE_MONSTER_COUNT + BRAINWASHED_MONSTER_COUNT {
            f.brainwashed
        } else if killed >= ELITE_MONSTER_COUNT {
            f.elite
        } else {
            return;
        };
        let Some(pos) = crate::game_loop::space::position::maybe_position(world, oid) else {
            return;
        };
        if let Some(new) = crate::game_loop::npc::spawn_npc_at(
            world,
            replacement,
            pos.x,
            pos.y,
            pos.z,
            pos.heading,
        ) {
            crate::game_loop::npc::introduce_npc(world, new);
        }
        delete_and_respawn(world, oid);
    } else if is_boss(npc_id) {
        let msg = if npc_id == f.keber {
            MSG_KEBER
        } else {
            f.lieutenant_msg
        };
        broadcast::broadcast_to_others(
            world,
            oid,
            &sp::ex_show_screen_message_npc_string(msg, TOP_CENTER, 5000, &[]),
        );
        let Some(region) = crate::game_loop::space::position::region_cell_of(world, oid) else {
            return;
        };
        let instance = crate::game_loop::helpers::instance_of(world, oid);
        let first = world
            .players_visible_from(region)
            .find(|&p| crate::game_loop::helpers::instance_of(world, p) == instance);
        if let Some(player) = first {
            crate::game_loop::ai::seed_attack(world, oid, player);
        }
    }
}

/// `onKill`.
pub(crate) fn on_kill(world: &mut World, oid: i32, npc_id: i32, killer: i32, client_id: u32) {
    if !world.keber.registered {
        return;
    }
    let Some(field) = field_of(npc_id) else {
        return;
    };
    let f = &FIELDS[field];
    if npc_id == f.normal || npc_id == f.elite {
        let count = world.keber.kills[field];
        if (count >= ELITE_MONSTER_COUNT && npc_id == f.elite) || count < ELITE_MONSTER_COUNT {
            world.keber.kills[field] += 1;
        }
        return;
    }
    let npc_level = world.data.npc_data.get(npc_id).map_or(0, |t| t.level);
    let killer_level = crate::game_loop::helpers::level_of(world, killer).unwrap_or(0);
    let drops: &[(i32, i32, i64)] =
        if npc_level > killer_level - 15 && npc_level < killer_level + 15 {
            match npc_id {
                18537 => &KEBER_LOW_DROP,
                18552 => &KEBER_MIDDLE_DROP,
                18553 => &KEBER_HIGH_DROP,
                18538 => &KISHAN_DROP,
                18542 => &NOMA_DROP,
                18546 => &SPALL_DROP,
                _ => &MINION_DROP,
            }
        } else {
            &[]
        };
    for &(item_id, chance, count) in drops {
        if world.roll(100) < chance {
            let clan = crate::game_loop::clans::clan_of(world, killer);
            match clan {
                Some(clan_id) if item_id == CLAN_XP => {
                    crate::game_loop::clans::pledge_v3::add_exp(
                        world,
                        clan_id,
                        killer,
                        count as i32,
                    );
                }
                _ => crate::game_loop::character::inventory::give_item_with_earned_message(
                    world, client_id, killer, item_id, count,
                ),
            }
        }
    }
    if !is_boss(npc_id) {
        return;
    }
    // `changeNpcSpawn(field, true, false)`: the field's minions go.
    if let Some(groups) = minion_groups(world) {
        let named = groups.into_iter().find(|&(s, g)| {
            world.data.spawn_data.spawns[s].groups[g].name.as_deref() == Some(f.group)
        });
        if let Some(key) = named {
            world.spawn_respawn_overrides.insert(key, (0, 0));
        }
    }
    let victims: Vec<i32> = [f.normal, f.elite, f.brainwashed]
        .iter()
        .flat_map(|id| world.npcs_by_id.get(id).into_iter().flatten().copied())
        .collect();
    for victim in victims {
        crate::game_loop::npc::despawn_npc_by_oid(world, victim);
    }
    let name = crate::game_loop::helpers::player_name_or_empty(world, killer);
    broadcast::broadcast_to_others(
        world,
        killer,
        &sp::ex_show_screen_message_npc_string(MSG_KILL, TOP_CENTER, 10000, &[&name]),
    );
    crate::game_loop::helpers::send_to_client(
        world,
        client_id,
        sp::ex_show_screen_message_npc_string(MSG_TO_KILLER, TOP_CENTER, 5000, &[]),
    );
    if let Some(region) = crate::game_loop::space::position::region_cell_of(world, oid) {
        let stone = world
            .npcs_visible_from(region)
            .into_iter()
            .find(|&o| crate::game_loop::npc::npc_id_of(world, o) == Some(KEBER_SEAL_STONE));
        if let Some(stone) = stone {
            crate::game_loop::admin::effects::set_display_effect(world, stone, 2);
        }
    }
}

use crate::game_loop::character::inventory;
use crate::game_loop::helpers::player_name_or_empty;
use crate::game_loop::npc::npc_id_of;
use crate::game_loop::scheduler::ScheduledTask;
use crate::game_loop::space::position::maybe_position;
use crate::game_loop::world::World;
use commons::number::ToNumber;
use data::model::components::space::{Position, RegionCell};
use data::model::components::stats::Vitals;

pub(crate) const CONQUEROR_MANAGER: i32 = 31921;
pub(crate) const EMPEROR_MANAGER: i32 = 31922;
pub(crate) const GREAT_SAGES_MANAGER: i32 = 31923;
pub(crate) const JUDGE_MANAGER: i32 = 31924;
pub(crate) const MYSTERIOUS_CHEST: i32 = 31468;
pub(crate) const KEY_CHEST: i32 = 31467;
pub(crate) const TELEPORTER: i32 = 31452;

pub(crate) const ENTRANCE_PASS: i32 = 7075;
pub(crate) const USED_PASS: i32 = 7261;
pub(crate) const CHAPEL_KEY: i32 = 7260;
pub(crate) const ANTIQUE_BROOCH: i32 = 7262;

const GOBLET_BASE: i32 = 7255;

pub(crate) const PARTY_MEMBER_COUNT: usize = 4;
pub(crate) const ENTRY_MINUTE: i64 = 55;
const EVENT_MS: u64 = 50 * 60_000;
const GATEKEEPERS: std::ops::RangeInclusive<i32> = 31925..=31944;

const ZONES: [i32; 4] = [200_221, 200_222, 200_224, 200_223];

pub(crate) fn manager_zone(manager_id: i32) -> Option<i32> {
    Some(match manager_id {
        CONQUEROR_MANAGER => ZONES[0],
        EMPEROR_MANAGER => ZONES[1],
        GREAT_SAGES_MANAGER => ZONES[2],
        JUDGE_MANAGER => ZONES[3],
        _ => return None,
    })
}

fn start_hall(manager_id: i32) -> (i32, i32, i32) {
    match manager_id {
        CONQUEROR_MANAGER => (181_632, -85587, -7218),
        EMPEROR_MANAGER => (179_963, -88978, -7218),
        GREAT_SAGES_MANAGER => (173_217, -86132, -7218),
        _ => (175_608, -82296, -7218),
    }
}

/// `(sepulcher, wave, door id)`; wave 7 is the boss hall gate.
const DOORS: [(i32, i32, i32); 20] = [
    (1, 2, 25_150_012),
    (1, 3, 25_150_013),
    (1, 4, 25_150_014),
    (1, 5, 25_150_015),
    (1, 7, 25_150_016),
    (2, 2, 25_150_002),
    (2, 3, 25_150_003),
    (2, 4, 25_150_004),
    (2, 5, 25_150_005),
    (2, 7, 25_150_006),
    (3, 2, 25_150_032),
    (3, 3, 25_150_033),
    (3, 4, 25_150_034),
    (3, 5, 25_150_035),
    (3, 7, 25_150_036),
    (4, 2, 25_150_022),
    (4, 3, 25_150_023),
    (4, 4, 25_150_024),
    (4, 5, 25_150_025),
    (4, 7, 25_150_026),
];

/// `(sepulcher, room, x, y, z, heading)`
const CHEST_SPAWNS: [(i32, i32, i32, i32, i32, i32); 20] = [
    (1, 1, 182_074, -85579, -7216, 32768),
    (1, 2, 183_868, -85577, -7216, 32768),
    (1, 3, 185_681, -85573, -7216, 32768),
    (1, 4, 187_498, -85566, -7216, 32768),
    (1, 5, 189_306, -85571, -7216, 32768),
    (2, 1, 180_375, -88968, -7216, 32768),
    (2, 2, 182_151, -88962, -7216, 32768),
    (2, 3, 183_960, -88964, -7216, 32768),
    (2, 4, 185_792, -88966, -7216, 32768),
    (2, 5, 187_625, -88953, -7216, 32768),
    (3, 1, 173_218, -85703, -7216, 49152),
    (3, 2, 173_206, -83929, -7216, 49152),
    (3, 3, 173_208, -82085, -7216, 49152),
    (3, 4, 173_191, -80290, -7216, 49152),
    (3, 5, 173_198, -78465, -7216, 49152),
    (4, 1, 175_601, -81905, -7216, 49152),
    (4, 2, 175_619, -80094, -7216, 49152),
    (4, 3, 175_608, -78268, -7216, 49152),
    (4, 4, 175_588, -76472, -7216, 49152),
    (4, 5, 175_594, -74655, -7216, 49152),
];

#[derive(Debug, Default)]
pub struct FsState {
    /// 1-based current wave.
    pub progress: [i32; 4],
    pub wave_spawns: [Vec<i32>; 4],
}

impl FsState {
    fn idx(sepulcher: i32) -> usize {
        (sepulcher.clamp(1, 4) - 1).to_usize()
    }
}

/// The hall zone the player stands in, 0 = none.
pub(crate) fn sepulcher_of(world: &World, player: i32) -> i32 {
    let Some(pos) = world.objects.get_component::<Position>(&player) else {
        return 0;
    };
    for (i, &zone_id) in ZONES.iter().enumerate() {
        let inside = world
            .data
            .zone_data
            .zones
            .iter()
            .any(|z| z.id == zone_id && z.contains(pos.x, pos.y, pos.z));
        if inside {
            return (i + 1).to_i32();
        }
    }
    0
}

fn any_player_inside(world: &mut World, zone_id: i32) -> bool {
    let mut found = false;
    let World { objects, data, .. } = world;
    objects.for_each_mut::<(&data::model::Player, &Position)>(|(_, pos)| {
        if !found
            && data
                .zone_data
                .zones
                .iter()
                .any(|z| z.id == zone_id && z.contains(pos.x, pos.y, pos.z))
        {
            found = true;
        }
    });
    found
}

pub(crate) enum EnterOutcome {
    Full,
    SmallParty,
    NotLeader,
    NoQuest(String),
    NoPass(String),
    NotTime,
    Overweight,
    Ok,
}

fn within_3d(a: &Position, b: &Position, range: f64) -> bool {
    a.distance_3d(b) <= range
}

pub(crate) fn try_enter(
    world: &mut World,
    manager_oid: i32,
    player: i32,
    now_ms: i64,
) -> EnterOutcome {
    let manager_template = npc_id_of(world, manager_oid).unwrap_or(0);
    let Some(zone_id) = manager_zone(manager_template) else {
        return EnterOutcome::Full;
    };
    let party = world
        .objects
        .get_component::<data::model::components::social::PartyRef>(&player)
        .map(|r| r.0)
        .and_then(|pid| world.parties.get(&pid));
    let Some(party) = party else {
        return EnterOutcome::SmallParty;
    };
    if party.members.first() != Some(&player) {
        return EnterOutcome::NotLeader;
    }
    let members = party.members.clone();
    if any_player_inside(world, zone_id) {
        return EnterOutcome::Full;
    }
    if members.len() < PARTY_MEMBER_COUNT {
        return EnterOutcome::SmallParty;
    }
    let minute = (now_ms / 60_000).rem_euclid(60);
    if minute < ENTRY_MINUTE {
        return EnterOutcome::NotTime;
    }
    for &mem in &members {
        if !quest_started_or_completed(world, mem, "Q00620_FourGoblets") {
            return EnterOutcome::NoQuest(player_name_or_empty(world, mem));
        }
        if inventory::count_of(world, mem, ENTRANCE_PASS) < 1 {
            return EnterOutcome::NoPass(player_name_or_empty(world, mem));
        }
        let penalty = world
            .objects
            .get_component::<data::model::components::stats::WeightPenalty>(&mem)
            .map_or(0, |w| w.level);
        if penalty >= 3 {
            crate::game_loop::helpers::send_sm_bare_to_player(
                world,
                mem,
                network::server_packets::sm_ids::UNABLE_TO_PROCESS_THIS_REQUEST_UNTIL_YOUR_INVENTORY_S_WEIGHT_AND_SLOT_COUNT_ARE_LESS_THAN_80_PERCENT_OF_CAPACITY,
            );
            return EnterOutcome::Overweight;
        }
    }
    let sepulcher = manager_sepulcher(manager_template);

    clear_hall(world, zone_id);
    reset_gatekeepers(world, zone_id);
    set_room4_effect_zones(world, sepulcher, false);
    for (s, _, door) in DOORS {
        if s == sepulcher {
            crate::game_loop::npc::doors::set_door_by_id(world, door, false);
        }
    }

    // Members within 700 of the leader are teleported in, within 80 of the
    // hall's start point.
    let leader_pos = maybe_position(world, player);
    let (hx, hy, hz) = start_hall(manager_template);
    for &mem in &members {
        let near = match (leader_pos, maybe_position(world, mem)) {
            (Some(a), Some(b)) => within_3d(&a, &b, 700.0),
            _ => false,
        };
        if !near {
            continue;
        }
        let x = hx + world.roll(161) - 80;
        let y = hy + world.roll(161) - 80;
        crate::game_loop::death::teleport_player(world, mem, x, y, hz);
        take_item(world, mem, ENTRANCE_PASS, 1);
        take_item(world, mem, CHAPEL_KEY, -1);
        if inventory::count_of(world, mem, ANTIQUE_BROOCH) < 1 {
            give_item(world, mem, USED_PASS, 1);
        }
    }

    let idx = FsState::idx(sepulcher);
    world.four_sepulchers.progress[idx] = 1;
    world.four_sepulchers.wave_spawns[idx].clear();
    // The chest timer is armed only after the members pass the checks, so a
    // refused party gets no chest.
    let chest_ms = (60 - minute) * 60_000;
    world.scheduler.schedule(
        world.tick + data::model::ticks::ms_to_ticks(chest_ms),
        ScheduledTask::FsMysteriousChest { sepulcher },
    );
    world.scheduler.schedule(
        world.tick + data::model::ticks::ms_to_ticks(EVENT_MS),
        ScheduledTask::FsOust { sepulcher },
    );
    EnterOutcome::Ok
}

fn reset_gatekeepers(world: &mut World, zone_id: i32) {
    let World { objects, data, .. } = world;
    objects.for_each_mut::<(&mut data::model::npc::Npc, &Position)>(|(mut n, pos)| {
        if GATEKEEPERS.contains(&n.npc_id)
            && data
                .zone_data
                .zones
                .iter()
                .any(|z| z.id == zone_id && z.contains(pos.x, pos.y, pos.z))
        {
            n.script_value = 0;
        }
    });
}

pub(crate) fn manager_sepulcher(manager_id: i32) -> i32 {
    match manager_id {
        CONQUEROR_MANAGER => 1,
        EMPEROR_MANAGER => 2,
        GREAT_SAGES_MANAGER => 3,
        JUDGE_MANAGER => 4,
        _ => 0,
    }
}

pub(crate) fn handle_mysterious_chest(world: &mut World, sepulcher: i32) {
    let wave = world.four_sepulchers.progress[FsState::idx(sepulcher)];
    for (s, room, x, y, z, h) in CHEST_SPAWNS {
        if s == sepulcher && room == wave {
            crate::game_loop::npc::spawn::spawn_npc_at(world, MYSTERIOUS_CHEST, x, y, z, h);
            break;
        }
    }
}

pub(crate) fn spawn_next_wave(world: &mut World, sepulcher: i32) {
    let idx = FsState::idx(sepulcher);
    let wave = world.four_sepulchers.progress[idx];
    let rows: Vec<_> = world
        .data
        .four_sepulchers
        .spawns
        .iter()
        .filter(|r| r.sepulcher == sepulcher && r.wave == wave)
        .map(|r| (r.npc_id, (r.x, r.y, r.z), r.heading))
        .collect();
    let spawned = crate::game_loop::npc::spawn::spawn_npcs_at(world, &rows);
    if wave == 4 {
        set_room4_effect_zones(world, sepulcher, true);
    }
    if wave == 2 || wave == 5 {
        world.four_sepulchers.wave_spawns[idx] = spawned;
        world
            .scheduler
            .schedule(world.tick + 50, ScheduledTask::FsWaveCheck { sepulcher });
    } else {
        world.four_sepulchers.wave_spawns[idx].clear();
    }
}

/// Wave 2 refills the room or pays a key chest, one in two; wave 5 goes
/// straight into wave 6.
pub(crate) fn handle_wave_check(world: &mut World, sepulcher: i32) {
    let idx = FsState::idx(sepulcher);
    let spawns = world.four_sepulchers.wave_spawns[idx].clone();
    if spawns.is_empty() {
        return;
    }
    let mut last_pos = None;
    let mut all_dead = true;
    for oid in &spawns {
        match world.objects.get_component::<Vitals>(oid) {
            Some(v) if !v.dead => {
                all_dead = false;
                break;
            }
            _ => {
                if let Some(p) = world.objects.get_component::<Position>(oid) {
                    last_pos = Some((p.x, p.y, p.z));
                }
            }
        }
    }
    if !all_dead {
        world
            .scheduler
            .schedule(world.tick + 50, ScheduledTask::FsWaveCheck { sepulcher });
        return;
    }
    world.four_sepulchers.wave_spawns[idx].clear();
    let wave = world.four_sepulchers.progress[idx];
    if wave == 2 {
        if world.roll(2) == 0 {
            spawn_next_wave(world, sepulcher);
            return;
        }
        let (x, y, z) = last_pos.unwrap_or_else(|| {
            let (hx, hy, hz) = start_hall(sepulcher_manager(sepulcher));
            (hx, hy, hz)
        });
        crate::game_loop::npc::spawn::spawn_npc_at(world, KEY_CHEST, x, y, z, 0);
    } else if wave == 5 {
        world.four_sepulchers.progress[idx] = wave + 1;
        spawn_next_wave(world, sepulcher);
    }
}

pub(crate) fn sepulcher_manager(sepulcher: i32) -> i32 {
    match sepulcher {
        1 => CONQUEROR_MANAGER,
        2 => EMPEROR_MANAGER,
        3 => GREAT_SAGES_MANAGER,
        _ => JUDGE_MANAGER,
    }
}

pub(crate) fn open_gate(world: &mut World, sepulcher: i32) {
    let idx = FsState::idx(sepulcher);
    let wave = world.four_sepulchers.progress[idx] + 1;
    world.four_sepulchers.progress[idx] = wave;
    for (s, w, door) in DOORS {
        if s == sepulcher && w == wave {
            crate::game_loop::npc::doors::open_door_timed(world, door, 150);
            break;
        }
    }
    if wave < 7 {
        handle_mysterious_chest(world, sepulcher);
    } else {
        spawn_next_wave(world, sepulcher);
    }
}

pub(crate) fn on_boss_killed(world: &mut World, boss_oid: i32, killer: i32) {
    let sepulcher = sepulcher_of(world, killer);
    if sepulcher == 0 {
        return;
    }
    let idx = FsState::idx(sepulcher);
    world.four_sepulchers.progress[idx] += 1;

    let members: Vec<i32> =
        crate::game_loop::party::party_members(world, killer).unwrap_or_default();
    let range = f64::from(world.cfg.character.alt_party_range);
    let killer_pos = maybe_position(world, killer);
    let goblet = GOBLET_BASE + sepulcher;
    for mem in members {
        let near = match (killer_pos, maybe_position(world, mem)) {
            (Some(a), Some(b)) => within_3d(&a, &b, range),
            _ => false,
        };
        let started = world
            .objects
            .get_component::<data::model::components::social::Quests>(&mem)
            .and_then(|q| q.0.get("Q00620_FourGoblets"))
            .is_some_and(|qs| qs.state == data::model::quest::state::STARTED);
        let count = |id| inventory::count_of(world, mem, id);
        if near && started && count(ANTIQUE_BROOCH) < 1 && count(goblet) < 1 {
            give_item(world, mem, goblet, 1);
            crate::game_loop::helpers::send_to_player(
                world,
                mem,
                network::server_packets::play_sound("ItemSound.quest_middle"),
            );
        }
    }
    spawn_next_wave(world, sepulcher);
    if let Some(p) = maybe_position(world, boss_oid) {
        let (dx, dy) = crate::game_loop::npc::spawn::random_spawn_offset(world);
        crate::game_loop::npc::spawn::spawn_npc_at(world, TELEPORTER, p.x + dx, p.y + dy, p.z, 0);
    }
}

/// The hall is not cleared here but at the next entry.
pub(crate) fn handle_oust(world: &mut World, sepulcher: i32) {
    let zone_id = ZONES[FsState::idx(sepulcher)];
    let mut inside: Vec<i32> = Vec::new();
    {
        let World { objects, data, .. } = world;
        objects.for_each_mut::<(&data::model::Player, &Position)>(|(p, pos)| {
            if data
                .zone_data
                .zones
                .iter()
                .any(|z| z.id == zone_id && z.contains(pos.x, pos.y, pos.z))
            {
                inside.push(p.object_id);
            }
        });
    }
    for player in inside {
        crate::game_loop::death::teleport_to_town(world, player, 0);
    }
}

fn clear_hall(world: &mut World, zone_id: i32) {
    let mut goners: Vec<(i32, data::model::region::RegionKey)> = Vec::new();
    {
        let World { objects, data, .. } = world;
        objects.for_each_mut::<(&data::model::npc::Npc, &Position, &RegionCell)>(|(n, pos, r)| {
            let inside = data
                .zone_data
                .zones
                .iter()
                .any(|z| z.id == zone_id && z.contains(pos.x, pos.y, pos.z));
            if !inside {
                return;
            }
            let is_service =
                n.npc_id == MYSTERIOUS_CHEST || n.npc_id == KEY_CHEST || n.npc_id == TELEPORTER;
            let is_monster = data
                .npc_data
                .get(n.npc_id)
                .is_some_and(|t| t.is_monster() || t.type_name == "RaidBoss");
            if is_service || is_monster {
                goners.push((n.object_id, r.0));
            }
        });
    }
    for (oid, region) in goners {
        crate::game_loop::npc::death::despawn_npc(world, oid, region);
    }
}

fn set_room4_effect_zones(world: &mut World, sepulcher: i32, enabled: bool) {
    let Some(&(_, _, x, y, z, _)) = CHEST_SPAWNS
        .iter()
        .find(|(s, room, ..)| *s == sepulcher && *room == 4)
    else {
        return;
    };
    for zone in &mut world.data.zone_data.zones {
        if zone.effect.is_some()
            && zone.contains(x, y, z)
            && let Some(e) = zone.effect.as_mut()
        {
            e.enabled = enabled;
        }
    }
}

pub(crate) fn disable_charm_zone(world: &mut World, killer: i32, charm_skill: i32) {
    let Some(pos) = maybe_position(world, killer) else {
        return;
    };
    for zone in &mut world.data.zone_data.zones {
        if !zone.contains(pos.x, pos.y, pos.z) {
            continue;
        }
        if let Some(e) = zone.effect.as_mut()
            && e.skills.iter().any(|&(id, _)| id == charm_skill)
        {
            e.enabled = false;
            break;
        }
    }
}

fn take_item(world: &mut World, player: i32, item_id: i32, count: i64) {
    let count = if count < 0 {
        inventory::count_of(world, player, item_id)
    } else {
        count
    };
    if count <= 0 {
        return;
    }
    if let Some(client_id) = crate::game_loop::helpers::client_for_player(world, player) {
        inventory::take_items(world, client_id, player, item_id, count);
    }
}

fn give_item(world: &mut World, player: i32, item_id: i32, count: i64) {
    if let Some(client_id) = crate::game_loop::helpers::client_for_player(world, player) {
        inventory::give_item_with_earned_message(world, client_id, player, item_id, count);
    }
}

pub(crate) fn quest_started_or_completed(world: &World, player: i32, quest: &str) -> bool {
    world
        .objects
        .get_component::<data::model::components::social::Quests>(&player)
        .and_then(|q| q.0.get(quest))
        .is_some_and(|qs| {
            qs.state == data::model::quest::state::STARTED
                || qs.state == data::model::quest::state::COMPLETED
        })
}

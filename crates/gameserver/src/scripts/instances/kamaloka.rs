//! Kamaloka — port of `instances/Kamaloka`: the Hall of the Abyss and the
//! Labyrinth of the Abyss, entered by a party through a town's guard captain.
//!
//! A hall is one boss. A labyrinth has three steps before its boss, each of
//! which weakens him: a shaman hidden among respawning minions, a room to
//! clear, and a miniboss. Killing the boss locks every member out of the
//! same kind of dungeon until the next 06:30.
//!
//! Three things differ from the Java text on purpose:
//! - a member who left comes back through the captain. Java looks at the
//!   instance the player *stands in*, which beside a captain is never one,
//!   so its re-entry branch could not run;
//! - the lock ends at the next 06:30. Java rolls to tomorrow whenever the
//!   hour is 6 or later, which at 06:10 skips today's reset;
//! - the pages' bare `Script Kamaloka` on the escape teleporter leaves, as
//!   `onTalk` does.

use crate::game_loop::helpers::{instance_of, level_of, player_name_or_empty, send_sm_to_player};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::game_loop::space::instances;
use crate::scripts::ai::others::page_by;
use commons::number::ToNumber;
use network::server_packets::{SmParam, sm_ids};

const TEMPLATE_IDS: [i32; 19] = [
    57, 58, 73, 60, 61, 74, 63, 64, 75, 66, 67, 76, 69, 70, 77, 72, 78, 79, 134,
];
const LEVEL: [i32; 19] = [
    23, 26, 29, 33, 36, 39, 43, 46, 49, 53, 56, 59, 63, 66, 69, 73, 78, 81, 83,
];
/// Minutes.
const DURATION: [i32; 19] = [
    30, 30, 45, 30, 30, 45, 30, 30, 45, 30, 30, 45, 30, 30, 45, 30, 45, 45, 45,
];
const MAX_PARTY_SIZE: [usize; 19] = [6, 6, 9, 6, 6, 9, 6, 6, 9, 6, 6, 9, 6, 6, 9, 6, 9, 9, 9];
const MAX_LEVEL_DIFFERENCE: i32 = 5;
/// Reset time for every Kamaloka, 06:30.
const RESET_MS_OF_DAY: i64 = (6 * 60 + 30) * 60_000;
/// The newbie guide's buffs stay on entry.
const BUFFS_WHITELIST: [i32; 13] = [
    4322, 4323, 4324, 4325, 4326, 4327, 4328, 4329, 4330, 4331, 5632, 5637, 5950,
];
const LABYRINTH_ENTRY: (i32, i32, i32) = (-10700, -174_882, -10936);
const TELEPORTS: [(i32, i32, i32); 19] = [
    (-88429, -220_629, -7903),
    (-82464, -219_532, -7899),
    LABYRINTH_ENTRY,
    (-89683, -213_573, -8106),
    (-81413, -213_568, -8104),
    LABYRINTH_ENTRY,
    (-89759, -206_143, -8120),
    (-81415, -206_078, -8107),
    LABYRINTH_ENTRY,
    (-56999, -219_856, -8117),
    (-48794, -220_261, -8075),
    LABYRINTH_ENTRY,
    (-56940, -212_939, -8072),
    (-55566, -206_139, -8120),
    LABYRINTH_ENTRY,
    (-49805, -206_139, -8117),
    LABYRINTH_ENTRY,
    LABYRINTH_ENTRY,
    (22003, -174_886, -10900),
];
const FIRST_ROOM_RESPAWN_MS: u64 = 25_000;

/// What a labyrinth holds besides its boss.
struct Labyrinth {
    index: usize,
    /// The first room's mob (the shaman looks like the rest: Java's
    /// `STEALTH_SHAMAN`) and the skill his death puts on the boss.
    minion: i32,
    first_skill: (i32, i32),
    first_spawns: &'static [(i32, i32, i32)],
    second: i32,
    second_skill: (i32, i32),
    second_spawns: &'static [(i32, i32, i32)],
    miniboss: (i32, i32, i32, i32),
    miniboss_skill: (i32, i32),
    teleporter: (i32, i32, i32),
}

const FIRST_SPAWNS: [(i32, i32, i32); 9] = [
    (-12381, -174_973, -10955),
    (-12413, -174_905, -10955),
    (-12377, -174_838, -10953),
    (-12316, -174_903, -10953),
    (-12326, -174_786, -10953),
    (-12330, -175_024, -10953),
    (-12211, -174_900, -10955),
    (-12238, -174_849, -10953),
    (-12233, -174_954, -10953),
];
const FIRST_SPAWNS_83: [(i32, i32, i32); 9] = [
    (20409, -174_827, -10912),
    (20409, -174_947, -10912),
    (20494, -174_887, -10912),
    (20494, -174_767, -10912),
    (20614, -174_887, -10912),
    (20579, -174_827, -10912),
    (20579, -174_947, -10912),
    (20494, -175_007, -10912),
    (20374, -174_887, -10912),
];
const SECOND_SPAWNS: [(i32, i32, i32); 5] = [
    (-14547, -174_901, -10690),
    (-14543, -175_030, -10690),
    (-14668, -174_900, -10690),
    (-14538, -174_774, -10690),
    (-14410, -174_904, -10690),
];
const SECOND_SPAWNS_83: [(i32, i32, i32); 5] = [
    (18175, -174_991, -10653),
    (18070, -174_890, -10655),
    (18157, -174_886, -10655),
    (18249, -174_885, -10653),
    (18144, -174_821, -10648),
];
const MINIBOSS_SPOT: (i32, i32, i32) = (-16874, -174_900, -10427);
const TELEPORTER_SPOT: (i32, i32, i32) = (-10865, -174_905, -10944);

const fn labyrinth(index: usize, first: i32, miniboss: i32, level: i32) -> Labyrinth {
    Labyrinth {
        index,
        minion: first + 1,
        first_skill: (5699, level),
        first_spawns: &FIRST_SPAWNS,
        second: first + 2,
        second_skill: (5700, level),
        second_spawns: &SECOND_SPAWNS,
        miniboss: (miniboss, MINIBOSS_SPOT.0, MINIBOSS_SPOT.1, MINIBOSS_SPOT.2),
        miniboss_skill: (5701, level),
        teleporter: TELEPORTER_SPOT,
    }
}

/// Every labyrinth's first-room minion (`LABYRINTHS[..].minion`).
const FIRST_ROOM_MINIONS: [i32; 8] = [22486, 22489, 22492, 22495, 22498, 22501, 22504, 25707];

const LABYRINTHS: [Labyrinth; 8] = [
    labyrinth(2, 22485, 25616, 1),
    labyrinth(5, 22488, 25617, 2),
    labyrinth(8, 22491, 25618, 3),
    labyrinth(11, 22494, 25619, 4),
    labyrinth(14, 22497, 25620, 5),
    labyrinth(16, 22500, 25621, 6),
    labyrinth(17, 22503, 25622, 7),
    Labyrinth {
        index: 18,
        minion: 25707,
        first_skill: (5699, 7),
        first_spawns: &FIRST_SPAWNS_83,
        second: 25708,
        second_skill: (5700, 7),
        second_spawns: &SECOND_SPAWNS_83,
        miniboss: (25709, 15828, -174_885, -10384),
        miniboss_skill: (5701, 7),
        teleporter: (21837, -174_885, -10904),
    },
];

/// `npcId, x, y, z`.
const BOSS: [(i32, i32, i32, i32); 19] = [
    (18554, -88998, -220_077, -7892),
    (18555, -81891, -220_078, -7893),
    (29129, -20659, -174_903, -9983),
    (18558, -89183, -213_564, -8100),
    (18559, -81937, -213_566, -8100),
    (29132, -20659, -174_903, -9983),
    (18562, -89054, -206_144, -8115),
    (18564, -81937, -206_077, -8100),
    (29135, -20659, -174_903, -9983),
    (18566, -56281, -219_859, -8115),
    (18568, -49336, -220_260, -8068),
    (29138, -20659, -174_903, -9983),
    (18571, -56415, -212_939, -8068),
    (18573, -56281, -206_140, -8115),
    (29141, -20659, -174_903, -9983),
    (18577, -49084, -206_140, -8115),
    (29144, -20659, -174_903, -9983),
    (29147, -20659, -174_903, -9983),
    (25710, 12047, -174_887, -9944),
];

/// The escape teleporter.
const TELEPORTER: i32 = 32496;
const CAPTAINS: [i32; 6] = [30332, 30071, 30916, 30196, 31981, 31340];
const TALK_NPCS: [i32; 7] = [TELEPORTER, 30332, 30071, 30916, 30196, 31981, 31340];

const KILL_NPCS: [i32; 43] = {
    let mut all = [0; 43];
    let mut n = 0;
    let mut i = 0;
    while i < LABYRINTHS.len() {
        all[n] = LABYRINTHS[i].minion;
        all[n + 1] = LABYRINTHS[i].second;
        all[n + 2] = LABYRINTHS[i].miniboss.0;
        n += 3;
        i += 1;
    }
    let mut i = 0;
    while i < BOSS.len() {
        all[n] = BOSS[i].0;
        n += 1;
        i += 1;
    }
    all
};

// Instance parameters.
const INDEX: &str = "index";
const SHAMAN: &str = "shaman";
const FIRST_ROOM: &str = "firstRoom";
const SECOND_ROOM: &str = "secondRoom";
const MINI_BOSS: &str = "miniBoss";
const BOSS_OID: &str = "boss";
// NPC variables.
/// A first-room minion's spawn point, from 1.
const SLOT: &str = "kama_slot";
const IN_SECOND_ROOM: &str = "kama_second";
/// `RESPAWN <instance> <slot>`.
const RESPAWN: &str = "RESPAWN";

fn labyrinth_of(index: usize) -> Option<&'static Labyrinth> {
    LABYRINTHS.iter().find(|l| l.index == index)
}

fn at((x, y, z): (i32, i32, i32)) -> (i32, i32, i32, i32) {
    (x, y, z, 0)
}

/// `removeBuffs`: everything that does not outlast death, the whitelist
/// aside.
fn remove_buffs(ctx: &mut QuestCtx, player: i32) {
    crate::game_loop::skills::effects::dispel_all_except(ctx.world, player, &BUFFS_WHITELIST);
}

fn say_of(ctx: &QuestCtx, message: i16, about: i32) {
    let name = player_name_or_empty(ctx.world, about);
    send_sm_to_player(ctx.world, ctx.player, message, &[SmParam::PlayerName(name)]);
}

fn level_fits(ctx: &QuestCtx, player: i32, index: usize) -> bool {
    level_of(ctx.world, player).is_some_and(|l| (l - LEVEL[index]).abs() <= MAX_LEVEL_DIFFERENCE)
}

/// `checkPartyConditions`.
fn party_may_enter(ctx: &mut QuestCtx, index: usize) -> bool {
    if !ctx.is_in_party() {
        ctx.send_sm(sm_ids::YOU_ARE_NOT_CURRENTLY_IN_A_PARTY_SO_YOU_CANNOT_ENTER);
        return false;
    }
    if !ctx.leads_party() {
        ctx.send_sm(sm_ids::ONLY_A_PARTY_LEADER_CAN_MAKE_THE_REQUEST_TO_ENTER);
        return false;
    }
    let members = ctx.party_members();
    if members.len() > MAX_PARTY_SIZE[index] {
        ctx.send_sm(sm_ids::YOU_CANNOT_ENTER_DUE_TO_THE_PARTY_HAVING_EXCEEDED_THE_LIMIT);
        return false;
    }
    // Halls share one client name and labyrinths another: a lock on either
    // kind bars every dungeon of that kind.
    let name_of = |ctx: &QuestCtx, template: i32| {
        ctx.world
            .data
            .instance_templates
            .instance_name(template)
            .map(str::to_owned)
    };
    let name = name_of(ctx, TEMPLATE_IDS[index]);
    let now = ctx.world.now_millis();
    for member in members {
        if !level_fits(ctx, member, index) {
            say_of(
                ctx,
                sm_ids::C1_S_LEVEL_DOES_NOT_CORRESPOND_TO_THE_REQUIREMENTS_FOR_ENTRY,
                member,
            );
            return false;
        }
        if !crate::game_loop::space::distance::within_3d(ctx.world, member, ctx.player, 1000.0) {
            say_of(
                ctx,
                sm_ids::C1_IS_IN_A_LOCATION_WHICH_CANNOT_BE_ENTERED_THEREFORE_IT_CANNOT_BE_PROCESSED,
                member,
            );
            return false;
        }
        let locked = instances::all_instance_times(ctx.world, member)
            .into_iter()
            .any(|(template, until)| name_of(ctx, template) == name && now < until);
        if locked {
            say_of(ctx, sm_ids::C1_MAY_NOT_RE_ENTER_YET, member);
            return false;
        }
    }
    true
}

fn bring_in(ctx: &mut QuestCtx, player: i32, instance: i32, index: usize) {
    remove_buffs(ctx, player);
    if instance_of(ctx.world, player) != instance {
        instances::enter(ctx.world, player, instance);
    }
    let (x, y, z) = TELEPORTS[index];
    crate::game_loop::combat::death::teleport_player(ctx.world, player, x, y, z);
}

/// `enterInstance`.
fn enter(ctx: &mut QuestCtx, index: usize) {
    let template = TEMPLATE_IDS[index];
    if let Some(instance) = ctx.world.instances.allowed_instance_of(ctx.player) {
        if ctx.instance_template(instance) != template {
            ctx.send_sm(
                sm_ids::YOU_HAVE_ENTERED_ANOTHER_INSTANT_ZONE_THEREFORE_YOU_CANNOT_ENTER_CORRESPONDING_DUNGEON,
            );
            return;
        }
        // The level is checked again on the way back.
        if !level_fits(ctx, ctx.player, index) {
            say_of(
                ctx,
                sm_ids::C1_S_LEVEL_DOES_NOT_CORRESPOND_TO_THE_REQUIREMENTS_FOR_ENTRY,
                ctx.player,
            );
            return;
        }
        bring_in(ctx, ctx.player, instance, index);
        return;
    }
    if !party_may_enter(ctx, index) {
        return;
    }
    let Some(instance) = instances::create_from_template(ctx.world, template) else {
        return;
    };
    instances::set_duration(ctx.world, instance, DURATION[index]);
    ctx.set_instance_param(instance, INDEX, index.to_i64());
    ctx.set_instance_status(instance, 0);
    spawn_kama(ctx, instance, index);
    for member in ctx.party_members() {
        ctx.world.instances.add_allowed(instance, member);
        bring_in(ctx, member, instance, index);
    }
}

fn spawn_minion(ctx: &mut QuestCtx, instance: i32, lab: &Labyrinth, slot: usize) -> Option<i32> {
    let npc = ctx.spawn_in_instance(instance, lab.minion, at(lab.first_spawns[slot]))?;
    ctx.npc_set_random_walking(npc, true);
    Some(npc)
}

/// `spawnKama`.
fn spawn_kama(ctx: &mut QuestCtx, instance: i32, index: usize) {
    if let Some(lab) = labyrinth_of(index) {
        // The shaman stands at a random one of the first room's points.
        let shaman = ctx.world.roll_index(lab.first_spawns.len());
        for slot in 0..lab.first_spawns.len() {
            let Some(npc) = spawn_minion(ctx, instance, lab, slot) else {
                continue;
            };
            if slot == shaman {
                ctx.set_instance_param(instance, SHAMAN, i64::from(npc));
            } else {
                ctx.set_npc_var_int_of(npc, SLOT, slot.to_i32() + 1);
            }
        }
        ctx.set_instance_param(instance, FIRST_ROOM, 1);

        let mut second = 0;
        for &spot in lab.second_spawns {
            if let Some(npc) = ctx.spawn_in_instance(instance, lab.second, at(spot)) {
                ctx.npc_set_random_walking(npc, true);
                ctx.set_npc_var_int_of(npc, IN_SECOND_ROOM, 1);
                second += 1;
            }
        }
        ctx.set_instance_param(instance, SECOND_ROOM, second);

        let (id, x, y, z) = lab.miniboss;
        if let Some(npc) = ctx.spawn_in_instance(instance, id, (x, y, z, 0)) {
            ctx.npc_set_random_walking(npc, true);
            ctx.set_instance_param(instance, MINI_BOSS, i64::from(npc));
        }
        ctx.spawn_in_instance(instance, TELEPORTER, at(lab.teleporter));
    }
    let (id, x, y, z) = BOSS[index];
    if let Some(npc) = ctx.spawn_in_instance(instance, id, (x, y, z, 0)) {
        ctx.set_instance_param(instance, BOSS_OID, i64::from(npc));
    }
}

/// The boss loses one of his defences.
fn weaken_boss(ctx: &mut QuestCtx, instance: i32, (skill, level): (i32, i32)) {
    let boss = crate::scripts::object_id(ctx.instance_param(instance, BOSS_OID));
    if boss != 0 {
        ctx.apply_skill_effects(skill, level, boss, boss);
    }
}

/// The next 06:30 after `now`.
fn next_reset(now: i64) -> i64 {
    const DAY: i64 = 86_400_000;
    let at = now.div_euclid(DAY) * DAY + RESET_MS_OF_DAY;
    if at <= now { at + DAY } else { at }
}

/// The boss is dead: everyone the instance let in is locked out until the
/// reset, and the instance winds down.
fn finish(ctx: &mut QuestCtx, instance: i32) {
    let template = ctx.instance_template(instance);
    let until = next_reset(ctx.world.now_millis());
    let mut allowed: Vec<i32> = ctx
        .world
        .instances
        .get(instance)
        .map_or_default(|i| i.allowed.iter().copied().collect());
    allowed.sort_unstable();
    for player in allowed {
        let _ = ctx.world.db.send(db::DbCommand::InsertInstanceTime {
            char_id: player,
            instance_id: template,
            time: until,
        });
        ctx.world
            .instances
            .set_reenter_penalty(player, template, until);
        send_sm_to_player(
            ctx.world,
            player,
            sm_ids::INSTANT_ZONE_S1_S_ENTRY_HAS_BEEN_RESTRICTED_YOU_CAN_CHECK_THE_NEXT_POSSIBLE_ENTRY_TIME_BY_USING_THE_COMMAND_INSTANCEZONE,
            &[SmParam::InstanceName(template)],
        );
    }
    let minutes = ctx.world.cfg.general.instance_finish_time_min;
    ctx.finish_instance(instance, minutes);
}

/// The leader takes whoever of the party is inside back out.
fn escape(ctx: &mut QuestCtx) {
    let instance = ctx.npc_instance();
    if instance == 0 || !ctx.leads_party() {
        return;
    }
    let allowed = ctx
        .world
        .instances
        .get(instance)
        .is_some_and(|i| i.allowed.contains(&ctx.player));
    if !allowed {
        return;
    }
    for member in ctx.party_members() {
        if instance_of(ctx.world, member) == instance {
            instances::exit(ctx.world, member);
        }
    }
}

/// The npc's first page, and the one for a player it does not serve.
const FIRST_PAGES: [&str; 2] = ["32496.htm", "32496-no.htm"];

pub struct Kamaloka;

impl QuestScript for Kamaloka {
    fn id(&self) -> i32 {
        -1
    }

    fn name(&self) -> &'static str {
        "Kamaloka"
    }

    fn html_dir(&self) -> &'static str {
        "instances/Kamaloka"
    }

    fn start_npcs(&self) -> &[i32] {
        &CAPTAINS
    }

    fn talk_npcs(&self) -> &[i32] {
        &TALK_NPCS
    }

    fn first_talk_npcs(&self) -> &[i32] {
        &[TELEPORTER]
    }

    fn kill_npcs(&self) -> &[i32] {
        &KILL_NPCS
    }

    fn creature_death_npcs(&self) -> &[i32] {
        &FIRST_ROOM_MINIONS
    }

    /// A first-room minion's `Spawn` brings it back whatever killed it — a
    /// player, another NPC or an ownerless `DoT` — while the shaman lives.
    fn on_creature_death(&self, ctx: &mut QuestCtx, _killer: i32) {
        let instance = ctx.npc_instance();
        if instance == 0
            || labyrinth_of(ctx.instance_param(instance, INDEX).to_usize()).is_none()
            || ctx.instance_param(instance, FIRST_ROOM) == 0
            || ctx.instance_param(instance, SHAMAN) == i64::from(ctx.npc)
        {
            return;
        }
        let slot = ctx.npc_var_int(SLOT);
        if slot != 0 {
            let event = format!("{RESPAWN} {instance} {slot}");
            ctx.add_timer(&event, FIRST_ROOM_RESPAWN_MS, 0, 0);
        }
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if ctx.npc != 0
            && let Ok(index) = event.parse::<usize>()
            && index < TEMPLATE_IDS.len()
        {
            enter(ctx, index);
        }
        None
    }

    fn on_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.npc_id != TELEPORTER {
            return Some(format!("{}.htm", ctx.npc_id));
        }
        escape(ctx);
        None
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        Some(page_by(ctx.leads_party(), FIRST_PAGES))
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let instance = ctx.npc_instance();
        if instance == 0 {
            return;
        }
        let index = ctx.instance_param(instance, INDEX).to_usize();
        let npc = i64::from(ctx.npc);
        let lab = labyrinth_of(index);

        if let Some(lab) = lab {
            if ctx.instance_param(instance, FIRST_ROOM) != 0
                && ctx.instance_param(instance, SHAMAN) == npc
            {
                // No more minions come back.
                ctx.set_instance_param(instance, SHAMAN, 0);
                ctx.set_instance_param(instance, FIRST_ROOM, 0);
                weaken_boss(ctx, instance, lab.first_skill);
                return;
            }
            if ctx.npc_var_int(IN_SECOND_ROOM) != 0 {
                let left = ctx.instance_param(instance, SECOND_ROOM) - 1;
                ctx.set_instance_param(instance, SECOND_ROOM, left);
                if left == 0 {
                    weaken_boss(ctx, instance, lab.second_skill);
                }
                return;
            }
            if ctx.instance_param(instance, MINI_BOSS) == npc {
                ctx.set_instance_param(instance, MINI_BOSS, 0);
                weaken_boss(ctx, instance, lab.miniboss_skill);
                return;
            }
        }
        if ctx.instance_param(instance, BOSS_OID) == npc {
            ctx.set_instance_param(instance, BOSS_OID, 0);
            finish(ctx, instance);
        }
    }

    /// A first-room minion comes back to its point, while the shaman lives.
    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        let mut words = event.split(' ');
        if words.next() != Some(RESPAWN) {
            return;
        }
        let (Some(instance), Some(slot)) = (
            words.next().and_then(|w| w.parse::<i32>().ok()),
            words.next().and_then(|w| w.parse::<usize>().ok()),
        ) else {
            return;
        };
        if ctx.instance_template(instance) == 0 || ctx.instance_param(instance, FIRST_ROOM) == 0 {
            return;
        }
        let index = ctx.instance_param(instance, INDEX).to_usize();
        let Some(lab) = labyrinth_of(index) else {
            return;
        };
        if slot == 0 || slot > lab.first_spawns.len() {
            return;
        }
        if let Some(npc) = spawn_minion(ctx, instance, lab, slot - 1) {
            ctx.set_npc_var_int_of(npc, SLOT, slot.to_i32());
        }
    }
}

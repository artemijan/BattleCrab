//! `ai/areas/ImperialTomb/FourSepulchers` — the chat/kill/spawn hooks; the
//! run machinery lives in `crate::game_loop::activities::four_sepulchers`.

use crate::game_loop::activities::four_sepulchers as fs;
use crate::game_loop::items::ground_items::lock_npc_drop;
use crate::game_loop::npc::ai;
use crate::game_loop::npc::npc_id_of;
use crate::game_loop::npc::say::npc_say;
use crate::game_loop::quests::{QuestCtx, QuestScript, timers};
use crate::game_loop::skills::skill_by_id;
use crate::game_loop::space::position::maybe_position;
use crate::game_loop::space::position::region_cell_of;
use crate::game_loop::world::World;
use data::model::components::space::Position;
use data::model::components::stats::Vitals;

const NAME: &str = "FourSepulchers";
const ANNOUNCE: &str = "ANNOUNCE";
const NPC_SHOUT: i32 = 23;
/// `MANAGER_MESSAGES`: "You may now enter the Sepulcher." and "If you place
/// your hand on the stone statue in front of each sepulcher, you will be
/// able to enter."
const MANAGER_MESSAGES: [i32; 2] = [1_000_500, 1_000_501];

const ROOM_3_VICTIM: i32 = 18150;
const ROOM_3_CHEST_REWARDER: i32 = 18158;
const ROOM_4_CHARMS: [i32; 4] = [18196, 18197, 18198, 18199];
const ROOM_5_STATUE_GUARD: i32 = 18232;
const ROOM_6_REWARD_CHEST: i32 = 18256;
const BOSSES: [i32; 4] = [25346, 25342, 25339, 25349];

/// Petrification (4616) the statue guards wear until the timer lifts it.
const PETRIFY: i32 = 4616;

/// `CHARM_SKILLS` — the trap-zone skill each charm shuts off.
fn charm_skill(npc_id: i32) -> Option<i32> {
    Some(match npc_id {
        18196 => 4146,
        18197 => 4145,
        18198 => 4148,
        18199 => 4624,
        _ => return None,
    })
}

/// `CHARM_MSG`: the P. Atk., the defence and twice the poison device (Java
/// flags the fourth with a TODO; ported as shipped).
fn charm_msg(npc_id: i32) -> i32 {
    match npc_id {
        18196 => 1010480, // P. Atk reduction device destroyed
        18197 => 1010481, // defence reduction device destroyed
        _ => 1010479,     // poison device destroyed
    }
}

const VICTIM_MSG: [i32; 3] = [8058, 8059, 8060]; // Help me! / Don't miss! / Keep pushing!
const MONSTERS_HAVE_SPAWNED: i32 = 1000502;

const ALL_TALK: [i32; 31] = [
    fs::CONQUEROR_MANAGER,
    fs::EMPEROR_MANAGER,
    fs::GREAT_SAGES_MANAGER,
    fs::JUDGE_MANAGER,
    fs::MYSTERIOUS_CHEST,
    fs::KEY_CHEST,
    fs::TELEPORTER,
    31453,
    31454,
    31919,
    31920,
    31925,
    31926,
    31927,
    31928,
    31929,
    31930,
    31931,
    31932,
    31933,
    31934,
    31935,
    31936,
    31937,
    31938,
    31939,
    31940,
    31941,
    31942,
    31943,
    31944,
];

const KILL_NPCS: [i32; 10] = [
    18120,
    ROOM_3_CHEST_REWARDER,
    18177,
    18212, // chest rewarders
    ROOM_3_VICTIM,
    18196,
    18197,
    18198,
    18199,
    ROOM_6_REWARD_CHEST,
];

const SPAWN_NPCS: [i32; 11] = [
    ROOM_3_VICTIM,
    18196,
    18197,
    18198,
    18199,
    ROOM_5_STATUE_GUARD,
    ROOM_6_REWARD_CHEST,
    25346,
    25342,
    25339,
    25349,
];

/// Real milliseconds to the next `hh:55:00`, never this very minute
/// (`ENTRY_TIME`; `calendar.get(MINUTE) >= ENTRY_TIME` goes an hour on).
fn until_announce(now_ms: i64) -> u64 {
    let into_hour = now_ms.rem_euclid(3_600_000);
    let mut at = fs::ENTRY_MINUTE * 60_000;
    if into_hour / 60_000 >= fs::ENTRY_MINUTE {
        at += 3_600_000;
    }
    (at - into_hour) as u64
}

/// The constructor's `startQuestTimer("ANNOUNCE", …)`: at five to every hour
/// the four managers call people in.
pub(crate) fn start(world: &mut World) {
    let wait = until_announce(commons::util::now_millis());
    timers::add(world, NAME, ANNOUNCE, wait, 0, 0, false);
}

pub struct FourSepulchers;

impl QuestScript for FourSepulchers {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        NAME
    }
    fn html_dir(&self) -> &'static str {
        "ai/areas/ImperialTomb/FourSepulchers"
    }
    fn start_npcs(&self) -> &[i32] {
        &ALL_TALK
    }
    fn talk_npcs(&self) -> &[i32] {
        &ALL_TALK
    }
    fn kill_npcs(&self) -> &[i32] {
        // The bosses route through their own registration below (they are
        // raid bosses, so the kill notification arrives the same way).
        &KILL_NPCS
    }
    fn spawn_npcs(&self) -> &[i32] {
        &SPAWN_NPCS
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &ALL_TALK
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let npc_id = ctx.npc_id;
        if npc_id == fs::MYSTERIOUS_CHEST {
            if ctx.npc_script_value() == 0 {
                ctx.set_npc_script_value(1);
                ctx.delete_npc();
                let sep = fs::sepulcher_of(ctx.world, ctx.player);
                if sep > 0 {
                    fs::spawn_next_wave(ctx.world, sep);
                }
            }
            return None;
        }
        if npc_id == fs::KEY_CHEST {
            if ctx.npc_script_value() == 0 {
                ctx.set_npc_script_value(1);
                ctx.delete_npc();
                ctx.give_items(fs::CHAPEL_KEY, 1);
            }
            return None;
        }
        Some(format!("{npc_id}.html"))
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        // The bypasses are Java's `ENTER` and `OPEN_GATE` (R19: the port
        // listened for `Enter` and `OpenGate`, which no page sends).
        match event {
            "ENTER" => {
                // J, fixed: Java answers a quest that is not under way with
                // the event name itself, as a chat line.
                if !quest_started(ctx) {
                    return Some(ctx.no_quest_html());
                }
                let npc_id = ctx.npc_id;
                let npc = ctx.npc;
                let player = ctx.player;
                let now = commons::util::now_millis();
                match fs::try_enter(ctx.world, npc, player, now) {
                    // Java asks for "-FULL.htm" but the datapack ships ".html" —
                    // the working file wins over the typo.
                    fs::EnterOutcome::Full => Some(format!("{npc_id}-FULL.html")),
                    fs::EnterOutcome::SmallParty => Some(format!("{npc_id}-SP.html")),
                    fs::EnterOutcome::NotLeader => Some(format!("{npc_id}-NL.html")),
                    fs::EnterOutcome::NoQuest(name) => {
                        Some(with_member(ctx, &format!("{npc_id}-NS.html"), &name))
                    }
                    fs::EnterOutcome::NoPass(name) => {
                        Some(with_member(ctx, &format!("{npc_id}-SE.html"), &name))
                    }
                    fs::EnterOutcome::NotTime => Some(format!("{npc_id}-NE.html")),
                    fs::EnterOutcome::Overweight => None,
                    fs::EnterOutcome::Ok => Some(format!("{npc_id}-OK.html")),
                }
            }
            "OPEN_GATE" => {
                // `qs.isStarted() && npc.isScriptValue(0)`, else the no-quest
                // page.
                if !quest_started(ctx) || ctx.npc_script_value() != 0 {
                    return Some(ctx.no_quest_html());
                }
                if ctx.item_object_id(fs::CHAPEL_KEY).is_some() {
                    ctx.set_npc_script_value(1);
                    ctx.take_items(fs::CHAPEL_KEY, -1);
                    let sep = fs::sepulcher_of(ctx.world, ctx.player);
                    if sep > 0 {
                        fs::open_gate(ctx.world, sep);
                    }
                    let npc = ctx.npc;
                    npc_say(ctx.world, npc, MONSTERS_HAVE_SPAWNED);
                    None
                } else {
                    Some("Gatekeeper-no.html".into())
                }
            }
            _ => None,
        }
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let npc_id = ctx.npc_id;
        match npc_id {
            ROOM_3_VICTIM => {
                ctx.spawn_near_npc(ROOM_3_CHEST_REWARDER, false);
            }
            _ if ROOM_4_CHARMS.contains(&npc_id) => {
                if let Some(skill) = charm_skill(npc_id) {
                    let killer = ctx.player;
                    fs::disable_charm_zone(ctx.world, killer, skill);
                }
                let npc = ctx.npc;
                let msg = charm_msg(npc_id);
                npc_say(ctx.world, npc, msg);
            }
            ROOM_6_REWARD_CHEST => {
                drop_adena_reward(ctx);
            }
            _ => {
                // Chest rewarders: a key chest appears on the corpse.
                let pos = ctx
                    .world
                    .objects
                    .get_component::<Position>(&ctx.npc)
                    .copied();
                if let Some(p) = pos {
                    crate::game_loop::npc::spawn::spawn_npc_at(
                        ctx.world,
                        fs::KEY_CHEST,
                        p.x,
                        p.y,
                        p.z,
                        0,
                    );
                }
            }
        }
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        if event != ANNOUNCE {
            return;
        }
        for manager in [
            fs::CONQUEROR_MANAGER,
            fs::EMPEROR_MANAGER,
            fs::GREAT_SAGES_MANAGER,
            fs::JUDGE_MANAGER,
        ] {
            // `World.getNpc(managerId)`: the first of them.
            let Some(&oid) = ctx.world.npcs_with_id(manager).first() else {
                tracing::warn!("Four Sepulcher Manager with ID {manager} is missing!");
                continue;
            };
            for line in MANAGER_MESSAGES {
                ctx.npc_say_typed(oid, NPC_SHOUT, line);
            }
        }
        let wait = until_announce(commons::util::now_millis());
        ctx.add_timer(ANNOUNCE, wait, 0, 0);
    }

    fn on_spawn(&self, ctx: &mut QuestCtx) {
        let npc = ctx.npc;
        ctx.npc_set_random_walking(npc, false);
        match ctx.npc_id {
            ROOM_3_VICTIM => {
                // `disableCoreAI(true)`, `setRunning()`.
                ctx.npc_disable_core_ai(npc);
                ctx.npc_set_running(npc);
                ctx.world.scheduler.schedule(
                    ctx.world.tick + 10,
                    crate::game_loop::scheduler::ScheduledTask::FsVictimFlee { npc_oid: npc },
                );
            }
            ROOM_5_STATUE_GUARD => {
                // Petrified (Fake Petrification blocks its actions) for the
                // first five minutes, and stays where it comes to life. Java
                // has the untargetable and invulnerable lines commented out:
                // it can be struck while it stands still.
                ctx.npc_stay_put(npc);
                if let Some(skill) = skill_by_id(ctx.world, PETRIFY, 1) {
                    crate::game_loop::npc::cast::start_cast(ctx.world, npc, npc, &skill);
                }
                ctx.world.scheduler.schedule(
                    ctx.world.tick + 5 * 60 * 10,
                    crate::game_loop::scheduler::ScheduledTask::FsRemovePetrify { npc_oid: npc },
                );
            }
            _ => {}
        }
    }
}

/// The four hall bosses are raid bosses with their own kill routing — a thin
/// second script keyed on just them, so the fan-out stays one-per-npc.
pub struct FourSepulchersBosses;

impl QuestScript for FourSepulchersBosses {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "FourSepulchersBosses"
    }
    fn html_dir(&self) -> &'static str {
        "ai/areas/ImperialTomb/FourSepulchers"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn kill_npcs(&self) -> &[i32] {
        &BOSSES
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let (npc, player) = (ctx.npc, ctx.player);
        fs::on_boss_killed(ctx.world, npc, player);
    }
}

/// `ROOM_6_REWARD_CHEST` pays 300–1300 adena on the ground.
fn drop_adena_reward(ctx: &mut QuestCtx) {
    let Some(p) = ctx
        .world
        .objects
        .get_component::<Position>(&ctx.npc)
        .copied()
    else {
        return;
    };
    let count = 300 + ctx.roll(1001) as i64;
    let (npc, player) = (ctx.npc, ctx.player);
    let ground_oid = crate::game_loop::items::ground_items::spawn_ground_item(
        ctx.world,
        57,
        count,
        0,
        p.x,
        p.y,
        p.z,
        npc,
        crate::game_loop::items::ground_items::DropSource::Npc,
    );
    lock_npc_drop(ctx.world, ground_oid, npc, player);
}

/// `VICTIM_FLEE` — the room-3 victim scrambles about its spawn point crying
/// for help every three seconds; it runs only while within 600 of it.
pub(crate) fn handle_victim_flee(world: &mut crate::game_loop::world::World, npc_oid: i32) {
    let alive = world
        .objects
        .get_component::<Vitals>(&npc_oid)
        .is_some_and(|v| !v.dead);
    if !alive {
        return;
    }
    let Some(pos) = maybe_position(world, npc_oid) else {
        return;
    };
    let Some(home) = world
        .objects
        .get_component::<data::model::npc::Npc>(&npc_oid)
        .map(|n| n.spawn_loc)
    else {
        return;
    };
    // `getRandom(-400, 400)` about the spawn, at the victim's own height.
    let dx = world.roll(801) - 400;
    let dy = world.roll(801) - 400;
    let away = f64::from(pos.x - home.0).hypot(f64::from(pos.y - home.1));
    if away < 600.0 {
        ai::move_npc_to(world, npc_oid, home.0 + dx, home.1 + dy, pos.z);
    }
    let msg = VICTIM_MSG[world.roll(3) as usize];
    if let Some(npc_id) = npc_id_of(world, npc_oid) {
        let pkt = network::server_packets::npc_say(npc_oid, npc_id, msg);
        if let Some(region) = region_cell_of(world, npc_oid) {
            crate::game_loop::net::broadcast::broadcast_near_region(world, region, &pkt);
        }
    }
    world.scheduler.schedule(
        world.tick + 30,
        crate::game_loop::scheduler::ScheduledTask::FsVictimFlee { npc_oid },
    );
}

/// `REMOVE_PETRIFY` — five minutes up: the statue comes alive
/// (`stopSkillEffects(PETRIFY)`; the petrification would last six).
pub(crate) fn handle_remove_petrify(world: &mut crate::game_loop::world::World, npc_oid: i32) {
    crate::game_loop::skills::effects::handle_buff_expire(world, npc_oid, PETRIFY);
}

/// `qs.isStarted()` for Four Goblets.
fn quest_started(ctx: &QuestCtx) -> bool {
    ctx.world
        .objects
        .get_component::<data::model::components::social::Quests>(&ctx.player)
        .and_then(|q| q.0.get("Q00620_FourGoblets"))
        .is_some_and(|qs| qs.state == data::model::quest::state::STARTED)
}

/// Load a script html and fill Java's `%member%` placeholder.
fn with_member(ctx: &mut QuestCtx, file: &str, member: &str) -> String {
    ctx.get_htm(file).replace("%member%", member)
}

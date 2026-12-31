//! The shows of Fantasy Isle — port of `ai/areas/FantasyIsle/Parade.java`
//! and `TalentShow.java`: the parade, every hour, and the evening with
//! Leyla Mira and the circus.
//!
//! F257: the evening was reckoned as if an hour of the game were an hour of
//! ours, so it began at whatever time the server's start made of that. It
//! begins at 20:30.

// The rest of Java's `ai/areas/FantasyIsle/`.
pub(in crate::scripts) mod handys_block_checker;
pub(crate) mod krateis_cube;

use commons::unsigned::ToUnsigned;
use std::sync::LazyLock;

use crate::game_loop::net::broadcast::broadcast_from;
use crate::game_loop::quests::{QuestCtx, QuestScript, timers};
use crate::game_loop::world::World;
use data::model::game_time::ms_until;
use network::server_packets::play_music;

type Place = (i32, i32, i32, i32);

const NPC_SHOUT: i32 = 23;

const PARADE: &str = "Parade";
const HOUR_MS: u64 = 3_600_000;
const ROW_MS: u64 = 5000;
/// Seven minutes after the start whoever is left goes.
const PARADE_MS: u64 = 420_000;
const GOAL: &str = "goal";

/// Who walks, three abreast, row by row.
const ACTORS: [[i32; 3]; 60] = [
    [32379, 0, 32379],
    [32379, 0, 32379],
    [32379, 0, 32379],
    [0, 0, 0],
    [32380, 0, 32380],
    [32380, 32381, 32380],
    [32380, 0, 32380],
    [32380, 32381, 32380],
    [0, 0, 0],
    [32382, 32382, 32382],
    [32382, 32383, 32382],
    [32383, 32384, 32383],
    [32383, 32384, 32383],
    [0, 0, 0],
    [0, 32385, 0],
    [32385, 0, 32385],
    [0, 32385, 0],
    [0, 0, 0],
    [32412, 0, 32411],
    [0, 0, 0],
    [32421, 0, 32409],
    [32423, 0, 32422],
    [0, 0, 0],
    [32420, 32419, 32417],
    [32418, 0, 32416],
    [0, 0, 0],
    [32414, 0, 32414],
    [0, 32413, 0],
    [32414, 0, 32414],
    [0, 0, 0],
    [32393, 0, 32394],
    [0, 32430, 0],
    [32392, 0, 32391],
    [0, 0, 0],
    [0, 32404, 0],
    [32403, 0, 32401],
    [0, 0, 0],
    [0, 32408, 0],
    [32406, 0, 32407],
    [0, 32405, 0],
    [0, 0, 0],
    [32390, 32389, 32387],
    [32388, 0, 32386],
    [0, 0, 0],
    [0, 32400, 0],
    [32397, 32398, 32396],
    [0, 0, 0],
    [0, 32450, 0],
    [32448, 32449, 32447],
    [0, 0, 0],
    [32380, 0, 32380],
    [32380, 32381, 32380],
    [32380, 0, 32380],
    [32380, 32381, 32380],
    [0, 0, 0],
    [32379, 0, 32379],
    [32379, 0, 32379],
    [32379, 0, 32379],
    [0, 0, 0],
    [0, 32415, 0],
];

const LEGS: [[(Place, (i32, i32, i32)); 3]; 5] = [
    [
        ((-54_780, -56_810, -2015, 49_152), (-54_780, -57_965, -2015)),
        ((-54_860, -56_810, -2015, 49_152), (-54_860, -57_965, -2015)),
        ((-54_940, -56_810, -2015, 49_152), (-54_940, -57_965, -2015)),
    ],
    [
        ((-55_715, -58_900, -2015, 32_768), (-60_850, -58_900, -2015)),
        ((-55_715, -58_820, -2015, 32_768), (-60_850, -58_820, -2015)),
        ((-55_715, -58_740, -2015, 32_768), (-60_850, -58_740, -2015)),
    ],
    [
        ((-61_790, -57_965, -2015, 16_384), (-61_790, -53_890, -2116)),
        ((-61_710, -57_965, -2015, 16_384), (-61_710, -53_890, -2116)),
        ((-61_630, -57_965, -2015, 16_384), (-61_630, -53_890, -2116)),
    ],
    [
        ((-60_840, -52_990, -2108, 0), (-58_620, -52_990, -2015)),
        ((-60_840, -53_070, -2108, 0), (-58_620, -53_070, -2015)),
        ((-60_840, -53_150, -2108, 0), (-58_620, -53_150, -2015)),
    ],
    [
        ((-57_233, -53_554, -2015, 57_344), (-55_338, -55_435, -2015)),
        ((-57_290, -53_610, -2015, 57_344), (-55_395, -55_491, -2015)),
        ((-57_346, -53_667, -2015, 57_344), (-55_451, -55_547, -2015)),
    ],
];

static MARCHERS: LazyLock<Vec<i32>> = LazyLock::new(|| {
    let mut ids: Vec<i32> = ACTORS.into_iter().flatten().filter(|&id| id != 0).collect();
    ids.sort_unstable();
    ids.dedup();
    ids
});

/// `timeLeftMilli(8, 0, 0)` and `scheduleTimer()`.
pub(crate) fn start(world: &mut World) {
    let now = commons::util::now_millis();
    let parade = ms_until(now, 8 * 60);
    timers::add(world, PARADE, "START", parade, 0, 0, false);
    let evening = ms_until(now, 20 * 60 + 30);
    timers::add(world, TALENT_SHOW, "Start", evening, 0, 0, false);
}

pub struct Parade;

impl QuestScript for Parade {
    fn id(&self) -> i32 {
        -1
    }

    fn name(&self) -> &'static str {
        PARADE
    }

    fn html_dir(&self) -> &'static str {
        "ai/areas/FantasyIsle"
    }

    fn start_npcs(&self) -> &[i32] {
        &[]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[]
    }

    fn move_finished_npcs(&self) -> &[i32] {
        &MARCHERS
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        if event == "START" {
            ctx.add_timer("START", HOUR_MS, 0, 0);
            ctx.add_timer("ROW 0", 0, 0, 0);
            return;
        }
        let Some(row) = event
            .strip_prefix("ROW ")
            .and_then(|r| r.parse::<usize>().ok())
        else {
            return;
        };
        if row + 1 < ACTORS.len() {
            ctx.add_timer(&format!("ROW {}", row + 1), ROW_MS, 0, 0);
        }
        for (file, npc_id) in ACTORS[row].into_iter().enumerate() {
            if npc_id == 0 {
                continue;
            }
            for (leg, files) in LEGS.iter().enumerate() {
                let (from, to) = files[file];
                let left = PARADE_MS - row as u64 * ROW_MS;
                if let Some(actor) = ctx.add_spawn(npc_id, from, false, left, 0) {
                    ctx.set_npc_var_int_of(actor, GOAL, (leg * 3 + file) as i32);
                    ctx.npc_set_running(actor);
                    ctx.npc_move_to(actor, to);
                }
            }
        }
    }

    fn on_move_finished(&self, ctx: &mut QuestCtx) {
        let goal = ctx.npc_var_int(GOAL).to_usize();
        let to = LEGS[goal / 3][goal % 3].1;
        let Some((x, y, _, _)) = ctx.npc_location(ctx.npc) else {
            return;
        };
        if f64::from(x - to.0).hypot(f64::from(y - to.1)) < 100.0 {
            ctx.delete_npc();
        } else {
            ctx.npc_move_to(ctx.npc, to);
        }
    }
}

const TALENT_SHOW: &str = "TalentShow";
/// A day of the game.
const EVERY_MS: u64 = 4 * HOUR_MS;

const MC: i32 = 32433;
const LEYLA_MIRA: i32 = 32431;
const DANCER: i32 = 32432;
const VOLUNTEERS: [i32; 3] = [32439, 32440, 32441];
/// The five at the end, and where they stand.
const FINALE: [(i32, Place); 5] = [
    (32424, (-56_672, -56_406, -2000, 32_768)),
    (32425, (-56_648, -56_368, -2000, 32_768)),
    (32426, (-56_608, -56_338, -2000, 32_768)),
    (32427, (-56_652, -56_307, -2000, 32_768)),
    (32428, (-56_672, -56_272, -2000, 32_768)),
];
const DANCERS: [Place; 6] = [
    (-56_552, -56_245, -2008, 36_863),
    (-56_546, -56_426, -2008, 28_672),
    (-56_570, -56_473, -2008, 28_672),
    (-56_594, -56_516, -2008, 28_672),
    (-56_580, -56_203, -2008, 36_863),
    (-56_606, -56_157, -2008, 36_863),
];
/// The circus: who, where, and when the dance begins; each has its round.
const CIRCUS: [(i32, (i32, i32), u64); 9] = [
    (32442, (-56_495, -56_375), 3000),
    (32442, (-56_491, -56_289), 3000),
    (32443, (-56_502, -56_246), 3000),
    (32443, (-56_496, -56_429), 3000),
    (32444, (-56_505, -56_334), 3500),
    (32445, (-56_545, -56_427), 4000),
    (32445, (-56_552, -56_248), 4000),
    (32446, (-56_493, -56_473), 3000),
    (32446, (-56_504, -56_201), 3000),
];
/// Each round: where to, and how long until the next step. The fifth goes on
/// from its second step.
const WALKS: [&[(i32, i32, u64)]; 9] = [
    &[
        (-56_546, -56_384, 1200),
        (-56_597, -56_384, 1200),
        (-56_596, -56_428, 1200),
        (-56_593, -56_474, 1000),
        (-56_542, -56_474, 1000),
        (-56_493, -56_473, 2000),
        (-56_495, -56_425, 4000),
    ],
    &[
        (-56_550, -56_291, 1200),
        (-56_601, -56_293, 1200),
        (-56_603, -56_247, 1200),
        (-56_605, -56_203, 1000),
        (-56_553, -56_202, 1100),
        (-56_504, -56_200, 2000),
        (-56_503, -56_243, 4000),
    ],
    &[
        (-56_500, -56_290, 1200),
        (-56_551, -56_313, 1200),
        (-56_601, -56_293, 1200),
        (-56_651, -56_294, 1200),
        (-56_653, -56_250, 1200),
        (-56_654, -56_204, 1200),
        (-56_605, -56_203, 1200),
        (-56_554, -56_202, 1200),
        (-56_503, -56_200, 1200),
        (-56_502, -56_244, 900),
    ],
    &[
        (-56_495, -56_381, 1200),
        (-56_548, -56_383, 1200),
        (-56_597, -56_383, 1200),
        (-56_643, -56_385, 1200),
        (-56_639, -56_436, 1200),
        (-56_639, -56_473, 1200),
        (-56_589, -56_473, 1200),
        (-56_541, -56_473, 1200),
        (-56_496, -56_473, 1200),
        (-56_496, -56_429, 900),
    ],
    &[
        (-56_549, -56_335, 1000),
        (-56_599, -56_337, 2000),
        (-56_649, -56_341, 26000),
        (-56_600, -56_341, 1000),
        (-56_553, -56_341, 1000),
        (-56_508, -56_331, 8000),
    ],
    &[
        (-56_595, -56_428, 1000),
        (-56_596, -56_383, 1000),
        (-56_648, -56_384, 1000),
        (-56_645, -56_429, 1000),
        (-56_644, -56_475, 1000),
        (-56_595, -56_473, 1000),
        (-56_542, -56_473, 1000),
        (-56_492, -56_472, 1200),
        (-56_495, -56_426, 2000),
        (-56_540, -56_426, 3000),
    ],
    &[
        (-56_603, -56_249, 1000),
        (-56_601, -56_294, 1000),
        (-56_651, -56_295, 1000),
        (-56_653, -56_248, 1000),
        (-56_605, -56_203, 1000),
        (-56_554, -56_202, 1000),
        (-56_504, -56_201, 1000),
        (-56_502, -56_247, 1200),
        (-56_549, -56_248, 2000),
        (-56_549, -56_248, 3000),
    ],
    &[
        (-56_493, -56_426, 1000),
        (-56_497, -56_381, 1200),
        (-56_544, -56_381, 1200),
        (-56_596, -56_383, 1200),
        (-56_594, -56_428, 900),
        (-56_645, -56_429, 1200),
        (-56_647, -56_384, 1200),
        (-56_649, -56_362, 9200),
        (-56_654, -56_429, 1200),
        (-56_644, -56_474, 900),
        (-56_593, -56_473, 1100),
        (-56_543, -56_472, 1200),
        (-56_491, -56_471, 1200),
    ],
    &[
        (-56_505, -56_246, 1000),
        (-56_504, -56_291, 1200),
        (-56_550, -56_291, 1200),
        (-56_600, -56_292, 1200),
        (-56_603, -56_248, 900),
        (-56_653, -56_249, 1200),
        (-56_651, -56_294, 1200),
        (-56_650, -56_316, 9200),
        (-56_660, -56_250, 1200),
        (-56_656, -56_205, 900),
        (-56_606, -56_204, 1100),
        (-56_554, -56_203, 1200),
        (-56_506, -56_203, 1200),
    ],
];
const STAGE_Z: i32 = -2008;
const WINGS: (i32, i32, i32) = (-56_698, -56_430, -2008);
const ASIDE: (i32, i32, i32) = (-56_511, -56_647, -2008);
const BACK_STAGE: (i32, i32, i32) = (-56_483, -56_665, -2034);
const MIDDLE: (i32, i32, i32) = (-56_702, -56_340, -2008);
const EDGE: (i32, i32, i32) = (-56_730, -56_340, -2008);

const LADIES_AND_GENTLEMEN: i32 = 1_800_105;
const PERFORMING_HER_LATEST_HIT: i32 = 1_800_087;
const THANK_YOU_LEYLA: i32 = 1_800_088;
const A_VERY_TALENTED_GROUP: i32 = 1_800_092;
const SOMETHING_MORE_EXCITING: i32 = 1_800_097;
const WE_LOVE_YOU_ALL: i32 = 1_800_104;
/// What the master of ceremonies only says: at which cue, what, and the next
/// cue with its time.
const TALKS: [(&str, i32, &str, u64); 18] = [
    ("1", 1_800_082, "2", 1000),
    ("2", 1_800_083, "3", 6000),
    ("3", 1_800_084, "4", 4000),
    ("4", 1_800_085, "5", 5000),
    ("5", 1_800_086, "6", 3000),
    // F257: Java has this line and never says it.
    ("7b", 1_800_089, "8", 5000),
    ("8", 1_800_090, "9", 5000),
    ("9", 1_800_091, "10", 5000),
    ("12", 1_800_093, "13", 5000),
    ("13", 1_800_094, "14", 5000),
    ("15", 1_800_095, "16", 5000),
    ("16", 1_800_096, "17", 5000),
    ("18", 1_800_098, "19", 5000),
    ("19", 1_800_099, "20", 5000),
    ("21", 1_800_100, "22", 5000),
    ("22", 1_800_101, "23", 400),
    ("25", 1_800_102, "26", 5000),
    ("26", 1_800_103, "27", 5400),
];

pub struct TalentShow;

impl QuestScript for TalentShow {
    fn id(&self) -> i32 {
        -1
    }

    fn name(&self) -> &'static str {
        TALENT_SHOW
    }

    fn html_dir(&self) -> &'static str {
        "ai/areas/FantasyIsle"
    }

    fn start_npcs(&self) -> &[i32] {
        &[]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        let npc = ctx.npc;
        if event == "Start" {
            ctx.add_timer("Start", EVERY_MS, 0, 0);
            let (x, y, z) = WINGS;
            if let Some(mc) = ctx.add_spawn(MC, (x, y, z, 32_768), false, 0, 0) {
                ctx.npc_say_typed(mc, NPC_SHOUT, LADIES_AND_GENTLEMEN);
                ctx.add_timer("1", 30_000, mc, 0);
            }
            return;
        }
        if ctx.npc_location(npc).is_none() {
            return;
        }
        if let Some(&(_, line, next, wait)) = TALKS.iter().find(|t| t.0 == event) {
            ctx.npc_say_typed(npc, NPC_SHOUT, line);
            ctx.add_timer(next, wait, npc, 0);
            return;
        }
        if let Some((round, step)) = event.strip_prefix("DANCE ").and_then(|e| {
            let (round, step) = e.split_once(' ')?;
            Some((round.parse::<usize>().ok()?, step.parse::<usize>().ok()?))
        }) {
            let (x, y, wait) = WALKS[round][step];
            ctx.npc_move_to(npc, (x, y, STAGE_Z));
            let again = usize::from(round == 4);
            let next = if step + 1 < WALKS[round].len() {
                step + 1
            } else {
                again
            };
            ctx.add_timer(&format!("DANCE {round} {next}"), wait, npc, 0);
            return;
        }
        match event {
            "BOW" | "BOW AGAIN" => ctx.npc_social_action(npc, 1),
            "6" => {
                ctx.npc_say_typed(npc, NPC_SHOUT, PERFORMING_HER_LATEST_HIT);
                ctx.npc_move_to(npc, ASIDE);
                broadcast_from(ctx.world, npc, &play_music("NS22_F"));
                let leyla = (LEYLA_MIRA, (-56_344, -56_328, -2008, 32_768));
                for (id, at) in [leyla].into_iter().chain(DANCERS.map(|at| (DANCER, at))) {
                    if let Some(oid) = ctx.add_spawn(id, at, false, 224_000, 0) {
                        if id == LEYLA_MIRA {
                            ctx.npc_move_to(oid, (-56_657, -56_338, -2008));
                        }
                        ctx.add_repeating_timer("BOW", 6000, oid, 0);
                        ctx.add_timer("7", 215_000, oid, 0);
                    }
                }
                ctx.add_timer("7", 215_000, npc, 0);
            }
            "7" if ctx.npc_id == MC => {
                ctx.npc_say_typed(npc, NPC_SHOUT, THANK_YOU_LEYLA);
                ctx.npc_move_to(npc, WINGS);
                ctx.add_timer("7b", 7000, npc, 0);
            }
            "7" => {
                ctx.cancel_timer("BOW", npc, 0);
                ctx.npc_move_to(npc, (-56_594, -56_064, -2008));
            }
            "10" => {
                ctx.npc_move_to(npc, BACK_STAGE);
                broadcast_from(ctx.world, npc, &play_music("TP05_F"));
                for (round, (id, (x, y), wait)) in CIRCUS.into_iter().enumerate() {
                    let at = (x, y, STAGE_Z, 32_768);
                    if let Some(oid) = ctx.add_spawn(id, at, false, 101_000, 0) {
                        ctx.add_timer(&format!("DANCE {round} 0"), wait, oid, 0);
                        ctx.add_timer("11", 100_000, oid, 0);
                    }
                }
                ctx.add_timer("11", 100_000, npc, 0);
            }
            "11" if ctx.npc_id == MC => {
                ctx.npc_say_typed(npc, NPC_SHOUT, A_VERY_TALENTED_GROUP);
                ctx.npc_move_to(npc, WINGS);
                ctx.add_timer("12", 5000, npc, 0);
            }
            "11" => ctx.npc_move_to(npc, (-56_343, -56_330, -2008)),
            "14" => volunteer(ctx, 0, (-56_700, -56_385), 49_000, ("15", 7000)),
            "17" => {
                ctx.npc_say_typed(npc, NPC_SHOUT, SOMETHING_MORE_EXCITING);
                volunteer(ctx, 1, (-56_700, -56_340), 32_000, ("18", 9000));
            }
            "20" => volunteer(ctx, 2, (-56_703, -56_296), 13_000, ("21", 8000)),
            "23" => {
                ctx.npc_move_to(npc, MIDDLE);
                ctx.add_timer("24", 2800, npc, 0);
                for (id, at) in FINALE {
                    if let Some(oid) = ctx.add_spawn(id, at, false, 20_900, 0) {
                        ctx.add_timer("BOW", 5500, oid, 0);
                        ctx.add_timer("BOW AGAIN", 12_500, oid, 0);
                        ctx.add_timer("28", 19_700, oid, 0);
                    }
                }
            }
            "24" => {
                ctx.npc_move_to(npc, EDGE);
                ctx.add_timer("25", 1800, npc, 0);
            }
            "27" => {
                ctx.npc_move_to(npc, MIDDLE);
                ctx.add_timer("29", 1800, npc, 0);
            }
            "28" => {
                // `autoChat(npc, MESSAGES[23], NPC_GENERAL)`: `broadcastPacket`.
                ctx.npc_say_known_of(npc, WE_LOVE_YOU_ALL);
                ctx.npc_social_action(npc, 1);
            }
            "29" => {
                ctx.npc_move_to(npc, EDGE);
                ctx.add_timer("END", 4100, npc, 0);
            }
            "END" => ctx.delete_npc(),
            _ => {}
        }
    }
}

/// Somebody from the audience who wishes to perform, and what comes after.
fn volunteer(ctx: &mut QuestCtx, who: usize, (x, y): (i32, i32), stays: u64, next: (&str, u64)) {
    let at = (x, y, STAGE_Z, 32_768);
    if let Some(oid) = ctx.add_spawn(VOLUNTEERS[who], at, false, stays, 0) {
        ctx.add_timer("BOW", 2000, oid, 0);
    }
    ctx.add_timer(next.0, next.1, ctx.npc, 0);
}

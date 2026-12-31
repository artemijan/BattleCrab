//! The Atelia Fortress — port of
//! `ai/areas/AteliaFortress/AteliaManager/AteliaManager.java`: its four
//! strongholds, which the Aden Vanguard and the Blackbird Clan hold for half
//! an hour once the infuser there has fallen; what the deaths of Hummel, Geork
//! and Burnstein do to the soldiers of their floors; the spies, the alerts,
//! and the doors behind the Trial Guardian Captain.
//!
//! F257: the third stronghold was looked for a little below where its infuser
//! stands, and was never taken. Raiders never spoke, for nobody told the
//! script of the blows they took. Geork's return restored the third floor as
//! well as his own. A stronghold taken again in time had everybody twice.

use crate::game_loop::npc::doors::set_door_by_id;
use crate::game_loop::quests::{QuestCtx, QuestScript};
use commons::unsigned::ToUnsigned;

type Place = (i32, i32, i32, i32);

const FLAG: i32 = 19594;
const INFUSERS: [i32; 2] = [23537, 23538];
const HALF_AN_HOUR_MS: u64 = 1_800_000;

struct Stronghold {
    infuser: i32,
    /// At what height the infuser stands.
    z: i32,
    people: &'static [(i32, Place)],
    flags: [Place; 2],
}

const STRONGHOLDS: [Stronghold; 4] = [
    // Barton and Glenkinchie
    Stronghold {
        infuser: 23537,
        z: -2904,
        people: &[
            (34059, (-45_675, 59_130, -2904, 54_353)),
            (34063, (-45_579, 59_169, -2904, 55_286)),
        ],
        flags: [
            (-45_690, 58_901, -2864, 36_407),
            (-45_419, 59_066, -2864, 54_421),
        ],
    },
    // Hayuk and Hurak
    Stronghold {
        infuser: 23537,
        z: -2032,
        people: &[
            (34060, (-41_879, 50_389, -2032, 55_286)),
            (34064, (-41_766, 50_416, -2032, 54_353)),
        ],
        flags: [
            (-41_962, 50_182, -1988, 36_407),
            (-41_631, 50_246, -2001, 54_421),
        ],
    },
    // Elise, Laffian, Julia and Mion
    Stronghold {
        infuser: 23538,
        z: -1416,
        people: &[
            (34061, (-44_715, 40_358, -1416, 29_326)),
            (34065, (-44_574, 40_318, -1416, 28_937)),
            (34074, (-44_603, 40_202, -1416, 32_350)),
            (34076, (-44_525, 40_430, -1416, 22_568)),
        ],
        flags: [
            (-44_778, 40_556, -1384, 22_322),
            (-44_860, 40_254, -1376, 23_239),
        ],
    },
    // Eliyah, Sherry, Saylem and Nika
    Stronghold {
        infuser: 23538,
        z: -1552,
        people: &[
            (34062, (-58_480, 44_000, -1552, 25_300)),
            (34066, (-58_395, 43_905, -1552, 28_798)),
            (34075, (-58_327, 43_957, -1552, 25_179)),
            (34077, (-58_450, 43_843, -1552, 32_767)),
        ],
        flags: [
            (-58_449, 44_207, -1512, 20_327),
            (-58_693, 43_986, -1520, 17_904),
        ],
    },
];
const PEOPLE: [i32; 12] = [
    34059, 34063, 34060, 34064, 34061, 34065, 34074, 34076, 34062, 34066, 34075, 34077,
];
/// Who gives out the teleport device of their stronghold, and which.
const DEVICES: [(&str, i32, &str); 4] = [
    ("give_tp_st_1", 46146, "34059-2.htm"),
    ("give_tp_st_2", 46147, "34060-2.htm"),
    ("give_tp_st_3", 46148, "34061-2.htm"),
    ("give_tp_st_4", 46149, "34062-2.htm"),
];

/// The soldiers of the fortress, floor by floor.
const SOLDIERS: [i32; 8] = [23505, 23506, 23507, 23508, 23509, 23510, 23511, 23512];
/// Those who may poison whoever strikes them.
const POISONERS: [i32; 4] = [23506, 23508, 23511, 23512];
const POISONOUS_ATELIA: i32 = 23653;
const LINES: [i32; 4] = [1_802_952, 1_802_953, 1_802_954, 1_802_955];
const ON_ALERT: [i32; 4] = [23595, 23596, 23597, 23598];

const HUMMEL: i32 = 23588;
const GEORK: i32 = 23586;
const BURNSTEIN: i32 = 23587;
/// Each commander, the heights of their floor, and what their death does.
const COMMANDERS: [(i32, std::ops::RangeInclusive<i32>, (i32, i32)); 3] = [
    (HUMMEL, -3246..=-2760, (16526, 1)),
    (GEORK, -2759..=-2020, (16542, 2)),
    (BURNSTEIN, -2019..=-1300, (16542, 3)),
];

const DEVIANNE: i32 = 34089;
const DEVIANNES_PLACE: Place = (-50_063, 49_439, -1760, 40_362);
const THREE_HOURS_MS: u64 = 10_800_000;

const SPY: i32 = 23589;
const SPIES: [(i32, i32, i32); 18] = [
    (-41_659, 44_081, -1448),
    (-50_091, 48_822, -1760),
    (-49_263, 50_204, -2400),
    (-48_556, 45_595, -1768),
    (-44_548, 58_729, -2928),
    (-44_636, 45_261, -1528),
    (-45_055, 44_769, -1544),
    (-45_729, 41_010, -1512),
    (-46_178, 49_001, -2400),
    (-46_466, 56_947, -3184),
    (-46_619, 43_794, -1560),
    (-46_814, 50_187, -2376),
    (-47_309, 55_932, -3184),
    (-47_470, 52_576, -2392),
    (-47_503, 58_967, -3192),
    (-47_815, 51_378, -2400),
    (-48_077, 55_335, -3160),
    (-43_866, 47_379, -2048),
];

const TRIAL_GUARDIAN_CAPTAIN: i32 = 23539;
const DOORS: [i32; 2] = [18_190_002, 18_190_004];
const HOUR_MS: u64 = 3_600_000;

const KILLED: [i32; 14] = [
    23505,
    23506,
    23507,
    23508,
    23509,
    23510,
    23511,
    23512,
    HUMMEL,
    GEORK,
    BURNSTEIN,
    TRIAL_GUARDIAN_CAPTAIN,
    INFUSERS[0],
    INFUSERS[1],
];

pub struct AteliaManager;

impl QuestScript for AteliaManager {
    fn id(&self) -> i32 {
        -1
    }

    fn name(&self) -> &'static str {
        "AteliaManager"
    }

    fn html_dir(&self) -> &'static str {
        "ai/areas/AteliaFortress/AteliaManager"
    }

    fn start_npcs(&self) -> &[i32] {
        &PEOPLE
    }

    fn talk_npcs(&self) -> &[i32] {
        &PEOPLE
    }

    fn first_talk_npcs(&self) -> &[i32] {
        &PEOPLE
    }

    fn kill_npcs(&self) -> &[i32] {
        &KILLED
    }

    fn attack_npcs(&self) -> &[i32] {
        &SOLDIERS
    }

    fn spawn_npcs(&self) -> &[i32] {
        &[HUMMEL, GEORK, BURNSTEIN]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        Some(format!("{}-1.htm", ctx.npc_id))
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if let Some(&(_, device, has_it)) = DEVICES.iter().find(|d| d.0 == event) {
            if ctx.quest_items_count(device) > 0 {
                return Some(has_it.to_string());
            }
            ctx.give_items(device, 1);
            ctx.play_sound("ItemSound.quest_itemget");
            return None;
        }
        match event {
            "34059-1.htm" | "34060-1.htm" | "34061-1.htm" | "34062-1.htm" | "34063-1.htm"
            | "34063-2.htm" | "34064-1.htm" | "34064-2.htm" | "34065-1.htm" | "34065-2.htm"
            | "34066-1.htm" | "34066-2.htm" | "34074-1.htm" | "34074-2.htm" | "34074-3.htm"
            | "34075-1.htm" | "34075-2.htm" | "34075-3.htm" | "34076-1.htm" | "34077-1.htm" => {
                Some(event.to_string())
            }
            _ => None,
        }
    }

    fn on_spawn(&self, ctx: &mut QuestCtx) {
        let Some((_, floor, (blow, _))) = COMMANDERS.into_iter().find(|c| c.0 == ctx.npc_id) else {
            return;
        };
        for soldier in soldiers(ctx, floor) {
            ctx.stop_skill_effects(soldier, blow);
        }
        if ctx.npc_id == BURNSTEIN {
            clear_spies(ctx);
            for (x, y, z) in SPIES {
                ctx.add_spawn(SPY, (x, y, z, 0), false, 0, 0);
            }
        }
    }

    fn on_attack(&self, ctx: &mut QuestCtx) {
        let chance = ctx.roll(1000);
        if POISONERS.contains(&ctx.npc_id) {
            if chance <= 20 {
                let level = 2 + ctx.roll(3);
                ctx.npc_do_cast(ctx.npc, ctx.player, (POISONOUS_ATELIA, level));
            }
        } else if chance <= 90 {
            // J, fixed: Java shouts at `chance > 90` (nine blows in ten) and
            // `ATELIA_MSG[getRandom(1)]`, the first line only; one in eleven,
            // any of the four.
            let line = *ctx.pick(&LINES);
            let npc = ctx.npc;
            ctx.npc_say_known_of(npc, line);
        }
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let id = ctx.npc_id;
        if INFUSERS.contains(&id) {
            take_stronghold(ctx);
        } else if id == TRIAL_GUARDIAN_CAPTAIN {
            ctx.world.atelia_captains_killed += 1;
            if ctx.world.atelia_captains_killed == 2 {
                for door in DOORS {
                    set_door_by_id(ctx.world, door, true);
                }
                ctx.add_timer("DOOR_CLOSE", HOUR_MS, 0, 0);
            }
        } else if let Some((_, floor, blow)) = COMMANDERS.into_iter().find(|c| c.0 == id) {
            for soldier in soldiers(ctx, floor) {
                ctx.npc_do_cast(soldier, soldier, blow);
            }
            if id == BURNSTEIN {
                clear_spies(ctx);
                // The datapack has Devianne standing there all the time.
                if ctx.world.npcs_with_id(DEVIANNE).is_empty() {
                    ctx.add_spawn(DEVIANNE, DEVIANNES_PLACE, false, THREE_HOURS_MS, 0);
                }
            }
        } else if ctx.roll(100) <= 6 {
            raise_alert(ctx);
        }
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, _event: &str) {
        ctx.world.atelia_captains_killed = 0;
        for door in DOORS {
            set_door_by_id(ctx.world, door, false);
        }
    }
}

/// The soldiers of one floor.
fn soldiers(ctx: &QuestCtx, floor: std::ops::RangeInclusive<i32>) -> Vec<i32> {
    SOLDIERS
        .iter()
        .flat_map(|&id| ctx.world.npcs_with_id(id))
        .copied()
        .filter(|&oid| {
            let at = ctx.npc_location(oid);
            at.is_some_and(|p| floor.contains(&p.2)) && !ctx.is_oid_dead(oid)
        })
        .collect()
}

fn clear_spies(ctx: &mut QuestCtx) {
    for spy in ctx.world.npcs_with_id(SPY).to_vec() {
        ctx.delete_npc_of(spy);
    }
}

fn take_stronghold(ctx: &mut QuestCtx) {
    let Some((_, _, z)) = ctx.npc_spawn_point(ctx.npc) else {
        return;
    };
    let id = ctx.npc_id;
    let ours = STRONGHOLDS.iter().filter(|s| s.infuser == id);
    let Some(stronghold) = ours.min_by_key(|s| (s.z - z).abs()) else {
        return;
    };
    if !ctx.world.npcs_with_id(stronghold.people[0].0).is_empty() {
        return;
    }
    let flags = stronghold.flags.map(|at| (FLAG, at));
    for (npc, at) in stronghold.people.iter().copied().chain(flags) {
        ctx.add_spawn(npc, at, false, HALF_AN_HOUR_MS, 0);
    }
}

/// Three or four of those on alert, upon the one who did it. Java leaves them
/// there for good; here they go off alert after half an hour.
fn raise_alert(ctx: &mut QuestCtx) {
    let Some((x, y, z, heading)) = ctx.npc_location(ctx.npc) else {
        return;
    };
    let target = ctx.killing_playable();
    let count = 3 + ctx.roll(2).to_usize();
    for id in ON_ALERT.into_iter().take(count) {
        let at = (x + 10, y + 10, z + 20, heading);
        if let Some(oid) = ctx.add_spawn(id, at, false, HALF_AN_HOUR_MS, 0) {
            ctx.set_npc_title(oid, "On Alert Stage 1".to_string());
            ctx.npc_broadcast_info(oid);
            ctx.npc_add_damage_hate(oid, target, 0.0, 999.0);
            ctx.seed_npc_attack(oid, target);
        }
    }
}

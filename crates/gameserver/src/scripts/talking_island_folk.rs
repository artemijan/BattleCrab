//! The people of Talking Island — port of the small scripts of
//! `dist/game/data/scripts/ai/areas/TalkingIsland/`: who calls out to the
//! passers-by, who strolls about the village, the couples walking its roads
//! (`Walkers/`), the drill, the soldiers at their dummies and the guards of
//! the Ruins of Ye Sagira. Then Milia, the Apprentice with the Kukuri, the
//! giants' minions below the museum and Hadel, whose pages have buttons.
//! A few shouters from elsewhere share the table: El and Plenos of the
//! Keucereus base, the guards of the Ruins of Agony and Despair, the Windmill
//! Hill commando and the Mystic Tavern employees (`TavernEmployee`).
//!
//! F254: Heymond's lines were said by Banette. Rinne took the parasol out,
//! and put it away, every 83 minutes. The guards of the Ruins of Ye Sagira
//! were set on a monster by a blow of its own that they are proof against.

use std::sync::LazyLock;

use crate::game_loop::combat::{combatant, has_attack_stance};
use crate::game_loop::helpers::is_dead;
use crate::game_loop::net::broadcast::broadcast_from;
use crate::game_loop::npc::npc_template;
use crate::game_loop::npc::say::npc_say_within;
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::model::npc::Talkable;
use crate::network::server_packets::npc_say_typed;

const NPC_GENERAL: i32 = 22;

struct Folk {
    npc: i32,
    lines: &'static [i32],
    /// How often the die falls on no line at all, by its sides.
    silent: i32,
    /// Seconds from line to line, and how many more there may be.
    every: (i32, i32),
    /// Only those within 1000 hear it.
    near: bool,
    /// Every player who knows of it hears it (`broadcastPacket`), not only
    /// those within 1250.
    known: bool,
    /// The gesture that goes with a line.
    gesture: i32,
    /// Further gestures, each with its period in milliseconds.
    gestures: &'static [(u64, i32)],
    /// Strolls about its place.
    strolls: bool,
    /// Makes no gestures of its own accord.
    still: bool,
}

/// Every ten to fourteen seconds, for all around.
const CALLS: Folk = Folk {
    npc: 0,
    lines: &[],
    silent: 0,
    every: (10, 5),
    near: false,
    known: false,
    gesture: 0,
    gestures: &[],
    strolls: false,
    still: false,
};
/// As regularly as the clock, for those nearby.
const CLOCKWORK: Folk = Folk {
    every: (10, 0),
    near: true,
    ..CALLS
};

/// `TavernEmployee`: `broadcastPacket(new NpcSay(…))`, to every known player.
const TAVERN: Folk = Folk {
    known: true,
    lines: &[
        1_803_227, 1_803_228, 1_803_229, 1_803_230, 1_803_231, 1_803_232, 1_803_233, 1_803_234,
        1_803_235, 1_803_236, 1_803_256, 1_803_257, 1_803_258, 1_803_259,
    ],
    ..CALLS
};

const FOLK: [Folk; 48] = [
    // Banette
    Folk {
        npc: 33114,
        lines: &[1_032_343, 1_032_344, 1_032_345],
        silent: 1,
        ..CALLS
    },
    // Heymond
    Folk {
        npc: 33026,
        lines: &[1_032_319, 1_032_320, 1_032_321],
        silent: 1,
        ..CALLS
    },
    // Devno
    Folk {
        npc: 33241,
        lines: &[1_032_333, 1_032_334, 1_032_335],
        silent: 1,
        strolls: true,
        ..CALLS
    },
    // Eleve
    Folk {
        npc: 33246,
        lines: &[1_032_338, 1_032_339],
        silent: 1,
        strolls: true,
        ..CALLS
    },
    // Karonf
    Folk {
        npc: 33242,
        lines: &[1_032_336, 1_032_337],
        silent: 1,
        strolls: true,
        ..CALLS
    },
    // Marsha
    Folk {
        npc: 33109,
        lines: &[1_032_313, 1_032_314],
        silent: 1,
        strolls: true,
        ..CALLS
    },
    // Morgan
    Folk {
        npc: 33121,
        lines: &[1_032_331, 1_032_332],
        silent: 1,
        strolls: true,
        ..CALLS
    },
    // Rubentis
    Folk {
        npc: 33120,
        lines: &[1_032_329, 1_032_330],
        silent: 1,
        strolls: true,
        ..CALLS
    },
    // Hera
    Folk {
        npc: 33208,
        lines: &[1_811_285, 1_811_286],
        ..CALLS
    },
    // Ruks
    Folk {
        npc: 33207,
        lines: &[1_811_289, 1_811_290],
        ..CALLS
    },
    Folk {
        npc: BOY,
        lines: &[1_811_253],
        ..CALLS
    },
    Folk {
        npc: GIRL,
        lines: &[1_811_254],
        ..CALLS
    },
    Folk {
        npc: RINNE,
        lines: &[1_811_250],
        ..CALLS
    },
    Folk {
        npc: ALLADA,
        lines: &[1_811_251],
        ..CALLS
    },
    Folk {
        npc: MEI,
        lines: &[1_811_255],
        ..CALLS
    },
    Folk {
        npc: ROTINA,
        lines: &[1_811_256],
        ..CALLS
    },
    Folk {
        npc: SOROS,
        lines: &[1_811_287],
        ..CALLS
    },
    Folk {
        npc: REMONS,
        lines: &[1_811_307],
        ..CALLS
    },
    // Bink
    Folk {
        npc: 33223,
        lines: &[1_811_243],
        ..CLOCKWORK
    },
    // Gagabu
    Folk {
        npc: 33284,
        lines: &[1_811_248, 1_811_249],
        every: (8, 0),
        ..CLOCKWORK
    },
    // Galad
    Folk {
        npc: 33572,
        lines: &[1_811_304],
        every: (8, 0),
        gesture: 3,
        ..CLOCKWORK
    },
    // Guard Soldier
    Folk {
        npc: 33286,
        lines: &[1_811_260],
        every: (12, 0),
        gesture: 3,
        gestures: &[(15_000, 2)],
        ..CLOCKWORK
    },
    // Luderic
    Folk {
        npc: 33575,
        lines: &[1_811_305, 1_811_306],
        every: (7, 0),
        gestures: &[(3000, 1)],
        ..CLOCKWORK
    },
    // Lumi
    Folk {
        npc: 33025,
        lines: &[1_032_340, 1_032_341, 1_032_342],
        every: (8, 0),
        ..CLOCKWORK
    },
    // Mahram
    Folk {
        npc: 33271,
        lines: &[1_811_245],
        ..CLOCKWORK
    },
    // Mai
    Folk {
        npc: 33238,
        lines: &[1_811_252],
        every: (15, 0),
        ..CLOCKWORK
    },
    // Marin Smith
    Folk {
        npc: 33285,
        lines: &[1_811_247],
        every: (6, 0),
        ..CLOCKWORK
    },
    // Sebion
    Folk {
        npc: 32978,
        lines: &[1_811_293],
        ..CLOCKWORK
    },
    // Shannon
    Folk {
        npc: 32974,
        lines: &[1_811_292],
        every: (12, 0),
        ..CLOCKWORK
    },
    // Theodore
    Folk {
        npc: 32975,
        lines: &[1_811_294],
        every: (12, 0),
        ..CLOCKWORK
    },
    // Holly
    Folk {
        npc: 33219,
        lines: &[1_811_259],
        gestures: &[(2000, 6)],
        still: true,
        ..CLOCKWORK
    },
    // Sodian
    Folk {
        npc: 33229,
        lines: &[1_032_317, 1_032_318],
        every: (8, 0),
        ..CLOCKWORK
    },
    // Stiller
    Folk {
        npc: 33125,
        lines: &[1_032_346, 1_032_347],
        ..CLOCKWORK
    },
    // Toma Junior
    Folk {
        npc: 33571,
        lines: &[1_811_303],
        every: (9, 0),
        gesture: 3,
        gestures: &[(15_000, 6)],
        ..CLOCKWORK
    },
    Folk {
        npc: ORIS,
        lines: &[1_811_244],
        gestures: &[(6500, 6)],
        still: true,
        ..CLOCKWORK
    },
    // Elsewhere: El and Plenos of the Keucereus base
    Folk {
        npc: 32556,
        lines: &[1_802_461],
        ..CLOCKWORK
    },
    Folk {
        npc: 32563,
        lines: &[1_802_462],
        ..CLOCKWORK
    },
    // The guards of the Ruins of Agony and of Despair
    Folk {
        npc: 33427,
        lines: &[1_811_164],
        ..CALLS
    },
    Folk {
        npc: 33432,
        lines: &[1_811_166],
        ..CALLS
    },
    // The commando of the Windmill Hill
    Folk {
        npc: 33422,
        lines: &[1_811_163],
        ..CALLS
    },
    // The employees of the Mystic Tavern
    Folk {
        npc: 34202,
        every: (17, 0),
        ..TAVERN
    },
    Folk {
        npc: 34203,
        lines: &[1_803_222],
        every: (180, 0),
        ..TAVERN
    },
    Folk {
        npc: 34204,
        every: (16, 0),
        ..TAVERN
    },
    Folk {
        npc: 34205,
        lines: &[1_803_226, 1_803_224, 1_803_225],
        every: (180, 0),
        ..TAVERN
    },
    Folk {
        npc: 34206,
        every: (15, 0),
        ..TAVERN
    },
    Folk {
        npc: 34207,
        every: (18, 0),
        ..TAVERN
    },
    // Lailly, who owns it: `broadcastPacket(new NpcSay(…))`, every known
    // player.
    Folk {
        npc: 34181,
        lines: &[1_803_274],
        every: (180, 0),
        known: true,
        ..CALLS
    },
    // Theorn of Hellbound: first 3 s after his spawn, then every
    // `(60 + getRandom(10)) * 3000` ms (`say_wait`).
    Folk {
        npc: THEORN,
        lines: &[1_802_459],
        every: (180, 28),
        ..CALLS
    },
];

const THEORN: i32 = 33897;

/// Milliseconds to a folk's next line: Theorn's in Java's 3 s steps, the
/// others' by the table.
fn say_wait(ctx: &mut QuestCtx, folk: &Folk) -> u64 {
    if folk.npc == THEORN {
        return (60 + ctx.roll(10)) as u64 * 3000;
    }
    (folk.every.0 + ctx.roll(folk.every.1.max(1))) as u64 * 1000
}

const BOY: i32 = 33224;
const GIRL: i32 = 33217;
const ORIS: i32 = 33116;
const HANDERMONKEY: i32 = 33203;
const DRILL_SERGEANT: i32 = 33007;
const DRILL_GUARD: i32 = 33018;
const TRAINING_SOLDIER: i32 = 33201;
const TRAINING_DUMMY: i32 = 33023;
const TRAINING_GOLEM: i32 = 27532;
const YE_SAGIRA_GUARDS: [i32; 2] = [19152, 19153];

const RINNE: i32 = 33234;
const ALLADA: i32 = 33220;
const MEI: i32 = 33280;
const ROTINA: i32 = 33027;
const SOROS: i32 = 33218;
const REMONS: i32 = 33570;

/// A parasol.
const PARASOL: i32 = 15304;
const RINNES_PARASOL: i32 = 15302;
const PARASOL_OUT: &str = "parasol";
const RUNS: &str = "runs";
const TAVERN_EMPLOYEES: std::ops::RangeInclusive<i32> = 34202..=34207;

/// Who walks with whom: leader, companion, at which angle behind, what the
/// companion holds, how far above the leader it is put down.
const COUPLES: [(i32, i32, f64, i32, i32); 3] = [
    (RINNE, ALLADA, 115.0, PARASOL, 0),
    (MEI, ROTINA, 115.0, PARASOL, 20),
    (SOROS, REMONS, 240.0, 0, 20),
];
const MIN_DISTANCE: f64 = 70.0;
const MAX_DISTANCE: f64 = 200.0;

static IDS: LazyLock<Vec<i32>> = LazyLock::new(|| {
    let mut ids: Vec<i32> = FOLK.iter().map(|f| f.npc).collect();
    ids.extend([
        HANDERMONKEY,
        DRILL_SERGEANT,
        TRAINING_SOLDIER,
        TRAINING_GOLEM,
    ]);
    ids.extend(YE_SAGIRA_GUARDS);
    ids
});

/// `npc.broadcastSay(NPC_GENERAL, line, 1000)`.
fn say_nearby(ctx: &QuestCtx, line: i32) {
    npc_say_within(ctx.world, ctx.npc, line, 1000.0);
}

/// `LocationUtil.getRandomLocation(npc.getSpawn(), min, max)`.
fn stroll(ctx: &mut QuestCtx, min: i32, max: i32) {
    let npc = ctx.npc;
    let Some((x, y, z)) = ctx.npc_spawn_point(npc) else {
        return;
    };
    let radius = || f64::from(min + ctx.roll(max - min + 1));
    let (rx, ry) = (radius(), radius());
    let angle = f64::from(ctx.roll(360)).to_radians();
    let to = (
        x + (rx * angle.cos()) as i32,
        y + (ry * angle.sin()) as i32,
        z,
    );
    ctx.npc_move_to(npc, to);
}

/// `WalkerAI.followNpc`: to its place behind the leader, at a run when it has
/// fallen back.
fn keep_up(ctx: &mut QuestCtx, leader: i32, angle: f64) {
    let npc = ctx.npc;
    let Some(&leader) = ctx.npcs_near(leader, i32::from(i16::MAX)).first() else {
        return;
    };
    let (Some((x, y, z, _)), Some((lx, ly, lz, heading))) =
        (ctx.npc_location(npc), ctx.npc_location(leader))
    else {
        return;
    };
    let apart = f64::from((x - lx).pow(2) + (y - ly).pow(2) + (z - lz).pow(2)).sqrt();
    let runs = ctx.npc_var_int(RUNS) == 1;
    if apart >= MAX_DISTANCE && !runs {
        ctx.npc_set_running(npc);
        ctx.set_npc_var_int(RUNS, 1);
    } else if apart <= MIN_DISTANCE * 1.5 && runs {
        ctx.npc_set_walking(npc);
        ctx.set_npc_var_int(RUNS, 0);
    }
    let width = |oid| combatant(ctx.world, oid).map_or(0.0, |c| c.collision_radius);
    let radius = width(npc) + width(leader) + MIN_DISTANCE;
    let course = std::f64::consts::PI
        + (f64::from(heading) * 360.0 / 65536.0).to_radians()
        + angle.to_radians();
    let to = (
        lx + (course.cos() * radius) as i32,
        ly + (course.sin() * radius) as i32,
        lz,
    );
    ctx.npc_move_to(npc, to);
}

pub struct TalkingIslandFolk;

impl QuestScript for TalkingIslandFolk {
    fn id(&self) -> i32 {
        -1
    }

    fn name(&self) -> &'static str {
        "TalkingIslandFolk"
    }

    fn html_dir(&self) -> &'static str {
        "ai/areas/TalkingIsland"
    }

    fn start_npcs(&self) -> &[i32] {
        &[]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[]
    }

    fn spawn_npcs(&self) -> &[i32] {
        &IDS
    }

    fn move_finished_npcs(&self) -> &[i32] {
        &[BOY, GIRL]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_spawn(&self, ctx: &mut QuestCtx) {
        let npc = ctx.npc;
        let id = ctx.npc_id;
        if let Some(folk) = FOLK.iter().find(|f| f.npc == id) {
            let wait = if id == THEORN {
                3000
            } else {
                say_wait(ctx, folk)
            };
            ctx.add_timer("SAY", wait, npc, 0);
            for &(period, action) in folk.gestures {
                ctx.add_repeating_timer(&format!("GESTURE {action}"), period, npc, 0);
            }
            if folk.strolls {
                let wait = 10 + ctx.roll(5);
                ctx.add_timer("STROLL", wait as u64 * 1000, npc, 0);
            }
            if folk.still {
                ctx.npc_no_random_animation(npc);
            }
            if TAVERN_EMPLOYEES.contains(&id) {
                // `npc.setTalkable(false)`.
                ctx.world.objects.add_components(&npc, Talkable(false));
            }
        }
        if COUPLES.iter().any(|c| c.0 == id) {
            ctx.add_timer("COMPANION", 100, npc, 0);
        }
        if let Some(&(leader, _, angle, held, _)) = COUPLES.iter().find(|c| c.1 == id) {
            if held != 0 {
                ctx.npc_set_rhand(npc, held);
            }
            keep_up(ctx, leader, angle);
            ctx.add_repeating_timer("KEEP_UP", 1000, npc, 0);
        }
        match id {
            BOY | GIRL => {
                ctx.npc_set_running(npc);
                ctx.add_timer("RUN_ABOUT", 100, npc, 0);
                let wait = 15 + ctx.roll(5);
                ctx.add_timer("PARASOL", wait as u64 * 1000, npc, 0);
            }
            RINNE => {
                let wait = 5 + ctx.roll(5);
                ctx.add_timer("PARASOL", wait as u64 * 1000, npc, 0);
            }
            HANDERMONKEY => {
                ctx.npc_set_running(npc);
                ctx.add_repeating_timer("MONKEY", 5000, npc, 0);
            }
            DRILL_SERGEANT => {
                ctx.npc_no_random_animation(npc);
                ctx.add_repeating_timer("DRILL", 10_000, npc, 0);
            }
            TRAINING_SOLDIER => {
                ctx.npc_no_random_animation(npc);
                ctx.add_timer("TRAIN", 5000, npc, 0);
            }
            TRAINING_GOLEM => ctx.npc_set_immobilized(npc, true),
            _ if YE_SAGIRA_GUARDS.contains(&id) => {
                ctx.npc_set_invul(npc, true);
                ctx.add_timer("GUARD", 5000, npc, 0);
            }
            _ => {}
        }
    }

    /// The children are never tired.
    fn on_move_finished(&self, ctx: &mut QuestCtx) {
        stroll(ctx, 200, 600);
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        let npc = ctx.npc;
        let id = ctx.npc_id;
        if ctx.npc_location(npc).is_none() || ctx.is_oid_dead(npc) {
            return;
        }
        if let Some(action) = event.strip_prefix("GESTURE ") {
            ctx.npc_social_action(npc, action.parse().unwrap_or(0));
            if event == "GESTURE 6" && id == ORIS {
                ctx.add_timer("GESTURE 7", 2500, npc, 0);
            }
            return;
        }
        match event {
            "SAY" => {
                let Some(folk) = FOLK.iter().find(|f| f.npc == id) else {
                    return;
                };
                let roll = ctx.roll(folk.lines.len() as i32 + folk.silent);
                if folk.gesture != 0 {
                    ctx.npc_social_action(npc, folk.gesture);
                }
                if let Some(&line) = folk.lines.get(roll as usize) {
                    if folk.near {
                        say_nearby(ctx, line);
                    } else if folk.known {
                        let pkt = npc_say_typed(npc, id, NPC_GENERAL, line);
                        broadcast_from(ctx.world, npc, &pkt);
                    } else {
                        ctx.npc_say(line);
                    }
                }
                let wait = say_wait(ctx, folk);
                ctx.add_timer("SAY", wait, npc, 0);
            }
            "STROLL" => {
                if ctx.roll(2) == 0 {
                    stroll(ctx, 0, 500);
                }
                let wait = 10 + ctx.roll(5);
                ctx.add_timer("STROLL", wait as u64 * 1000, npc, 0);
            }
            "RUN_ABOUT" => stroll(ctx, 200, 600),
            "PARASOL" => {
                let out = ctx.npc_var_int(PARASOL_OUT) == 1;
                let (parasol, base) = if id == RINNE {
                    (RINNES_PARASOL, 5)
                } else {
                    (PARASOL, 15)
                };
                ctx.npc_set_rhand(npc, if out { 0 } else { parasol });
                ctx.set_npc_var_int(PARASOL_OUT, i32::from(!out));
                let wait = base + ctx.roll(5);
                ctx.add_timer("PARASOL", wait as u64 * 1000, npc, 0);
            }
            "COMPANION" => {
                let Some(&(_, companion, _, _, above)) = COUPLES.iter().find(|c| c.0 == id) else {
                    return;
                };
                if let Some((x, y, z, _)) = ctx.npc_location(npc) {
                    ctx.add_spawn(companion, (x + 10, y + 10, z + above, 0), false, 0, 0);
                }
            }
            "KEEP_UP" => {
                if let Some(&(leader, _, angle, ..)) = COUPLES.iter().find(|c| c.1 == id) {
                    keep_up(ctx, leader, angle);
                }
            }
            "MONKEY" => {
                if ctx.roll(100) >= 70 {
                    return ctx.npc_social_action(npc, 9);
                }
                let (dx, dy) = (ctx.roll(201) - 100, ctx.roll(201) - 100);
                if let Some((x, y, _)) = ctx.npc_spawn_point(npc)
                    && let Some((.., z, _)) = ctx.npc_location(npc)
                {
                    ctx.npc_move_to(npc, (x + dx, y + dy, z));
                }
            }
            "DRILL" => {
                let action = [9, 10, 11, 1][ctx.roll(4) as usize];
                ctx.npc_social_action(npc, action);
                for guard in ctx.npcs_near(DRILL_GUARD, 500) {
                    let late = 500 + ctx.roll(1001) as u64;
                    ctx.add_timer(&format!("GESTURE {action}"), late, guard, 0);
                }
            }
            "TRAIN" => {
                if !has_attack_stance(ctx.world, npc)
                    && let Some(&dummy) = ctx.npcs_near(TRAINING_DUMMY, 150).first()
                {
                    ctx.npc_attack_desire(npc, dummy);
                }
                ctx.add_timer("TRAIN", 10_000, npc, 0);
            }
            "GUARD" => {
                // One monster in sight by lot; a dead or busy one spares the
                // rest this round.
                if !has_attack_stance(ctx.world, npc) {
                    let monsters: Vec<i32> = ctx
                        .visible_npcs(npc, Some(1000))
                        .into_iter()
                        .filter(|&oid| npc_template(ctx.world, oid).is_some_and(|t| t.is_monster()))
                        .collect();
                    if !monsters.is_empty() {
                        let one = monsters[ctx.roll(monsters.len() as i32) as usize];
                        if !is_dead(ctx.world, one) && !has_attack_stance(ctx.world, one) {
                            ctx.npc_attack_desire(npc, one);
                        }
                    }
                }
                ctx.add_timer("GUARD", 10_000, npc, 0);
            }
            _ => {}
        }
    }
}

const MILIA: i32 = 30006;
const GLUDIO_AIRSHIP: (i32, i32, i32) = (-149_406, 255_247, -80);
const SPEAK_WITH_ME: i32 = 1_811_308;

pub struct Milia;

impl QuestScript for Milia {
    fn id(&self) -> i32 {
        -1
    }

    fn name(&self) -> &'static str {
        "Milia"
    }

    fn html_dir(&self) -> &'static str {
        "ai/areas/TalkingIsland"
    }

    fn start_npcs(&self) -> &[i32] {
        &[MILIA]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[MILIA]
    }

    fn spawn_npcs(&self) -> &[i32] {
        &[MILIA]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_spawn(&self, ctx: &mut QuestCtx) {
        ctx.add_repeating_timer("SAY", 10_000, ctx.npc, 0);
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, _event: &str) {
        say_nearby(ctx, SPEAK_WITH_ME);
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if event == "gludioAirship" {
            let (x, y, z) = GLUDIO_AIRSHIP;
            ctx.teleport_to(x, y, z);
        }
        None
    }
}

const APPRENTICE: i32 = 33124;
const KUKURI: (i32, i32) = (9204, 1);
const TRY_RIDING_A_KUKURI: i32 = 17_178_345;
const YOU_CANT_RIDE_A_KUKURI_NOW: i32 = 1_811_297;

pub struct Apprentice;

impl QuestScript for Apprentice {
    fn id(&self) -> i32 {
        -1
    }

    fn name(&self) -> &'static str {
        "Apprentice"
    }

    fn html_dir(&self) -> &'static str {
        "ai/areas/TalkingIsland/Apprentice"
    }

    fn start_npcs(&self) -> &[i32] {
        &[APPRENTICE]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[APPRENTICE]
    }

    fn first_talk_npcs(&self) -> &[i32] {
        &[APPRENTICE]
    }

    fn spawn_npcs(&self) -> &[i32] {
        &[APPRENTICE]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        Some("33124.html".to_string())
    }

    fn on_spawn(&self, ctx: &mut QuestCtx) {
        ctx.add_repeating_timer("SAY", 12_000, ctx.npc, 0);
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, _event: &str) {
        say_nearby(ctx, TRY_RIDING_A_KUKURI);
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if event == "rideKukuru" {
            if ctx.is_transformed() {
                ctx.npc_say(YOU_CANT_RIDE_A_KUKURI_NOW);
            } else {
                ctx.apply_skill_effects(KUKURI.0, KUKURI.1, ctx.npc, ctx.player);
            }
        }
        None
    }
}

const LAKSIAN: i32 = 33486;
const BELOA: i32 = 33487;
/// All but Cellphine have their pages here.
const GIANT_SOLDIERS: [i32; 9] = [
    LAKSIAN, BELOA, 33484, 33483, 33485, 33482, 33480, 33481, 33477,
];
const NEAR_PANTHEON: (i32, i32, i32) = (-114_371, 260_183, -1192);
/// What Laksian and Beloa tell each other, over and over, and the wait after
/// each line.
const LAKSIAN_SAYS: [(i32, u64); 4] = [
    (11_021_701, 2000),
    (11_021_703, 15_000),
    (11_021_705, 1500),
    (11_021_707, 15_000),
];
const BELOA_SAYS: [(i32, u64); 4] = [
    (11_021_702, 1500),
    (11_021_704, 15_000),
    (11_021_706, 2000),
    (11_021_708, 15_000),
];

pub struct GiantSoldiers;

impl QuestScript for GiantSoldiers {
    fn id(&self) -> i32 {
        -1
    }

    fn name(&self) -> &'static str {
        "GiantSoldiers"
    }

    fn html_dir(&self) -> &'static str {
        "ai/areas/TalkingIsland/GiantSoldiers"
    }

    fn start_npcs(&self) -> &[i32] {
        &GIANT_SOLDIERS
    }

    fn talk_npcs(&self) -> &[i32] {
        &[]
    }

    fn first_talk_npcs(&self) -> &[i32] {
        &GIANT_SOLDIERS[..8]
    }

    fn spawn_npcs(&self) -> &[i32] {
        &[LAKSIAN, BELOA]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        Some(format!("{}.html", ctx.npc_id))
    }

    fn on_spawn(&self, ctx: &mut QuestCtx) {
        let first = if ctx.npc_id == LAKSIAN { 1500 } else { 2500 };
        ctx.add_timer("0", first, ctx.npc, 0);
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        let says = if ctx.npc_id == LAKSIAN {
            LAKSIAN_SAYS
        } else {
            BELOA_SAYS
        };
        let at = event.parse::<usize>().unwrap_or(0) % says.len();
        let (line, wait) = says[at];
        say_nearby(ctx, line);
        ctx.add_timer(&((at + 1) % says.len()).to_string(), wait, ctx.npc, 0);
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        match event {
            "33485-1.html" => Some(event.to_string()),
            "TELEPORT_OUT" => {
                let (x, y, z) = NEAR_PANTHEON;
                ctx.teleport_to(x, y, z);
                None
            }
            _ => None,
        }
    }
}

const HADEL: i32 = 33344;
const GIANTS: (i32, i32, i32) = (-114_562, 227_307, -2864);
const HARNAK: (i32, i32, i32) = (-114_700, 147_909, -7720);

pub struct Hadel;

impl QuestScript for Hadel {
    fn id(&self) -> i32 {
        -1
    }

    fn name(&self) -> &'static str {
        "Hadel"
    }

    fn html_dir(&self) -> &'static str {
        "ai/areas/TalkingIsland/Hadel"
    }

    fn start_npcs(&self) -> &[i32] {
        &[HADEL]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[HADEL]
    }

    fn first_talk_npcs(&self) -> &[i32] {
        &[HADEL]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        Some("33344.html".to_string())
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        let (x, y, z) = match event {
            "33344.html" | "33344-01.html" => return Some(event.to_string()),
            "teleportToGiants" => GIANTS,
            "teleportToHarnak"
                if ctx.is_in_category("SIXTH_CLASS_GROUP") && ctx.player_level() >= 85 =>
            {
                HARNAK
            }
            "teleportToHarnak" => return Some("33344-noClass.html".to_string()),
            _ => return None,
        };
        ctx.teleport_to(x, y, z);
        None
    }
}

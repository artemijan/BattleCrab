//! Earth Wyrm Trasken and Daichir at his door — port of
//! `dist/game/data/scripts/ai/bosses/Trasken/`, a grand boss of the open world.
//! The raid cuts down his tentacles, then the Teredors, then his tail, and then
//! he comes himself. At 40 and at 30% he faints, and whoever stands by him is
//! swallowed: if they destroy his heart in nine minutes, he dies.
//!
//! F231. Java's fight could not be finished: nobody was ever taken to the
//! heart, and whoever got there was moved out at once (the two places were
//! swapped); a Trasken killed by plain blows left the fight on for ever, with
//! no day for his return. Everyone who came in brought all his monsters
//! again, and set the fight back to its start. The kills were counted over all
//! the fights of a server's run, so the second one stuck at the tentacles. The
//! end of a fight took away the cave's own people too, with the device that
//! leads out. A raid that left, or died and returned to town, kept the cave
//! shut until a restart. The heart took one player, whatever the raid's size.
//!
//! That the sleeping wyrm swallows those within [`SWALLOW_RANGE`] is the
//! port's own: Java names the hall, the limit and the message, not the way in.

use crate::game_loop::grand_boss;
use crate::game_loop::helpers::{instance_of, is_dead, send_to_player};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::game_loop::space::zones::players_in_zone;
use crate::geo::distance::within_3d;
use crate::model::components::combat::Casting;
use crate::network::{enter_world, server_packets as sp};
use crate::world::World;

pub const TRASKEN: i32 = 29197;
const DAICHIR: i32 = 30537;
const TELEPORT_DEVICE: i32 = 33513;
const TAIL: i32 = 29200;
const TIE: i32 = 29205;
const BIG_TIE: i32 = 29199;
const VICTIM_1: i32 = 29201;
const VICTIM_2: i32 = 29202;
const VICTIM_3: i32 = 29203;
const LARVA_1: i32 = 29204;
const LARVA_2: i32 = 29207;
const LARVA_3: i32 = 29208;
const GLAND: i32 = 29206;
const TEREDOR: i32 = 19160;
const HEART: i32 = 19081;
const POISON_CLOUD: i32 = 18998;

/// Everything the fight brings: what its end takes away.
const BROOD: [i32; 14] = [
    TRASKEN,
    TAIL,
    TIE,
    BIG_TIE,
    VICTIM_1,
    VICTIM_2,
    VICTIM_3,
    LARVA_1,
    LARVA_2,
    LARVA_3,
    GLAND,
    TEREDOR,
    HEART,
    POISON_CLOUD,
];

/// `Trasken_Zone`.
pub const LAIR: i32 = 12108;
/// `Heart_Trasken_Zone`.
const HEART_HALL: i32 = 12109;
const EMITTERS: [i32; 4] = [22_120_840, 22_120_842, 22_120_844, 22_120_846];
const DOOR: i32 = 22_120_001;

const ENTRANCE: (i32, i32, i32) = (75_445, -182_112, -9880);
const EXIT: (i32, i32, i32) = (87_679, -141_982, -1341);
const CENTER: (i32, i32, i32) = (81_208, -182_095, -9895);
const BY_THE_HEART: (i32, i32, i32) = (88_110, -173_795, -15_980);
const HEART_SPAWN: (i32, i32, i32, i32) = (88_292, -173_758, -15_965, 0);
const TAIL_PLACES: [(i32, i32, i32); 4] = [
    (80_966, -183_780, -9896),
    (82_949, -181_947, -9899),
    (81_688, -181_059, -9895),
    CENTER,
];
const TRASKEN_PLACES: [(i32, i32, i32); 5] = [
    (82_564, -180_742, -9896),
    (82_379, -183_532, -9896),
    (79_602, -183_321, -9896),
    (79_698, -180_859, -9896),
    CENTER,
];

const ROOT: (i32, i32) = (14332, 1);
const CHAIN: (i32, i32) = (14333, 1);
/// A tentacle's reach, the cast range of both.
const TIE_RANGE: f64 = 600.0;
const POISON_PUDDLE: (i32, i32) = (14334, 1);
const HIDE: (i32, i32) = (14336, 1);
/// His blows, each with its chance; the first three are only shown, as in the
/// data.
const BLOWS: [((i32, i32), i32); 4] = [
    ((14337, 1), 50),
    ((14338, 1), 40),
    ((14339, 1), 25),
    ((14340, 1), 15),
];
const AGONY: (i32, i32) = (14341, 1);
const TAIL_RISE: (i32, i32) = (14342, 1);
const TAIL_HIDE: (i32, i32) = (14343, 1);
/// 45 s of it.
const FAINTED: (i32, i32) = (14504, 1);
const RISE: (i32, i32) = (14505, 1);

/// 1620005.
const YOU_WERE_INGESTED_BY_THE_EARTH_WYRM: i32 = 1_620_005;
/// 1620011.
const HEART_OF_EARTH_WYRM_HAS_BEEN_DESTROYED: i32 = 1_620_011;
/// 1620013.
const YOU_VE_EXCEEDED_THE_MAXIMUM_NUMBER_OF_PERSONNEL: i32 = 1_620_013;
/// 1620093.
const THE_EARTH_WYRM_HAS_LOST_CONSCIOUSNESS: i32 = 1_620_093;
/// 1811302.
const REMAINING_TIME: i32 = 1_811_302;
/// `Movie.SC_EARTHWORM_ENDING`.
const ENDING: i32 = 49;

/// `grandboss_data`'s statuses of the bosses with four; he does not wait.
const FIGHTING: i32 = 2;

const TIES_TO_KILL: i32 = 27;
const TEREDORS_TO_KILL: i32 = 18;
/// He measures 500 himself.
const SWALLOW_RANGE: f64 = 700.0;
const FAINT_SECONDS: i32 = 45;
const HEART_SECONDS: u64 = 540;
/// How long the cave may stand empty.
const EMPTY_SECONDS: u64 = 900;
const WATCH_SECONDS: u64 = 10;

const WATCH_TIMER: &str = "WATCH";
const MOVE: &str = "spawn_rnd";
const EMERGE: &str = "EMERGE";
const FAINT: &str = "FAINT";
const SWALLOW: &str = "SWALLOW";
const HEART_TIME: &str = "HEART_TIME";
const FINISH: &str = "finish";
const RESPAWN: &str = "RESPAWN";

const SECONDS_LEFT: &str = "SECONDS_LEFT";

const TIE_SPAWN: [(i32, i32, i32, i32); 22] = [
    (79_075, -180_963, -9897, 4527),
    (81_047, -182_282, -9897, 33_582),
    (79_942, -179_851, -9897, 40_574),
    (81_931, -180_069, -9897, 2849),
    (80_864, -184_281, -9897, 46_457),
    (81_233, -179_842, -9897, 28_503),
    (78_735, -183_107, -9897, 34_160),
    (80_139, -180_923, -9897, 34_232),
    (81_758, -181_902, -9897, 29_365),
    (81_851, -180_719, -9897, 11_837),
    (79_181, -182_178, -9897, 65_110),
    (83_296, -182_275, -9897, 4710),
    (83_966, -181_084, -9897, 18_435),
    (83_181, -181_023, -9897, 63_036),
    (82_263, -182_977, -9897, 36_550),
    (80_950, -182_856, -9897, 27_788),
    (79_966, -182_812, -9897, 26_489),
    (82_237, -184_076, -9897, 45_551),
    (80_868, -181_154, -9897, 13_967),
    (80_209, -184_234, -9897, 27_683),
    (83_150, -183_279, -9897, 62_418),
    (79_795, -182_271, -9897, 5870),
];
const BIG_TIE_SPAWN: [(i32, i32, i32, i32); 19] = [
    (83_235, -182_070, -9897, 31_663),
    (83_913, -183_256, -9897, 4038),
    (82_853, -180_868, -9897, 32_158),
    (78_730, -182_917, -9897, 35_257),
    (82_175, -180_300, -9897, 39_388),
    (79_981, -181_057, -9897, 14_008),
    (79_019, -181_882, -9897, 6394),
    (79_846, -182_025, -9897, 28_780),
    (81_224, -184_186, -9897, 4064),
    (80_725, -181_051, -9897, 34_486),
    (79_838, -184_216, -9897, 45_196),
    (82_073, -181_956, -9897, 27_212),
    (81_920, -180_981, -9897, 47_056),
    (80_820, -183_285, -9897, 31_129),
    (81_788, -183_047, -9897, 18_980),
    (78_860, -179_717, -9897, 53_788),
    (81_105, -180_268, -9897, 23_643),
    (83_222, -184_038, -9897, 13_689),
    (82_093, -184_188, -9897, 61_993),
];
const LARVA_SPAWN_1: [(i32, i32, i32, i32); 8] = [
    (81_869, -181_917, -9897, 59_394),
    (82_831, -182_837, -9897, 19_463),
    (79_771, -184_114, -9897, 15_764),
    (79_887, -180_114, -9897, 17_733),
    (80_987, -181_006, -9897, 12_119),
    (79_065, -182_890, -9897, 63_705),
    (78_883, -183_839, -9897, 5843),
    (80_014, -182_944, -9897, 6195),
];
const LARVA_SPAWN_2: [(i32, i32, i32, i32); 8] = [
    (81_869, -181_917, -9897, 20_701),
    (82_831, -182_837, -9897, 6257),
    (79_771, -184_114, -9897, 28_729),
    (79_887, -180_114, -9897, 26_087),
    (80_987, -181_006, -9897, 59_020),
    (79_065, -182_890, -9897, 44_820),
    (78_883, -183_839, -9897, 23_282),
    (80_014, -182_944, -9897, 9306),
];
/// The Teredors, and later the third kind of larvae.
const SWARM_SPAWN: [(i32, i32, i32, i32); 29] = [
    (79_785, -181_954, -9897, 65_516),
    (81_727, -184_036, -9897, 63_858),
    (81_909, -181_006, -9897, 12_875),
    (79_264, -180_704, -9897, 53_464),
    (80_769, -183_944, -9897, 31_310),
    (79_886, -183_771, -9897, 53_311),
    (78_706, -183_267, -9897, 862),
    (81_947, -182_190, -9897, 43_213),
    (83_103, -181_089, -9897, 30_877),
    (81_847, -179_971, -9897, 40_880),
    (81_908, -183_298, -9897, 6597),
    (79_227, -181_739, -9897, 63_462),
    (79_918, -183_288, -9897, 31_839),
    (80_720, -181_130, -9897, 9352),
    (80_166, -179_956, -9897, 28_989),
    (81_156, -179_891, -9897, 9000),
    (80_874, -182_796, -9897, 51_715),
    (80_205, -180_998, -9897, 1193),
    (77_961, -182_792, -9897, 16_867),
    (83_190, -184_199, -9897, 57_438),
    (82_764, -182_099, -9897, 36_113),
    (78_890, -179_873, -9897, 50_574),
    (77_805, -180_767, -9897, 20_522),
    (82_806, -180_142, -9897, 46_858),
    (82_152, -184_742, -9897, 26_490),
    (82_732, -183_220, -9897, 60_425),
    (77_975, -181_902, -9897, 23_116),
    (81_255, -182_176, -9897, 53_943),
    (78_796, -184_218, -9897, 40_593),
];
/// The victims' lines have z 0 in Java; this is the floor by the heart.
const VICTIM_SPAWN_1: [(i32, i32, i32, i32); 3] = [
    (87_891, -173_888, -15_980, 14_559),
    (87_777, -172_808, -15_980, 54_130),
    (88_896, -174_206, -15_980, 4641),
];
const VICTIM_SPAWN_2: [(i32, i32, i32, i32); 4] = [
    (88_085, -174_105, -15_980, 39_106),
    (88_949, -174_227, -15_980, 58_094),
    (89_000, -172_909, -15_980, 55_350),
    (87_941, -173_185, -15_980, 22_119),
];
const VICTIM_SPAWN_3: [(i32, i32, i32, i32); 3] = [
    (88_247, -174_298, -15_980, 4884),
    (88_924, -173_858, -15_980, 44_289),
    (88_204, -172_812, -15_980, 24_052),
];
const GLAND_SPAWN: [(i32, i32, i32, i32); 4] = [
    (88_114, -173_387, -15_980, 0),
    (88_640, -173_491, -15_980, 0),
    (88_546, -174_051, -15_981, 0),
    (87_913, -173_950, -15_981, 0),
];

/// The fight going on in the cave.
#[derive(Debug, Clone, Default)]
pub struct Fight {
    /// When it began: what one fight left to be done, the next does not do.
    began: u64,
    /// 0 the tentacles, 1 the Teredors, 2 the tail, 3 Trasken, 4 and 5 once he
    /// has fainted.
    stage: i32,
    ties: i32,
    teredors: i32,
    /// How long nobody has been there.
    empty: u64,
    /// The tick the time by the heart ends at.
    heart_ends: Option<u64>,
}

fn stage(ctx: &QuestCtx) -> Option<i32> {
    ctx.world.trasken.as_ref().map(|f| f.stage)
}

fn inside(world: &World, zone: i32) -> Vec<i32> {
    let mut players = players_in_zone(world, zone);
    players.retain(|&p| instance_of(world, p) == 0);
    players
}

/// Everybody in the cave and in the wyrm.
pub fn raid(world: &World) -> Vec<i32> {
    let mut players = inside(world, LAIR);
    for player in inside(world, HEART_HALL) {
        if !players.contains(&player) {
            players.push(player);
        }
    }
    players
}

fn living(world: &World, npc_id: i32) -> Option<i32> {
    world
        .npcs_with_id(npc_id)
        .iter()
        .copied()
        .find(|&oid| instance_of(world, oid) == 0 && !is_dead(world, oid))
}

fn announce(ctx: &QuestCtx, to: &[i32], message: i32, ms: i32) {
    for &player in to {
        let pkt = sp::ex_show_screen_message_npc_string_effect(message, 5, ms, true, &[]);
        send_to_player(ctx.world, player, pkt);
    }
}

fn is_casting(ctx: &QuestCtx, npc: i32) -> bool {
    ctx.world.objects.has_component::<Casting>(&npc)
}

fn spawn_all(ctx: &mut QuestCtx, npc_id: i32, places: &[(i32, i32, i32, i32)]) {
    for &place in places {
        ctx.add_spawn(npc_id, place, false, 0, 0);
    }
}

/// The party, or channel, is in: the fight begins.
fn begin(ctx: &mut QuestCtx) {
    ctx.world.trasken = Some(Fight {
        began: ctx.world.tick,
        ..Default::default()
    });
    grand_boss::set_status(ctx.world, TRASKEN, FIGHTING);
    crate::game_loop::npc::doors::open_door_by_id(ctx.world, DOOR);
    crate::game_loop::quests::timers::add(
        ctx.world,
        SCRIPT,
        WATCH_TIMER,
        WATCH_SECONDS * 1000,
        0,
        0,
        true,
    );
    spawn_all(ctx, TIE, &TIE_SPAWN);
    spawn_all(ctx, BIG_TIE, &BIG_TIE_SPAWN);
    spawn_all(ctx, HEART, &[HEART_SPAWN]);
    spawn_all(ctx, VICTIM_1, &VICTIM_SPAWN_1);
    spawn_all(ctx, VICTIM_2, &VICTIM_SPAWN_2);
    spawn_all(ctx, VICTIM_3, &VICTIM_SPAWN_3);
    spawn_all(ctx, GLAND, &GLAND_SPAWN);
}

fn next_stage(ctx: &mut QuestCtx, stage: i32) {
    if let Some(fight) = &mut ctx.world.trasken {
        fight.stage = stage;
    }
    let (x, y, z) = CENTER;
    match stage {
        1 => spawn_all(ctx, TEREDOR, &SWARM_SPAWN),
        2 => {
            if let Some(tail) = ctx.add_spawn(TAIL, (x, y, z, 0), false, 0, 0) {
                ctx.add_timer(MOVE, 3_000_000, tail, 0);
            }
        }
        3 => {
            if let Some(trasken) = ctx.add_spawn(TRASKEN, (x, y, z, 0), false, 0, 0) {
                ctx.npc_do_cast(trasken, trasken, RISE);
                ctx.add_timer(MOVE, 9_000_000, trasken, 0);
            }
            spawn_all(ctx, LARVA_1, &LARVA_SPAWN_1);
            spawn_all(ctx, LARVA_2, &LARVA_SPAWN_2);
            spawn_all(ctx, LARVA_3, &SWARM_SPAWN);
        }
        _ => {}
    }
}

/// The fight is over: his monsters are gone, the cave's own people stay.
fn clean(world: &mut World, but: i32) {
    world.trasken = None;
    for npc_id in BROOD {
        for oid in world.npcs_with_id(npc_id).to_vec() {
            if oid != but && instance_of(world, oid) == 0 {
                crate::game_loop::npc::on_decay(world, oid);
            }
        }
    }
}

/// Nobody won: out with everyone, and he may be challenged again.
fn fail(world: &mut World) {
    let players = raid(world);
    clean(world, 0);
    for player in players {
        let pick = world.roll(i32::MAX) as usize;
        crate::game_loop::combat::death::teleport_to_town(world, player, pick);
    }
    grand_boss::set_status(world, TRASKEN, grand_boss::ALIVE);
}

/// `RESPAWN_TRASKEN` of the administrator's page.
pub(crate) fn admin_respawn(world: &mut World) -> &'static str {
    if grand_boss::status(world, TRASKEN) != Some(grand_boss::dead_status(TRASKEN)) {
        return "Trasken: You can't respawn Earth Wyrm Trasken while he is alive!";
    }
    grand_boss::handle_grand_boss_respawn(world, TRASKEN);
    "Trasken: Earth Wyrm Trasken has been respawned."
}

/// `ABORT_FIGHT` of the administrator's page.
pub(crate) fn admin_abort(world: &mut World) -> &'static str {
    if grand_boss::status(world, TRASKEN) != Some(FIGHTING) {
        return "Trasken: You can't abort fight right now!";
    }
    fail(world);
    "Trasken: Fight has been aborted!"
}

/// How many of a raid the wyrm takes in at a time.
fn heart_limit(world: &World) -> usize {
    match raid(world).len() {
        ..14 => 1,
        14..=28 => 7,
        29..=56 => 14,
        _ => 21,
    }
}

/// He takes in whoever stands by him, until he has had enough.
fn swallow(ctx: &mut QuestCtx) {
    let trasken = ctx.npc;
    let limit = heart_limit(ctx.world);
    let mut within = inside(ctx.world, HEART_HALL).len();
    for player in inside(ctx.world, LAIR) {
        if is_dead(ctx.world, player) || !within_3d(ctx.world, trasken, player, SWALLOW_RANGE) {
            continue;
        }
        if within >= limit {
            announce(
                ctx,
                &[player],
                YOU_VE_EXCEEDED_THE_MAXIMUM_NUMBER_OF_PERSONNEL,
                4000,
            );
            continue;
        }
        within += 1;
        ctx.retarget(player);
        let (x, y, z) = BY_THE_HEART;
        ctx.teleport_scattered(x, y, z);
        announce(ctx, &[player], YOU_WERE_INGESTED_BY_THE_EARTH_WYRM, 4000);
        let now = ctx.world.tick;
        let Some(fight) = &mut ctx.world.trasken else {
            return;
        };
        let began = fight.heart_ends.is_none();
        let ends = *fight.heart_ends.get_or_insert(now + HEART_SECONDS * 10);
        if began {
            ctx.add_timer(HEART_TIME, HEART_SECONDS * 1000, 0, 0);
        }
        let left = (ends.saturating_sub(now) / 10) as i32;
        ctx.send_ui_event(false, false, left, 0, REMAINING_TIME);
    }
    let left = ctx.npc_var_int(SECONDS_LEFT) - 1;
    ctx.set_npc_var_int(SECONDS_LEFT, left);
    if within >= limit {
        ctx.npc_abort_cast(trasken);
    } else if left > 0 {
        ctx.add_timer(SWALLOW, 1000, trasken, 0);
    }
}

/// Is anybody still there? And by the heart?
fn watch(ctx: &mut QuestCtx) {
    let by_heart = !inside(ctx.world, HEART_HALL).is_empty();
    let empty = raid(ctx.world).is_empty();
    let Some(fight) = &mut ctx.world.trasken else {
        ctx.cancel_timer(WATCH_TIMER, 0, 0);
        return;
    };
    fight.empty = if empty {
        fight.empty + WATCH_SECONDS
    } else {
        0
    };
    let too_long = fight.empty >= EMPTY_SECONDS;
    if !by_heart && fight.heart_ends.take().is_some() {
        ctx.cancel_timer(HEART_TIME, 0, 0);
    }
    if too_long {
        fail(ctx.world);
    }
}

const SCRIPT: &str = "Trasken";

pub struct Trasken;

impl QuestScript for Trasken {
    fn id(&self) -> i32 {
        // A raid, not a quest.
        -1
    }
    fn name(&self) -> &'static str {
        SCRIPT
    }
    fn html_dir(&self) -> &'static str {
        "ai/bosses/Trasken"
    }
    fn start_npcs(&self) -> &[i32] {
        &[TELEPORT_DEVICE]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[TELEPORT_DEVICE]
    }
    fn spawn_npcs(&self) -> &[i32] {
        &[TRASKEN, TAIL, TIE, BIG_TIE, GLAND, HEART]
    }
    fn attack_npcs(&self) -> &[i32] {
        &[TRASKEN]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[
            TRASKEN, TAIL, TIE, BIG_TIE, VICTIM_1, VICTIM_2, VICTIM_3, LARVA_1, LARVA_2, LARVA_3,
            GLAND, TEREDOR, HEART,
        ]
    }
    fn creature_see_npcs(&self) -> &[i32] {
        &[LARVA_1, LARVA_2, LARVA_3, TEREDOR, TIE, BIG_TIE]
    }
    fn enter_zone_ids(&self) -> &[i32] {
        &[LAIR]
    }
    fn exit_zone_ids(&self) -> &[i32] {
        &[LAIR]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if event == "exitEarthWyrnCave" && ctx.npc_id == TELEPORT_DEVICE {
            let (x, y, z) = EXIT;
            ctx.teleport_to(x, y, z);
        }
        None
    }

    fn on_enter_zone(&self, ctx: &mut QuestCtx, creature: i32, _zone: i32) {
        show_cave(ctx, creature, true);
    }

    fn on_exit_zone(&self, ctx: &mut QuestCtx, creature: i32, _zone: i32) {
        show_cave(ctx, creature, false);
    }

    fn on_spawn(&self, ctx: &mut QuestCtx) {
        let npc = ctx.npc;
        ctx.npc_stay_put(npc);
        ctx.npc_set_immobilized(npc, true);
        if ctx.npc_id == TAIL {
            ctx.npc_do_cast(npc, npc, TAIL_RISE);
        }
    }

    fn on_creature_see(&self, ctx: &mut QuestCtx, creature: i32) {
        if stage(ctx).is_none() || ctx.npc_instance() != 0 {
            return;
        }
        let npc = ctx.npc;
        if matches!(ctx.npc_id, TIE | BIG_TIE) {
            if !crate::game_loop::helpers::is_playable(ctx.world, creature) {
                return;
            }
            let skill = if ctx.roll(100) < 60 { ROOT } else { CHAIN };
            if within_3d(ctx.world, npc, creature, TIE_RANGE) {
                ctx.npc_do_cast(npc, creature, skill);
            }
            ctx.npc_attack_player_desire(npc, creature);
            return;
        }
        let mut prey = inside(ctx.world, LAIR);
        prey.retain(|&p| !is_dead(ctx.world, p));
        if !prey.is_empty() {
            let one = prey[ctx.roll(prey.len() as i32) as usize];
            ctx.npc_attack_player_desire(npc, one);
        }
    }

    fn on_attack(&self, ctx: &mut QuestCtx) {
        let (npc, attacker) = (ctx.npc, ctx.player);
        let Some(stage) = stage(ctx) else {
            return;
        };
        if ctx.npc_instance() != 0 || is_casting(ctx, npc) || ctx.is_oid_dead(npc) {
            return;
        }
        if ctx.roll(100) < 30
            && let Some((x, y, z, _)) = ctx.npc_location(attacker)
            && let Some(cloud) =
                ctx.add_spawn(POISON_CLOUD, (x + 25, y + 25, z, 0), false, 15_000, 0)
        {
            ctx.npc_do_cast(cloud, cloud, POISON_PUDDLE);
        }
        let ratio = ctx.npc_hp_ratio();
        let faints = match stage {
            3 => ratio <= 0.4,
            4 => ratio <= 0.3,
            _ => false,
        };
        if faints {
            if let Some(fight) = &mut ctx.world.trasken {
                fight.stage += 1;
            }
            let all = raid(ctx.world);
            announce(ctx, &all, THE_EARTH_WYRM_HAS_LOST_CONSCIOUSNESS, 4600);
            ctx.npc_do_cast(npc, npc, AGONY);
            ctx.add_timer(FAINT, 4050, npc, 0);
            return;
        }
        let near = inside(ctx.world, LAIR)
            .into_iter()
            .rfind(|&p| within_3d(ctx.world, npc, p, 250.0));
        for (skill, chance) in BLOWS {
            if ctx.roll(100) < chance && ctx.npc_do_cast(npc, near.unwrap_or(attacker), skill) {
                return;
            }
        }
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        let Some(stage) = stage(ctx) else {
            if event == WATCH_TIMER {
                ctx.cancel_timer(WATCH_TIMER, 0, 0);
            }
            return;
        };
        let npc = ctx.npc;
        if npc != 0 && ctx.is_oid_dead(npc) {
            return;
        }
        match event {
            WATCH_TIMER => watch(ctx),
            HEART_TIME => fail(ctx.world),
            MOVE if matches!((ctx.npc_id, stage), (TAIL, 2) | (TRASKEN, 3)) => {
                ctx.npc_disable_core_ai(npc);
                ctx.npc_set_targetable(npc, false);
                ctx.npc_abort_attack(npc);
                ctx.npc_abort_cast(npc);
                let (hide, below) = if ctx.npc_id == TAIL {
                    (TAIL_HIDE, 5000)
                } else {
                    (HIDE, 10_000)
                };
                ctx.npc_do_cast(npc, npc, hide);
                ctx.add_timer(EMERGE, below, npc, 0);
            }
            EMERGE => {
                let (places, rise, stays): (&[_], _, _) = if ctx.npc_id == TAIL {
                    (&TAIL_PLACES, TAIL_RISE, 30_000)
                } else {
                    (&TRASKEN_PLACES, RISE, 70_000)
                };
                let place = places[ctx.roll(places.len() as i32) as usize];
                ctx.npc_abort_cast(npc);
                ctx.npc_teleport(npc, place);
                ctx.npc_set_targetable(npc, true);
                ctx.npc_enable_core_ai(npc);
                ctx.npc_do_cast(npc, npc, rise);
                ctx.add_timer(MOVE, stays, npc, 0);
            }
            FAINT => {
                ctx.npc_abort_cast(npc);
                ctx.npc_do_cast(npc, npc, FAINTED);
                ctx.set_npc_var_int(SECONDS_LEFT, FAINT_SECONDS);
                swallow(ctx);
            }
            SWALLOW => swallow(ctx),
            FINISH => {
                if let Some(trasken) = living(ctx.world, TRASKEN) {
                    let killer = ctx.player;
                    ctx.npc_do_die(trasken, killer);
                }
            }
            _ => respawn(ctx, event),
        }
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let npc = ctx.npc;
        if ctx.npc_instance() != 0 {
            return;
        }
        let Some(fight) = &mut ctx.world.trasken else {
            return;
        };
        let began = fight.began;
        let mut next = None;
        match ctx.npc_id {
            TIE | BIG_TIE => {
                fight.ties += 1;
                next = (fight.stage == 0 && fight.ties >= TIES_TO_KILL).then_some(1);
            }
            TEREDOR => {
                fight.teredors += 1;
                next = (fight.stage == 1 && fight.teredors >= TEREDORS_TO_KILL).then_some(2);
            }
            TAIL => next = (fight.stage == 2).then_some(3),
            HEART => {
                let all = raid(ctx.world);
                announce(ctx, &all, HEART_OF_EARTH_WYRM_HAS_BEEN_DESTROYED, 4000);
                ctx.cancel_timer(HEART_TIME, 0, 0);
                let killer = ctx.player;
                ctx.add_timer(FINISH, 5000, 0, killer);
            }
            TRASKEN => {
                let (x, y, z) = CENTER;
                let all = raid(ctx.world);
                for player in inside(ctx.world, HEART_HALL) {
                    ctx.retarget(player);
                    ctx.send_ui_event(true, false, 0, 0, REMAINING_TIME);
                    ctx.teleport_to(x, y, z);
                }
                for player in all {
                    ctx.play_movie(player, ENDING);
                }
                clean(ctx.world, npc);
                return;
            }
            _ => {}
        }
        let seconds = match ctx.npc_id {
            TEREDOR => 120,
            LARVA_1 | LARVA_2 | LARVA_3 => 200,
            VICTIM_1 | VICTIM_2 | VICTIM_3 => 30,
            GLAND => 60,
            _ => 0,
        };
        if seconds > 0
            && let Some(n) = ctx
                .world
                .objects
                .get_component::<crate::model::npc::Npc>(&npc)
        {
            let (x, y, z) = n.spawn_loc;
            let event = format!("{RESPAWN} {began} {} {x} {y} {z}", n.npc_id);
            ctx.add_timer(&event, seconds * 1000, 0, 0);
        }
        if let Some(stage) = next {
            next_stage(ctx, stage);
        }
    }
}

/// `RESPAWN <fight> <npc> <x> <y> <z>`.
fn respawn(ctx: &mut QuestCtx, event: &str) {
    let Some(line) = event.strip_prefix(RESPAWN) else {
        return;
    };
    let line: Vec<i64> = line.split(' ').filter_map(|n| n.parse().ok()).collect();
    let &[began, npc_id, x, y, z] = &line[..] else {
        return;
    };
    let fight = ctx.world.trasken.as_ref().map(|f| f.began);
    if fight == Some(began as u64) {
        let heading = ctx.roll(65_536);
        let place = (x as i32, y as i32, z as i32, heading);
        ctx.add_spawn(npc_id as i32, place, false, 0, 0);
    }
}

fn show_cave(ctx: &QuestCtx, creature: i32, shown: bool) {
    for emitter in EMITTERS {
        let pkt = enter_world::event_trigger(emitter, shown);
        send_to_player(ctx.world, creature, pkt);
    }
}

pub struct Daichir;

impl QuestScript for Daichir {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "Daichir"
    }
    fn html_dir(&self) -> &'static str {
        "ai/bosses/Trasken/Daichir"
    }
    fn start_npcs(&self) -> &[i32] {
        &[DAICHIR]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[DAICHIR]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[DAICHIR]
    }

    fn on_first_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        Some("30537.html".to_string())
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if event != "enterEarthWyrnCave" || ctx.npc_id != DAICHIR {
            return None;
        }
        let (x, y, z) = ENTRANCE;
        let status = grand_boss::status(ctx.world, TRASKEN)?;
        if crate::game_loop::helpers::is_gm(ctx.world, ctx.player) {
            ctx.teleport_to(x, y, z);
            if status == grand_boss::ALIVE {
                begin(ctx);
            }
            return None;
        }
        if status == FIGHTING {
            return Some("30537-1.html".to_string());
        }
        if status != grand_boss::ALIVE {
            return Some("30537-2.html".to_string());
        }
        if !ctx.leads_group() {
            return Some("30537-3.html".to_string());
        }
        let members = ctx.players_for_each(true, true);
        let cfg = &ctx.world.cfg.grand_boss;
        let (min, max) = (cfg.trasken_min_players, cfg.trasken_max_players);
        let min_level = cfg.trasken_min_level;
        if !(min..=max).contains(&(members.len() as i32)) {
            return Some(
                ctx.get_htm("30537-4.html")
                    .replace("%min%", &min.to_string())
                    .replace("%max%", &max.to_string()),
            );
        }
        for &member in &members {
            ctx.retarget(member);
            if ctx.player_level() < min_level {
                ctx.retarget(members[0]);
                return Some(
                    ctx.get_htm("30537-5.html")
                        .replace("%minLevel%", &min_level.to_string()),
                );
            }
        }
        let range = ctx.world.cfg.character.alt_party_range;
        for member in members {
            if ctx.in_range_of_npc(member, range, true) {
                ctx.retarget(member);
                ctx.teleport_to(x, y, z);
            }
        }
        begin(ctx);
        None
    }
}

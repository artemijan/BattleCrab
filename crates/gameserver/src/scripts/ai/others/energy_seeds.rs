//! The energy seeds of Gracia — port of
//! `dist/game/data/scripts/ai/others/EnergySeeds.java`, and of the part of
//! `GraciaSeedsManager` it and the fortress need: the Seed of Destruction is a
//! raid's fortress (state 1) until Tiat has died so often, and then open to all
//! for half a day (state 2). Its defence (state 3) was never written.
//!
//! F235. Every one of Tiat's deaths opened the seed's doors, not the last
//! alone. A state the administrator set opened and closed nothing. Seeds still
//! due when the half day ended came twice in the next. What burst from a seed
//! went after 30 seconds even in a fight, for it was told to go twice.

use crate::game_loop::helpers::{instance_of, is_gm};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::game_loop::upkeep::global_vars;
use crate::game_loop::world::World;
use network::server_packets::sm_ids;

const SCRIPT: &str = "EnergySeeds";
const STATE_VAR: &str = "SoDState";
pub(crate) const TIAT_KILLS_VAR: &str = "SoDTiatKilled";
const SINCE_VAR: &str = "SoDLSCDate";

const FORTRESS: i32 = 1;
pub(crate) const OPEN: i32 = 2;

const TELEPORTER: i32 = 32602;
/// Water, fire, wind, earth, divinity, darkness; and what each gives.
const ALL: [i32; 6] = [18678, 18679, 18680, 18681, 18682, 18683];
const STONES: [i32; 6] = [14016, 14015, 14017, 14018, 14020, 14019];
const COLLECT: i32 = 5780;

const SOD_DOORS: std::ops::RangeInclusive<i32> = 12_240_003..=12_240_031;
const SOD_ZONE: i32 = 60009;
const SOD_EXIT: (i32, i32, i32) = (-248_717, 250_260, 4337);

const RESPAWN_MS: u64 = 480_000;
const RESPAWN_SPREAD_MS: i32 = 180_000;

/// A timer's name with the place in [`PLACES`] behind it.
const RESPAWN: &str = "RESPAWN ";
const SOD_ENDS: &str = "SOD_ENDS";
const LEAVE: &str = "DeSpawnTask";
const LEAVE_MS: u64 = 30_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Seed {
    Destruction,
    Bistakon,
    Reptilikon,
    Cokrakon,
}
use Seed::{Bistakon, Cokrakon, Destruction, Reptilikon};

impl Seed {
    /// What may burst from an energy seed of the Seed of Annihilation.
    fn surprises(self) -> &'static [i32] {
        match self {
            Destruction => &[],
            Bistakon => &[22746, 22747, 22748, 22749],
            Reptilikon => &[22754, 22755, 22756],
            Cokrakon => &[22760, 22761, 22762],
        }
    }
}

pub(crate) fn sod_state(world: &World) -> i32 {
    global_vars::get_i64(world, STATE_VAR, i64::from(FORTRESS)) as i32
}

/// When the open seed closes, in unix milliseconds.
pub(crate) fn sod_ends(world: &World) -> Option<i64> {
    (sod_state(world) == OPEN).then(|| {
        let since = global_vars::get_i64(world, SINCE_VAR, 0);
        since + world.cfg.gracia_seeds.stage_2_minutes * 60_000
    })
}

/// `setSoDState(value, true)`.
pub(crate) fn set_sod_state(world: &mut World, state: i32) {
    let state = if state == OPEN { OPEN } else { FORTRESS };
    let before = sod_state(world);
    global_vars::set(world, STATE_VAR, state);
    global_vars::set(world, SINCE_VAR, commons::util::now_millis());
    if state == FORTRESS {
        global_vars::set(world, TIAT_KILLS_VAR, 0);
        // J, fixed: Java's closing task is a bare `ThreadPool.schedule` that
        // nothing cancels, so a seed shut early (by an administrator) still
        // had it pending, and when it ran it zeroed the Tiat kills counted
        // since.
        world.script_timers.cancel(SCRIPT, SOD_ENDS);
    } else {
        await_end(world);
    }
    if state != before {
        open_or_close(world);
    }
}

/// `increaseSoDTiatKilled`.
pub(crate) fn tiat_killed(world: &mut World) {
    if sod_state(world) != FORTRESS {
        return;
    }
    let kills = global_vars::get_i64(world, TIAT_KILLS_VAR, 0) + 1;
    global_vars::set(world, TIAT_KILLS_VAR, kills);
    if kills >= world.cfg.gracia_seeds.tiat_kills {
        set_sod_state(world, OPEN);
    }
}

fn timer(world: &mut World, event: &str, delay_ms: u64) {
    crate::game_loop::quests::timers::add(world, SCRIPT, event, delay_ms, 0, 0, false);
}

fn await_end(world: &mut World) {
    if let Some(ends) = sod_ends(world) {
        let left = (ends - commons::util::now_millis()).max(1000);
        timer(world, SOD_ENDS, left as u64);
    }
}

/// `StartSoDAi` and `StopSoDAi`.
fn open_or_close(world: &mut World) {
    let open = sod_state(world) == OPEN;
    for door in SOD_DOORS {
        crate::game_loop::npc::doors::set_door_by_id(world, door, open);
    }
    if open {
        for (place, &(seed, ..)) in PLACES.iter().enumerate() {
            if seed == Destruction {
                appear(world, place);
            }
        }
        return;
    }
    for player in world.in_game_player_oids().collect::<Vec<_>>() {
        if in_sod(world, player) {
            leave_sod(world, player);
        }
    }
    let out: Vec<i32> = world
        .energy_seeds
        .iter()
        .filter(|&(_, &place)| PLACES[place].0 == Destruction)
        .map(|(&oid, _)| oid)
        .collect();
    for oid in out {
        world.energy_seeds.remove(&oid);
        crate::game_loop::npc::death::delete_me(world, oid);
    }
}

/// The constructor's half, with the stored state at hand: the seeds that are
/// open fill up, and the Seed of Destruction closes when its time comes.
pub(crate) fn start(world: &mut World) {
    for (place, &(seed, ..)) in PLACES.iter().enumerate() {
        if seed != Destruction {
            appear(world, place);
        }
    }
    // `handleSodStages` at start: a half day already over closes the seed
    // there and then; it never opens for the second the timer would take.
    if sod_ends(world).is_some_and(|ends| ends <= commons::util::now_millis()) {
        set_sod_state(world, FORTRESS);
    } else if sod_state(world) == OPEN {
        open_or_close(world);
        await_end(world);
    }
}

/// One of the place's kinds, if it is empty and its seed is open.
fn appear(world: &mut World, place: usize) {
    let (seed, (x, y, z), kinds) = PLACES[place];
    if (seed == Destruction && sod_state(world) != OPEN)
        || world.energy_seeds.values().any(|&p| p == place)
    {
        return;
    }
    let npc = kinds[world.roll(kinds.len() as i32) as usize];
    if let Some(oid) = crate::game_loop::npc::spawn::spawn_npc_at(world, npc, x, y, z, 0) {
        crate::game_loop::npc::introduce_npc(world, oid);
        world.energy_seeds.insert(oid, place);
    }
}

fn in_sod(world: &World, player: i32) -> bool {
    let at = crate::game_loop::space::position::pos_of(world, player);
    instance_of(world, player) == 0
        && at
            .zip(world.data.zone_data.by_id(SOD_ZONE))
            .is_some_and(|((x, y, z), zone)| zone.contains(x, y, z))
}

fn leave_sod(world: &mut World, player: i32) {
    let (x, y, z) = SOD_EXIT;
    crate::game_loop::combat::death::teleport_player(world, player, x, y, z);
}

pub struct EnergySeeds;

impl QuestScript for EnergySeeds {
    fn id(&self) -> i32 {
        // Not a quest.
        -1
    }
    fn name(&self) -> &'static str {
        SCRIPT
    }
    fn html_dir(&self) -> &'static str {
        "ai/others"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[18678, 18679, 18680, 18681, 18682, 18683, TELEPORTER]
    }
    fn skill_see_npcs(&self) -> &[i32] {
        &ALL
    }
    fn kill_npcs(&self) -> &[i32] {
        &ALL
    }
    fn enter_zone_ids(&self) -> &[i32] {
        &[SOD_ZONE]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.npc_id == TELEPORTER {
            leave_sod(ctx.world, ctx.player);
        }
        None
    }

    fn on_enter_zone(&self, ctx: &mut QuestCtx, creature: i32, _zone: i32) {
        let is_player = ctx
            .world
            .objects
            .has_component::<data::model::Player>(&creature);
        if is_player
            && instance_of(ctx.world, creature) == 0
            && sod_state(ctx.world) != OPEN
            && !is_gm(ctx.world, creature)
        {
            leave_sod(ctx.world, creature);
        }
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        if let Some(place) = event.strip_prefix(RESPAWN).and_then(|p| p.parse().ok()) {
            appear(ctx.world, place);
        } else if event == SOD_ENDS && sod_state(ctx.world) == OPEN {
            set_sod_state(ctx.world, FORTRESS);
        } else if event == LEAVE {
            let npc = ctx.npc;
            if crate::game_loop::npc::area::npc_in_combat(ctx.world, npc) {
                ctx.add_timer(LEAVE, LEAVE_MS, npc, 0);
            } else {
                crate::game_loop::npc::death::delete_me(ctx.world, npc);
            }
        }
    }

    fn on_skill_see(&self, ctx: &mut QuestCtx, skill_id: i32, _level: i32, targets: &[i32]) {
        let (npc, player) = (ctx.npc, ctx.player);
        if skill_id != COLLECT || !targets.contains(&npc) {
            return;
        }
        let at = ctx.npc_location(npc);
        let place = ctx.world.energy_seeds.remove(&npc);
        crate::game_loop::npc::death::delete_me(ctx.world, npc);
        let (Some(place), Some(kind)) = (place, ALL.iter().position(|&k| k == ctx.npc_id)) else {
            return;
        };
        respawn(ctx, place);
        let seed = PLACES[place].0;
        let count = if ctx.roll(100) < 33 { 2 } else { 1 };
        crate::game_loop::helpers::send_sm_bare_to_player(
            ctx.world,
            player,
            sm_ids::YOUR_COLLECTION_HAS_SUCCEEDED,
        );
        ctx.give_items(STONES[kind], count);
        let surprises = seed.surprises();
        if let Some(at) = at
            && !surprises.is_empty()
            && ctx.roll(100) < 50
        {
            let mob = surprises[ctx.roll(surprises.len() as i32) as usize];
            if let Some(mob) = ctx.add_spawn(mob, at, false, 0, 0) {
                ctx.npc_attack_player_desire(mob, player);
                ctx.add_timer(LEAVE, LEAVE_MS, mob, 0);
            }
        }
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let npc = ctx.npc;
        if let Some(place) = ctx.world.energy_seeds.remove(&npc) {
            respawn(ctx, place);
        }
    }
}

fn respawn(ctx: &mut QuestCtx, place: usize) {
    let delay = RESPAWN_MS + ctx.roll(RESPAWN_SPREAD_MS) as u64;
    timer(ctx.world, &format!("{RESPAWN}{place}"), delay);
}

type Place = (Seed, (i32, i32, i32), &'static [i32]);

/// Where the seeds grow, and of which kinds.
static PLACES: [Place; 301] = [
    (Destruction, (-245_790, 220_320, -12_104), &[TELEPORTER]),
    (Destruction, (-249_770, 207_300, -11_952), &[TELEPORTER]),
    (
        Destruction,
        (-248_360, 219_272, -12_448),
        &[18678, 18679, 18680],
    ),
    (
        Destruction,
        (-249_448, 219_256, -12_448),
        &[18678, 18679, 18680],
    ),
    (
        Destruction,
        (-249_432, 220_872, -12_448),
        &[18678, 18679, 18680],
    ),
    (
        Destruction,
        (-248_360, 220_888, -12_448),
        &[18678, 18679, 18680],
    ),
    (Destruction, (-250_088, 219_256, -12_448), &[18681, 18682]),
    (Destruction, (-250_600, 219_272, -12_448), &[18681, 18682]),
    (Destruction, (-250_584, 220_904, -12_448), &[18681, 18682]),
    (Destruction, (-250_072, 220_888, -12_448), &[18681, 18682]),
    (Destruction, (-253_096, 217_704, -12_296), &[18683, 18678]),
    (Destruction, (-253_112, 217_048, -12_288), &[18683, 18678]),
    (Destruction, (-251_448, 217_032, -12_288), &[18683, 18678]),
    (Destruction, (-251_416, 217_672, -12_296), &[18683, 18678]),
    (Destruction, (-251_416, 217_672, -12_296), &[18679, 18680]),
    (Destruction, (-251_416, 217_016, -12_280), &[18679, 18680]),
    (Destruction, (-249_752, 217_016, -12_280), &[18679, 18680]),
    (Destruction, (-249_736, 217_688, -12_296), &[18679, 18680]),
    (Destruction, (-252_472, 215_208, -12_120), &[18681, 18682]),
    (Destruction, (-252_552, 216_760, -12_248), &[18681, 18682]),
    (Destruction, (-253_160, 216_744, -12_248), &[18681, 18682]),
    (Destruction, (-253_128, 215_160, -12_096), &[18681, 18682]),
    (Destruction, (-250_392, 215_208, -12_120), &[18683, 18678]),
    (Destruction, (-250_264, 216_744, -12_248), &[18683, 18678]),
    (Destruction, (-249_720, 216_744, -12_248), &[18683, 18678]),
    (Destruction, (-249_752, 215_128, -12_096), &[18683, 18678]),
    (
        Destruction,
        (-250_280, 216_760, -12_248),
        &[18679, 18680, 18681],
    ),
    (
        Destruction,
        (-250_344, 216_152, -12_248),
        &[18679, 18680, 18681],
    ),
    (
        Destruction,
        (-252_504, 216_152, -12_248),
        &[18679, 18680, 18681],
    ),
    (
        Destruction,
        (-252_520, 216_792, -12_248),
        &[18679, 18680, 18681],
    ),
    (
        Destruction,
        (-242_520, 217_272, -12_384),
        &[18681, 18682, 18683],
    ),
    (
        Destruction,
        (-241_432, 217_288, -12_384),
        &[18681, 18682, 18683],
    ),
    (
        Destruction,
        (-241_432, 218_936, -12_384),
        &[18681, 18682, 18683],
    ),
    (
        Destruction,
        (-242_536, 218_936, -12_384),
        &[18681, 18682, 18683],
    ),
    (Destruction, (-240_808, 217_272, -12_384), &[18678, 18679]),
    (Destruction, (-240_280, 217_272, -12_384), &[18678, 18679]),
    (Destruction, (-240_280, 218_952, -12_384), &[18678, 18679]),
    (Destruction, (-240_792, 218_936, -12_384), &[18678, 18679]),
    (
        Destruction,
        (-239_576, 217_240, -12_640),
        &[18680, 18681, 18682],
    ),
    (
        Destruction,
        (-239_560, 216_168, -12_640),
        &[18680, 18681, 18682],
    ),
    (
        Destruction,
        (-237_896, 216_152, -12_640),
        &[18680, 18681, 18682],
    ),
    (
        Destruction,
        (-237_912, 217_256, -12_640),
        &[18680, 18681, 18682],
    ),
    (Destruction, (-237_896, 215_528, -12_640), &[18683, 18678]),
    (Destruction, (-239_560, 215_528, -12_640), &[18683, 18678]),
    (Destruction, (-239_560, 214_984, -12_640), &[18683, 18678]),
    (Destruction, (-237_896, 215_000, -12_640), &[18683, 18678]),
    (
        Destruction,
        (-237_896, 213_640, -12_768),
        &[18678, 18679, 18680],
    ),
    (
        Destruction,
        (-239_560, 213_640, -12_768),
        &[18678, 18679, 18680],
    ),
    (
        Destruction,
        (-239_544, 212_552, -12_768),
        &[18678, 18679, 18680],
    ),
    (
        Destruction,
        (-237_912, 212_552, -12_768),
        &[18678, 18679, 18680],
    ),
    (Destruction, (-237_912, 211_912, -12_768), &[18681, 18682]),
    (Destruction, (-237_912, 211_400, -12_768), &[18681, 18682]),
    (Destruction, (-239_560, 211_400, -12_768), &[18681, 18682]),
    (Destruction, (-239_560, 211_912, -12_768), &[18681, 18682]),
    (
        Destruction,
        (-241_960, 214_536, -12_512),
        &[18683, 18678, 18679],
    ),
    (
        Destruction,
        (-241_976, 213_448, -12_512),
        &[18683, 18678, 18679],
    ),
    (
        Destruction,
        (-243_624, 213_448, -12_512),
        &[18683, 18678, 18679],
    ),
    (
        Destruction,
        (-243_624, 214_520, -12_512),
        &[18683, 18678, 18679],
    ),
    (Destruction, (-241_976, 212_808, -12_504), &[18680, 18681]),
    (Destruction, (-241_960, 212_280, -12_504), &[18680, 18681]),
    (Destruction, (-243_624, 212_264, -12_504), &[18680, 18681]),
    (Destruction, (-243_624, 212_792, -12_504), &[18680, 18681]),
    (
        Destruction,
        (-243_640, 210_920, -12_640),
        &[18682, 18683, 18678],
    ),
    (
        Destruction,
        (-243_624, 209_832, -12_640),
        &[18682, 18683, 18678],
    ),
    (
        Destruction,
        (-241_976, 209_832, -12_640),
        &[18682, 18683, 18678],
    ),
    (
        Destruction,
        (-241_976, 210_920, -12_640),
        &[18682, 18683, 18678],
    ),
    (Destruction, (-241_976, 209_192, -12_640), &[18679, 18680]),
    (Destruction, (-241_976, 208_664, -12_640), &[18679, 18680]),
    (Destruction, (-243_624, 208_664, -12_640), &[18679, 18680]),
    (Destruction, (-243_624, 209_192, -12_640), &[18679, 18680]),
    (
        Destruction,
        (-241_256, 208_664, -12_896),
        &[18681, 18682, 18683],
    ),
    (
        Destruction,
        (-240_168, 208_648, -12_896),
        &[18681, 18682, 18683],
    ),
    (
        Destruction,
        (-240_168, 207_000, -12_896),
        &[18681, 18682, 18683],
    ),
    (
        Destruction,
        (-241_256, 207_000, -12_896),
        &[18681, 18682, 18683],
    ),
    (Destruction, (-239_528, 208_648, -12_896), &[18678, 18679]),
    (Destruction, (-238_984, 208_664, -12_896), &[18678, 18679]),
    (Destruction, (-239_000, 207_000, -12_896), &[18678, 18679]),
    (Destruction, (-239_512, 207_000, -12_896), &[18678, 18679]),
    (
        Destruction,
        (-245_064, 213_144, -12_384),
        &[18680, 18681, 18682],
    ),
    (
        Destruction,
        (-245_064, 212_072, -12_384),
        &[18680, 18681, 18682],
    ),
    (
        Destruction,
        (-246_696, 212_072, -12_384),
        &[18680, 18681, 18682],
    ),
    (
        Destruction,
        (-246_696, 213_160, -12_384),
        &[18680, 18681, 18682],
    ),
    (Destruction, (-245_064, 211_416, -12_384), &[18683, 18678]),
    (Destruction, (-245_048, 210_904, -12_384), &[18683, 18678]),
    (Destruction, (-246_712, 210_888, -12_384), &[18683, 18678]),
    (Destruction, (-246_712, 211_416, -12_384), &[18683, 18678]),
    (
        Destruction,
        (-245_048, 209_544, -12_512),
        &[18679, 18680, 18681],
    ),
    (
        Destruction,
        (-245_064, 208_456, -12_512),
        &[18679, 18680, 18681],
    ),
    (
        Destruction,
        (-246_696, 208_456, -12_512),
        &[18679, 18680, 18681],
    ),
    (
        Destruction,
        (-246_712, 209_544, -12_512),
        &[18679, 18680, 18681],
    ),
    (Destruction, (-245_048, 207_816, -12_512), &[18682, 18683]),
    (Destruction, (-245_048, 207_288, -12_512), &[18682, 18683]),
    (Destruction, (-246_696, 207_304, -12_512), &[18682, 18683]),
    (Destruction, (-246_712, 207_816, -12_512), &[18682, 18683]),
    (
        Destruction,
        (-244_328, 207_272, -12_768),
        &[18678, 18679, 18680],
    ),
    (
        Destruction,
        (-243_256, 207_256, -12_768),
        &[18678, 18679, 18680],
    ),
    (
        Destruction,
        (-243_256, 205_624, -12_768),
        &[18678, 18679, 18680],
    ),
    (
        Destruction,
        (-244_328, 205_608, -12_768),
        &[18678, 18679, 18680],
    ),
    (Destruction, (-242_616, 207_272, -12_768), &[18681, 18682]),
    (Destruction, (-242_104, 207_272, -12_768), &[18681, 18682]),
    (Destruction, (-242_088, 205_624, -12_768), &[18681, 18682]),
    (Destruction, (-242_600, 205_608, -12_768), &[18681, 18682]),
    (Bistakon, (-184_519, 183_007, -10_456), &ALL),
    (Bistakon, (-184_873, 181_445, -10_488), &ALL),
    (Bistakon, (-184_009, 180_962, -10_488), &ALL),
    (Bistakon, (-185_321, 181_641, -10_448), &ALL),
    (Bistakon, (-184_035, 182_775, -10_512), &ALL),
    (Bistakon, (-185_433, 181_935, -10_424), &ALL),
    (Bistakon, (-183_309, 183_007, -10_560), &ALL),
    (Bistakon, (-184_929, 181_886, -10_488), &ALL),
    (Bistakon, (-184_009, 180_392, -10_424), &ALL),
    (Bistakon, (-183_793, 183_239, -10_488), &ALL),
    (Bistakon, (-184_245, 180_848, -10_464), &ALL),
    (Bistakon, (-182_704, 183_761, -10_528), &ALL),
    (Bistakon, (-184_705, 181_886, -10_504), &ALL),
    (Bistakon, (-184_304, 181_076, -10_488), &ALL),
    (Bistakon, (-183_596, 180_430, -10_424), &ALL),
    (Bistakon, (-184_422, 181_038, -10_480), &ALL),
    (Bistakon, (-184_929, 181_543, -10_496), &ALL),
    (Bistakon, (-184_398, 182_891, -10_472), &ALL),
    (Bistakon, (-177_606, 182_848, -10_584), &ALL),
    (Bistakon, (-178_104, 183_224, -10_560), &ALL),
    (Bistakon, (-177_274, 182_284, -10_600), &ALL),
    (Bistakon, (-177_772, 183_224, -10_560), &ALL),
    (Bistakon, (-181_532, 180_364, -10_504), &ALL),
    (Bistakon, (-181_802, 180_276, -10_496), &ALL),
    (Bistakon, (-178_429, 180_444, -10_512), &ALL),
    (Bistakon, (-177_606, 182_190, -10_600), &ALL),
    (Bistakon, (-177_357, 181_908, -10_576), &ALL),
    (Bistakon, (-178_747, 179_534, -10_408), &ALL),
    (Bistakon, (-178_429, 179_534, -10_392), &ALL),
    (Bistakon, (-178_853, 180_094, -10_472), &ALL),
    (Bistakon, (-181_937, 179_660, -10_416), &ALL),
    (Bistakon, (-180_992, 179_572, -10_416), &ALL),
    (Bistakon, (-185_552, 179_252, -10_368), &ALL),
    (Bistakon, (-184_572, 178_913, -10_400), &ALL),
    (Bistakon, (-184_768, 178_348, -10_312), &ALL),
    (Bistakon, (-184_572, 178_574, -10_352), &ALL),
    (Bistakon, (-185_062, 178_913, -10_384), &ALL),
    (Bistakon, (-181_397, 179_484, -10_416), &ALL),
    (Bistakon, (-181_667, 179_044, -10_408), &ALL),
    (Bistakon, (-185_258, 177_896, -10_240), &ALL),
    (Bistakon, (-183_506, 176_570, -10_280), &ALL),
    (Bistakon, (-183_719, 176_804, -10_240), &ALL),
    (Bistakon, (-183_648, 177_116, -10_240), &ALL),
    (Bistakon, (-183_932, 176_492, -10_240), &ALL),
    (Bistakon, (-183_861, 176_570, -10_240), &ALL),
    (Bistakon, (-183_790, 175_946, -10_240), &ALL),
    (Bistakon, (-178_641, 179_604, -10_416), &ALL),
    (Bistakon, (-178_959, 179_814, -10_432), &ALL),
    (Bistakon, (-176_367, 178_456, -10_376), &ALL),
    (Bistakon, (-175_845, 177_172, -10_264), &ALL),
    (Bistakon, (-175_323, 177_600, -10_248), &ALL),
    (Bistakon, (-174_975, 177_172, -10_216), &ALL),
    (Bistakon, (-176_019, 178_242, -10_352), &ALL),
    (Bistakon, (-174_801, 178_456, -10_264), &ALL),
    (Reptilikon, (-185_648, 183_384, -15_680), &ALL),
    (Reptilikon, (-186_740, 180_908, -15_528), &ALL),
    (Reptilikon, (-185_297, 184_658, -15_680), &ALL),
    (Reptilikon, (-185_697, 181_601, -15_488), &ALL),
    (Reptilikon, (-186_684, 182_744, -15_536), &ALL),
    (Reptilikon, (-184_908, 183_384, -15_616), &ALL),
    (Reptilikon, (-184_994, 185_572, -15_784), &ALL),
    (Reptilikon, (-185_796, 182_616, -15_608), &ALL),
    (Reptilikon, (-184_970, 184_385, -15_648), &ALL),
    (Reptilikon, (-185_995, 180_809, -15_512), &ALL),
    (Reptilikon, (-185_352, 182_872, -15_632), &ALL),
    (Reptilikon, (-185_624, 184_294, -15_680), &ALL),
    (Reptilikon, (-184_486, 185_774, -15_816), &ALL),
    (Reptilikon, (-186_496, 184_112, -15_680), &ALL),
    (Reptilikon, (-184_232, 185_976, -15_816), &ALL),
    (Reptilikon, (-184_994, 185_673, -15_792), &ALL),
    (Reptilikon, (-185_733, 184_203, -15_680), &ALL),
    (Reptilikon, (-185_079, 184_294, -15_680), &ALL),
    (Reptilikon, (-184_803, 180_710, -15_528), &ALL),
    (Reptilikon, (-186_293, 180_413, -15_528), &ALL),
    (Reptilikon, (-185_352, 182_936, -15_632), &ALL),
    (Reptilikon, (-184_356, 180_611, -15_496), &ALL),
    (Reptilikon, (-185_375, 186_784, -15_816), &ALL),
    (Reptilikon, (-184_867, 186_784, -15_816), &ALL),
    (Reptilikon, (-180_553, 180_454, -15_152), &ALL),
    (Reptilikon, (-180_422, 180_454, -15_152), &ALL),
    (Reptilikon, (-181_863, 181_138, -15_120), &ALL),
    (Reptilikon, (-181_732, 180_454, -15_152), &ALL),
    (Reptilikon, (-180_684, 180_397, -15_152), &ALL),
    (Reptilikon, (-182_256, 180_682, -15_112), &ALL),
    (Reptilikon, (-185_492, 179_492, -15_392), &ALL),
    (Reptilikon, (-185_894, 178_538, -15_336), &ALL),
    (Reptilikon, (-186_028, 178_856, -15_336), &ALL),
    (Reptilikon, (-185_224, 179_068, -15_336), &ALL),
    (Reptilikon, (-185_492, 178_538, -15_336), &ALL),
    (Reptilikon, (-185_894, 178_538, -15_336), &ALL),
    (Reptilikon, (-180_619, 178_855, -15_152), &ALL),
    (Reptilikon, (-180_255, 177_892, -15_152), &ALL),
    (Reptilikon, (-185_804, 176_472, -15_336), &ALL),
    (Reptilikon, (-184_580, 176_370, -15_320), &ALL),
    (Reptilikon, (-184_308, 176_166, -15_320), &ALL),
    (Reptilikon, (-183_764, 177_186, -15_304), &ALL),
    (Reptilikon, (-180_801, 177_571, -15_144), &ALL),
    (Reptilikon, (-184_716, 176_064, -15_320), &ALL),
    (Reptilikon, (-184_444, 175_452, -15_296), &ALL),
    (Reptilikon, (-180_164, 177_464, -15_152), &ALL),
    (Reptilikon, (-180_164, 178_213, -15_152), &ALL),
    (Reptilikon, (-179_982, 178_320, -15_152), &ALL),
    (Reptilikon, (-176_925, 177_757, -15_824), &ALL),
    (Reptilikon, (-176_164, 179_282, -15_720), &ALL),
    (Reptilikon, (-175_692, 177_613, -15_800), &ALL),
    (Reptilikon, (-175_418, 178_117, -15_824), &ALL),
    (Reptilikon, (-176_103, 177_829, -15_824), &ALL),
    (Reptilikon, (-175_966, 177_325, -15_792), &ALL),
    (Reptilikon, (-174_778, 179_732, -15_664), &ALL),
    (Reptilikon, (-175_692, 178_261, -15_824), &ALL),
    (Reptilikon, (-176_038, 179_192, -15_736), &ALL),
    (Reptilikon, (-175_660, 179_462, -15_680), &ALL),
    (Reptilikon, (-175_912, 179_732, -15_664), &ALL),
    (Reptilikon, (-175_156, 180_182, -15_680), &ALL),
    (Reptilikon, (-174_240, 182_059, -15_664), &ALL),
    (Reptilikon, (-175_590, 181_478, -15_640), &ALL),
    (Reptilikon, (-174_510, 181_561, -15_616), &ALL),
    (Reptilikon, (-174_240, 182_391, -15_688), &ALL),
    (Reptilikon, (-174_105, 182_806, -15_672), &ALL),
    (Reptilikon, (-174_645, 182_806, -15_712), &ALL),
    (Cokrakon, (-214_962, 182_403, -10_992), &ALL),
    (Cokrakon, (-215_019, 182_493, -11_000), &ALL),
    (Cokrakon, (-211_374, 180_793, -11_672), &ALL),
    (Cokrakon, (-211_198, 180_661, -11_680), &ALL),
    (Cokrakon, (-213_097, 178_936, -12_720), &ALL),
    (Cokrakon, (-213_517, 178_936, -12_712), &ALL),
    (Cokrakon, (-214_105, 179_191, -12_720), &ALL),
    (Cokrakon, (-213_769, 179_446, -12_720), &ALL),
    (Cokrakon, (-214_021, 179_344, -12_720), &ALL),
    (Cokrakon, (-210_582, 180_595, -11_672), &ALL),
    (Cokrakon, (-210_934, 180_661, -11_696), &ALL),
    (Cokrakon, (-207_058, 178_460, -12_656), &ALL),
    (Cokrakon, (-207_454, 179_151, -11_368), &ALL),
    (Cokrakon, (-207_422, 181_365, -11_344), &ALL),
    (Cokrakon, (-207_358, 180_627, -11_344), &ALL),
    (Cokrakon, (-207_230, 180_996, -11_344), &ALL),
    (Cokrakon, (-208_515, 184_160, -11_344), &ALL),
    (Cokrakon, (-207_613, 184_000, -11_344), &ALL),
    (Cokrakon, (-208_597, 183_760, -11_352), &ALL),
    (Cokrakon, (-206_710, 176_142, -12_656), &ALL),
    (Cokrakon, (-206_361, 178_136, -11_336), &ALL),
    (Cokrakon, (-206_178, 178_630, -12_672), &ALL),
    (Cokrakon, (-205_738, 178_715, -12_656), &ALL),
    (Cokrakon, (-206_442, 178_205, -12_648), &ALL),
    (Cokrakon, (-206_585, 178_874, -11_336), &ALL),
    (Cokrakon, (-206_073, 179_366, -11_344), &ALL),
    (Cokrakon, (-206_009, 178_628, -11_344), &ALL),
    (Cokrakon, (-206_155, 181_301, -12_656), &ALL),
    (Cokrakon, (-206_595, 181_641, -12_656), &ALL),
    (Cokrakon, (-206_507, 181_641, -12_656), &ALL),
    (Cokrakon, (-206_507, 181_471, -12_640), &ALL),
    (Cokrakon, (-206_974, 175_972, -12_672), &ALL),
    (Cokrakon, (-206_304, 175_130, -11_344), &ALL),
    (Cokrakon, (-206_886, 175_802, -12_672), &ALL),
    (Cokrakon, (-207_238, 175_972, -12_672), &ALL),
    (Cokrakon, (-206_386, 174_857, -11_328), &ALL),
    (Cokrakon, (-206_386, 175_039, -11_336), &ALL),
    (Cokrakon, (-205_976, 174_584, -11_344), &ALL),
    (Cokrakon, (-207_367, 184_320, -11_336), &ALL),
    (Cokrakon, (-219_002, 180_419, -12_608), &ALL),
    (Cokrakon, (-218_853, 182_790, -12_592), &ALL),
    (Cokrakon, (-218_853, 183_343, -12_600), &ALL),
    (Cokrakon, (-218_358, 186_247, -11_344), &ALL),
    (Cokrakon, (-218_358, 186_083, -11_344), &ALL),
    (Cokrakon, (-217_574, 185_796, -11_352), &ALL),
    (Cokrakon, (-219_178, 181_051, -12_592), &ALL),
    (Cokrakon, (-220_171, 180_313, -11_344), &ALL),
    (Cokrakon, (-219_293, 183_738, -12_592), &ALL),
    (Cokrakon, (-219_381, 182_553, -12_584), &ALL),
    (Cokrakon, (-219_600, 183_024, -11_336), &ALL),
    (Cokrakon, (-219_940, 182_680, -11_344), &ALL),
    (Cokrakon, (-219_260, 183_884, -11_344), &ALL),
    (Cokrakon, (-219_855, 183_540, -11_344), &ALL),
    (Cokrakon, (-218_946, 186_575, -11_344), &ALL),
    (Cokrakon, (-219_882, 180_103, -12_592), &ALL),
    (Cokrakon, (-219_266, 179_787, -12_584), &ALL),
    (Cokrakon, (-219_201, 178_337, -12_592), &ALL),
    (Cokrakon, (-219_716, 179_875, -11_336), &ALL),
    (Cokrakon, (-219_716, 180_021, -11_328), &ALL),
    (Cokrakon, (-219_989, 179_437, -11_336), &ALL),
    (Cokrakon, (-219_078, 178_298, -12_592), &ALL),
    (Cokrakon, (-218_684, 178_954, -11_328), &ALL),
    (Cokrakon, (-219_089, 178_456, -11_328), &ALL),
    (Cokrakon, (-220_266, 177_623, -12_608), &ALL),
    (Cokrakon, (-219_201, 178_025, -12_592), &ALL),
    (Cokrakon, (-219_142, 177_044, -12_592), &ALL),
    (Cokrakon, (-219_690, 177_895, -12_592), &ALL),
    (Cokrakon, (-219_754, 177_623, -12_584), &ALL),
    (Cokrakon, (-218_791, 177_830, -12_584), &ALL),
    (Cokrakon, (-218_904, 176_219, -12_592), &ALL),
    (Cokrakon, (-218_768, 176_384, -12_584), &ALL),
    (Cokrakon, (-218_774, 177_626, -11_320), &ALL),
    (Cokrakon, (-218_774, 177_792, -11_328), &ALL),
    (Cokrakon, (-219_880, 175_901, -11_344), &ALL),
    (Cokrakon, (-219_210, 176_054, -12_592), &ALL),
    (Cokrakon, (-219_850, 175_991, -12_608), &ALL),
    (Cokrakon, (-219_079, 175_021, -11_336), &ALL),
    (Cokrakon, (-218_812, 174_229, -11_344), &ALL),
    (Cokrakon, (-218_723, 174_669, -11_336), &ALL),
];

// `AdminGraciaSeeds`: the Seed of Destruction's state, and its two levers. The
// admin dispatcher reaches it through `ScriptHooks::admin_gracia_seeds`.
//
// Round 21: `//set_sodstate` without a number threw in Java (no page); the
// port showed the menu. The next change time is Java's `Date.toString()`.

/// `//gracia_seeds`, `//kill_tiat` and `//set_sodstate <1-3>`.
pub(crate) fn admin_gracia_seeds(world: &mut World, client_id: u32, command: &str, args: &[&str]) {
    match command {
        "admin_kill_tiat" => tiat_killed(world),
        "admin_set_sodstate" => {
            // `Integer.parseInt(val)`, `val` "" when no number was given.
            let val = args.first().copied().unwrap_or("");
            let Ok(state) = val.parse::<i32>() else {
                crate::game_loop::admin::grand_boss::exec_exception_nfe(
                    world, client_id, command, args, val,
                );
                return;
            };
            // J, fixed: Java stores any number, and a state outside 1-3 is an
            // "Unknown Seed of Destruction state" the seed never leaves.
            if (1..=3).contains(&state) {
                set_sod_state(world, state);
            }
        }
        _ => {}
    }
    let next = sod_ends(world).map_or_else(|| "-1".to_string(), java_date_string);
    let kills = global_vars::get_i64(world, TIAT_KILLS_VAR, 0);
    let replacements = [
        ("sodstate", sod_state(world).to_string()),
        ("sodtiatkill", kills.to_string()),
        ("sodtime", next),
    ];
    crate::game_loop::admin::menu::show_admin_html_replace(
        world,
        client_id,
        "graciaseeds.htm",
        &replacements,
    );
}

/// Java `Date.toString()` (`EEE MMM dd HH:mm:ss zzz yyyy`), in UTC like every
/// clock of the port.
fn java_date_string(ms: i64) -> String {
    const DAYS: [&str; 7] = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"];
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let (y, m, d, hh, mm, ss) = commons::util::civil_from_millis(ms);
    // 1970-01-01 was a Thursday.
    let weekday = DAYS[ms.div_euclid(86_400_000).rem_euclid(7) as usize];
    let month = MONTHS[(m - 1).clamp(0, 11) as usize];
    format!("{weekday} {month} {d:02} {hh:02}:{mm:02}:{ss:02} UTC {y}")
}

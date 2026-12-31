//! Small scenes — port of `ai/areas/KeucereusAllianceBase/GeneralDilios`,
//! `ai/areas/Rune/AltarOfSacrifice`,
//! `ai/areas/WharfGludioAirships/ZealotOfShilen`,
//! `ai/areas/KeucereusAllianceBase/LindviorScene`,
//! `ai/areas/GardenOfSpirits/GardenOfSpirits` and
//! `ai/areas/GardenOfSpirits/Isabella`.
//!
//! F257: Lindvior, after a server start on a Saturday, came on Wednesday.

use crate::game_loop::npc::doors::set_door_by_id;
use crate::game_loop::npc::npc_template;
use crate::game_loop::quests::{QuestCtx, QuestScript, timers};
use crate::game_loop::siege::next_siege_millis;
use crate::game_loop::world::World;
use commons::unsigned::ToUnsigned;

const NPC_SHOUT: i32 = 23;

const DILIOS: i32 = 32549;
const DILIOS_GUARD: i32 = 32619;
const STABBING_THREE_TIMES: i32 = 1_800_704;
const SPREAD_THE_WORD: [i32; 3] = [1_800_695, 1_800_698, 1_800_700];

const IMMARIEL: i32 = 19478;
const JENNAS_GUARD: i32 = 33887;
const GIGGLE: i32 = 33812;
/// What is said at the Altar of Sacrifice, by whom and when.
const AT_THE_ALTAR: [(i32, i32, u64); 13] = [
    (GIGGLE, 1_802_353, 10_000),
    (IMMARIEL, 1_802_354, 25_000),
    (JENNAS_GUARD, 1_802_379, 35_000),
    (GIGGLE, 1_802_355, 37_000),
    (GIGGLE, 1_802_356, 42_000),
    (IMMARIEL, 1_802_357, 52_000),
    (IMMARIEL, 1_802_358, 57_000),
    (GIGGLE, 1_802_348, 87_000),
    (JENNAS_GUARD, 1_802_379, 97_000),
    (IMMARIEL, 1_802_349, 99_000),
    (GIGGLE, 1_802_350, 109_000),
    (IMMARIEL, 1_802_351, 119_000),
    (IMMARIEL, 1_802_352, 126_000),
];

/// General Dilios has his guard stab the air every minute, and every seventh
/// speaks to the world; the three at the altar talk among themselves.
pub struct AreaScenes;

impl QuestScript for AreaScenes {
    fn id(&self) -> i32 {
        -1
    }

    fn name(&self) -> &'static str {
        "AreaScenes"
    }

    fn html_dir(&self) -> &'static str {
        "ai/areas"
    }

    fn start_npcs(&self) -> &[i32] {
        &[]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[]
    }

    fn spawn_npcs(&self) -> &[i32] {
        &[DILIOS]
    }

    fn creature_see_npcs(&self) -> &[i32] {
        &[JENNAS_GUARD]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_spawn(&self, ctx: &mut QuestCtx) {
        ctx.add_timer("COMMAND 0", 60_000, ctx.npc, 0);
    }

    fn on_creature_see(&self, ctx: &mut QuestCtx, _creature: i32) {
        if ctx.player != 0 && !ctx.has_timer("TALK", ctx.npc, 0) {
            ctx.add_timer("TALK", 3000, ctx.npc, 0);
        }
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        let npc = ctx.npc;
        let (event, n) = event.split_once(' ').unwrap_or((event, "0"));
        let n: usize = n.parse().unwrap_or(0);
        match event {
            "COMMAND" if n < 6 => {
                ctx.npc_say(STABBING_THREE_TIMES);
                ctx.add_timer("STAB 0", 3400, npc, 0);
                ctx.add_timer(&format!("COMMAND {}", n + 1), 60_000, npc, 0);
            }
            "COMMAND" => {
                let line = *ctx.pick(&SPREAD_THE_WORD);
                ctx.npc_say_typed(npc, NPC_SHOUT, line);
                ctx.add_timer("COMMAND 0", 60_000, npc, 0);
            }
            "STAB" => {
                for guard in ctx.world.npcs_with_id(DILIOS_GUARD).to_vec() {
                    ctx.npc_social_action(guard, 4);
                }
                if n < 2 {
                    ctx.add_timer(&format!("STAB {}", n + 1), 1500, npc, 0);
                }
            }
            "TALK" => {
                for (i, (_, _, when)) in AT_THE_ALTAR.iter().enumerate() {
                    ctx.add_timer(&format!("LINE {i}"), *when, npc, 0);
                }
                ctx.add_timer("TALK", 135_000, npc, 0);
            }
            _ => {
                let (who, line, _) = AT_THE_ALTAR[n];
                // `sendMessage`: `broadcastPacket(new NpcSay(…))`, every
                // known player.
                if let Some(&who) = ctx.world.npcs_with_id(who).first() {
                    ctx.npc_say_known_of(who, line);
                }
            }
        }
    }
}

const ZEALOT: i32 = 18782;
const WHARF_PATROL: [i32; 2] = [32628, 32629];

/// The patrol of the airship wharf looks for monsters every ten seconds.
pub struct ZealotOfShilen;

impl QuestScript for ZealotOfShilen {
    fn id(&self) -> i32 {
        -1
    }

    fn name(&self) -> &'static str {
        "ZealotOfShilen"
    }

    fn html_dir(&self) -> &'static str {
        "ai/areas/WharfGludioAirships/ZealotOfShilen"
    }

    fn start_npcs(&self) -> &[i32] {
        &[]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[]
    }

    fn first_talk_npcs(&self) -> &[i32] {
        &WHARF_PATROL
    }

    fn spawn_npcs(&self) -> &[i32] {
        &[ZEALOT, WHARF_PATROL[0], WHARF_PATROL[1]]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        if ctx.npc_is_attacking(ctx.npc) {
            return Some("32628-01.html".to_string());
        }
        Some(format!("{}.html", ctx.npc_id))
    }

    fn on_spawn(&self, ctx: &mut QuestCtx) {
        let npc = ctx.npc;
        if ctx.npc_id == ZEALOT {
            ctx.npc_set_random_walking(npc, false);
            return;
        }
        ctx.npc_set_invul(npc, true);
        ctx.npc_stay_put(npc);
        ctx.add_repeating_timer("WATCH", 10_000, npc, 0);
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, _event: &str) {
        let npc = ctx.npc;
        if ctx.npc_is_attacking(npc) || ctx.is_oid_dead(npc) {
            return;
        }
        let Some((x, y, ..)) = ctx.npc_location(npc) else {
            return;
        };
        let mut nearest: Option<(f64, i32)> = None;
        for other in ctx.visible_npcs(npc, None) {
            if ctx.is_oid_dead(other)
                || !npc_template(ctx.world, other)
                    .is_some_and(data::npc_data::NpcTemplate::is_monster)
            {
                continue;
            }
            let Some((ox, oy, ..)) = ctx.npc_location(other) else {
                continue;
            };
            let away = f64::from(ox - x).hypot(f64::from(oy - y));
            if nearest.is_none_or(|(d, _)| away < d) {
                nearest = Some((away, other));
            }
        }
        if let Some((_, prey)) = nearest {
            ctx.npc_set_running(npc);
            ctx.npc_add_damage_hate(npc, prey, 0.0, 999.0);
            ctx.seed_npc_attack(npc, prey);
        }
    }
}

const LINDVIOR_SCENE: &str = "LindviorScene";
const CAMERA: i32 = 18669;
const TOMARIS: i32 = 32552;
const ARTIUS: i32 = 32559;
const SC_LINDVIOR: i32 = 1;
/// Who speaks of the thing in the sky, what, and when.
const SKY_WATCH: [(i32, i32, u64); 3] = [
    (TOMARIS, 1_800_225, 1000),
    (ARTIUS, 1_800_226, 60_000),
    (TOMARIS, 1_800_227, 90_000),
];
const FLIGHT_MS: u64 = 120_000;

/// The next Tuesday, Wednesday, Thursday or Friday at 18:58.
fn next_visit(now: i64) -> i64 {
    let minutes = 58 * 60_000;
    (1..=4)
        .map(|day| next_siege_millis(now - minutes, day, 18) + minutes)
        .min()
        .unwrap_or(now)
}

/// `scheduleNextLindviorVisit()`.
pub(crate) fn await_lindvior(world: &mut World) {
    let now = commons::util::now_millis();
    let wait = (next_visit(now) - now).to_u64();
    timers::add(world, LINDVIOR_SCENE, "start", wait, 0, 0, false);
}

#[cfg(test)]
pub(crate) fn next_visit_for_test(now: i64) -> i64 {
    next_visit(now)
}

/// Lindvior flies over the Keucereus base.
pub struct LindviorScene;

impl QuestScript for LindviorScene {
    fn id(&self) -> i32 {
        -1
    }

    fn name(&self) -> &'static str {
        LINDVIOR_SCENE
    }

    fn html_dir(&self) -> &'static str {
        "ai/areas/KeucereusAllianceBase"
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
        if event == "start" {
            for (i, (_, _, when)) in SKY_WATCH.into_iter().enumerate() {
                ctx.add_timer(&i.to_string(), when, 0, 0);
            }
            ctx.add_timer("scene", FLIGHT_MS, 0, 0);
            await_lindvior(ctx.world);
            return;
        }
        if let Some(&(who, line, _)) = event.parse().ok().and_then(|i: usize| SKY_WATCH.get(i)) {
            if let Some(&who) = ctx.world.npcs_with_id(who).first() {
                ctx.npc_say_typed(who, NPC_SHOUT, line);
            }
        } else if let Some(&camera) = ctx.world.npcs_with_id(CAMERA).first() {
            let players = ctx.visible_players(camera, 4000);
            ctx.play_movie_group(&players, SC_LINDVIOR);
        }
    }
}

/// The portals of the Garden of Spirits: zone by zone, where they lead.
const PORTALS: [(i32, i32, i32); 8] = [
    (-55_613, 84_681, -4560),
    (-53_634, 88_711, -3944),
    (-42_123, 79_254, -4056),
    (-45_887, 77_906, -3656),
    (-34_900, 83_422, -3512),
    (-42_123, 79_254, -4056),
    (-42_123, 91_991, -3793),
    (-39_725, 80_900, -3931),
];
const PORTAL_ZONES: [i32; 8] = [
    200_213, 200_214, 200_215, 200_216, 200_217, 200_218, 200_219, 200_220,
];

pub struct GardenOfSpirits;

impl QuestScript for GardenOfSpirits {
    fn id(&self) -> i32 {
        -1
    }

    fn name(&self) -> &'static str {
        "GardenOfSpirits"
    }

    fn html_dir(&self) -> &'static str {
        "ai/areas/GardenOfSpirits"
    }

    fn start_npcs(&self) -> &[i32] {
        &[]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[]
    }

    fn enter_zone_ids(&self) -> &[i32] {
        &PORTAL_ZONES
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_enter_zone(&self, ctx: &mut QuestCtx, _creature: i32, zone_id: i32) {
        let portal = PORTAL_ZONES.iter().position(|&z| z == zone_id);
        if let Some(i) = portal
            && ctx.player != 0
        {
            let (x, y, z) = PORTALS[i];
            ctx.teleport_to(x, y, z);
        }
    }
}

const ISABELLA: i32 = 26131;
const CROA: i32 = 26132;
const AMIS: i32 = 26133;
const CROAMIS: i32 = 23563;
const ISABELLAS_DOORS: [i32; 2] = [18_200_001, 18_200_002];
const CROAMIS_POST: (i32, i32, i32, i32) = (-51_033, 82_405, -4882, 44_107);
/// Who comes at each of the queen's calls, where, and whether a little off
/// the spot.
const ISABELLAS_GUARD: [(i32, (i32, i32, i32, i32), bool); 6] = [
    (CROA, (-51_104, 83_436, -5120, 61_567), false),
    (AMIS, (-50_307, 83_662, -5120, 45_183), false),
    (CROA, (-50_259, 82_825, -5120, 23_684), false),
    (AMIS, (-50_183, 82_901, -5120, 28_180), false),
    (CROA, (-50_387, 83_732, -5112, 45_183), false),
    (AMIS, (-51_157, 83_298, -5112, 64_987), true),
];
/// How long a called guard stays.
const GUARD_STAYS_MS: u64 = 300_000;
/// The health (percent) at which the queen calls, the first to the third time.
const ISABELLAS_CALLS: [f64; 3] = [80.0, 50.0, 10.0];

/// Isabella, the queen of the Garden of Spirits: Croamis keeps her door, and
/// she calls her guard three times in the fight.
pub struct Isabella;

impl QuestScript for Isabella {
    fn id(&self) -> i32 {
        -1
    }

    fn name(&self) -> &'static str {
        "Isabella"
    }

    fn html_dir(&self) -> &'static str {
        "ai/areas/GardenOfSpirits"
    }

    fn start_npcs(&self) -> &[i32] {
        &[]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[]
    }

    fn attack_npcs(&self) -> &[i32] {
        &[ISABELLA]
    }

    fn spawn_npcs(&self) -> &[i32] {
        &[ISABELLA, CROAMIS]
    }

    fn kill_npcs(&self) -> &[i32] {
        &[ISABELLA, CROAMIS]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_spawn(&self, ctx: &mut QuestCtx) {
        let npc = ctx.npc;
        if ctx.npc_id == ISABELLA {
            ctx.add_spawn(CROAMIS, CROAMIS_POST, false, 0, 0);
            return;
        }
        ctx.npc_set_random_walking(npc, false);
        let (x, y, z, heading) = CROAMIS_POST;
        ctx.npc_teleport(npc, (x, y, z));
        ctx.npc_set_heading(npc, heading);
        for door in ISABELLAS_DOORS {
            set_door_by_id(ctx.world, door, false);
        }
    }

    fn on_attack(&self, ctx: &mut QuestCtx) {
        let npc = ctx.npc;
        if ctx.is_oid_dead(npc) {
            return;
        }
        let calls = ctx.npc_script_value();
        let Some(&at) = ISABELLAS_CALLS.get(calls.to_usize()) else {
            return;
        };
        if ctx.npc_hp_ratio() * 100.0 <= at {
            ctx.add_timer("SPAWN", 500, npc, ctx.player);
            ctx.set_npc_script_value(calls + 1);
        }
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, _event: &str) {
        let player = ctx.player;
        for (id, place, off_the_spot) in ISABELLAS_GUARD {
            if let Some(guard) = ctx.add_spawn(id, place, off_the_spot, GUARD_STAYS_MS, 0)
                && player != 0
            {
                ctx.npc_attack_player_desire(guard, player);
            }
        }
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if ctx.npc_id == CROAMIS {
            for door in ISABELLAS_DOORS {
                set_door_by_id(ctx.world, door, true);
            }
            return;
        }
        for id in [CROA, AMIS] {
            for guard in ctx.npcs_near(id, 1500) {
                ctx.delete_npc_of(guard);
            }
        }
    }
}

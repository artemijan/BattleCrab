//! Nerva's temporary prisons at the Raiders' Crossroads, and the treasure
//! dealer Kaysen in each — port of `ai/areas/RaidersCrossroads/Kaysen` and
//! `NervasTemporaryPrison`.
//!
//! F256: once freed and left standing, Kaysen never called for help again when
//! the prison had shut. Whoever knew the button had their answer through the
//! bars.

use crate::game_loop::helpers::instance_of;
use crate::game_loop::npc::doors::{close_door, door_open_state, open_door};
use crate::game_loop::npc::{introduce_npc, spawn::spawn_npc_at};
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::game_loop::world::World;
use commons::unsigned::ToUnsigned;
use data::model::door::Door;
use network::server_packets::ex_show_screen_message_npc_string;

const KAYSEN: i32 = 19458;
const PRISON: i32 = 19459;
const NERVAS_KAYSEN: i32 = 23329;
const NERVA_KEY: i32 = 36665;
const ADENA: i32 = 57;
const REWARD: i64 = 1_000_000;
const EXP: i64 = 1_000_000_000;
const HOUR_MS: u64 = 3_600_000;
const NEAR: i32 = 250;
const TOP_CENTER: i32 = 2;

const GET_ME_OUT_OF_HERE: i32 = 1_802_300;
const WHATS_HAPPENING_TO_MY_BODY: i32 = 1_802_301;
const YOU_THOUGHT_ID_BE_A_PUSHOVER: i32 = 1_802_305;
const YOU_GOT_THEIR_KEY: i32 = 1_802_328;
const YOU_HAVE_OBTAINED_EXTRA_XP: i32 = 1_802_347;

const SPOKEN_TO: &str = "spoken_to";

const PRISONS: [(i32, i32, i32); 8] = [
    (10_595, -136_216, -1192),
    (11_924, -141_102, -592),
    (18_263, -137_084, -896),
    (19_991, -142_252, -576),
    (22_752, -139_032, -744),
    (23_220, -146_000, -464),
    (6516, -139_680, -656),
    (8555, -146_514, -312),
];
const KAYSENS: [(i32, i32, i32, i32); 8] = [
    (6636, -139_744, -648, 26_632),
    (8662, -146_437, -312, 39_968),
    (10_668, -136_336, -1192, 21_368),
    (11_820, -141_016, -592, 57_448),
    (18_232, -136_944, -896, 51_256),
    (20_032, -142_116, -576, 46_192),
    (22_684, -139_168, -744, 9416),
    (23_120, -146_104, -464, 8732),
];

pub(crate) fn spawn_at_boot(world: &mut World) {
    let prisons = PRISONS.map(|(x, y, z)| (PRISON, (x, y, z, 0)));
    for (npc, (x, y, z, heading)) in prisons.into_iter().chain(KAYSENS.map(|at| (KAYSEN, at))) {
        if let Some(oid) = spawn_npc_at(world, npc, x, y, z, heading) {
            introduce_npc(world, oid);
        }
    }
}

/// The doors within reach of this NPC, in its own instance only (Java
/// `World.getVisibleObjectsInRange` sees one instance's objects).
fn doors(ctx: &mut QuestCtx) -> Vec<(i32, i32)> {
    let mut doors = Vec::new();
    ctx.world
        .objects
        .for_each_mut::<&Door>(|d| doors.push((d.object_id, d.door_id)));
    let here = instance_of(ctx.world, ctx.npc);
    doors.retain(|&(oid, _)| {
        instance_of(ctx.world, oid) == here && ctx.in_range_of_npc(oid, NEAR, true)
    });
    doors
}

/// A timer for an NPC that is gone, which comes back where it stood.
fn comes_back(ctx: &mut QuestCtx) {
    if let Some((x, y, z, heading)) = ctx.npc_location(ctx.npc) {
        ctx.add_timer(&format!("BACK {x} {y} {z} {heading}"), HOUR_MS, 0, 0);
    }
}

fn is_back(ctx: &mut QuestCtx, npc: i32, event: &str) -> bool {
    let Some(place) = event.strip_prefix("BACK ") else {
        return false;
    };
    let at: Vec<i32> = place.split(' ').filter_map(|n| n.parse().ok()).collect();
    if let [x, y, z, heading] = at[..] {
        ctx.add_spawn(npc, (x, y, z, heading), false, 0, 0);
    }
    true
}

pub struct NervasTemporaryPrison;

impl QuestScript for NervasTemporaryPrison {
    fn id(&self) -> i32 {
        -1
    }

    fn name(&self) -> &'static str {
        "NervasTemporaryPrison"
    }

    fn html_dir(&self) -> &'static str {
        "ai/areas/RaidersCrossroads/NervasTemporaryPrison"
    }

    fn start_npcs(&self) -> &[i32] {
        &[PRISON]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[PRISON]
    }

    fn first_talk_npcs(&self) -> &[i32] {
        &[PRISON]
    }

    fn spawn_npcs(&self) -> &[i32] {
        &[PRISON]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        Some("19459.html".to_string())
    }

    fn on_spawn(&self, ctx: &mut QuestCtx) {
        for (door, _) in doors(ctx) {
            close_door(ctx.world, door);
        }
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if event != "OPEN" {
            return None;
        }
        if ctx.quest_items_count(NERVA_KEY) == 0 {
            return Some("19459-no.html".to_string());
        }
        for (door, _) in doors(ctx) {
            open_door(ctx.world, door);
        }
        if let Some(&kaysen) = ctx.npcs_near(KAYSEN, NEAR).first() {
            ctx.npc_say_of(kaysen, YOU_GOT_THEIR_KEY);
        }
        ctx.take_items(NERVA_KEY, 1);
        comes_back(ctx);
        ctx.delete_npc();
        None
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        is_back(ctx, PRISON, event);
    }
}

pub struct Kaysen;

impl QuestScript for Kaysen {
    fn id(&self) -> i32 {
        -1
    }

    fn name(&self) -> &'static str {
        "Kaysen"
    }

    fn html_dir(&self) -> &'static str {
        "ai/areas/RaidersCrossroads/Kaysen"
    }

    fn start_npcs(&self) -> &[i32] {
        &[KAYSEN]
    }

    fn talk_npcs(&self) -> &[i32] {
        &[KAYSEN]
    }

    fn first_talk_npcs(&self) -> &[i32] {
        &[KAYSEN]
    }

    fn spawn_npcs(&self) -> &[i32] {
        &[KAYSEN]
    }

    fn kill_npcs(&self) -> &[i32] {
        &[NERVAS_KAYSEN]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        let locked = !ctx.npcs_near(PRISON, NEAR).is_empty();
        Some(
            if locked {
                "19458-no.html"
            } else {
                "19458.html"
            }
            .to_string(),
        )
    }

    fn on_spawn(&self, ctx: &mut QuestCtx) {
        let wait = 10_000 + ctx.roll(6).to_u64() * 1000;
        ctx.add_timer("CALL", wait, ctx.npc, 0);
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if event != "KAYSEN_OKAY"
            || ctx.npc_id != KAYSEN
            || ctx.npc_var_int(SPOKEN_TO) == 1
            || !ctx.in_range_of_npc(ctx.player, NEAR, true)
            || !ctx.npcs_near(PRISON, NEAR).is_empty()
        {
            return None;
        }
        ctx.set_npc_var_int(SPOKEN_TO, 1);
        if ctx.roll(100) < 10 {
            ctx.npc_say(YOU_THOUGHT_ID_BE_A_PUSHOVER);
            ctx.give_items(ADENA, REWARD);
            ctx.add_timer("LEAVES", 3000, ctx.npc, 0);
        } else {
            ctx.npc_say(WHATS_HAPPENING_TO_MY_BODY);
            ctx.add_timer("CHANGES", 3000, ctx.npc, 0);
        }
        None
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        if is_back(ctx, KAYSEN, event) {
            return;
        }
        if event == "CALL" {
            let shut = doors(ctx)
                .iter()
                .any(|&(oid, id)| !door_open_state(ctx.world, oid, id));
            if shut {
                ctx.npc_say(GET_ME_OUT_OF_HERE);
            }
            let wait = 10_000 + ctx.roll(6).to_u64() * 1000;
            return ctx.add_timer("CALL", wait, ctx.npc, 0);
        }
        let Some(place) = ctx.npc_location(ctx.npc) else {
            return;
        };
        comes_back(ctx);
        ctx.delete_npc();
        if event == "CHANGES" {
            ctx.add_spawn(NERVAS_KAYSEN, place, false, 180_000, 0);
        }
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let above = i64::from(ctx.player_level() - ctx.npc_level());
        if above <= -9 {
            return;
        }
        let exp = if above > 9 { EXP / above } else { EXP };
        ctx.add_plain_exp_and_sp(exp, 0);
        let words =
            ex_show_screen_message_npc_string(YOU_HAVE_OBTAINED_EXTRA_XP, TOP_CENTER, 10_000, &[]);
        crate::game_loop::net::broadcast::broadcast_from(ctx.world, ctx.player, &words);
    }
}

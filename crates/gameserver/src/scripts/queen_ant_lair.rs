//! `instances/QueenAntLair`: the Defeat the Queen event's Queen Ant
//! (template 217).
//!
//! - Jio (34185, the event's NPC) sends a party or command channel in, every
//!   member within 1000 of him, a GM alone, or a lone player within 1000.
//! - The Queen (18020), hit, casts Rain of Stones (48254) a few seconds
//!   later, sooner as her HP falls. Each 10% band from 90% down to 31% brings
//!   three Escort Ants and six Nurse Ants once; every five seconds the
//!   nurses heal her.
//! - Her death clears the lair, puts Jio by the throne with the rewards, says
//!   so on screen and finishes the instance.
//!
//! # Java quirks kept
//!
//! - A party is entered member by member; the first member out of range
//!   stops the loop with a message, after the earlier members have gone.
//! - Below 20% the band's second Rain of Stones (2 s, stage 6) is refused
//!   while the first (4 s) is pending, and nothing happens between 30% and
//!   21% or under 9%.
//! - Each wave replaces the healers the instance remembers, so only the
//!   newest six nurses heal; the heal beat keeps going for as long as the
//!   Queen lasts.
//! - The kill cancels the minion and heal timers under the killer, which
//!   they were not started under, so it cancels nothing (the Queen's body
//!   going stops them).
//! - The "Time left" window sent at the end is shown with zero time, not
//!   hidden.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::network::server_packets;

const QUEEN: i32 = 18020;
const ESCORT: i32 = 18023;
const NURSE: i32 = 18022;
const JIO: i32 = 34185;

const RAIN_OF_STONES: i32 = 48254;
const HEAL: i32 = 4020;

const TEMPLATE_ID: i32 = 217;

/// `NpcStringId.YOU_HAVE_SUCCEEDED_IN_DEFEATING_QUEEN_ANT_RECEIVE_YOUR_REWARD_FROM_JIO`.
const QUEEN_DEFEATED: i32 = 1804090;
/// `NpcStringId.TIME_LEFT`.
const TIME_LEFT: i32 = 1811302;

const NURSE_PARAMS: [&str; 6] = [
    "minion1", "minion2", "minion3", "minion4", "minion5", "minion6",
];

fn message(ctx: &QuestCtx, player: i32, text: &str) {
    if let Some(client) = crate::game_loop::helpers::client_for_player(ctx.world, player) {
        crate::game_loop::helpers::send_message(ctx.world, client, text);
    }
}

/// `isInsideRadius3D(npc, 1000)`.
fn within_1000(ctx: &QuestCtx, player: i32, npc: i32) -> bool {
    crate::geo::distance::distance_3d(ctx.world, player, npc).is_some_and(|d| d < 1000.0)
}

/// `enterInstance(member, npc, TEMPLATE_ID)`.
fn enter_instance(ctx: &mut QuestCtx, member: i32) {
    if member == ctx.player {
        ctx.enter_instance(TEMPLATE_ID);
    } else {
        crate::game_loop::space::instances::enter_instance(ctx.world, member, TEMPLATE_ID);
    }
}

/// `ENTER`.
fn enter(ctx: &mut QuestCtx) {
    let (player, npc) = (ctx.player, ctx.npc);
    if let Some(party_members) = ctx.party_members() {
        let members = ctx.command_channel().map_or(party_members, |(_, cc)| cc);
        for member in members {
            if !within_1000(ctx, member, npc) {
                let name =
                    crate::game_loop::helpers::player_name(ctx.world, member).unwrap_or_default();
                message(
                    ctx,
                    player,
                    &format!("Player {name} must go closer to Jio."),
                );
                break;
            }
            enter_instance(ctx, member);
        }
    } else if crate::game_loop::helpers::is_gm(ctx.world, player) {
        enter_instance(ctx, player);
        message(
            ctx,
            player,
            "SYS: You have entered as GM/Admin to Queen Ant's Lair.",
        );
    } else {
        if !within_1000(ctx, player, npc) {
            message(ctx, player, "You must go closer to Jio.");
            return;
        }
        enter_instance(ctx, player);
    }
}

/// `SPAWN_MINION`: one wave around the Queen per stage.
fn spawn_minions(ctx: &mut QuestCtx) {
    let instance = ctx.npc_instance();
    if instance == 0 || ctx.instance_param(instance, "spawnedMinions") != 0 {
        return;
    }
    ctx.set_instance_param(instance, "spawnedMinions", 1);
    let stage = ctx.instance_param(instance, "stage");
    ctx.set_instance_param(instance, "stage", stage + 1);
    let Some((x, y, z, _)) = ctx
        .instance_npc(instance, QUEEN)
        .and_then(|queen| ctx.npc_location(queen))
    else {
        return;
    };
    let around = |ctx: &mut QuestCtx, npc_id: i32| {
        let at = (
            x + ctx.world.roll(751) - 400,
            y + ctx.world.roll(751) - 400,
            z,
            31011,
        );
        ctx.add_spawn(npc_id, at, true, 0, instance)
    };
    for _ in 0..3 {
        around(ctx, ESCORT);
    }
    for key in NURSE_PARAMS {
        let nurse = around(ctx, NURSE).unwrap_or(0);
        ctx.set_instance_param(instance, key, i64::from(nurse));
    }
    let npc = ctx.npc;
    ctx.start_quest_timer_for("SUPPORT_QUEEN", 5000, npc, 0, false);
}

/// `SUPPORT_QUEEN`: the remembered nurses heal the Queen.
fn support_queen(ctx: &mut QuestCtx) {
    let instance = ctx.npc_instance();
    if instance == 0 {
        return;
    }
    let queen = ctx.instance_npc(instance, QUEEN);
    for key in NURSE_PARAMS {
        let nurse = ctx.instance_param(instance, key) as i32;
        if nurse == 0 || ctx.is_oid_dead(nurse) {
            continue;
        }
        ctx.world
            .objects
            .add_components(&nurse, crate::model::components::combat::TargetRef(queen));
        ctx.npc_do_cast(nurse, HEAL, 1);
    }
    let npc = ctx.npc;
    ctx.start_quest_timer_for("SUPPORT_QUEEN", 5000, npc, 0, false);
}

/// `RAINOF_STONES`.
fn rain_of_stones(ctx: &mut QuestCtx) {
    let npc = ctx.npc;
    let usable = crate::game_loop::skills::skill_by_id(ctx.world, RAIN_OF_STONES, 1)
        .is_some_and(|s| crate::game_loop::npc::cast::check_use_conditions(ctx.world, npc, &s));
    if usable {
        ctx.npc_do_cast(npc, RAIN_OF_STONES, 1);
    }
}

/// `instances/QueenAntLair/QueenAntLair`.
pub struct QueenAntLair;

impl QuestScript for QueenAntLair {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "QueenAntLair"
    }
    fn html_dir(&self) -> &'static str {
        "instances/QueenAntLair"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[]
    }
    fn attack_npcs(&self) -> &[i32] {
        &[QUEEN]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[QUEEN, ESCORT, NURSE]
    }
    fn instance_template_ids(&self) -> &[i32] {
        &[TEMPLATE_ID]
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if event == "ENTER" && ctx.npc_id == JIO {
            enter(ctx);
        }
        None
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        match event {
            "SPAWN_MINION" => spawn_minions(ctx),
            "SUPPORT_QUEEN" => support_queen(ctx),
            "RAINOF_STONES" => rain_of_stones(ctx),
            _ => {}
        }
    }

    fn on_attack(&self, ctx: &mut QuestCtx) {
        let instance = ctx.npc_instance();
        if instance == 0 || ctx.npc_id != QUEEN {
            return;
        }
        let npc = ctx.npc;
        let hp = ctx.npc_hp_ratio();
        let stage = ctx.instance_param(instance, "stage");
        // (upper, lower, rain delay, the stage that brings a wave)
        let bands: [(f64, f64, u64); 7] = [
            (0.90, 0.81, 10_000),
            (0.80, 0.71, 8000),
            (0.70, 0.61, 8000),
            (0.60, 0.51, 8000),
            (0.50, 0.41, 7000),
            (0.40, 0.31, 6000),
            (0.20, 0.09, 4000),
        ];
        let Some(band) = bands.iter().position(|&(hi, lo, _)| hp < hi && hp > lo) else {
            return;
        };
        if band > 0 {
            ctx.set_instance_param(instance, "spawnedMinions", 0);
        }
        ctx.start_quest_timer_for("RAINOF_STONES", bands[band].2, npc, 0, false);
        if stage == band as i64 {
            if band == 6 {
                ctx.start_quest_timer_for("RAINOF_STONES", 2000, npc, 0, false);
            } else {
                ctx.start_quest_timer_for("SPAWN_MINION", 1000, npc, 0, false);
            }
        }
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let instance = ctx.npc_instance();
        if instance == 0 || ctx.npc_id != QUEEN {
            return;
        }
        let (npc, player) = (ctx.npc, ctx.player);
        ctx.remove_instance_npcs(instance);
        ctx.cancel_timer("SPAWN_MINION", npc, player);
        ctx.cancel_timer("SUPPORT_QUEEN", npc, player);
        let player_instance = crate::game_loop::helpers::instance_of(ctx.world, player);
        ctx.add_spawn(
            JIO,
            (-22130, 182482, -5720, 49151),
            false,
            0,
            player_instance,
        );
        ctx.instance_screen_message_npc_string(instance, QUEEN_DEFEATED, 2, 9000, false);
        for gamer in ctx.instance_players(instance) {
            crate::game_loop::helpers::send_to_player(
                ctx.world,
                gamer,
                server_packets::ex_send_ui_event(gamer, false, false, 0, 0, TIME_LEFT),
            );
        }
        let delay = ctx.world.cfg.general.instance_finish_time_min;
        ctx.finish_instance(instance, delay);
    }
}

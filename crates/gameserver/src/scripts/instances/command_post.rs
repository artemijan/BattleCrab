//! The Command Post (instance template 259) — port of
//! `dist/game/data/scripts/instances/CommandPost/`: a floor of guards, then
//! four cells that open one after another, then Burnstein.
//!
//! F249: the floors were counted by how many NPCs the instance had left,
//! those of the first floor that need not die and the freed vanguard among
//! them, so the second cell or the third never opened. The gates counted who
//! had gone up: one who left, or came twice, shut the rest out, and whoever
//! came late stayed below for good. The watch stood with one player and fell
//! with them. Adolph and the others were freed on Burnstein's floor and told
//! to walk to a place under it. Each step of a cell's inmates put the nearest
//! player at the head of their hate again.

use crate::game_loop::npc::ai::set_walking;
use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::game_loop::space::position::pos_of;
use crate::game_loop::space::zones::players_in_zone;
use crate::scripts::instances::nightmare_kamaloka::may_enter;
use commons::unsigned::ToUnsigned;
use network::server_packets::sm_ids;

pub const TEMPLATE_ID: i32 = 259;

const DEVIANNE: i32 = 34089;
const GEORK: i32 = 26135;
const BURNSTEIN: i32 = 26136;
/// Raider, captain, soldier, flame master: the rest may live.
const FIRST_FLOOR: [i32; 4] = [23595, 23596, 23597, 23600];

type Spot = (i32, i32, i32);

const FLOOR_1_GATE: i32 = 25901;
const FLOOR_2_GATE: i32 = 25902;
const FLOOR_2: Spot = (-44037, 44009, -8097);
const FLOOR_3: Spot = (-44035, 45439, -6971);
/// Between the floors.
const ABOVE_FLOOR_1: i32 = -8450;
const ABOVE_FLOOR_2: i32 = -7500;
const GEORK_ON_FLOOR_2: Spot = (-44035, 45365, -8031);

/// The cells: who is in, the parameter with the door, where they come out.
const CELLS: [(&str, &str, Spot); 4] = [
    ("group_1", "firstGroupId", (-43540, 44519, -8097)),
    ("group_2", "secondGroupId", (-43514, 44116, -8097)),
    ("group_3", "thirdGroupId", (-44532, 44510, -8097)),
    ("group_4", "fourthGroupId", (-44532, 44109, -8097)),
];

/// The brainwashed, their own selves, and where those go.
const VANGUARD: [(i32, &str, Spot); 5] = [
    (23590, "adolph", (-44020, 45085, -8097)),
    (23591, "barton", (-43922, 44994, -8097)),
    (23592, "hayuk", (-44014, 44998, -8097)),
    (23593, "elise", (-44120, 44999, -8097)),
    (23594, "elryah", (-44072, 45004, -8097)),
];

const TOP_CENTER: i32 = 2;
const GATE_TO_THE_2ND_FLOOR: i32 = 1_803_018;
const GATE_TO_THE_3RD_FLOOR: i32 = 1_803_020;
const BURNSTEIN_DEFEATED: i32 = 1_803_021;

const CHECK: &str = "check_status";

const MOVE_FINISHED_NPCS: &[i32] = &[
    23590, 23591, 23592, 23593, 23594, 23605, 23606, 23607, 23608, 23610, 23612, 23613, 23614,
    23615,
];

pub struct CommandPost;

/// Untouchable until it is their turn.
fn hold(ctx: &mut QuestCtx, npc: i32) {
    ctx.npc_set_invul(npc, true);
    ctx.npc_stay_put(npc);
    ctx.npc_set_targetable(npc, false);
}

/// Up with who stands in the gate; whether nobody alive is left below.
fn gate(ctx: &mut QuestCtx, world: i32, zone: i32, to: Spot, above: i32) -> bool {
    let players = ctx.instance_players(world);
    for player in players_in_zone(ctx.world, zone) {
        let teleporting = ctx
            .world
            .objects
            .get_component::<data::model::Player>(&player)
            .is_none_or(|p| p.teleporting);
        if players.contains(&player) && !teleporting && !ctx.is_oid_dead(player) {
            crate::game_loop::combat::death::teleport_player(ctx.world, player, to.0, to.1, to.2);
        }
    }
    let is_up = |player: i32| pos_of(ctx.world, player).is_some_and(|p| p.2 > above);
    players.iter().any(|&p| is_up(p))
        && players
            .iter()
            .all(|&p| is_up(p) || pos_of(ctx.world, p).is_none() || ctx.is_oid_dead(p))
}

/// The cell's door opens and its inmates come out.
fn open_cell(ctx: &mut QuestCtx, world: i32, cell: usize) {
    let (group, door, to) = CELLS[cell];
    let door = ctx.instance_template_int(world, door);
    ctx.open_close_instance_door(world, door, true);
    for npc in ctx.instance_group_npcs(world, group) {
        ctx.npc_set_immobilized(npc, false);
        set_walking(ctx.world, npc);
        ctx.npc_move_to(npc, to);
    }
}

fn check_status(ctx: &mut QuestCtx, world: i32) {
    let status = ctx.instance_status(world);
    // Both gates stay open for whoever comes late.
    if status >= 2 {
        let all_up = gate(ctx, world, FLOOR_1_GATE, FLOOR_2, ABOVE_FLOOR_1);
        if status == 2 && all_up {
            open_cell(ctx, world, 0);
            ctx.set_instance_status(world, 4);
        }
    }
    if status >= 8 {
        let all_up = gate(ctx, world, FLOOR_2_GATE, FLOOR_3, ABOVE_FLOOR_2);
        if status == 8 && all_up {
            ctx.spawn_instance_group(world, "boss");
            ctx.set_instance_status(world, 9);
        }
    }
    match status {
        0 => {
            ctx.set_instance_status(world, 1);
            for geork in ctx.spawn_instance_group(world, "geork") {
                hold(ctx, geork);
                ctx.npc_set_immobilized(geork, true);
            }
        }
        1 if FIRST_FLOOR
            .iter()
            .all(|&id| ctx.instance_alive_npcs(world, id).is_empty()) =>
        {
            banner(ctx, world, GATE_TO_THE_2ND_FLOOR, 2000);
            if let Some(geork) = ctx.instance_npc(world, GEORK) {
                ctx.npc_teleport(geork, GEORK_ON_FLOOR_2);
            }
            for (group, ..) in CELLS {
                for npc in ctx.spawn_instance_group(world, group) {
                    hold(ctx, npc);
                    ctx.npc_set_immobilized(npc, true);
                }
            }
            ctx.set_instance_status(world, 2);
        }
        // The cell that is open, 0 to 3.
        4..=7 => {
            let cell = status.to_usize() - 4;
            if ctx.instance_group_lives(world, CELLS[cell].0) {
                return;
            }
            if cell < 3 {
                open_cell(ctx, world, cell + 1);
            } else {
                banner(ctx, world, GATE_TO_THE_3RD_FLOOR, 2000);
                if let Some(geork) = ctx.instance_npc(world, GEORK) {
                    ctx.delete_npc_of(geork);
                }
            }
            ctx.set_instance_status(world, status + 1);
        }
        _ => {}
    }
}

fn banner(ctx: &mut QuestCtx, world: i32, text: i32, ms: i32) {
    ctx.instance_screen_message_npc_string(world, text, TOP_CENTER, ms, true, &[]);
}

impl QuestScript for CommandPost {
    fn id(&self) -> i32 {
        // An `InstanceScript`, not a quest.
        -1
    }
    fn name(&self) -> &'static str {
        "CommandPost"
    }
    fn html_dir(&self) -> &'static str {
        "instances/CommandPost"
    }
    fn start_npcs(&self) -> &[i32] {
        &[DEVIANNE]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[DEVIANNE]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[BURNSTEIN, 23590, 23591, 23592, 23593, 23594]
    }
    fn move_finished_npcs(&self) -> &[i32] {
        MOVE_FINISHED_NPCS
    }
    fn instance_templates(&self) -> &[i32] {
        &[TEMPLATE_ID]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        // Its own words for one who stands off or is not due yet.
        let not_yet =
            sm_ids::YOU_HAVE_ENTERED_ANOTHER_INSTANT_ZONE_THEREFORE_YOU_CANNOT_ENTER_CORRESPONDING_DUNGEON;
        if event == "enterInstance"
            && ctx.npc_id == DEVIANNE
            && may_enter(
                ctx,
                TEMPLATE_ID,
                "must go closer to Gatekeeper Spirit.",
                not_yet,
            )
        {
            ctx.enter_instance(TEMPLATE_ID);
        }
        None
    }

    fn on_instance_enter(&self, ctx: &mut QuestCtx, _instance_id: i32, _first_enter: bool) {
        ctx.add_repeating_timer(CHECK, 3000, 0, ctx.player);
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        if event != CHECK {
            return;
        }
        let world = ctx.player_instance();
        if ctx.instance_template(world) != TEMPLATE_ID {
            ctx.cancel_timer(CHECK, 0, ctx.player);
            return;
        }
        // Everyone's clock runs; one of those present speaks for all.
        let first = ctx
            .instance_players(world)
            .into_iter()
            .find(|&p| pos_of(ctx.world, p).is_some());
        if first == Some(ctx.player) {
            check_status(ctx, world);
        }
    }

    fn on_move_finished(&self, ctx: &mut QuestCtx) {
        let (npc, world) = (ctx.npc, ctx.npc_instance());
        if ctx.instance_template(world) != TEMPLATE_ID || ctx.is_targetable(npc) {
            return;
        }
        ctx.npc_set_invul(npc, false);
        ctx.npc_set_targetable(npc, true);
        let Some((x, y, _)) = pos_of(ctx.world, npc) else {
            return;
        };
        let nearest = ctx
            .instance_players(world)
            .into_iter()
            .filter(|&p| !ctx.is_oid_dead(p))
            .filter_map(|p| {
                let at = pos_of(ctx.world, p)?;
                Some((p, f64::from(at.0 - x).hypot(f64::from(at.1 - y))))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((player, _)) = nearest {
            ctx.npc_set_running(npc);
            ctx.npc_attack_player_desire(npc, player);
        }
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        let world = ctx.npc_instance();
        if ctx.instance_template(world) != TEMPLATE_ID {
            return;
        }
        if ctx.npc_id == BURNSTEIN {
            let minutes = ctx.world.cfg.general.instance_finish_time_min;
            ctx.finish_instance(world, minutes);
            banner(ctx, world, BURNSTEIN_DEFEATED, 10_000);
            return;
        }
        let Some(&(_, group, to)) = VANGUARD.iter().find(|v| v.0 == ctx.npc_id) else {
            return;
        };
        let fell = pos_of(ctx.world, ctx.npc);
        for freed in ctx.spawn_instance_group(world, group) {
            if let Some(at) = fell {
                ctx.npc_teleport(freed, at);
            }
            hold(ctx, freed);
            ctx.npc_move_to(freed, to);
        }
    }
}

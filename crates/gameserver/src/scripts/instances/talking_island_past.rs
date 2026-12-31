//! Talking Island Past (instance template 241) — port of
//! `dist/game/data/scripts/instances/TalkingIslandPast/`: the village before
//! its fall, where the Mother Tree's memory takes the player of
//! [`crate::scripts::quests::q10385_red_thread_of_fate`]. The Mysterious Dark Knight comes up
//! outside the temple once they have spoken with Biotin.
//!
//! F246: whoever passed the temple's two watchers on the way to Biotin was
//! known to them already, so on the way back no knight came. Each return to
//! the village brought another knight beside the first. Both of Java's plain
//! events are gone: the tree lets the player in, and no page has `exitInstance`.

use crate::game_loop::quests::{QuestCtx, QuestScript};
use crate::scripts::instances::pailaka_song_of_ice_and_fire::send_back;
use crate::scripts::quests::q10385_red_thread_of_fate as q10385;
use crate::scripts::quests::q10751_winds_of_fate_encounters::TOP_CENTER;

pub const TEMPLATE_ID: i32 = 241;

const DARIN: i32 = 33748;
const ROXXY: i32 = 33749;
pub const MYSTERIOUS_DARK_KNIGHT: i32 = 33751;
const INVISIBLE_TI_NPC: i32 = 18919;

const TOWN: (i32, i32, i32) = (210_799, 13_426, -3720);
/// Where the knight comes up: by the first watcher, by the second, and for
/// one who comes back.
const TI_LOC_1: (i32, i32, i32, i32) = (210_779, 15_547, -3732, 0);
const TI_LOC_2: (i32, i32, i32, i32) = (209_267, 14_943, -3729, 0);
const TI_LOC_3: (i32, i32, i32, i32) = (210_332, 13_156, -3729, 0);
const TALKING_ISLAND_ZONE: i32 = 12035;

const A_MYSTERIOUS_DARK_KNIGHT_IS_HERE: i32 = 1_801_805;
const TALK_TO_THE_MYSTERIOUS_DARK_KNIGHT: i32 = 1_801_806;

pub struct TalkingIslandPast;

/// The knight comes up at `at` and follows the player.
fn bring_knight(ctx: &mut QuestCtx, world: i32, at: (i32, i32, i32, i32)) {
    if ctx.instance_npc(world, MYSTERIOUS_DARK_KNIGHT).is_some() {
        return;
    }
    let Some(knight) = ctx.spawn_in_instance(world, MYSTERIOUS_DARK_KNIGHT, at) else {
        return;
    };
    let player = ctx.player;
    ctx.npc_set_running(knight);
    ctx.npc_start_follow(knight, player);
    ctx.send_screen_message_npc_string(A_MYSTERIOUS_DARK_KNIGHT_IS_HERE, TOP_CENTER, 5000);
    ctx.add_timer("MSG", 5000, 0, player);
}

/// Biotin has sent the player outside; `memo` 2 once the knight has come.
fn awaits_knight(ctx: &mut QuestCtx, memo: i32) -> bool {
    ctx.other_quest_cond(q10385::QUEST_NAME) == 21
        && ctx.other_quest_memo_state(q10385::QUEST_NAME) == memo
}

impl QuestScript for TalkingIslandPast {
    fn id(&self) -> i32 {
        // An `InstanceScript`, not a quest.
        -1
    }
    fn name(&self) -> &'static str {
        "TalkingIslandPast"
    }
    fn html_dir(&self) -> &'static str {
        "instances/TalkingIslandPast"
    }
    fn start_npcs(&self) -> &[i32] {
        &[]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[DARIN, ROXXY, MYSTERIOUS_DARK_KNIGHT]
    }
    fn first_talk_npcs(&self) -> &[i32] {
        &[DARIN, ROXXY, MYSTERIOUS_DARK_KNIGHT]
    }
    fn creature_see_npcs(&self) -> &[i32] {
        &[INVISIBLE_TI_NPC]
    }
    fn exit_zone_ids(&self) -> &[i32] {
        &[TALKING_ISLAND_ZONE]
    }
    fn instance_templates(&self) -> &[i32] {
        &[TEMPLATE_ID]
    }

    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_first_talk(&self, ctx: &mut QuestCtx) -> Option<String> {
        Some(format!("{}.html", ctx.npc_id))
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        if ctx.instance_template(ctx.player_instance()) != TEMPLATE_ID {
            return;
        }
        match event {
            "MSG" => ctx.send_screen_message_npc_string(
                TALK_TO_THE_MYSTERIOUS_DARK_KNIGHT,
                TOP_CENTER,
                5000,
            ),
            "TELEPORT" => ctx.teleport_to(TOWN.0, TOWN.1, TOWN.2),
            _ => {}
        }
    }

    fn on_instance_enter(&self, ctx: &mut QuestCtx, instance_id: i32, _first_enter: bool) {
        if awaits_knight(ctx, 2) {
            bring_knight(ctx, instance_id, TI_LOC_3);
        }
    }

    fn on_exit_zone(&self, ctx: &mut QuestCtx, creature: i32, _zone_id: i32) {
        send_back(ctx, creature, TEMPLATE_ID);
    }

    fn on_creature_see(&self, ctx: &mut QuestCtx, creature: i32) {
        let world = ctx.npc_instance();
        if creature != ctx.player || ctx.instance_template(world) != TEMPLATE_ID {
            return;
        }
        let npc = ctx.npc;
        if !awaits_knight(ctx, 1) {
            // F246: they may come by again.
            ctx.npc_forget_seen(npc, creature);
            return;
        }
        let first = ctx.npc_location(npc).is_some_and(|(x, y, ..)| {
            f64::from(x - TI_LOC_1.0).hypot(f64::from(y - TI_LOC_1.1)) < 1000.0
        });
        ctx.with_other_quest(q10385::QUEST_NAME, |q| q.set_memo_state(2));
        bring_knight(ctx, world, if first { TI_LOC_1 } else { TI_LOC_2 });
    }
}

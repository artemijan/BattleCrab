//! `instances/GolbergRoom`: Golberg's treasure room (template 207).
//!
//! - Sora (34091) takes a party leader's Golberg Room Key (91636) and
//!   enters the instance; the rest of the party is put by the leader.
//! - Five seconds later Golberg walks out talking ("Rats have become kings
//!   while I've been dormant.", then two more lines seven seconds apart).
//! - Golberg's death finishes the instance and starts a chest a second
//!   around the room for the killer's party: up to 2, 3, 5, 8, 11, 14, 17
//!   or 28 chests for a party of 2 to 9 (28 for a GM).
//!
//! # Java quirks kept
//!
//! - The key is taken before `enterInstance` runs its conditions, so a
//!   refused entry still costs it. The template asks for at least 18 in the
//!   group, more than a party holds, so only a GM gets in.
//! - Each chest count is one more than its limit (`<=` against a counter
//!   from 0), and a party of 1 or over 9 gets none.
//! - The chest timer is bound to Golberg's body, so the chests stop when the
//!   corpse decays.
//! - The leave registration does nothing, and the chest's kill does nothing.

use crate::game_loop::quests::{QuestCtx, QuestScript};

const SORA: i32 = 34091;
const GOLBERG: i32 = 18359;
const GOLBERG_TREASURE_CHEST: i32 = 18357;
const GOLBERG_KEY_ROOM: i32 = 91636;
const TEMPLATE_ID: i32 = 207;

const TREASURE_COUNTER: &str = "treasureCounter";

/// `ExShowScreenMessage(text, 5000)`: top center.
fn screen_message(ctx: &mut QuestCtx, text: &str) {
    ctx.show_screen_message(text, 2, 5000);
}

/// The chest limit for the killer: 27 for a GM, else by party size.
fn treasure_limit(ctx: &QuestCtx, player: i32) -> Option<i64> {
    if crate::game_loop::helpers::is_gm(ctx.world, player) {
        return Some(27);
    }
    match ctx.party_members()?.len() {
        2 => Some(1),
        3 => Some(2),
        4 => Some(4),
        5 => Some(7),
        6 => Some(10),
        7 => Some(13),
        8 => Some(16),
        9 => Some(27),
        _ => None,
    }
}

/// `ENTER`.
fn enter(ctx: &mut QuestCtx) -> Option<String> {
    let player = ctx.player;
    let Some(party) = ctx.party_members() else {
        return Some("no_party.htm".to_string());
    };
    if ctx.quest_items_count(GOLBERG_KEY_ROOM) == 0 {
        return Some("no_item.htm".to_string());
    }
    ctx.take_items(GOLBERG_KEY_ROOM, 1);
    ctx.enter_instance(TEMPLATE_ID);
    let instance = ctx.player_instance();
    if instance == 0 {
        return None;
    }
    let (x, y, z) = crate::game_loop::space::position::pos_of(ctx.world, player)?;
    for member in party {
        if member == player {
            continue;
        }
        // `teleToLocation(player, 10, world)`.
        let to = (x + ctx.world.roll(21) - 10, y + ctx.world.roll(21) - 10, z);
        if crate::game_loop::helpers::instance_of(ctx.world, member) == instance {
            crate::game_loop::combat::death::teleport_player(ctx.world, member, to.0, to.1, to.2);
        } else {
            crate::game_loop::space::instances::enter_at(ctx.world, member, instance, Some(to));
        }
    }
    let golberg = ctx.instance_npc(instance, GOLBERG).unwrap_or(0);
    ctx.start_quest_timer_for("GOLBERG_MOVE", 5000, golberg, player, false);
    None
}

/// `instances/GolbergRoom/GolbergRoom`.
pub struct GolbergRoom;

impl QuestScript for GolbergRoom {
    fn id(&self) -> i32 {
        -1
    }
    fn name(&self) -> &'static str {
        "GolbergRoom"
    }
    fn html_dir(&self) -> &'static str {
        "instances/GolbergRoom"
    }
    fn start_npcs(&self) -> &[i32] {
        &[SORA]
    }
    fn talk_npcs(&self) -> &[i32] {
        &[SORA]
    }
    fn kill_npcs(&self) -> &[i32] {
        &[GOLBERG, GOLBERG_TREASURE_CHEST]
    }
    fn instance_template_ids(&self) -> &[i32] {
        &[TEMPLATE_ID]
    }
    fn on_talk(&self, _ctx: &mut QuestCtx) -> Option<String> {
        None
    }

    fn on_event(&self, ctx: &mut QuestCtx, event: &str) -> Option<String> {
        if event == "ENTER" && ctx.npc_id == SORA {
            return enter(ctx);
        }
        None
    }

    fn on_timer_event(&self, ctx: &mut QuestCtx, event: &str) {
        let (npc, player) = (ctx.npc, ctx.player);
        let instance = ctx.player_instance();
        match event {
            "GOLBERG_MOVE" => {
                if instance != 0 {
                    screen_message(ctx, "Rats have become kings while I've been dormant.");
                    let golberg = ctx.instance_npc(instance, GOLBERG).unwrap_or(0);
                    ctx.start_quest_timer_for("NEXT_TEXT", 7000, golberg, player, false);
                }
                ctx.npc_move_to(npc, (11711, -86508, -10928));
            }
            "NEXT_TEXT" if instance != 0 => {
                screen_message(
                    ctx,
                    "Zaken or whatever is going wild all over the southern sea.",
                );
                let golberg = ctx.instance_npc(instance, GOLBERG).unwrap_or(0);
                ctx.start_quest_timer_for("NEXT_TEXT_2", 7000, golberg, player, false);
            }
            "NEXT_TEXT_2" if instance != 0 => {
                screen_message(ctx, "Who dare enter my place? Zaken sent you?");
            }
            "SPAWN_TRESURE" if instance != 0 => {
                let Some(limit) = treasure_limit(ctx, player) else {
                    return;
                };
                let counter = ctx.instance_param(instance, TREASURE_COUNTER);
                if counter <= limit {
                    let x = 11708 + ctx.world.roll(2001) - 1000;
                    let y = -86505 + ctx.world.roll(2001) - 1000;
                    ctx.add_spawn(GOLBERG_TREASURE_CHEST, (x, y, -10928, 0), true, 0, instance);
                    ctx.start_quest_timer_for("SPAWN_TRESURE", 1000, npc, player, false);
                    ctx.set_instance_param(instance, TREASURE_COUNTER, counter + 1);
                }
            }
            _ => {}
        }
    }

    fn on_kill(&self, ctx: &mut QuestCtx) {
        if ctx.npc_id != GOLBERG {
            return;
        }
        let (npc, player) = (ctx.npc, ctx.player);
        ctx.start_quest_timer_for("SPAWN_TRESURE", 1000, npc, player, false);
        let instance = ctx.npc_instance();
        if instance != 0 {
            let delay = ctx.world.cfg.general.instance_finish_time_min;
            ctx.finish_instance(instance, delay);
        }
    }
}
